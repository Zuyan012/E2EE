//! Tahap 5: dua profil di satu Mac saling mengirim teks dan file lewat relay lokal.

mod common;

use std::os::unix::fs::{MetadataExt, PermissionsExt};
use std::sync::atomic::{AtomicU32, Ordering::SeqCst};

use axum::extract::Request;
use axum::middleware::{Next, from_fn};
use axum::response::IntoResponse;
use clip_cli::{CliError, Client, Event, Profile};
use clip_core::Error;
use clip_core::ids::{Seq, Time};
use clip_core::item::seal_text;
use common::*;

#[test]
fn teks_dua_arah() {
    let w = World::new();
    let (mut a, mut b) = w.two();
    b.send_text("halo dari b 👋").unwrap();
    let got = drain(&mut a);
    assert_eq!(texts(&got), ["halo dari b 👋"]);
    assert!(alarms(&got).is_empty(), "{got:?}");
    assert!(matches!(&got[0], Event::Text { from, .. } if from.as_str() == "b"));
    a.send_text("balasan").unwrap();
    assert_eq!(texts(&drain(&mut b)), ["balasan"]);
    assert!(drain(&mut a).is_empty() && drain(&mut b).is_empty());
}

#[test]
fn profil_offline_menerima_semua_secara_urut() {
    let w = World::new();
    let (_, mut b) = w.two();
    let sent: Vec<String> = (1..=30).map(|n| format!("item {n}")).collect();
    for text in &sent {
        b.send_text(text).unwrap();
    }
    let got = drain(&mut w.client("a"));
    assert_eq!(texts(&got), sent);
    assert!(alarms(&got).is_empty(), "{got:?}");
}

#[test]
fn amplop_rusak_tidak_menghalangi_yang_di_belakangnya() {
    let w = World::new();
    let (mut a, mut b) = w.two();
    // Amplop yang tanda tangannya rusak lolos dari relay, karena relay memang tidak memeriksanya.
    b.send_text("asli").unwrap();
    let (keys, state) = (w.profile("b").identity().unwrap(), w.profile("b").state().unwrap());
    let mut bad = seal_text(&keys, state.my_id(), state.list(), Seq(2), Time(1), "rusak").unwrap();
    *bad.last_mut().unwrap() ^= 1;
    w.raw_session("b").send(&bad, None).unwrap();
    b.send_text("sesudahnya").unwrap();
    let got = drain(&mut a);
    assert_eq!(texts(&got), ["asli", "sesudahnya"]);
    assert_eq!(got.iter().filter(|e| matches!(e, Event::Rejected)).count(), 1);
}

/// Relay yang mengirim sampah terus-menerus tidak boleh membuat disk klien menulis tanpa henti.
#[test]
fn item_yang_ditolak_tidak_menulis_ke_disk() {
    let w = World::new();
    let (mut a, mut b) = w.two();
    b.send_text("asli").unwrap();
    drain(&mut a);
    // Setiap tulisan mengganti berkasnya dengan yang baru, jadi nomor inode-nya ikut berganti.
    let state = w.home().join("a/state");
    let inode = || std::fs::metadata(&state).unwrap().ino();
    let before = inode();
    let (keys, list) = (w.profile("b").identity().unwrap(), w.profile("b").state().unwrap());
    for n in 0..20 {
        let mut bad = seal_text(&keys, list.my_id(), list.list(), Seq(100 + n), Time(1), "x").unwrap();
        *bad.last_mut().unwrap() ^= 1;
        w.raw_session("b").send(&bad, None).unwrap();
    }
    assert_eq!(drain(&mut a).len(), 20);
    assert_eq!(inode(), before, "state tidak ditulis ulang");
    b.send_text("asli lagi").unwrap();
    drain(&mut a);
    assert_ne!(inode(), before, "tetapi item yang diterima memang menulisnya");
}

