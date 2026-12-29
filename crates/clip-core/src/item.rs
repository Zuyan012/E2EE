//! Isi satu item, dan urutan pemeriksaan sebelum isinya boleh dibaca.

use std::fmt;

use zeroize::Zeroizing;

use crate::Error;
use crate::codec::{Decode, Encode};
use crate::envelope::{Envelope, Header, Kind, seal};
use crate::file::Manifest;
use crate::ids::{DeviceId, ListVersion, Seq, Time};
use crate::keys::Identity;
use crate::list::DeviceList;

/// Batas satu teks: 64 KiB.
pub const MAX_TEXT: usize = 64 * 1024;

pub enum Content {
    Text(Zeroizing<String>),
    /// File-nya sendiri ada di relay sebagai blob; ini kunci dan sidik jarinya.
    File(Manifest),
}

/// Isi tidak ikut tercetak, supaya tidak ada teks clipboard yang bocor lewat log.
impl fmt::Debug for Content {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Content::Text(_) => "Text(..)",
            Content::File(_) => "File(..)",
        })
    }
}

/// Item yang sudah lolos semua pemeriksaan.
#[derive(Debug)]
pub struct Opened {
    pub sender: DeviceId,
    pub seq: Seq,
    pub list_version: ListVersion,
    pub time: Time,
    pub content: Content,
}

pub fn seal_text(
    me: &Identity,
    my_id: DeviceId,
    list: &DeviceList,
    seq: Seq,
    now: Time,
    text: &str,
) -> Result<Vec<u8>, Error> {
    if text.len() > MAX_TEXT {
        return Err(Error::TooLarge);
    }
    seal_item(me, my_id, list, Kind::Text, seq, now, text.as_bytes())
}

pub fn seal_file(
    me: &Identity,
    my_id: DeviceId,
    list: &DeviceList,
    seq: Seq,
    now: Time,
    manifest: &Manifest,
) -> Result<Vec<u8>, Error> {
    let body = Zeroizing::new(manifest.to_bytes());
    seal_item(me, my_id, list, Kind::File, seq, now, &body)
}

fn seal_item(
    me: &Identity,
    my_id: DeviceId,
    list: &DeviceList,
    kind: Kind,
    seq: Seq,
    now: Time,
    body: &[u8],
) -> Result<Vec<u8>, Error> {
    let to = list.recipients(my_id);
    if to.is_empty() {
        return Err(Error::NoRecipients);
    }
    let header = Header { kind, sender: my_id, seq, list_version: list.version(), time: now };
    seal(me, header, &to, body)
}

/// Langkah 2 sampai 7 di "Menerima teks". **Urutannya tidak boleh ditukar.**
///
/// Fungsi ini murni: tidak ada state yang ia ubah, jadi amplop palsu tidak bisa meninggalkan
/// bekas. Menyimpan nomor urut (langkah 8) dilakukan pemanggilnya, dan hanya setelah `Ok`.
pub fn open(
    me: &Identity,
    my_id: DeviceId,
    list: &DeviceList,
    last_seq: Option<Seq>,
    raw: &[u8],
) -> Result<Opened, Error> {
    let env = Envelope::parse(raw)?; // 2. ukuran, versi, byte sisa
    let header = *env.header();
    if header.kind == Kind::List {
        return Err(Error::BadKind); // daftar perangkat punya jalurnya sendiri
    }
    let sender = list.get(&header.sender).ok_or(Error::UnknownSender)?; // 3. ada di daftarku
    env.verify(&sender.sign_pk)?; // 4. tanda tangan sah
    if header.seq <= last_seq.unwrap_or(Seq(0)) {
        return Err(Error::Replay); // 5. masih segar
    }
    if header.list_version > list.version() {
        return Err(Error::NeedList(header.list_version)); // 6. daftarku tertinggal
    }
    read(&env, me, my_id) // 7. baru buka isinya
}

/// Buka ulang amplop yang sudah pernah diterima dan disimpan di disk sendiri.
///
/// Nomor urutnya tidak diperiksa, karena sudah tercatat saat pertama diterima. Pemeriksaan lain
/// tetap jalan, termasuk apakah pengirimnya masih ada di daftar.
pub fn reopen(me: &Identity, my_id: DeviceId, list: &DeviceList, raw: &[u8]) -> Result<Opened, Error> {
    open(me, my_id, list, None, raw)
}

fn read(env: &Envelope<'_>, me: &Identity, my_id: DeviceId) -> Result<Opened, Error> {
    let header = *env.header();
    let body = env.decrypt(me, my_id)?;
    let content = match header.kind {
        Kind::Text if body.len() > MAX_TEXT => return Err(Error::TooLarge),
        Kind::Text => {
            let text = std::str::from_utf8(&body).map_err(|_| Error::BadValue)?;
            Content::Text(Zeroizing::new(text.to_owned()))
        }
        Kind::File => Content::File(Manifest::from_bytes(&body)?),
        Kind::List => return Err(Error::BadKind),
    };
    Ok(Opened { sender: header.sender, seq: header.seq, list_version: header.list_version, time: header.time, content })
}
