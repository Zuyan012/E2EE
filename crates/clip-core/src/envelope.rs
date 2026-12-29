//! Susunan satu amplop, persis seperti tabel "Susunan amplop" di laporan.
//!
//! ```text
//!   0  versi 4 · jenis 1 · pengirim 16 · nomor urut 8 · versi daftar 8 · waktu 8 · n 1   = 46 byte
//!  46  n × (nomor penerima 16 · kunci HPKE 32 · kunci item terbungkus 48)
//!      nonce 24 · panjang isi 4 · isi (kelipatan 256, tambah 16)
//!      tanda tangan 64
//! ```
//!
//! Dua lapis menjaga isinya. AAD mengikat isi dan kunci ke header, dan tanda tangan mengikat
//! semuanya ke pengirim.

use chacha20poly1305::XChaCha20Poly1305;
use chacha20poly1305::aead::{Aead, KeyInit, Payload};
use zeroize::Zeroizing;

use crate::Error;
use crate::codec::{Encode, Reader, Writer};
use crate::ids::{DeviceId, ListVersion, Seq, Time};
use crate::keys::{Domain, Identity, KemPk, SIGNATURE, SignPk, verify};
use crate::pad::{BLOCK, pad, unpad};
use crate::random::random;
use crate::wrap::{self, ENC, ItemKey, WRAPPED};

/// Batas ukuran amplop, sama dengan batas di relay.
pub const MAX_ENVELOPE: usize = 128 * 1024;

const MAGIC: [u8; 4] = *b"CLP1";
const HEAD: usize = 46;
const SLOT: usize = 16 + ENC + WRAPPED;
const NONCE: usize = 24;
const TAG: usize = 16;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Text = 1,
    File = 2,
    List = 3,
}

impl Kind {
    fn from_byte(b: u8) -> Result<Self, Error> {
        match b {
            1 => Ok(Kind::Text),
            2 => Ok(Kind::File),
            3 => Ok(Kind::List),
            _ => Err(Error::BadKind),
        }
    }
}

/// Bagian amplop yang bisa dibaca siapa saja, termasuk relay.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Header {
    pub kind: Kind,
    pub sender: DeviceId,
    pub seq: Seq,
    /// Versi daftar yang dipakai pengirim.
    pub list_version: ListVersion,
    /// Hanya untuk tampilan, tidak dipakai untuk keputusan.
    pub time: Time,
}

/// AAD untuk satu bungkusan kunci: 46 byte pertama amplop ditambah nomor penerima.
fn wrap_aad(head: &[u8], recipient: &DeviceId) -> Vec<u8> {
    [head, &recipient.0].concat()
}

/// Enkripsi `body` untuk `to`, lalu tanda tangani.
pub fn seal(me: &Identity, header: Header, to: &[(DeviceId, KemPk)], body: &[u8]) -> Result<Vec<u8>, Error> {
    let count = u8::try_from(to.len()).map_err(|_| Error::TooLarge)?;
    let mut w = Writer::new();
    w.bytes(&MAGIC).u8(header.kind as u8);
    header.sender.encode(&mut w);
    header.seq.encode(&mut w);
    header.list_version.encode(&mut w);
    header.time.encode(&mut w);
    w.u8(count);
    let head = w.into_vec();

    // Kunci baru untuk setiap amplop, jadi pasangan kunci dan nonce tidak pernah terulang.
    let key = ItemKey::random()?;
    let mut w = Writer::new();
    w.bytes(&head);
    for (id, pk) in to {
        let (enc, wrapped) = wrap::wrap(&key, pk, &wrap_aad(&head, id))?;
        w.bytes(&id.0).bytes(&enc).bytes(&wrapped);
    }
    let aad = w.into_vec();

    let nonce: [u8; NONCE] = random()?;
    let sealed = XChaCha20Poly1305::new(key.0.as_slice().try_into().map_err(|_| Error::BadBody)?)
        .encrypt(&nonce.into(), Payload { msg: &pad(body), aad: &aad })
        .map_err(|_| Error::BadBody)?;

    let mut w = Writer::new();
    w.bytes(&aad).bytes(&nonce).block(&sealed);
    let mut raw = w.into_vec();
    let sig = me.sign(Domain::ITEM, &raw);
    raw.extend_from_slice(&sig);
    if raw.len() > MAX_ENVELOPE {
        return Err(Error::TooLarge);
    }
    Ok(raw)
}