#[test]
fn item_pertama_dari_perangkat_baru_langsung_diterima() {
    let w = World::new();
    let (mut a, mut b) = w.two();
    // b belum tahu ada c. Item c menyebut daftar versi 3, dan b mengambil daftarnya lebih dulu.
    let mut c = w.pair(&mut a, "c");
    c.send_text("aku baru").unwrap();
    let got = drain(&mut b);
    assert_eq!(texts(&got), ["aku baru"]);
    assert!(alarms(&got).is_empty(), "{got:?}");
    assert!(got.iter().any(|e| matches!(e, Event::ListChanged { added, .. } if added[0].as_str() == "c")));
    // Item b berikutnya sampai ke dua-duanya, tanpa peringatan item hilang.
    b.send_text("untuk semua").unwrap();
    for client in [&mut a, &mut c] {
        let got = drain(client);
        assert!(texts(&got).contains(&"untuk semua".to_owned()));
        assert!(alarms(&got).is_empty(), "{got:?}");
    }
}

#[test]
fn file_sampai_dengan_nama_dan_isi_yang_sama() {
    let w = World::new();
    let (mut a, mut b) = w.two();
    let data: Vec<u8> = (0..300_000u32).map(|i| (i % 253) as u8).collect();
    for (name, bytes) in [("laporan akhir.pdf", data.as_slice()), ("kosong.txt", b"")] {
        let path = w.dir.path().join(name);
        std::fs::write(&path, bytes).unwrap();
        b.send_file(&path).unwrap();
        let got = drain(&mut a);
        let paths = files(&got);
        assert_eq!(paths, [w.downloads("a").join(name)]);
        assert_eq!(std::fs::read(&paths[0]).unwrap(), bytes);
        assert!(alarms(&got).is_empty(), "{got:?}");
    }
    // Tidak ada sisa: hanya dua file itu di folder unduhan, dan tidak ada lagi yang tertunda.
    assert_eq!(names_in(&w.downloads("a")), ["kosong.txt", "laporan akhir.pdf"]);
    assert!(drain(&mut a).is_empty());
}

#[test]
fn nama_yang_sudah_ada_tidak_tertimpa() {
    let w = World::new();
    let (mut a, mut b) = w.two();
    let target = w.downloads("a").join("foto.jpg");
    std::fs::write(&target, b"punyaku").unwrap();
    let path = w.dir.path().join("foto.jpg");
    for (n, want) in [(1, "foto (2).jpg"), (2, "foto (3).jpg")] {
        std::fs::write(&path, [n; 10]).unwrap();
        b.send_file(&path).unwrap();
        assert_eq!(files(&drain(&mut a)), [w.downloads("a").join(want)]);
    }
    assert_eq!(std::fs::read(&target).unwrap(), b"punyaku");
}

#[test]
fn file_100_mb_lewat_relay_identik() {
    let w = World::new();
    let (mut a, mut b) = w.two();
    let block: Vec<u8> = (0..1_048_573u32).map(|i| (i.wrapping_mul(2_654_435_761) >> 11) as u8).collect();
    let mut data: Vec<u8> = block.iter().copied().cycle().take(100 * 1024 * 1024).collect();
    let path = w.dir.path().join("besar.bin");
    std::fs::write(&path, &data).unwrap();
    b.send_file(&path).unwrap();
    let got = files(&drain(&mut a));
    assert!(std::fs::read(&got[0]).unwrap() == data, "isinya identik");
    // Satu byte di atas batas ditolak sebelum ada yang diunggah.
    data.push(0);
    std::fs::write(&path, &data).unwrap();
    assert!(matches!(b.send_file(&path), Err(CliError::FileTooBig)));
}

#[test]
fn pencabutan_berlaku_mulai_item_berikutnya() {
    let w = World::new();
    let (mut a, mut b) = w.two();
    let mut c = w.pair(&mut a, "c");
    drain(&mut b);
    a.revoke("c").unwrap();
    a.send_text("tanpa c").unwrap();
    assert_eq!(texts(&drain(&mut b)), ["tanpa c"]);
    // c tidak bisa login lagi, dan tahu sebabnya.
    let err = try_drain(&mut c).unwrap_err();
    assert!(matches!(err, CliError::LoginRejected), "{err:?}");
    assert!(c.send_text("masih bisa?").is_err());
    // Daftar b sudah tidak memuat c, jadi itemnya tidak dibungkus untuk c.
    assert!(w.profile("b").state().unwrap().list().by_name("c").is_none());
    assert!(matches!(a.revoke("c"), Err(CliError::Core(Error::NoSuchDevice))));
    assert!(matches!(b.revoke("a"), Err(CliError::Core(Error::OnlyMac))));
}

