//! Capaian Tahap 1: `decode(encode(x))` mengembalikan `x`, dan byte sisa ditolak, untuk **semua**
//! tipe yang bisa di-encode. Tipe baru harus ditambahkan di sini.

mod common;

use std::fmt::Debug;

use clip_core::Error;
use clip_core::auth::{Acl, LoginProof};
use clip_core::codec::{Decode, Encode};
use clip_core::envelope::Envelope;
use clip_core::file::{Manifest, encrypt_file};
use clip_core::ids::{BlobId, DeviceId, ListVersion, RelayUrl, RoomId, Seq, Time};
use clip_core::item::seal_text;
use clip_core::list::{Device, DeviceList};
use clip_core::names::DeviceName;
use clip_core::pairing::{MacOffer, QrPayload, Welcome};
use clip_core::state::State;
use common::{Dev, NOW, list_of};
use proptest::prelude::*;

/// Nilainya sama setelah bolak-balik, dan satu byte tambahan atau kurang ditolak.
fn check<T: Encode + Decode + PartialEq + Debug>(value: &T) {
    let bytes = value.to_bytes();
    assert_eq!(T::from_bytes(&bytes).as_ref(), Ok(value));
    check_edges::<T>(&bytes);
}

/// Untuk tipe yang menyimpan rahasia dan sengaja tidak punya `==`: bandingkan byte-nya.
fn check_bytes<T: Encode + Decode>(value: &T) {
    let bytes = value.to_bytes();
    assert_eq!(T::from_bytes(&bytes).map(|again| again.to_bytes()), Ok(bytes.clone()));
    check_edges::<T>(&bytes);
}

fn check_edges<T: Decode>(bytes: &[u8]) {
    assert_eq!(T::from_bytes(&[bytes, &[0]].concat()).err(), Some(Error::Trailing));
    assert!(T::from_bytes(&bytes[..bytes.len() - 1]).is_err());
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(48))]
    #[test]
    fn semua_tipe_bolak_balik(id: [u8; 16], n: u64, key: [u8; 32], name in ".{0,60}", port in 1u16.., others in 0u8..5) {
        check(&DeviceId(id));
        check(&RoomId(id));
        check(&BlobId(id));
        check(&Seq(n));
        check(&ListVersion(n));
        check(&Time(n));
        let relay = RelayUrl::parse(&format!("https://relay-{n}.example:{port}")).unwrap();
        check(&relay);
        check(&DeviceName::clean(&name));

        let mac = Dev::new(1, "mac");
        let devs: Vec<Dev> = (0..others).map(|i| Dev::new(i + 2, ["a", "b", "c", "d", "e"][usize::from(i)])).collect();
        let list: DeviceList = list_of(&mac, &devs.iter().collect::<Vec<_>>());
        check(&list);
        let entry: Device = mac.entry();
        check(&entry);
        check(&mac.keys.public());
        check(&Acl::of(&list));
        check(&LoginProof::new(&mac.keys, DeviceId(id), relay.host(), key).unwrap());
        check(&Welcome { id: DeviceId(id), list: list.clone() });

        let (_, sealed) = { let mut sink = Vec::new(); let s = encrypt_file(&mut &key[..], &mut sink).unwrap(); (sink, s) };
        check(&Manifest { size: n, sha256: key, name: name.clone(), ..sealed.into_manifest(BlobId(id), &name) });
        let (qr, _) = MacOffer::new(relay.clone(), Time(n)).unwrap();
        check_bytes::<QrPayload>(&qr);
        check_bytes(&State::joined(relay, Welcome { id: DeviceId(id), list: list.clone() }, n.is_multiple_of(2)));

        // Amplop tidak pernah di-encode ulang; yang diperiksa header-nya terbaca seperti ditulis.
        if others > 0 {
            let raw = seal_text(&mac.keys, mac.id, &list, Seq(n), NOW, &name).unwrap();
            let env = Envelope::parse(&raw).unwrap();
            prop_assert_eq!((env.header().seq, env.header().list_version, env.header().time), (Seq(n), list.version(), NOW));
            prop_assert_eq!(env.recipients().count(), usize::from(others));
            prop_assert!(Envelope::parse(&[raw.as_slice(), &[0]].concat()).is_err());
        }
    }
}
