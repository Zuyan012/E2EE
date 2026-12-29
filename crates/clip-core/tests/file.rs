//! Tahap 4: file terpotong tidak pernah muncul.

use clip_core::Error;
use clip_core::codec::{Decode, Encode};
use clip_core::file::{
    CHUNK, Decryptor, Encryptor, MAX_FILE, Manifest, SealedFile, ciphertext_len, decrypt_file, encrypt_file,
};
use clip_core::ids::BlobId;
use proptest::prelude::*;

const TAG: usize = 16;

fn data(len: usize) -> Vec<u8> {
    (0..len).map(|i| (i * 31 % 251) as u8).collect()
}

fn manifest(sealed: SealedFile) -> Manifest {
    sealed.into_manifest(BlobId([7; 16]), "laporan.pdf")
}

fn encrypt(plain: &[u8]) -> (Vec<u8>, Manifest) {
    let mut out = Vec::new();
    let sealed = encrypt_file(&mut &plain[..], &mut out).unwrap();
    (out, manifest(sealed))
}

fn decrypt(m: &Manifest, blob: &[u8]) -> Result<Vec<u8>, Error> {
    let mut out = Vec::new();
    decrypt_file(m, &mut &blob[..], &mut out).map(|()| out)
}

#[test]
fn ukuran_di_sekitar_batas_chunk_kembali_identik() {
    for size in [0, 1, 65_535, 65_536, 65_537, 131_072, 200_000] {
        let plain = data(size);
        let (blob, m) = encrypt(&plain);
        assert_eq!(blob.len() as u64, ciphertext_len(size as u64), "ukuran {size}");
        assert_eq!(m.size, size as u64);
        assert_eq!(decrypt(&m, &blob).unwrap(), plain, "ukuran {size}");
    }
}

/// Chunk terakhir dari file kelipatan 64 KiB itu penuh, dan tetap harus ditandai terakhir.
#[test]
fn kelipatan_64_kib_tidak_menghasilkan_chunk_kosong() {
    let (blob, _) = encrypt(&data(2 * CHUNK));
    assert_eq!(blob.len(), 2 * (CHUNK + TAG));
    let (blob, _) = encrypt(&[]);
    assert_eq!(blob.len(), TAG);
}

#[test]
fn chunk_dipotong_ditukar_dihilangkan_atau_ditambah_ditolak() {
    let plain = data(3 * CHUNK + 500);
    let (blob, m) = encrypt(&plain);
    let chunks: Vec<&[u8]> = blob.chunks(CHUNK + TAG).collect();
    assert_eq!(chunks.len(), 4);
    let cases = [
        ("byte terakhir dipotong", blob[..blob.len() - 1].to_vec()),
        ("chunk terakhir hilang", chunks[..3].concat()),
        ("chunk tengah hilang", [chunks[0], chunks[2], chunks[3]].concat()),
        ("dua chunk ditukar", [chunks[1], chunks[0], chunks[2], chunks[3]].concat()),
        ("chunk diulang", [chunks[0], chunks[1], chunks[1], chunks[2], chunks[3]].concat()),
        ("byte ditambah", [blob.as_slice(), &[0]].concat()),
        ("chunk ditambah", [blob.as_slice(), chunks[3]].concat()),
        ("kosong", vec![]),
    ];
    for (what, bad) in cases {
        assert_eq!(decrypt(&m, &bad), Err(Error::BadChunk), "{what}");
    }
    for at in [0, CHUNK, CHUNK + TAG, blob.len() - 1] {
        let mut bad = blob.clone();
        bad[at] ^= 1;
        assert_eq!(decrypt(&m, &bad), Err(Error::BadChunk), "byte {at}");
    }
}

/// Penyerang yang tahu kunci dan nonce file memakai pustakanya sendiri untuk mengenkripsi isi lain.
fn forge(m: &Manifest, plain: &[u8]) -> Vec<u8> {
    let mut enc = aead_stream::EncryptorBE32::<chacha20poly1305::XChaCha20Poly1305>::new(
        m.key.as_bytes().into(),
        (&m.nonce).into(),
    );
    let mut chunks: Vec<&[u8]> = plain.chunks(CHUNK).collect();
    let last = chunks.pop().unwrap_or_default();
    let mut out: Vec<u8> = chunks.iter().flat_map(|c| enc.encrypt_next(*c).unwrap()).collect();
    out.extend(enc.encrypt_last(last).unwrap());
    out
}

