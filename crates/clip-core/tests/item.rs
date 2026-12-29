//! Tahap 2: satu bit berubah, item ditolak.

mod common;

use clip_core::Error;
use clip_core::envelope::{Envelope, Header, Kind, MAX_ENVELOPE, seal};
use clip_core::ids::{DeviceId, ListVersion, Seq};
use clip_core::item::{Content, MAX_TEXT, open, seal_text};
use clip_core::keys::Identity;
use clip_core::list::DeviceList;
use clip_core::pad::{pad, unpad};
use common::{Dev, NOW, list_of, trio};
use proptest::prelude::*;

fn text_from(sender: &Dev, list: &DeviceList, seq: u64, text: &str) -> Vec<u8> {
    seal_text(&sender.keys, sender.id, list, Seq(seq), NOW, text).unwrap()
}

fn text_of(content: &Content) -> &str {
    match content {
        Content::Text(t) => t,
        Content::File(_) => panic!("mengharapkan teks"),
    }
}

#[test]
fn teks_sampai_utuh() {
    let (mac, iphone, matepad) = trio();
    let list = list_of(&mac, &[&iphone, &matepad]);
    let raw = text_from(&matepad, &list, 1, "halo 👋 dari MatePad");
    for dev in [&mac, &iphone] {
        let item = open(&dev.keys, dev.id, &list, None, &raw).unwrap();
        assert_eq!(text_of(&item.content), "halo 👋 dari MatePad");
        assert_eq!((item.sender, item.seq, item.time), (matepad.id, Seq(1), NOW));
    }
}

#[test]
fn ukuran_amplop_sama_untuk_6_dan_200_huruf() {
    let (mac, iphone, matepad) = trio();
    let list = list_of(&mac, &[&iphone, &matepad]);
    // Angka 602 berasal dari laporan: 46 + 2×96 + 24 + 4 + (256 + 16) + 64.
    assert_eq!(text_from(&mac, &list, 1, "123456").len(), 602);
    assert_eq!(text_from(&mac, &list, 2, &"x".repeat(200)).len(), 602);
    assert_eq!(text_from(&mac, &list, 3, &"x".repeat(255)).len(), 602);
    assert_eq!(text_from(&mac, &list, 4, &"x".repeat(256)).len(), 602 + 256);
}

#[test]
fn isi_tidak_terlihat_di_amplop() {
    let (mac, iphone, _) = trio();
    let list = list_of(&mac, &[&iphone]);
    let secret = "kata-sandi-rahasia";
    let raw = text_from(&mac, &list, 1, secret);
    assert!(!raw.windows(secret.len()).any(|w| w == secret.as_bytes()));
}

#[test]
fn satu_bit_berubah_di_posisi_mana_pun_ditolak() {
    let (mac, iphone, matepad) = trio();
    let list = list_of(&mac, &[&iphone, &matepad]);
    let raw = text_from(&matepad, &list, 5, "kode 123456");
    for bit in 0..raw.len() * 8 {
        let mut bad = raw.clone();
        bad[bit / 8] ^= 1 << (bit % 8);
        let err = open(&mac.keys, mac.id, &list, None, &bad).unwrap_err();
        // Ditolak sebelum dekripsi: karena bentuknya, pengirimnya, atau tanda tangannya.
        assert!(
            matches!(
                err,
                Error::BadVersion
                    | Error::BadKind
                    | Error::UnknownSender
                    | Error::BadSignature
                    | Error::Short
                    | Error::Trailing
                    | Error::TooLarge
                    | Error::BadValue
            ),
            "bit {bit}: {err:?}"
        );
    }
}

#[test]
fn dipotong_atau_ditambah_ditolak() {
    let (mac, iphone, _) = trio();
    let list = list_of(&mac, &[&iphone]);
    let raw = text_from(&mac, &list, 1, "halo");
    for len in 0..raw.len() {
        assert!(open(&iphone.keys, iphone.id, &list, None, &raw[..len]).is_err(), "panjang {len}");
    }
    let longer = [raw.as_slice(), &[0]].concat();
    assert_eq!(open(&iphone.keys, iphone.id, &list, None, &longer).unwrap_err(), Error::Trailing);
    let huge = vec![0; MAX_ENVELOPE + 1];
    assert_eq!(open(&iphone.keys, iphone.id, &list, None, &huge).unwrap_err(), Error::TooLarge);
}

