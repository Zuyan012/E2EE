//! Urutan kejadian sembarang pada state: item dengan nomor dan versi daftar acak, dari dua pengirim,
//! diselingi daftar baru. Yang diperiksa adalah invarian 1: pasangan pengirim dan nomor urut yang
//! sama tidak pernah diterima dua kali, dan nomor yang diterima selalu naik.

#![no_main]

#[path = "../src_common.rs"]
#[allow(dead_code)]
mod common;

use std::collections::BTreeMap;

use clip_core::codec::{Decode, Encode};
use clip_core::envelope::{Header, Kind, seal};
use clip_core::ids::{DeviceId, ListVersion, Seq, Time};
use clip_core::list::{DeviceList, seal_list};
use clip_core::state::{MAX_HOLD, Received, State, Storage};
use common::{LIST, MAC, ME, NOW, OTHER, STATE};
use libfuzzer_sys::fuzz_target;

/// Disk yang membaca kembali apa yang ditulis, jadi bentuk di disk ikut diuji.
struct Disk;

impl Storage for Disk {
    type Error = std::convert::Infallible;
    fn save(&mut self, state: &State) -> Result<(), Self::Error> {
        let bytes = state.to_bytes();
        assert_eq!(State::from_bytes(&bytes).unwrap().to_bytes(), bytes);
        Ok(())
    }
}

fuzz_target!(|data: &[u8]| {
    let mut state = STATE.clone();
    let mut accepted: BTreeMap<DeviceId, Seq> = BTreeMap::new();
    let mut list: DeviceList = LIST.clone();
    let mut note = |got: &Received| {
        if let Received::Accepted { item, .. } = got {
            let last = accepted.insert(item.sender, item.seq);
            assert!(last < Some(item.seq), "nomor yang diterima harus selalu naik");
        }
    };
    for (step, op) in data.chunks_exact(3).take(40).enumerate() {
        let now = Time(NOW.0 + step as u64);
        if op[0] % 8 == 7 {
            // Mac membuat daftar berikutnya: MatePad keluar atau masuk lagi.
            list = match list.without(&OTHER.id) {
                Ok(next) => next,
                Err(_) => list.with(LIST.get(&OTHER.id).unwrap().clone()).unwrap(),
            };
            let raw = seal_list(&MAC.keys, &list, now).unwrap();
            let Ok(change) = state.accept_list(&ME.keys, now, &raw) else { continue };
            let (next, result) = change.commit(&mut Disk).unwrap();
            result.released.iter().for_each(&mut note);
            state = next;
            assert_eq!(state.list(), &list);
        } else {
            let from = if op[0] % 2 == 0 { &*MAC } else { &*OTHER };
            let header = Header {
                kind: Kind::Text,
                sender: from.id,
                seq: Seq(u64::from(op[1] % 16)),
                list_version: ListVersion(u64::from(op[2] % 12)),
                time: now,
            };
            let raw = seal(&from.keys, header, &[(ME.id, ME.keys.public().kem_pk)], b"x").unwrap();
            let (next, got) = state.receive(&ME.keys, now, &raw).commit(&mut Disk).unwrap();
            note(&got);
            state = next;
        }
        let _ = (state.overdue_claims(Time(u64::MAX)), state.kept_items(&ME.keys).len(), MAX_HOLD);
        assert!(state.list().version() <= list.version());
    }
});
