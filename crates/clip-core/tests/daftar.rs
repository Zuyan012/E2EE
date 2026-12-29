//! Tahap 3: hanya Mac yang bisa mengubah daftar, dan versinya harus naik.

mod common;

use clip_core::Error;
use clip_core::codec::{Decode, Encode};
use clip_core::envelope::{Header, Kind, seal};
use clip_core::ids::{DeviceId, ListVersion, Seq};
use clip_core::item::{open, seal_text};
use clip_core::list::{Device, DeviceList, open_list, seal_list};
use clip_core::names::{DeviceName, safe_name};
use common::{Dev, NOW, list_of, trio};
use proptest::prelude::*;

/// Amplop jenis 3 dengan isi sembarang, ditandatangani `signer` atas nama `sender`.
fn forged(signer: &Dev, sender: &Dev, seq: u64, version: u64, body: &DeviceList, to: &[&Dev]) -> Vec<u8> {
    let header =
        Header { kind: Kind::List, sender: sender.id, seq: Seq(seq), list_version: ListVersion(version), time: NOW };
    let to: Vec<_> = to.iter().map(|d| (d.id, d.keys.public().kem_pk)).collect();
    seal(&signer.keys, header, &to, &body.to_bytes()).unwrap()
}

#[test]
fn daftar_baru_dari_mac_diterima() {
    let (mac, iphone, matepad) = trio();
    let old = list_of(&mac, &[&iphone]);
    let new = old.with(matepad.entry()).unwrap();
    assert_eq!(new.version(), ListVersion(3));
    let raw = seal_list(&mac.keys, &new, NOW).unwrap();
    assert_eq!(open_list(&iphone.keys, iphone.id, &old, &raw), Ok(new));
}

#[test]
fn daftar_lama_atau_sama_ditolak() {
    let (mac, iphone, matepad) = trio();
    let v2 = list_of(&mac, &[&iphone]);
    let v3 = v2.with(matepad.entry()).unwrap();
    let raw = seal_list(&mac.keys, &v2, NOW).unwrap();
    assert_eq!(open_list(&iphone.keys, iphone.id, &v3, &raw), Err(Error::StaleList));
    assert_eq!(open_list(&iphone.keys, iphone.id, &v2, &raw), Err(Error::StaleList));
}

#[test]
fn daftar_dari_selain_mac_ditolak() {
    let (mac, iphone, matepad) = trio();
    let list = list_of(&mac, &[&iphone, &matepad]);
    let evil = list.without(&iphone.id).unwrap().with(iphone.entry()).unwrap();
    // MatePad mengirim daftar atas namanya sendiri, lalu mengaku sebagai Mac.
    let raw = forged(&matepad, &matepad, 0, 9, &evil, &[&iphone]);
    assert_eq!(open_list(&iphone.keys, iphone.id, &list, &raw), Err(Error::NotFromMac));
    let raw = forged(&matepad, &mac, 0, 9, &evil, &[&iphone]);
    assert_eq!(open_list(&iphone.keys, iphone.id, &list, &raw), Err(Error::BadSignature));
}

#[test]
fn daftar_yang_tidak_konsisten_ditolak() {
    let (mac, iphone, matepad) = trio();
    let old = list_of(&mac, &[&iphone]);
    let new = old.with(matepad.entry()).unwrap(); // versi 3
    let check = |raw: &[u8]| open_list(&iphone.keys, iphone.id, &old, raw);

    // Versi di amplop berbeda dari versi di dalam.
    assert_eq!(check(&forged(&mac, &mac, 0, 8, &new, &[&iphone])), Err(Error::BadList));
    // Nomor urut daftar harus 0.
    assert_eq!(check(&forged(&mac, &mac, 1, 3, &new, &[&iphone])), Err(Error::BadValue));
    // Identitas Mac tidak bisa diganti lewat daftar baru.
    let other_mac = Dev::new(1, "macbook");
    let swapped = list_of(&other_mac, &[&iphone, &matepad]);
    assert_eq!(check(&forged(&mac, &mac, 0, 3, &swapped, &[&iphone])), Err(Error::BadList));
    // Aku ada di daftar, tetapi dengan kunci milik orang lain.
    let fake_me = Dev::new(2, "iphone");
    let wrong_key = list_of(&mac, &[&fake_me, &matepad]);
    assert_eq!(check(&forged(&mac, &mac, 0, 3, &wrong_key, &[&iphone])), Err(Error::BadList));
    // Item biasa tidak bisa dipakai sebagai daftar.
    let text = seal_text(&mac.keys, mac.id, &old, Seq(1), NOW, "x").unwrap();
    assert_eq!(check(&text), Err(Error::BadKind));
}

#[test]
fn perangkat_yang_dicabut_tahu_dari_tanda_tangan_mac() {
    let (mac, iphone, matepad) = trio();
    let old = list_of(&mac, &[&iphone, &matepad]);
    let new = old.without(&matepad.id).unwrap();
    let raw = seal_list(&mac.keys, &new, NOW).unwrap();
    assert_eq!(open_list(&matepad.keys, matepad.id, &old, &raw), Err(Error::Revoked));
}

