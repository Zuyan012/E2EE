//! HPKE mode Base (RFC 9180), ditulis tangan untuk belajar.
//!
//! **Jangan dipakai crate lain.** Program utama memakai crate `hpke`. Kode di sini belum
//! ditinjau siapa pun, tidak menghapus kunci dari memori, dan hanya punya satu ciphersuite.
//!
//! Gagasannya dalam empat langkah:
//!
//! 1. Pengirim membuat pasangan kunci sekali pakai, lalu melakukan Diffie-Hellman dengan
//!    public key penerima ([`encap_with`]). Penerima mengulanginya dengan private key-nya
//!    ([`decap`]) dan sampai di angka yang sama.
//! 2. Angka itu tidak langsung dipakai sebagai kunci. Ia diperas dengan HKDF bersama kedua
//!    public key, supaya hasilnya acak merata dan terikat ke percakapan ini.
//! 3. Dari rahasia itu diturunkan kunci AEAD, nonce dasar, dan rahasia ekspor ([`key_schedule`]).
//! 4. Tiap pesan memakai nonce dasar XOR nomor urut ([`Context`]), jadi nonce tidak pernah sama.
//!
//! Mau mengerjakannya sendiri? Hapus isi berkas ini. `tests/rfc9180_a21.rs` tetap menjadi penilainya.

use chacha20poly1305::ChaCha20Poly1305;
use chacha20poly1305::aead::{Aead, KeyInit, Payload};
use hmac::{Hmac, Mac};
use sha2::Sha256;

/// DHKEM(X25519, HKDF-SHA256)
const KEM_ID: u16 = 0x0020;
/// HKDF-SHA256
const KDF_ID: u16 = 0x0001;
/// ChaCha20Poly1305
const AEAD_ID: u16 = 0x0003;
/// Mode Base: pengirim tidak membuktikan siapa dirinya. Itu sebabnya item di program utama
/// tetap harus ditandatangani.
const MODE_BASE: u8 = 0x00;

const VERSION_LABEL: &[u8] = b"HPKE-v1";

#[derive(Debug, PartialEq, Eq)]
pub enum Error {
    /// Hasil Diffie-Hellman nol semua, artinya public key lawan berorde kecil (RFC 9180 bagian 7.1.4).
    ZeroSharedSecret,
    /// Ciphertext atau AAD tidak cocok.
    Open,
    /// Nomor urut habis.
    MessageLimit,
}

// ---------------------------------------------------------------------------
// HKDF (RFC 5869) di atas HMAC
// ---------------------------------------------------------------------------

fn hmac(key: &[u8], parts: &[&[u8]]) -> [u8; 32] {
    let mut mac = Hmac::<Sha256>::new_from_slice(key).expect("HMAC menerima kunci sepanjang apa pun");
    parts.iter().for_each(|p| mac.update(p));
    mac.finalize().into_bytes().into()
}

/// Memadatkan masukan yang tidak merata menjadi satu kunci 32 byte yang merata.
fn extract(salt: &[u8], ikm: &[&[u8]]) -> [u8; 32] {
    hmac(salt, ikm)
}

/// Merentangkan satu kunci menjadi `len` byte: T(i) = HMAC(prk, T(i-1) || info || i).
fn expand(prk: &[u8; 32], info: &[&[u8]], len: usize) -> Vec<u8> {
    assert!(len <= 255 * 32, "HKDF hanya bisa menghasilkan 255 blok");
    let mut out = Vec::with_capacity(len);
    let mut block: Vec<u8> = Vec::new();
    for i in 1..=255u8 {
        if out.len() >= len {
            break;
        }
        let parts: Vec<&[u8]> = [&[block.as_slice()], info, &[std::slice::from_ref(&i)]].concat();
        block = hmac(prk, &parts).to_vec();
        out.extend_from_slice(&block);
    }
    out.truncate(len);
    out
}

// ---------------------------------------------------------------------------
// HKDF berlabel (bagian 4). Label mencegah satu nilai turunan dipakai untuk dua tujuan.
// ---------------------------------------------------------------------------

