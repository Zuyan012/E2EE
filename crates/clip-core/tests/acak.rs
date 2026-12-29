//! Capaian Tahap 1: satu juta input acak tidak pernah menyebabkan panic, dan semuanya ditolak.

mod common;

use clip_core::auth::{LoginProof, SignedAcl};
use clip_core::codec::{Decode, Encode};
use clip_core::envelope::Envelope;
use clip_core::file::Manifest;
use clip_core::item::open;
use clip_core::list::{Device, DeviceList, open_list, seal_list};
use clip_core::pairing::{QrPayload, Welcome};
use clip_core::state::State;
use common::{NOW, list_of, trio};

/// SplitMix64: kecil, cepat, dan hasilnya selalu sama, jadi kegagalan bisa diulang.
struct Rng(u64);

impl Rng {
    fn next(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9e37_79b9_7f4a_7c15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
        z ^ (z >> 31)
    }

    fn below(&mut self, n: usize) -> usize {
        (self.next() % n as u64) as usize
    }

    fn bytes(&mut self, len: usize) -> Vec<u8> {
        let mut out: Vec<u8> = (0..len.div_ceil(8)).flat_map(|_| self.next().to_le_bytes()).collect();
        out.truncate(len);
        out
    }
}

/// Input yang sebagian besar berawalan benar, supaya pembacanya tidak berhenti di byte pertama.
fn input(rng: &mut Rng, seeds: &[Vec<u8>]) -> Vec<u8> {
    match rng.below(4) {
        0 => {
            let len = rng.below(400);
            rng.bytes(len)
        }
        1 => {
            let len = rng.below(400);
            [b"CLP1".as_slice(), &[1 + rng.below(3) as u8], &rng.bytes(len)].concat()
        }
        // Pesan sah yang dirusak: beberapa byte diganti, lalu mungkin dipotong.
        _ => {
            let mut raw = seeds[rng.below(seeds.len())].clone();
            for _ in 0..=rng.below(4) {
                let at = rng.below(raw.len());
                raw[at] = rng.next() as u8;
            }
            if rng.below(3) == 0 {
                raw.truncate(rng.below(raw.len() + 1));
            }
            raw
        }
    }
}

/// Dibagi empat bagian supaya jalan serentak.
fn quarter_million(seed: u64) {
    let (mac, iphone, matepad) = trio();
    let list = list_of(&mac, &[&iphone, &matepad]);
    let item = clip_core::item::seal_text(&mac.keys, mac.id, &list, clip_core::ids::Seq(1), NOW, "halo").unwrap();
    let sealed_list = seal_list(&mac.keys, &list, NOW).unwrap();
    let state = State::joined(
        clip_core::ids::RelayUrl::parse("https://relay.example").unwrap(),
        Welcome { id: iphone.id, list: list.clone() },
        true,
    );
    let seeds = [
        item.clone(),
        sealed_list.clone(),
        list.to_bytes(),
        state.to_bytes(),
        clip_core::auth::Acl::of(&list).sign(&mac.keys),
        Welcome { id: iphone.id, list: list.clone() }.to_bytes(),
    ];
    let older = list_of(&mac, &[&iphone]);
    let mut rng = Rng(seed);
    for _ in 0..250_000 {
        let raw = input(&mut rng, &seeds);
        let _ = Envelope::parse(&raw).map(|env| env.recipients().count());
        let _ = DeviceList::from_bytes(&raw);
        let _ = Device::from_bytes(&raw);
        let _ = Manifest::from_bytes(&raw);
        let _ = State::from_bytes(&raw);
        let _ = Welcome::from_bytes(&raw);
        let _ = LoginProof::from_bytes(&raw);
        let _ = SignedAcl::parse(&raw).map(|acl| acl.claimed_mac_key());
        let _ = QrPayload::from_bytes(&raw);
        // Yang bertanda tangan harus ditolak, kecuali byte-nya kebetulan kembali seperti semula.
        assert!(raw == item || open(&iphone.keys, iphone.id, &list, None, &raw).is_err());
        assert!(raw == sealed_list || open_list(&iphone.keys, iphone.id, &older, &raw).is_err());
    }
}

#[test]
fn satu_juta_input_acak_bagian_1() {
    quarter_million(1);
}
#[test]
fn satu_juta_input_acak_bagian_2() {
    quarter_million(2);
}
#[test]
fn satu_juta_input_acak_bagian_3() {
    quarter_million(3);
}
#[test]
fn satu_juta_input_acak_bagian_4() {
    quarter_million(4);
}
