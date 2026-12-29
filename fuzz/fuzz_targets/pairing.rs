//! Pesan pairing sembarang ke kedua sisi. Tanpa rahasia QR, tidak ada yang boleh lolos.

#![no_main]

#[path = "../src_common.rs"]
#[allow(dead_code)]
mod common;

use clip_core::ids::RelayUrl;
use clip_core::names::DeviceName;
use clip_core::pairing::{JoinHello, MacOffer};
use common::{ME, NOW};
use libfuzzer_sys::fuzz_target;

fuzz_target!(|data: &[u8]| {
    let relay = RelayUrl::parse("https://relay.example").unwrap();
    let (qr, offer) = MacOffer::new(relay, NOW).unwrap();
    assert!(offer.on_hello(NOW, data).is_err());
    let (_, join) = JoinHello::new(&qr, DeviceName::clean("x")).unwrap();
    assert!(join.on_proof(&ME.keys, data).is_err());
    // Setelah handshake yang sah pun, pesan ketiga dan keempat yang palsu ditolak.
    let relay = RelayUrl::parse("https://relay.example").unwrap();
    let (qr, offer) = MacOffer::new(relay, NOW).unwrap();
    let (hello, join) = JoinHello::new(&qr, DeviceName::clean("x")).unwrap();
    let (proof, proven) = offer.on_hello(NOW, &hello).unwrap();
    let (_, _, waiting) = join.on_proof(&ME.keys, &proof).unwrap();
    assert!(proven.on_intro(NOW, data).is_err());
    assert!(waiting.on_welcome(&ME.keys, data).is_err());
});
