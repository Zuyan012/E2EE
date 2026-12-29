//! Semua fungsi `decode`: byte sembarang tidak pernah membuat panic, dan yang diterima selalu bisa
//! ditulis lalu dibaca lagi menjadi nilai yang sama.

#![no_main]

use clip_core::auth::{Acl, LoginProof, SignedAcl};
use clip_core::codec::{Decode, Encode};
use clip_core::envelope::Envelope;
use clip_core::file::Manifest;
use clip_core::list::{Device, DeviceList};
use clip_core::names::{DeviceName, safe_name};
use clip_core::pairing::{QrPayload, Welcome};
use clip_core::state::State;
use libfuzzer_sys::fuzz_target;

fn again<T: Decode + Encode>(data: &[u8]) {
    if let Ok(value) = T::from_bytes(data) {
        let bytes = value.to_bytes();
        let twice = T::from_bytes(&bytes).unwrap_or_else(|e| panic!("hasil encode ditolak: {e}")).to_bytes();
        assert_eq!(bytes, twice);
    }
}

fuzz_target!(|data: &[u8]| {
    // Byte pertama memilih pembacanya, supaya fuzzer bisa mendalami satu per satu.
    let Some((pick, data)) = data.split_first() else { return };
    match pick % 11 {
        0 => drop(Envelope::parse(data).map(|env| env.recipients().count())),
        1 => again::<DeviceList>(data),
        2 => again::<Device>(data),
        3 => again::<Manifest>(data),
        4 => again::<State>(data),
        5 => again::<Welcome>(data),
        6 => again::<LoginProof>(data),
        7 => again::<Acl>(data),
        8 => again::<QrPayload>(data),
        9 => drop(SignedAcl::parse(data).map(|acl| acl.claimed_mac_key())),
        _ => {
            let text = String::from_utf8_lossy(data);
            let name = safe_name(&text);
            assert!(!name.is_empty() && name.len() <= 200);
            assert!(!name.contains(['/', '\\', '\0']) && !name.starts_with('.'));
            assert_eq!(safe_name(&name), name);
            assert!(!DeviceName::clean(&text).as_str().chars().any(char::is_control));
            let _ = QrPayload::from_text(&text);
        }
    }
});