#[test]
fn relay_mati_lalu_hidup_lagi() {
    let mut w = World::new();
    let (mut a, mut b) = w.two();
    b.send_text("sebelum").unwrap();
    w.relay_down();
    // Itemnya tersimpan di kotak keluar, dan pengguna diberi tahu bahwa itu belum terkirim.
    assert!(matches!(b.send_text("selagi mati"), Err(CliError::Queued)));
    assert!(matches!(try_drain(&mut a), Err(CliError::Offline(_))));
    w.relay_up();
    // Kiriman berikutnya membawa yang tertinggal, sesuai urutan.
    b.send_text("sesudah").unwrap();
    let got = drain(&mut a);
    assert_eq!(texts(&got), ["sebelum", "selagi mati", "sesudah"]);
    assert!(alarms(&got).is_empty(), "{got:?}");
}

#[test]
fn watch_ikut_mengosongkan_kotak_keluar() {
    let mut w = World::new();
    let (mut a, mut b) = w.two();
    w.relay_down();
    assert!(b.send_text("tertinggal").is_err());
    w.relay_up();
    drain(&mut b);
    assert_eq!(texts(&drain(&mut a)), ["tertinggal"]);
}

/// `clip watch` dan `clip send` untuk profil yang sama adalah dua proses yang menulis state yang sama.
#[test]
fn dua_proses_untuk_profil_yang_sama() {
    let w = World::new();
    let (mut a, _) = w.two();
    std::thread::scope(|t| {
        for who in 0..4 {
            let w = &w;
            t.spawn(move || {
                let mut b = w.client("b");
                for n in 0..10 {
                    b.send_text(&format!("{who}-{n}")).unwrap();
                }
            });
        }
        // Sambil itu a mengirim, dan b yang lain mengambilnya.
        let w = &w;
        t.spawn(move || {
            let mut a = w.client("a");
            (0..10).for_each(|n| a.send_text(&format!("a-{n}")).unwrap());
        });
        t.spawn(move || {
            let mut b = w.client("b");
            let mut got = 0;
            while got < 10 {
                got += texts(&drain(&mut b)).len();
            }
        });
    });
    let got = drain(&mut a);
    let mut unique = texts(&got);
    unique.sort();
    unique.dedup();
    assert_eq!(unique.len(), 40, "tidak ada yang hilang atau dobel");
    assert_eq!(texts(&got).len(), 40);
    assert!(alarms(&got).is_empty(), "{got:?}");
}

/// Relay menjawab 410 untuk item file yang pertama, seolah blob-nya sudah dibersihkan.
fn forget_first_blob(router: axum::Router) -> axum::Router {
    static CALLS: AtomicU32 = AtomicU32::new(0);
    router.layer(from_fn(|req: Request, next: Next| async {
        let claims = req.uri().query().is_some_and(|q| q.contains("blob="));
        if claims && CALLS.fetch_add(1, SeqCst) == 0 {
            return axum::http::StatusCode::GONE.into_response();
        }
        next.run(req).await
    }))
}

#[test]
fn blob_yang_hilang_diunggah_ulang() {
    let w = World::wrapped(forget_first_blob);
    let (mut a, mut b) = w.two();
    let path = w.dir.path().join("ulang.txt");
    std::fs::write(&path, b"isi").unwrap();
    b.send_file(&path).unwrap();
    let got = drain(&mut a);
    assert_eq!(files(&got).len(), 1);
    // Dua unggahan, dua ID, dua kunci: yang pertama tertinggal di relay sampai 15 menit.
    assert_eq!(names_in(&w.dir.path().join("relay/blob")).len(), 2);
}