fn labeled_extract(suite: &[u8], salt: &[u8], label: &str, ikm: &[u8]) -> [u8; 32] {
    extract(salt, &[VERSION_LABEL, suite, label.as_bytes(), ikm])
}

fn labeled_expand(suite: &[u8], prk: &[u8; 32], label: &str, info: &[u8], len: usize) -> Vec<u8> {
    let len_bytes = u16::try_from(len).expect("panjangnya konstan dan kecil").to_be_bytes();
    expand(prk, &[&len_bytes, VERSION_LABEL, suite, label.as_bytes(), info], len)
}

fn labeled_expand32(suite: &[u8], prk: &[u8; 32], label: &str, info: &[u8]) -> [u8; 32] {
    labeled_expand(suite, prk, label, info, 32).try_into().expect("diminta tepat 32 byte")
}

fn kem_suite() -> Vec<u8> {
    [b"KEM".as_slice(), &KEM_ID.to_be_bytes()].concat()
}

fn hpke_suite() -> Vec<u8> {
    [b"HPKE".as_slice(), &KEM_ID.to_be_bytes(), &KDF_ID.to_be_bytes(), &AEAD_ID.to_be_bytes()].concat()
}

// ---------------------------------------------------------------------------
// DHKEM (bagian 4.1)
// ---------------------------------------------------------------------------

/// Titik dasar X25519: koordinat u = 9.
const BASE_POINT: [u8; 32] = {
    let mut p = [0; 32];
    p[0] = 9;
    p
};

fn public_key(sk: &[u8; 32]) -> [u8; 32] {
    x25519_dalek::x25519(*sk, BASE_POINT)
}

fn dh(sk: &[u8; 32], pk: &[u8; 32]) -> Result<[u8; 32], Error> {
    let shared = x25519_dalek::x25519(*sk, *pk);
    if shared == [0; 32] { Err(Error::ZeroSharedSecret) } else { Ok(shared) }
}

/// Pasangan (private key, public key) yang diturunkan dari bahan acak `ikm`.
pub fn derive_key_pair(ikm: &[u8]) -> ([u8; 32], [u8; 32]) {
    let prk = labeled_extract(&kem_suite(), b"", "dkp_prk", ikm);
    let sk = labeled_expand32(&kem_suite(), &prk, "sk", b"");
    (sk, public_key(&sk))
}

/// Mencampur kedua public key ke dalam rahasia, supaya rahasia itu hanya berlaku untuk pasangan ini.
fn extract_and_expand(dh: &[u8; 32], enc: &[u8; 32], pk_r: &[u8; 32]) -> [u8; 32] {
    let kem_context = [enc.as_slice(), pk_r].concat();
    let prk = labeled_extract(&kem_suite(), b"", "eae_prk", dh);
    labeled_expand32(&kem_suite(), &prk, "shared_secret", &kem_context)
}

/// Sisi pengirim. Mengembalikan (rahasia bersama, `enc`); `enc` dikirim terbuka ke penerima.
///
/// `sk_e` harus acak dan hanya dipakai sekali. Di sini ia menjadi argumen supaya bisa
/// dicocokkan dengan RFC; pustaka sungguhan membuatnya sendiri.
pub fn encap_with(sk_e: &[u8; 32], pk_r: &[u8; 32]) -> Result<([u8; 32], [u8; 32]), Error> {
    let enc = public_key(sk_e);
    let shared = extract_and_expand(&dh(sk_e, pk_r)?, &enc, pk_r);
    Ok((shared, enc))
}

/// Sisi penerima: rahasia bersama yang sama, dari `enc` dan private key penerima.
pub fn decap(enc: &[u8; 32], sk_r: &[u8; 32]) -> Result<[u8; 32], Error> {
    Ok(extract_and_expand(&dh(sk_r, enc)?, enc, &public_key(sk_r)))
}

// ---------------------------------------------------------------------------
// Jadwal kunci (bagian 5.1), dengan psk dan psk_id kosong karena modenya Base
// ---------------------------------------------------------------------------

