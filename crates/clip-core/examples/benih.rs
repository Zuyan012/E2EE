//! Tulis contoh sah dari setiap format sebagai benih untuk `cargo fuzz`.
//!
//!     cargo run -p clip-core --example benih -- fuzz/corpus

use std::path::Path;

use clip_core::auth::{Acl, LoginProof};
use clip_core::codec::Encode;
use clip_core::file::encrypt_file;
use clip_core::ids::{BlobId, DeviceId, RelayUrl, Time};
use clip_core::keys::Identity;
use clip_core::list::{Device, DeviceList, seal_list};
use clip_core::names::DeviceName;
use clip_core::pairing::{MacOffer, Welcome};
use clip_core::state::{State, Storage};

struct Nowhere;
impl Storage for Nowhere {
    type Error = std::convert::Infallible;
    fn save(&mut self, _: &State) -> Result<(), Self::Error> {
        Ok(())
    }
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let out = std::env::args().nth(1).unwrap_or_else(|| "fuzz/corpus".into());
    let write = |target: &str, name: &str, data: &[u8]| -> std::io::Result<()> {
        let dir = Path::new(&out).join(target);
        std::fs::create_dir_all(&dir)?;
        std::fs::write(dir.join(name), data)
    };
    let now = Time(1_798_500_000);
    let relay = RelayUrl::parse("https://relay.example")?;
    // Kunci dan nomor yang sama dengan `fuzz/src_common.rs`.
    let device = |n: u8, name: &str| -> Result<(Identity, Device), clip_core::Error> {
        let keys = Identity::from_secret_bytes(&[b"CLK1".as_slice(), &[n; 32], &[n ^ 0x80; 32]].concat())?;
        let public = keys.public();
        let entry = Device {
            id: DeviceId([n; 16]),
            name: DeviceName::clean(name),
            sign_pk: public.sign_pk,
            kem_pk: public.kem_pk,
        };
        Ok((keys, entry))
    };
    let (mac_keys, mac) = device(1, "mac")?;
    let (my_keys, me) = device(2, "aku")?;
    let (_, other) = device(3, "lain")?;
    let list = DeviceList::new(mac.clone()).with(me.clone())?.with(other)?;
    let next = list.without(&DeviceId([3; 16]))?;

    let state = State::joined(relay.clone(), Welcome { id: me.id, list: list.clone() }, true);
    let (state, _) = state.send_text(&my_keys, now, "halo")?.commit(&mut Nowhere)?;
    let item = clip_core::item::seal_text(&mac_keys, mac.id, &list, clip_core::ids::Seq(1), now, "halo")?;
    let (state, _) = state.receive(&my_keys, now, &item).commit(&mut Nowhere)?;
    let mut sink = Vec::new();
    let manifest = encrypt_file(&mut &b"isi"[..], &mut sink)?.into_manifest(BlobId([9; 16]), "laporan.pdf");
    let (qr, _) = MacOffer::new(relay, now)?;

    // Byte pertama memilih pembacanya; lihat `fuzz/fuzz_targets/baca.rs`.
    let samples: Vec<(u8, &str, Vec<u8>)> = vec![
        (0, "amplop", item.clone()),
        (0, "amplop-daftar", seal_list(&mac_keys, &next, now)?),
        (1, "daftar", list.to_bytes()),
        (2, "perangkat", me.to_bytes()),
        (3, "manifest", manifest.to_bytes()),
        (4, "state", state.to_bytes()),
        (
            4,
            "state-mac",
            State::new_group(&mac_keys, RelayUrl::parse("https://relay.example")?, DeviceName::clean("mac"), now)?
                .to_bytes(),
        ),
        (5, "sambutan", Welcome { id: me.id, list: list.clone() }.to_bytes()),
        (6, "login", LoginProof::new(&my_keys, me.id, "relay.example", [7; 32])?.to_bytes()),
        (7, "acl", Acl::of(&list).to_bytes()),
        (8, "qr", qr.to_bytes()),
        (9, "acl-bertanda-tangan", Acl::of(&list).sign(&mac_keys)),
        (10, "nama", "../../.zshrc\u{202e}\u{1b}[2J laporan.tar.gz".into()),
        (10, "qr-teks", qr.to_text().as_bytes().to_vec()),
    ];
    for (pick, name, data) in samples {
        write("baca", name, &[&[pick], data.as_slice()].concat())?;
    }
    // Target `buka` menuntut semuanya ditolak, jadi benihnya ditandatangani kunci orang lain. Benih
    // yang sah lalu dirusak tidak cukup: fuzzer bisa kebetulan mengembalikan byte yang rusak itu.
    let stranger = Identity::generate()?;
    write("buka", "item", &clip_core::item::seal_text(&stranger, mac.id, &list, clip_core::ids::Seq(1), now, "halo")?)?;
    write("buka", "daftar", &seal_list(&stranger, &next, now)?)?;
    write("terinfeksi", "teks", b"\x00halo")?;
    write("terinfeksi", "file", &[&[1], manifest.to_bytes().as_slice()].concat())?;
    write("terinfeksi", "daftar", &[&[2], next.to_bytes().as_slice()].concat())?;
    write("terinfeksi", "amplop", &[&[3], item[21..].as_ref()].concat())?;
    write("state", "campur", &[0, 1, 3, 1, 1, 4, 7, 0, 0, 1, 2, 4, 0, 2, 5, 7, 0, 0, 1, 3, 5, 0, 1, 3])?;
    write("pairing", "pesan", &[0x42; 48])?;
    println!("benih ditulis ke {out}");
    Ok(())
}
