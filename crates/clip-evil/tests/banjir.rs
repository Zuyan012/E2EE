//! Baris 31: membanjiri klien dengan amplop besar. Memori klien harus tetap datar.
//!
//! Klien dan relay jahat berjalan di proses yang sama, jadi penghitungnya hanya mencatat thread
//! klien. `clip` tidak membuat thread lain.

mod common;

use std::alloc::{GlobalAlloc, Layout, System};
use std::cell::Cell;

use clip_core::Error;
use clip_core::envelope::MAX_ENVELOPE;
use clip_evil::Trick;
use common::*;

struct PerThread;

thread_local! {
    static WATCHED: Cell<bool> = const { Cell::new(false) };
    static NOW: Cell<isize> = const { Cell::new(0) };
    static PEAK: Cell<isize> = const { Cell::new(0) };
}

fn count(change: isize) {
    if WATCHED.get() {
        NOW.set(NOW.get() + change);
        PEAK.set(PEAK.get().max(NOW.get()));
    }
}

unsafe impl GlobalAlloc for PerThread {
    unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
        count(layout.size() as isize);
        unsafe { System.alloc(layout) }
    }
    unsafe fn dealloc(&self, ptr: *mut u8, layout: Layout) {
        count(-(layout.size() as isize));
        unsafe { System.dealloc(ptr, layout) }
    }
}

#[global_allocator]
static ALLOC: PerThread = PerThread;

/// Puncak memori thread ini selama `work`, di atas yang sudah terpakai.
fn peak_during<T>(work: impl FnOnce() -> T) -> (isize, T) {
    NOW.set(0);
    PEAK.set(0);
    WATCHED.set(true);
    let value = work();
    WATCHED.set(false);
    (PEAK.get(), value)
}

#[test]
fn ulah_31_membanjiri_klien_dengan_amplop_besar() {
    let (w, mut mac, mut iphone) = World::duo();
    // Pembanding: satu item biasa. Sekaligus memastikan sambungan dan token sudah siap.
    iphone.send_text(&"x".repeat(60_000)).unwrap();
    let (normal, got) = peak_during(|| drain(&mut mac));
    assert_eq!(texts(&got).len(), 1);

    // Satu jawaban yang mengaku amplop, sebesar 1 MB lalu 256 MB. Klien berhenti membaca di batasnya.
    let mut flood = |bytes: u64| {
        w.evil.on(Trick::Flood { bytes });
        let (peak, found) = peak_during(|| mac.poll(Some(0)).unwrap());
        w.evil.off();
        assert!(found);
        assert_eq!(rejected(&mac.take_events()), 1);
        peak
    };
    let (small, huge) = (flood(1 << 20), flood(256 << 20));
    w.assert_only_reason("macbook", Error::TooLarge);

    // Ratusan amplop sebesar batas, satu per satu.
    let mut stream = |count: usize| {
        for _ in 0..count {
            w.evil.inject(w.id("macbook"), vec![0x5a; MAX_ENVELOPE]);
        }
        let (peak, got) = peak_during(|| drain(&mut mac));
        assert_eq!(rejected(&got), count);
        peak
    };
    let (few, many) = (stream(5), stream(300));

    println!(
        "puncak memori klien: biasa {normal}, banjir 1 MB {small}, 256 MB {huge}, 5 amplop {few}, 300 amplop {many}"
    );
    assert!(huge <= small + 65_536, "{small} lalu {huge}");
    assert!(many <= few + 65_536, "{few} lalu {many}");
    assert!(huge < 1 << 20 && many < 1 << 20);
}