#[test]
fn nomor_urut_yang_sama_atau_lebih_kecil_ditolak() {
    let (mac, iphone, _) = trio();
    let list = list_of(&mac, &[&iphone]);
    let raw = text_from(&mac, &list, 5, "halo");
    assert!(open(&iphone.keys, iphone.id, &list, Some(Seq(4)), &raw).is_ok());
    assert_eq!(open(&iphone.keys, iphone.id, &list, Some(Seq(5)), &raw).unwrap_err(), Error::Replay);
    assert_eq!(open(&iphone.keys, iphone.id, &list, Some(Seq(6)), &raw).unwrap_err(), Error::Replay);
    // Nomor 0 milik daftar perangkat, jadi tidak pernah sah untuk item.
    let zero =
        seal(&mac.keys, header(&mac, Kind::Text, 0, 2), &[(iphone.id, iphone.keys.public().kem_pk)], b"x").unwrap();
    assert_eq!(open(&iphone.keys, iphone.id, &list, None, &zero).unwrap_err(), Error::Replay);
}

fn header(sender: &Dev, kind: Kind, seq: u64, version: u64) -> Header {
    Header { kind, sender: sender.id, seq: Seq(seq), list_version: ListVersion(version), time: NOW }
}

#[test]
fn urutan_pemeriksaan_sesuai_laporan() {
    let (mac, iphone, matepad) = trio();
    let stranger = Dev::new(9, "asing");
    let list = list_of(&mac, &[&iphone]); // versi 2, tanpa MatePad
    let me = |raw: &[u8], last| open(&iphone.keys, iphone.id, &list, last, raw).unwrap_err();
    let to_iphone = [(iphone.id, iphone.keys.public().kem_pk)];

    // 3 sebelum 4: pengirim tak dikenal ditolak tanpa sempat memeriksa tanda tangan.
    let mut raw = seal(&stranger.keys, header(&stranger, Kind::Text, 1, 2), &to_iphone, b"x").unwrap();
    assert_eq!(me(&raw, None), Error::UnknownSender);
    *raw.last_mut().unwrap() ^= 1;
    assert_eq!(me(&raw, None), Error::UnknownSender);

    // 4 sebelum 5: tanda tangan rusak dilaporkan sebagai itu, walaupun nomornya juga basi.
    let mut raw = seal(&mac.keys, header(&mac, Kind::Text, 1, 2), &to_iphone, b"x").unwrap();
    *raw.last_mut().unwrap() ^= 1;
    assert_eq!(me(&raw, Some(Seq(9))), Error::BadSignature);

    // 5 sebelum 6: item basi tidak masuk kotak tunggu walaupun mengaku memakai daftar baru.
    let raw = seal(&mac.keys, header(&mac, Kind::Text, 1, 7), &to_iphone, b"x").unwrap();
    assert_eq!(me(&raw, Some(Seq(1))), Error::Replay);

    // 6 sebelum 7: daftar lebih baru diperiksa sebelum mencoba membuka isinya.
    let to_matepad = [(matepad.id, matepad.keys.public().kem_pk)];
    let raw = seal(&mac.keys, header(&mac, Kind::Text, 1, 7), &to_matepad, b"x").unwrap();
    assert_eq!(me(&raw, None), Error::NeedList(ListVersion(7)));
    let raw = seal(&mac.keys, header(&mac, Kind::Text, 1, 2), &to_matepad, b"x").unwrap();
    assert_eq!(me(&raw, None), Error::NotForMe);
}