#[test]
fn file_yang_sudah_kedaluwarsa_dilaporkan() {
    let w = World::new();
    let (mut a, mut b) = w.two();
    let path = w.dir.path().join("lama.txt");
    std::fs::write(&path, b"isi").unwrap();
    b.send_file(&path).unwrap();
    // Blob-nya hilang dari relay, tetapi manifestnya masih di antrean.
    for name in names_in(&w.dir.path().join("relay/blob")) {
        std::fs::remove_file(w.dir.path().join("relay/blob").join(name)).unwrap();
    }
    let got = drain(&mut a);
    assert!(matches!(&got[..], [Event::FileFailed { name, .. }] if name == "lama.txt"), "{got:?}");
    assert!(names_in(&w.downloads("a")).is_empty());
    assert!(drain(&mut a).is_empty(), "tidak dicoba terus-menerus");
}

#[test]
fn mac_mengunggah_ulang_daftar_yang_hilang_dari_relay() {
    let mut w = World::new();
    let (mut a, mut b) = w.two();
    w.relay_down();
    // Relay kehilangan salinan daftarnya, tetapi masih tahu siapa yang boleh login.
    w.forget_list();
    w.relay_up();
    drain(&mut a);
    let mut c = w.pair(&mut a, "c");
    c.send_text("halo").unwrap();
    assert_eq!(texts(&drain(&mut b)), ["halo"]);
}

#[test]
fn init_boleh_diulang() {
    let w = World::new();
    w.init("a");
    let id = w.profile("a").state().unwrap().my_id();
    // Diulang dengan token yang sama: identitasnya tetap.
    let again = Client::init(w.profile("a"), &w.url(), TOKEN, "a").unwrap();
    drop(again);
    assert_eq!(w.profile("a").state().unwrap().my_id(), id);
    let wrong = Client::init(w.profile("x"), &w.url(), "token-yang-salah", "x");
    assert!(matches!(wrong.map(|_| ()), Err(CliError::InstallRejected)));
}

#[test]
fn berkas_rahasia_hanya_untuk_pemiliknya() {
    let w = World::new();
    w.init("a");
    let dir = w.home().join("a");
    let mode = |p: &std::path::Path| std::fs::metadata(p).unwrap().permissions().mode() & 0o777;
    assert_eq!(mode(&dir), 0o700);
    for name in ["kunci", "state"] {
        assert_eq!(mode(&dir.join(name)), 0o600, "{name}");
    }
    // Kunci yang bisa dibaca orang lain tidak dipakai, seperti kebiasaan ssh.
    std::fs::set_permissions(dir.join("kunci"), std::fs::Permissions::from_mode(0o644)).unwrap();
    assert!(matches!(Client::open(w.profile("a")).map(|_| ()), Err(CliError::KeyTooOpen(_))));
}

#[test]
fn profil_yang_belum_ada_atau_bernama_aneh() {
    let w = World::new();
    assert!(matches!(Client::open(w.profile("tidak-ada")).map(|_| ()), Err(CliError::NoProfile)));
    for bad in ["", "../keluar", "a/b", ".sembunyi", "a b"] {
        assert!(matches!(Profile::new(&w.home(), bad).map(|_| ()), Err(CliError::BadProfileName)), "{bad:?}");
    }
}

#[test]
fn teks_kosong_dan_terlalu_panjang_ditolak_sebelum_dikirim() {
    let w = World::new();
    let (mut a, mut b) = w.two();
    assert!(matches!(b.send_text(""), Err(CliError::EmptyText)));
    assert!(matches!(b.send_text(&"x".repeat(65_537)), Err(CliError::Core(Error::TooLarge))));
    b.send_text(&"é".repeat(32_768)).unwrap();
    assert_eq!(texts(&drain(&mut a))[0].len(), 65_536);
}

#[test]
fn mengirim_tanpa_perangkat_lain() {
    let w = World::new();
    let mut a = w.init("a");
    assert!(matches!(a.send_text("halo"), Err(CliError::Core(Error::NoRecipients))));
}