/// Amplop yang bentuknya benar, tetapi **belum dipercaya**.
///
/// Semua field-nya pinjaman dari byte yang diterima. Tanda tangan diperiksa atas byte itu juga;
/// tidak ada yang di-encode ulang.
pub struct Envelope<'a> {
    header: Header,
    /// 46 byte pertama.
    head: &'a [u8],
    /// Semua byte sebelum nonce: header dan daftar penerima.
    aad: &'a [u8],
    slots: &'a [u8],
    nonce: &'a [u8; NONCE],
    body: &'a [u8],
    /// Semua byte sebelum tanda tangan.
    signed: &'a [u8],
    sig: &'a [u8; SIGNATURE],
}

impl<'a> Envelope<'a> {
    /// Langkah 2 di "Menerima teks": tolak yang terlalu besar, versi asing, dan byte sisa.
    pub fn parse(raw: &'a [u8]) -> Result<Self, Error> {
        if raw.len() > MAX_ENVELOPE {
            return Err(Error::TooLarge);
        }
        let (signed, sig) = raw.split_last_chunk().ok_or(Error::Short)?;
        let (head, _) = signed.split_at_checked(HEAD).ok_or(Error::Short)?;

        let mut r = Reader::new(head);
        if r.array()? != MAGIC {
            return Err(Error::BadVersion);
        }
        let header = Header {
            kind: Kind::from_byte(r.u8()?)?,
            sender: DeviceId(r.array()?),
            seq: Seq(r.u64()?),
            list_version: ListVersion(r.u64()?),
            time: Time(r.u64()?),
        };
        // Paling banyak 255 × 96 byte, jadi perkaliannya tidak mungkin meluap.
        let slots_len = usize::from(r.u8()?).saturating_mul(SLOT);
        r.finish()?;

        let (aad, rest) = signed.split_at_checked(HEAD.saturating_add(slots_len)).ok_or(Error::Short)?;
        let (_, slots) = aad.split_at_checked(HEAD).ok_or(Error::Short)?;

        let mut r = Reader::new(rest);
        let nonce = r.array_ref()?;
        let body = r.block(MAX_ENVELOPE)?;
        r.finish()?;
        // Kelipatan 256 yang tidak nol, ditambah tag.
        let padded = body.len().checked_sub(TAG).ok_or(Error::BadValue)?;
        if padded == 0 || !padded.is_multiple_of(BLOCK) {
            return Err(Error::BadValue);
        }
        Ok(Envelope { header, head, aad, slots, nonce, body, signed, sig })
    }

    pub fn header(&self) -> &Header {
        &self.header
    }

    pub fn nonce(&self) -> &[u8; NONCE] {
        self.nonce
    }

    pub fn body(&self) -> &[u8] {
        self.body
    }

    /// Nomor semua penerima. Relay memakainya untuk memilih antrean.
    pub fn recipients(&self) -> impl Iterator<Item = DeviceId> + 'a {
        slots(self.slots).map(|(id, _, _)| id)
    }

    /// Langkah 4: apakah byte yang diterima ini benar ditandatangani pemilik `pk`?
    pub fn verify(&self, pk: &SignPk) -> Result<(), Error> {
        verify(Domain::ITEM, pk, self.signed, self.sig)
    }

    /// Langkah 7: buka kunci item, lalu isi, lalu periksa padding.
    pub fn decrypt(&self, me: &Identity, my_id: DeviceId) -> Result<Zeroizing<Vec<u8>>, Error> {
        let (_, enc, wrapped) = slots(self.slots).find(|(id, _, _)| *id == my_id).ok_or(Error::NotForMe)?;
        let key = wrap::unwrap(enc, wrapped, me.kem(), &wrap_aad(self.head, &my_id))?;
        let padded = XChaCha20Poly1305::new(key.0.as_slice().try_into().map_err(|_| Error::BadBody)?)
            .decrypt(self.nonce.into(), Payload { msg: self.body, aad: self.aad })
            .map(Zeroizing::new)
            .map_err(|_| Error::BadBody)?;
        Ok(Zeroizing::new(unpad(&padded)?.to_vec()))
    }
}

/// Pecah bagian penerima menjadi (nomor, kunci HPKE, kunci terbungkus).
fn slots(raw: &[u8]) -> impl Iterator<Item = (DeviceId, &[u8; ENC], &[u8; WRAPPED])> {
    raw.as_chunks::<SLOT>().0.iter().filter_map(|slot| {
        let (id, rest) = slot.split_first_chunk()?;
        let (enc, rest) = rest.split_first_chunk()?;
        let (wrapped, _) = rest.split_first_chunk()?;
        Some((DeviceId(*id), enc, wrapped))
    })
}