pub struct KeySchedule {
    pub key_schedule_context: Vec<u8>,
    pub secret: [u8; 32],
    pub key: [u8; 32],
    pub base_nonce: [u8; 12],
    pub exporter_secret: [u8; 32],
}

pub fn key_schedule(shared_secret: &[u8; 32], info: &[u8]) -> KeySchedule {
    let suite = hpke_suite();
    let psk_id_hash = labeled_extract(&suite, b"", "psk_id_hash", b"");
    let info_hash = labeled_extract(&suite, b"", "info_hash", info);
    let context = [&[MODE_BASE], psk_id_hash.as_slice(), &info_hash].concat();

    let secret = labeled_extract(&suite, shared_secret, "secret", b"");
    KeySchedule {
        key: labeled_expand32(&suite, &secret, "key", &context),
        base_nonce: labeled_expand(&suite, &secret, "base_nonce", &context, 12)
            .try_into()
            .expect("diminta tepat 12 byte"),
        exporter_secret: labeled_expand32(&suite, &secret, "exp", &context),
        secret,
        key_schedule_context: context,
    }
}

// ---------------------------------------------------------------------------
// Konteks enkripsi (bagian 5.2 dan 5.3)
// ---------------------------------------------------------------------------

/// Satu arah percakapan. Pengirim dan penerima masing-masing memegang satu, dan nomor
/// urutnya harus berjalan bersama.
pub struct Context {
    cipher: ChaCha20Poly1305,
    base_nonce: [u8; 12],
    seq: u64,
    exporter_secret: [u8; 32],
}

impl Context {
    fn new(ks: KeySchedule) -> Self {
        Context {
            cipher: ChaCha20Poly1305::new(&ks.key.into()),
            base_nonce: ks.base_nonce,
            seq: 0,
            exporter_secret: ks.exporter_secret,
        }
    }

    /// Nonce dasar XOR nomor urut (big-endian, rata kanan). Nomor urut tidak pernah berulang,
    /// jadi nonce-nya juga tidak.
    pub fn next_nonce(&self) -> [u8; 12] {
        let mut nonce = self.base_nonce;
        for (n, s) in nonce[4..].iter_mut().zip(self.seq.to_be_bytes()) {
            *n ^= s;
        }
        nonce
    }

    fn advance(&mut self) -> Result<(), Error> {
        self.seq = self.seq.checked_add(1).ok_or(Error::MessageLimit)?;
        Ok(())
    }

    pub fn seal(&mut self, aad: &[u8], pt: &[u8]) -> Result<Vec<u8>, Error> {
        let ct = self
            .cipher
            .encrypt(&self.next_nonce().into(), Payload { msg: pt, aad })
            .map_err(|_| Error::MessageLimit)?;
        self.advance()?;
        Ok(ct)
    }

    /// Nomor urut hanya maju kalau pesannya sah. Pesan palsu tidak menggeser hitungan.
    pub fn open(&mut self, aad: &[u8], ct: &[u8]) -> Result<Vec<u8>, Error> {
        let pt = self.cipher.decrypt(&self.next_nonce().into(), Payload { msg: ct, aad }).map_err(|_| Error::Open)?;
        self.advance()?;
        Ok(pt)
    }

    /// Menurunkan rahasia lain dari percakapan yang sama, untuk keperluan di luar enkripsi.
    pub fn export(&self, exporter_context: &[u8], len: usize) -> Vec<u8> {
        labeled_expand(&hpke_suite(), &self.exporter_secret, "sec", exporter_context, len)
    }
}

/// `SetupBaseS`: konteks pengirim dan `enc` yang harus ikut dikirim.
pub fn seal_context(sk_e: &[u8; 32], pk_r: &[u8; 32], info: &[u8]) -> Result<(Context, [u8; 32]), Error> {
    let (shared, enc) = encap_with(sk_e, pk_r)?;
    Ok((Context::new(key_schedule(&shared, info)), enc))
}

/// `SetupBaseR`: konteks penerima.
pub fn open_context(enc: &[u8; 32], sk_r: &[u8; 32], info: &[u8]) -> Result<Context, Error> {
    Ok(Context::new(key_schedule(&decap(enc, sk_r)?, info)))
}
