//! File sebesar apa pun dengan memori tetap.
//!
//! File dienkripsi per 64 KiB memakai pola STREAM: nomor chunk dan tanda "ini yang terakhir"
//! ikut masuk nonce. Chunk yang ditukar, dihilangkan, atau ditambah membuat nonce-nya tidak
//! cocok, dan file yang dipotong ketahuan karena chunk terakhirnya tidak bertanda.

use std::fmt;
use std::io::{Read, Write};

use aead_stream::{DecryptorBE32, EncryptorBE32};
use chacha20poly1305::XChaCha20Poly1305;
use sha2::{Digest, Sha256};
use zeroize::Zeroizing;

use crate::Error;
use crate::codec::{Decode, Encode, Reader, Writer};
use crate::ids::BlobId;
use crate::random::random;

/// Isi satu chunk sebelum dienkripsi.
pub const CHUNK: usize = 64 * 1024;
/// Ukuran satu chunk penuh setelah dienkripsi.
pub const SEALED_CHUNK: usize = CHUNK + TAG;
/// File terbesar yang boleh dikirim: 100 MiB.
pub const MAX_FILE: u64 = 100 * 1024 * 1024;

const TAG: usize = 16;
/// XChaCha20 punya nonce 24 byte. STREAM memakai 5 byte terakhir: 4 untuk nomor chunk dan 1
/// untuk tanda terakhir.
const NONCE: usize = 19;
const MAX_NAME: usize = 1024;

/// Kunci acak untuk satu unggahan. Unggahan yang diulang memakai kunci baru.
#[derive(Clone, PartialEq, Eq)]
pub struct FileKey(Zeroizing<[u8; 32]>);

impl FileKey {
    pub fn as_bytes(&self) -> &[u8; 32] {
        &self.0
    }
}

impl fmt::Debug for FileKey {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("FileKey(..)")
    }
}

/// Semua yang dibutuhkan penerima untuk membuka satu file. Dikirim sebagai item jenis 2.
#[derive(Clone, PartialEq, Eq)]
pub struct Manifest {
    pub blob: BlobId,
    pub key: FileKey,
    pub nonce: [u8; NONCE],
    /// Ukuran file asli.
    pub size: u64,
    /// SHA-256 dari ciphertext. Tanpa ini, perangkat lain yang tahu kunci file bisa menukar isinya.
    pub sha256: [u8; 32],
    /// Nama dari pengirim, **belum dibersihkan**. Pakai [`crate::names::safe_name`].
    pub name: String,
}

/// Nama file juga rahasia, jadi ikut disembunyikan.
impl fmt::Debug for Manifest {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "Manifest {{ blob: {}, key: {:?}, size: {}, .. }}", self.blob, self.key, self.size)
    }
}

/// Hasil enkripsi satu file, sebelum diberi nama dan tempat di relay.
#[derive(Debug)]
pub struct SealedFile {
    key: FileKey,
    nonce: [u8; NONCE],
    pub size: u64,
    pub sha256: [u8; 32],
}

impl SealedFile {
    pub fn into_manifest(self, blob: BlobId, name: &str) -> Manifest {
        let cut = name.floor_char_boundary(MAX_NAME);
        let name = name.get(..cut).unwrap_or_default().to_owned();
        Manifest { blob, key: self.key, nonce: self.nonce, size: self.size, sha256: self.sha256, name }
    }
}

/// Ukuran ciphertext untuk file sebesar `size`: tiap chunk mendapat tag 16 byte, dan file kosong
/// tetap punya satu chunk.
pub fn ciphertext_len(size: u64) -> u64 {
    let chunks = size.div_ceil(CHUNK as u64).max(1);
    size.saturating_add(chunks.saturating_mul(TAG as u64))
}

/// Enkripsi chunk demi chunk. Semua chunk selain yang terakhir harus penuh.
pub struct Encryptor {
    stream: EncryptorBE32<XChaCha20Poly1305>,
    hash: Sha256,
    done: SealedFile,
}

impl Encryptor {
    /// Selalu dengan kunci dan nonce baru. Tidak ada cara memilih sendiri keduanya, karena dua file
    /// dengan pasangan yang sama membocorkan XOR dari isinya.
    pub fn new() -> Result<Self, Error> {
        let key = FileKey(Zeroizing::new(random()?));
        let nonce = random()?;
        Ok(Encryptor {
            stream: EncryptorBE32::new(key.as_bytes().into(), (&nonce).into()),
            hash: Sha256::new(),
            done: SealedFile { key, nonce, size: 0, sha256: [0; 32] },
        })
    }

    pub fn next(&mut self, chunk: &[u8]) -> Result<Vec<u8>, Error> {
        if chunk.len() != CHUNK {
            return Err(Error::BadChunk);
        }
        self.count(chunk)?;
        let sealed = self.stream.encrypt_next(chunk).map_err(|_| Error::BadChunk)?;
        self.hash.update(&sealed);
        Ok(sealed)
    }

    /// Chunk terakhir, boleh pendek atau kosong. Mengambil `self`, jadi tidak ada chunk lagi setelahnya.
    pub fn last(mut self, chunk: &[u8]) -> Result<(Vec<u8>, SealedFile), Error> {
        if chunk.len() > CHUNK {
            return Err(Error::BadChunk);
        }
        self.count(chunk)?;
        let sealed = self.stream.encrypt_last(chunk).map_err(|_| Error::BadChunk)?;
        self.hash.update(&sealed);
        self.done.sha256 = self.hash.finalize().into();
        Ok((sealed, self.done))
    }

