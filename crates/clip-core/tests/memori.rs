//! Capaian Tahap 4: file 100 MB kembali identik, dan memorinya tidak ikut naik.
//!
//! Hanya ada satu test di berkas ini, karena allocator penghitung berlaku untuk seluruh program.

use std::alloc::{GlobalAlloc, Layout, System};
use std::io::{Read, Write};
use std::sync::LazyLock;
use std::sync::atomic::{AtomicUsize, Ordering::Relaxed};

use clip_core::file::{MAX_FILE, ciphertext_len, decrypt_file, encrypt_file};
use clip_core::ids::BlobId;
use sha2::{Digest, Sha256};

struct Counting;
static NOW: AtomicUsize = AtomicUsize::new(0);
static PEAK: AtomicUsize = AtomicUsize::new(0);

unsafe impl GlobalAlloc for Counting {
    unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
        let now = NOW.fetch_add(layout.size(), Relaxed) + layout.size();
        PEAK.fetch_max(now, Relaxed);
        unsafe { System.alloc(layout) }
    }
    unsafe fn dealloc(&self, ptr: *mut u8, layout: Layout) {
        NOW.fetch_sub(layout.size(), Relaxed);
        unsafe { System.dealloc(ptr, layout) }
    }
}

#[global_allocator]
static ALLOC: Counting = Counting;

/// Puncak pemakaian memori selama `work`, di atas yang sudah terpakai sebelumnya.
fn peak_during<T>(work: impl FnOnce() -> T) -> (usize, T) {
    let before = NOW.load(Relaxed);
    PEAK.store(before, Relaxed);
    let value = work();
    (PEAK.load(Relaxed) - before, value)
}

/// Pola yang panjangnya bilangan prima, jadi tidak pernah sejajar dengan batas chunk 64 KiB.
static TABLE: LazyLock<Vec<u8>> = LazyLock::new(|| (0..65_521u64).map(|i| ((i * 2_654_435_761) >> 13) as u8).collect());

/// File buatan sebesar `left` byte, tanpa menyimpannya di memori.
struct Pattern {
    left: u64,
    at: usize,
}

impl Read for Pattern {
    fn read(&mut self, buf: &mut [u8]) -> std::io::Result<usize> {
        let from = &TABLE[self.at..];
        let n = buf.len().min(from.len()).min(usize::try_from(self.left).unwrap_or(usize::MAX));
        buf[..n].copy_from_slice(&from[..n]);
        self.at = (self.at + n) % TABLE.len();
        self.left -= n as u64;
        Ok(n)
    }
}

/// Mencatat sidik jari dan ukuran, lalu membuang isinya.
#[derive(Default)]
struct Digesting(Sha256, u64);

impl Write for Digesting {
    fn write(&mut self, buf: &[u8]) -> std::io::Result<usize> {
        self.0.update(buf);
        self.1 += buf.len() as u64;
        Ok(buf.len())
    }
    fn flush(&mut self) -> std::io::Result<()> {
        Ok(())
    }
}

fn digest(mut r: impl Read) -> [u8; 32] {
    let mut d = Digesting::default();
    std::io::copy(&mut r, &mut d).unwrap();
    d.0.finalize().into()
}

/// Enkripsi ke berkas sementara lalu dekripsi lagi. Hasilnya puncak memori kedua arah.
fn round_trip(size: u64) -> (usize, usize) {
    let source = || Pattern { left: size, at: 0 };
    let mut blob = tempfile::tempfile().unwrap();
    let (up, sealed) = peak_during(|| encrypt_file(&mut source(), &mut blob).unwrap());
    assert_eq!(blob.metadata().unwrap().len(), ciphertext_len(size));
    std::io::Seek::rewind(&mut blob).unwrap();
    let manifest = sealed.into_manifest(BlobId([1; 16]), "besar.bin");
    let mut out = Digesting::default();
    let (down, ()) = peak_during(|| decrypt_file(&manifest, &mut blob, &mut out).unwrap());
    assert_eq!(out.1, size);
    assert_eq!(<[u8; 32]>::from(out.0.finalize()), digest(source()), "isinya identik");
    (up, down)
}

#[test]
fn file_100_mb_identik_dengan_memori_tetap() {
    LazyLock::force(&TABLE);
    let small = round_trip(1024 * 1024);
    let large = round_trip(MAX_FILE);
    println!("puncak memori kirim/terima: 1 MB = {small:?}, 100 MB = {large:?}");
    // File seratus kali lebih besar tidak boleh memakai memori lebih banyak.
    assert!(large.0 <= small.0 + 4096 && large.1 <= small.1 + 4096, "{small:?} lalu {large:?}");
    assert!(large.0 < 512 * 1024 && large.1 < 512 * 1024, "{large:?}");
}