#[test]
fn pemegang_kunci_file_tidak_bisa_menukar_isinya() {
    let plain = data(CHUNK + 10);
    let (_, m) = encrypt(&plain);
    // Cara menempanya benar: isi yang sama menghasilkan ciphertext yang diterima.
    assert_eq!(decrypt(&m, &forge(&m, &plain)).unwrap(), plain);
    // Isi lain yang sama panjang: semua chunk-nya sah, tetapi hash-nya berbeda.
    let mut other = plain.clone();
    other[3] ^= 0xff;
    assert_eq!(decrypt(&m, &forge(&m, &other)), Err(Error::BadHash));
    // Isi yang lebih pendek ketahuan dari ukurannya.
    assert_eq!(decrypt(&m, &forge(&m, b"pendek")), Err(Error::BadSize));
}

#[test]
fn ukuran_palsu_di_manifest_ditolak() {
    let (blob, m) = encrypt(&data(1000));
    for size in [0, 999, 1001, u64::MAX] {
        let lie = Manifest { size, ..m.clone() };
        assert_eq!(decrypt(&lie, &blob), Err(Error::BadSize), "{size}");
    }
}

/// Kunci baru untuk setiap unggahan, juga untuk file yang sama.
#[test]
fn enkripsi_ulang_memakai_kunci_baru() {
    let plain = data(100);
    let (blob_a, a) = encrypt(&plain);
    let (blob_b, b) = encrypt(&plain);
    assert_ne!(a.key.as_bytes(), b.key.as_bytes());
    assert_ne!(a.nonce, b.nonce);
    assert_ne!(blob_a, blob_b);
}

#[test]
fn chunk_yang_tidak_penuh_hanya_boleh_di_akhir() {
    let mut enc = Encryptor::new().unwrap();
    assert_eq!(enc.next(&[0; 10]).unwrap_err(), Error::BadChunk);
    let enc = Encryptor::new().unwrap();
    assert_eq!(enc.last(&vec![0; CHUNK + 1]).unwrap_err(), Error::BadChunk);
    let (_, m) = encrypt(&data(10));
    let mut dec = Decryptor::new(&m);
    assert_eq!(dec.next(&[0; 26]).unwrap_err(), Error::BadChunk);
}

#[test]
fn manifest_tidak_mencetak_kunci() {
    let (_, m) = encrypt(b"x");
    let printed = format!("{m:?}");
    assert!(printed.contains("FileKey(..)"), "{printed}");
    assert!(!printed.contains("laporan.pdf"), "nama file juga rahasia: {printed}");
}

#[test]
fn panjang_ciphertext() {
    assert_eq!(ciphertext_len(0), 16);
    assert_eq!(ciphertext_len(1), 17);
    assert_eq!(ciphertext_len(65_536), 65_552);
    assert_eq!(ciphertext_len(65_537), 65_537 + 32);
    assert_eq!(ciphertext_len(MAX_FILE), 104_857_600 + 1600 * 16);
    // Tidak meluap untuk angka palsu.
    assert_eq!(ciphertext_len(u64::MAX), u64::MAX);
}

/// Pembaca yang hanya memberi beberapa byte sekali baca, seperti soket sungguhan.
struct Trickle<'a>(&'a [u8]);
impl std::io::Read for Trickle<'_> {
    fn read(&mut self, buf: &mut [u8]) -> std::io::Result<usize> {
        let n = buf.len().min(self.0.len()).min(1000);
        buf[..n].copy_from_slice(&self.0[..n]);
        self.0 = &self.0[n..];
        Ok(n)
    }
}

#[test]
fn pembaca_yang_memberi_sedikit_demi_sedikit() {
    let plain = data(CHUNK + 1234);
    let mut blob = Vec::new();
    let m = manifest(encrypt_file(&mut Trickle(&plain), &mut blob).unwrap());
    let mut out = Vec::new();
    decrypt_file(&m, &mut Trickle(&blob), &mut out).unwrap();
    assert_eq!(out, plain);
}

/// Pembaca yang putus di tengah, seperti unduhan yang gagal.
struct Broken<'a>(&'a [u8]);
impl std::io::Read for Broken<'_> {
    fn read(&mut self, buf: &mut [u8]) -> std::io::Result<usize> {
        match std::io::Read::read(&mut self.0, buf)? {
            0 => Err(std::io::ErrorKind::ConnectionReset.into()),
            n => Ok(n),
        }
    }
}

#[test]
fn unduhan_putus_dilaporkan_sebagai_putus() {
    let (blob, m) = encrypt(&data(CHUNK * 2));
    let mut out = Vec::new();
    let err = decrypt_file(&m, &mut Broken(&blob[..CHUNK]), &mut out).unwrap_err();
    assert_eq!(err, Error::Io(std::io::ErrorKind::ConnectionReset));
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(64))]
    #[test]
    fn manifest_bolak_balik(size: u64, name in ".{0,60}", hash: [u8; 32]) {
        let (_, m) = encrypt(b"x");
        let m = Manifest { size, sha256: hash, name, ..m };
        prop_assert_eq!(Manifest::from_bytes(&m.to_bytes()), Ok(m.clone()));
    }
}