    fn count(&mut self, chunk: &[u8]) -> Result<(), Error> {
        self.done.size = self.done.size.saturating_add(chunk.len() as u64);
        if self.done.size > MAX_FILE { Err(Error::TooLarge) } else { Ok(()) }
    }
}

/// Dekripsi chunk demi chunk. Isi yang sudah keluar **belum boleh dipakai** sebelum
/// [`Decryptor::last`] berhasil, karena ukuran dan hash baru diketahui di ujung.
pub struct Decryptor {
    stream: DecryptorBE32<XChaCha20Poly1305>,
    hash: Sha256,
    size: u64,
    want_size: u64,
    want_hash: [u8; 32],
}

impl Decryptor {
    pub fn new(manifest: &Manifest) -> Self {
        Decryptor {
            stream: DecryptorBE32::new(manifest.key.as_bytes().into(), (&manifest.nonce).into()),
            hash: Sha256::new(),
            size: 0,
            want_size: manifest.size,
            want_hash: manifest.sha256,
        }
    }

    pub fn next(&mut self, sealed: &[u8]) -> Result<Vec<u8>, Error> {
        if sealed.len() != SEALED_CHUNK {
            return Err(Error::BadChunk);
        }
        let chunk = self.stream.decrypt_next(sealed).map_err(|_| Error::BadChunk)?;
        self.count(sealed, &chunk);
        // Berhenti begitu melewati ukuran yang dijanjikan, bukan setelah disk penuh.
        if self.size > self.want_size { Err(Error::BadSize) } else { Ok(chunk) }
    }

    /// Chunk terakhir, lalu ukuran, lalu hash.
    pub fn last(self, sealed: &[u8]) -> Result<Vec<u8>, Error> {
        if sealed.len() > SEALED_CHUNK {
            return Err(Error::BadChunk);
        }
        // `decrypt_last` menghabiskan stream, jadi hitungannya dipisah lebih dulu.
        let Decryptor { stream, mut hash, size, want_size, want_hash } = self;
        let chunk = stream.decrypt_last(sealed).map_err(|_| Error::BadChunk)?;
        if size.saturating_add(chunk.len() as u64) != want_size {
            return Err(Error::BadSize);
        }
        hash.update(sealed);
        if <[u8; 32]>::from(hash.finalize()) != want_hash {
            return Err(Error::BadHash);
        }
        Ok(chunk)
    }

    fn count(&mut self, sealed: &[u8], chunk: &[u8]) {
        self.hash.update(sealed);
        self.size = self.size.saturating_add(chunk.len() as u64);
    }
}

/// Isi `buf` sampai penuh atau sampai datanya habis. Soket sering memberi sedikit demi sedikit.
fn fill(r: &mut impl Read, buf: &mut Vec<u8>, size: usize) -> Result<(), Error> {
    buf.clear();
    r.by_ref().take(size as u64).read_to_end(buf)?;
    Ok(())
}

/// Baca per `size` byte sambil selalu melihat satu chunk ke depan, supaya chunk terakhir diketahui
/// sebelum diolah. Tanpa itu, file yang ukurannya tepat kelipatan 64 KiB tidak punya penutup.
fn for_each_chunk(
    r: &mut impl Read,
    size: usize,
    mut each: impl FnMut(&[u8]) -> Result<(), Error>,
) -> Result<Vec<u8>, Error> {
    let (mut current, mut ahead) = (Vec::new(), Vec::new());
    fill(r, &mut current, size)?;
    loop {
        if current.len() < size {
            return Ok(current);
        }
        fill(r, &mut ahead, size)?;
        if ahead.is_empty() {
            return Ok(current);
        }
        each(&current)?;
        std::mem::swap(&mut current, &mut ahead);
    }
}

/// Enkripsi seluruh `r` ke `w` dengan kunci baru.
pub fn encrypt_file(r: &mut impl Read, w: &mut impl Write) -> Result<SealedFile, Error> {
    let mut enc = Encryptor::new()?;
    let last = for_each_chunk(r, CHUNK, |chunk| Ok(w.write_all(&enc.next(chunk)?)?))?;
    let (sealed, done) = enc.last(&last)?;
    w.write_all(&sealed)?;
    Ok(done)
}

/// Dekripsi seluruh `r` ke `w`. Kalau hasilnya `Err`, apa pun yang sudah tertulis di `w` harus dibuang.
pub fn decrypt_file(manifest: &Manifest, r: &mut impl Read, w: &mut impl Write) -> Result<(), Error> {
    let mut dec = Decryptor::new(manifest);
    let last = for_each_chunk(r, SEALED_CHUNK, |chunk| Ok(w.write_all(&dec.next(chunk)?)?))?;
    w.write_all(&dec.last(&last)?)?;
    Ok(())
}

impl Encode for Manifest {
    fn encode(&self, w: &mut Writer) {
        self.blob.encode(w);
        w.bytes(self.key.as_bytes()).bytes(&self.nonce).u64(self.size).bytes(&self.sha256).block(self.name.as_bytes());
    }
}

impl Decode for Manifest {
    fn decode(r: &mut Reader<'_>) -> Result<Self, Error> {
        Ok(Manifest {
            blob: BlobId::decode(r)?,
            key: FileKey(Zeroizing::new(r.array()?)),
            nonce: r.array()?,
            size: r.u64()?,
            sha256: r.array()?,
            name: std::str::from_utf8(r.block(MAX_NAME)?).map_err(|_| Error::BadValue)?.to_owned(),
        })
    }
}