#[test]
fn yang_dicabut_tidak_bisa_membaca_atau_mengirim() {
    let (mac, iphone, matepad) = trio();
    let old = list_of(&mac, &[&iphone, &matepad]);
    let new = old.without(&matepad.id).unwrap();
    // Item baru tidak punya kunci untuk MatePad.
    let raw = seal_text(&iphone.keys, iphone.id, &new, Seq(1), NOW, "rahasia").unwrap();
    assert_eq!(open(&matepad.keys, matepad.id, &new, None, &raw).unwrap_err(), Error::NotForMe);
    // Kiriman MatePad ditolak yang sudah punya daftar baru.
    let raw = seal_text(&matepad.keys, matepad.id, &old, Seq(1), NOW, "halo").unwrap();
    assert_eq!(open(&mac.keys, mac.id, &new, None, &raw).unwrap_err(), Error::UnknownSender);
}

#[test]
fn daftar_dengan_isi_dobel_tidak_bisa_dibuat_atau_dibaca() {
    let (mac, iphone, matepad) = trio();
    let list = list_of(&mac, &[&iphone]);
    let clash = |change: fn(&mut Device, &Device)| {
        let mut d = matepad.entry();
        change(&mut d, &iphone.entry());
        list.with(d)
    };
    assert_eq!(clash(|d, x| d.id = x.id), Err(Error::BadList));
    assert_eq!(clash(|d, x| d.name = x.name.clone()), Err(Error::BadList));
    assert_eq!(clash(|d, x| d.sign_pk = x.sign_pk), Err(Error::BadList));
    assert_eq!(clash(|d, x| d.kem_pk = x.kem_pk), Err(Error::BadList));

    // Hal yang sama kalau datang sebagai byte: gandakan entri iPhone di dalam daftar.
    let bytes = list.to_bytes();
    let entry = iphone.entry().to_bytes();
    let count_at = bytes.len() - entry.len() - 1;
    let mut doubled = bytes.clone();
    doubled[count_at] = 2;
    doubled.extend_from_slice(&entry);
    assert_eq!(DeviceList::from_bytes(&doubled), Err(Error::BadList));
}

#[test]
fn mac_tidak_bisa_dicabut() {
    let (mac, iphone, _) = trio();
    let list = list_of(&mac, &[&iphone]);
    assert_eq!(list.without(&mac.id), Err(Error::CannotRevokeMac));
    assert_eq!(list.without(&DeviceId([7; 16])), Err(Error::NoSuchDevice));
}

#[test]
fn nama_perangkat_aman_dicetak() {
    let evil = "\u{1b}[2J\u{1b}[31miPad\r\n\u{7}\u{202e}kcah\u{200b}\u{9b}1m";
    let clean = DeviceName::clean(evil);
    assert_eq!(clean.as_str(), "[2J[31miPadkcah1m");
    assert_eq!(DeviceName::clean("  iPhone Baru  ").as_str(), "iPhone Baru");
    assert_eq!(DeviceName::clean("\u{1b}\n").as_str(), "perangkat");
    assert_eq!(DeviceName::clean(&"é".repeat(500)).as_str().chars().count(), 32);
}

#[test]
fn nama_file_tidak_bisa_keluar_folder() {
    for (raw, want) in [
        ("../../.zshrc", "zshrc"),
        ("/etc/passwd", "passwd"),
        ("..\\..\\boot.ini", "boot.ini"),
        ("..", "file"),
        ("", "file"),
        ("a/", "file"),
        ("...", "file"),
        ("laporan akhir.pdf", "laporan akhir.pdf"),
        (".ssh/authorized_keys", "authorized_keys"),
        ("foto\u{202e}gpj.exe", "fotogpj.exe"),
        ("a\nb\u{1b}[0m.txt", "ab[0m.txt"),
        (" . .rahasia", "rahasia"),
        ("arsip.tar.gz", "arsip.tar.gz"),
    ] {
        assert_eq!(safe_name(raw), want, "{raw:?}");
    }
    let long = safe_name(&format!("{}.pdf", "é".repeat(400)));
    assert!(long.len() <= 200 && long.ends_with(".pdf"), "{long}");
    let no_ext = safe_name(&"x".repeat(400));
    assert_eq!(no_ext.len(), 200);
}

proptest! {
    #[test]
    fn nama_file_selalu_satu_komponen(raw in ".{0,300}") {
        let name = safe_name(&raw);
        prop_assert!(!name.is_empty() && name.len() <= 200);
        let has_separator = name.contains('/') || name.contains('\\');
        prop_assert!(!has_separator);
        prop_assert!(!name.starts_with('.'));
        prop_assert!(!name.chars().any(char::is_control));
        prop_assert_eq!(std::path::Path::new(&name).components().count(), 1);
        // Dibersihkan dua kali hasilnya sama.
        prop_assert_eq!(safe_name(&name), name.clone());
    }

    #[test]
    fn nama_perangkat_bolak_balik(raw in ".{0,80}") {
        let name = DeviceName::clean(&raw);
        prop_assert_eq!(DeviceName::from_bytes(&name.to_bytes()), Ok(name.clone()));
        prop_assert!(!name.as_str().chars().any(char::is_control));
        prop_assert_eq!(DeviceName::clean(name.as_str()), name.clone());
    }
}

#[test]
fn daftar_bolak_balik() {
    let (mac, iphone, matepad) = trio();
    for list in [list_of(&mac, &[]), list_of(&mac, &[&iphone]), list_of(&mac, &[&iphone, &matepad])] {
        assert_eq!(DeviceList::from_bytes(&list.to_bytes()), Ok(list.clone()));
        for d in list.iter() {
            assert_eq!(Device::from_bytes(&d.to_bytes()).as_ref(), Ok(d));
        }
    }
}
