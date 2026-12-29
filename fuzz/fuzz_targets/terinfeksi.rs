//! Perangkat terinfeksi: tanda tangannya sah, tetapi isinya sembarang. Di sinilah kode setelah
//! pemeriksaan tanda tangan diuji, yang tidak pernah tercapai oleh byte acak biasa.

#![no_main]

#[path = "../src_common.rs"]
#[allow(dead_code)]
mod common;

use clip_core::envelope::{Header, Kind, seal};
use clip_core::ids::{ListVersion, Seq, Time};
use clip_core::item::{Content, open};
use clip_core::keys::Domain;
use clip_core::list::open_list;
use clip_core::names::safe_name;
use common::{LIST, MAC, ME, OTHER};
use libfuzzer_sys::fuzz_target;

fuzz_target!(|data: &[u8]| {
    let Some((pick, body)) = data.split_first() else { return };
    let to = [(ME.id, ME.keys.public().kem_pk)];
    let header = |kind, sender, seq, version| Header {
        kind,
        sender,
        seq: Seq(seq),
        list_version: ListVersion(version),
        time: Time(0),
    };
    match pick % 4 {
        // Isi item sembarang, dienkripsi dan ditandatangani dengan benar.
        kind @ (0 | 1) => {
            let kind = if kind == 0 { Kind::Text } else { Kind::File };
            let Ok(raw) = seal(&OTHER.keys, header(kind, OTHER.id, 1, 3), &to, body) else { return };
            if let Ok(item) = open(&ME.keys, ME.id, &LIST, None, &raw) {
                match item.content {
                    Content::Text(text) => assert_eq!(text.as_bytes(), body),
                    Content::File(manifest) => assert!(!safe_name(&manifest.name).contains('/')),
                }
            }
        }
        // Isi daftar sembarang, seolah Mac-nya yang rusak. Daftar yang lolos tetap harus memuat aku
        // dan Mac yang sama.
        2 => {
            let Ok(raw) = seal(&MAC.keys, header(Kind::List, MAC.id, 0, 4), &to, body) else { return };
            if let Ok(list) = open_list(&ME.keys, ME.id, &LIST, &raw) {
                assert_eq!(list.mac(), LIST.mac());
                assert_eq!(list.get(&ME.id).map(|d| d.keys()), Some(ME.keys.public()));
            }
        }
        // Seluruh amplop sembarang, tetapi tanda tangannya sah.
        _ => {
            let mut raw = [b"CLP1\x01".as_slice(), &OTHER.id.0, body].concat();
            raw.extend(OTHER.keys.sign(Domain::ITEM, &raw));
            let _ = open(&ME.keys, ME.id, &LIST, None, &raw);
        }
    }
});