#[test]
fn daftar_lama_tetap_diterima() {
    let (mac, iphone, matepad) = trio();
    let old = list_of(&mac, &[&iphone]);
    let new = list_of(&mac, &[&iphone, &matepad]);
    let raw = text_from(&iphone, &old, 1, "belum tahu ada MatePad");
    let item = open(&mac.keys, mac.id, &new, None, &raw).unwrap();
    assert!(item.list_version < new.version());
}

#[test]
fn perangkat_sah_tidak_bisa_menyamar() {
    let (mac, iphone, matepad) = trio();
    let list = list_of(&mac, &[&iphone, &matepad]);
    let to_mac = [(mac.id, mac.keys.public().kem_pk)];
    // MatePad menulis "dari iPhone", tetapi hanya punya kunci tanda tangannya sendiri.
    let raw = seal(&matepad.keys, header(&iphone, Kind::Text, 1, 3), &to_mac, b"x").unwrap();
    assert_eq!(open(&mac.keys, mac.id, &list, None, &raw).unwrap_err(), Error::BadSignature);
}

/// MatePad mengambil amplop iPhone, mengganti nama pengirim menjadi dirinya, lalu menandatangani
/// ulang. Tanda tangannya sah, tetapi pengirim ikut masuk AAD.
#[test]
fn amplop_orang_lain_tidak_bisa_diaku() {
    let (mac, iphone, matepad) = trio();
    let list = list_of(&mac, &[&iphone, &matepad]);
    let mut raw = text_from(&iphone, &list, 1, "milik iPhone");
    raw[5..21].copy_from_slice(&matepad.id.0);
    let signed = raw.len() - 64;
    let sig = matepad.keys.sign(clip_core::keys::Domain::ITEM, &raw[..signed]);
    raw[signed..].copy_from_slice(&sig);
    assert_eq!(open(&mac.keys, mac.id, &list, None, &raw).unwrap_err(), Error::BadWrap);
}

/// Slot HPKE untuk iPhone tidak bisa dipindah menjadi slot untuk Mac, dan mengganti slot
/// membuat isinya tidak bisa dibuka karena semua byte sebelum nonce masuk AAD.
#[test]
fn slot_penerima_terikat_ke_isi() {
    let (mac, iphone, matepad) = trio();
    let list = list_of(&mac, &[&iphone, &matepad]);
    let raw = text_from(&iphone, &list, 1, "halo");
    let resign = |mut raw: Vec<u8>| {
        let signed = raw.len() - 64;
        let sig = iphone.keys.sign(clip_core::keys::Domain::ITEM, &raw[..signed]);
        raw[signed..].copy_from_slice(&sig);
        raw
    };
    // Mengubah slot MatePad (kedua) tidak mengganggu kunci Mac, tetapi isinya tidak lagi cocok.
    let mut other = raw.clone();
    other[46 + 96 + 20] ^= 1;
    assert_eq!(open(&mac.keys, mac.id, &list, None, &resign(other)).unwrap_err(), Error::BadBody);
    // Nomor penerima di slot Mac diganti: Mac tidak menemukan slotnya.
    let mut other = raw.clone();
    other[46..62].copy_from_slice(&[0x77; 16]);
    assert_eq!(open(&mac.keys, mac.id, &list, None, &resign(other)).unwrap_err(), Error::NotForMe);
}

#[test]
fn daftar_perangkat_tidak_boleh_lewat_jalur_item() {
    let (mac, iphone, _) = trio();
    let list = list_of(&mac, &[&iphone]);
    let raw = clip_core::list::seal_list(&mac.keys, &list, NOW).unwrap();
    assert_eq!(open(&iphone.keys, iphone.id, &list, None, &raw).unwrap_err(), Error::BadKind);
}

