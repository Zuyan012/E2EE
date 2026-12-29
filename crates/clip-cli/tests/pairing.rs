//! Pairing lewat relay sungguhan, termasuk yang gagal di tengah jalan.

mod common;

use std::sync::mpsc;

use clip_cli::{CliError, Client};
use clip_core::Error;
use common::*;

/// Jalankan pairing yang kodenya diketik `typed(kode asli)`.
fn pair_typing(
    w: &World,
    mac: &mut Client,
    name: &str,
    typed: impl Fn(String) -> String,
) -> (Result<(), CliError>, Result<(), CliError>) {
    let (qr_out, qr_in) = mpsc::channel::<String>();
    let (code_out, code_in) = mpsc::channel::<String>();
    std::thread::scope(|t| {
        let joiner = t.spawn(move || {
            let qr = qr_in.recv().unwrap();
            Client::join(w.profile(name), &qr, name, |c| code_out.send(c.to_string()).unwrap()).map(|_| ())
        });
        let paired =
            mac.pair(|qr| qr_out.send(qr.to_text().to_string()).unwrap(), |_| Ok(typed(code_in.recv().unwrap())));
        // Perangkat baru menunggu sambutan yang tidak akan datang; majukan jam supaya ruangnya tutup.
        w.skew.fetch_add(200, std::sync::atomic::Ordering::SeqCst);
        (paired.map(|_| ()), joiner.join().unwrap())
    })
}

#[test]
fn kode_salah_membatalkan_dan_daftar_tidak_berubah() {
    let w = World::new();
    let mut a = w.init("a");
    let before = w.profile("a").state().unwrap().list().version();
    let (mac, joiner) =
        pair_typing(&w, &mut a, "b", |code| if code == "000000" { "000001".into() } else { "000000".into() });
    assert!(matches!(mac, Err(CliError::Core(Error::WrongCode))), "{mac:?}");
    assert!(joiner.is_err());
    assert_eq!(w.profile("a").state().unwrap().list().version(), before);
    assert!(matches!(Client::open(w.profile("b")).map(|_| ()), Err(CliError::NoProfile)), "b tidak menyimpan apa pun");
}

#[test]
fn qr_yang_sudah_dipakai_tidak_bisa_dipakai_lagi() {
    let w = World::new();
    let mut a = w.init("a");
    let (seen_out, seen_in) = mpsc::channel::<String>();
    let (qr_out, qr_in) = mpsc::channel::<String>();
    let (code_out, code_in) = mpsc::channel::<String>();
    std::thread::scope(|t| {
        let w = &w;
        t.spawn(move || {
            let qr = qr_in.recv().unwrap();
            Client::join(w.profile("b"), &qr, "b", |c| code_out.send(c.to_string()).unwrap()).unwrap();
        });
        let show = |qr: &clip_core::pairing::QrPayload| {
            seen_out.send(qr.to_text().to_string()).unwrap();
            qr_out.send(qr.to_text().to_string()).unwrap();
        };
        a.pair(show, |_| Ok(code_in.recv().unwrap())).unwrap();
    });
    let used = seen_in.recv().unwrap();
    let again = Client::join(w.profile("c"), &used, "c", |_| panic!("kode tidak boleh tampil")).map(|_| ());
    assert!(matches!(again, Err(CliError::QrUsed)), "{again:?}");
}

#[test]
fn pengguna_membatalkan_saat_ditanya_kode() {
    let w = World::new();
    let mut a = w.init("a");
    let (qr_out, qr_in) = mpsc::channel::<String>();
    std::thread::scope(|t| {
        let w = &w;
        let joiner = t.spawn(move || Client::join(w.profile("b"), &qr_in.recv().unwrap(), "b", |_| ()).map(|_| ()));
        let result = a.pair(|qr| qr_out.send(qr.to_text().to_string()).unwrap(), |_| Err(CliError::Cancelled));
        assert!(matches!(result, Err(CliError::Cancelled)));
        w.skew.fetch_add(200, std::sync::atomic::Ordering::SeqCst);
        assert!(joiner.join().unwrap().is_err());
    });
    assert_eq!(w.profile("a").state().unwrap().list().iter().count(), 1);
}

#[test]
fn hanya_mac_yang_bisa_memasangkan() {
    let w = World::new();
    let (_, mut b) = w.two();
    let result = b.pair(|_| panic!("QR tidak boleh tampil"), |_| Ok(String::new()));
    assert!(matches!(result, Err(CliError::Core(Error::OnlyMac))), "{result:?}");
}

#[test]
fn nama_yang_sama_mendapat_nomor() {
    let w = World::new();
    let mut a = w.init("a");
    w.pair(&mut a, "b");
    let (qr_out, qr_in) = mpsc::channel::<String>();
    let (code_out, code_in) = mpsc::channel::<String>();
    std::thread::scope(|t| {
        let w = &w;
        t.spawn(move || {
            let qr = qr_in.recv().unwrap();
            Client::join(w.profile("lain"), &qr, "b", |c| code_out.send(c.to_string()).unwrap()).unwrap();
        });
        let device =
            a.pair(|qr| qr_out.send(qr.to_text().to_string()).unwrap(), |_| Ok(code_in.recv().unwrap())).unwrap();
        assert_eq!(device.as_str(), "b 2");
    });
    assert!(w.profile("lain").state().unwrap().list().by_name("b 2").is_some());
}