#[test]
fn batas_teks_64_kib() {
    let (mac, iphone, matepad) = trio();
    let list = list_of(&mac, &[&iphone, &matepad]);
    let max = "x".repeat(MAX_TEXT);
    let raw = text_from(&mac, &list, 1, &max);
    assert!(raw.len() <= MAX_ENVELOPE);
    assert_eq!(text_of(&open(&iphone.keys, iphone.id, &list, None, &raw).unwrap().content), max);
    let too_long = seal_text(&mac.keys, mac.id, &list, Seq(2), NOW, &format!("{max}x"));
    assert_eq!(too_long.unwrap_err(), Error::TooLarge);
    // Teks kosong tetap sah di tingkat protokol; CLI dan PWA yang menolaknya lebih dulu.
    let raw = text_from(&mac, &list, 3, "");
    assert_eq!(text_of(&open(&iphone.keys, iphone.id, &list, None, &raw).unwrap().content), "");
}

/// Perangkat yang terinfeksi bisa mengirim isi yang bukan UTF-8 dengan tanda tangan sah.
#[test]
fn isi_yang_bukan_utf8_ditolak() {
    let (mac, iphone, _) = trio();
    let list = list_of(&mac, &[&iphone]);
    let raw =
        seal(&mac.keys, header(&mac, Kind::Text, 1, 2), &[(iphone.id, iphone.keys.public().kem_pk)], &[0xff, 0xfe])
            .unwrap();
    assert_eq!(open(&iphone.keys, iphone.id, &list, None, &raw).unwrap_err(), Error::BadValue);
}

#[test]
fn dua_amplop_untuk_teks_yang_sama_tidak_mirip() {
    let (mac, iphone, _) = trio();
    let list = list_of(&mac, &[&iphone]);
    let a = text_from(&mac, &list, 1, "sama");
    let b = text_from(&mac, &list, 1, "sama");
    let (a, b) = (Envelope::parse(&a).unwrap(), Envelope::parse(&b).unwrap());
    assert_ne!(a.nonce(), b.nonce());
    assert_ne!(a.body(), b.body());
}

#[test]
fn kunci_tidak_pernah_tercetak() {
    let me = Identity::generate().unwrap();
    let secret = me.to_secret_bytes();
    let printed = format!("{me:?}");
    assert_eq!(printed, "Identity(..)");
    let again = Identity::from_secret_bytes(&secret).unwrap();
    assert_eq!(again.public(), me.public());
    assert_eq!(Identity::from_secret_bytes(&secret[1..]).unwrap_err(), Error::BadVersion);
}

proptest! {
    #[test]
    fn padding_bolak_balik(data in prop::collection::vec(any::<u8>(), 0..1200)) {
        let padded = pad(&data);
        prop_assert_eq!(padded.len() % 256, 0);
        prop_assert!(padded.len() > data.len() && padded.len() - data.len() <= 256);
        prop_assert_eq!(unpad(&padded).unwrap(), &data[..]);
    }

    #[test]
    fn padding_yang_tidak_baku_ditolak(blocks in 2usize..4, last in 1usize..256) {
        // Penanda 0x80 yang jaraknya lebih dari satu blok dari ujung berarti ada blok kosong tambahan.
        let mut odd = vec![0u8; blocks * 256];
        odd[(blocks - 1) * 256 - last] = 0x80;
        prop_assert_eq!(unpad(&odd), Err(Error::BadPadding));
    }

    #[test]
    fn parse_tidak_pernah_panic(data in prop::collection::vec(any::<u8>(), 0..900)) {
        let _ = Envelope::parse(&data);
        let _ = Envelope::parse(&[b"CLP1\x01", data.as_slice()].concat());
    }
}

#[test]
fn padding_rusak_ditolak() {
    for bad in [vec![], vec![0; 256], vec![0x80; 255], vec![1; 256], vec![0x80; 257]] {
        assert_eq!(unpad(&bad), Err(Error::BadPadding));
    }
}

#[test]
fn penerima_terbaca_dari_header() {
    let (mac, iphone, matepad) = trio();
    let list = list_of(&mac, &[&iphone, &matepad]);
    let raw = text_from(&mac, &list, 1, "x");
    let env = Envelope::parse(&raw).unwrap();
    assert_eq!(env.recipients().collect::<Vec<DeviceId>>(), [iphone.id, matepad.id]);
}
