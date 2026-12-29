//! Tahap 5: jalur relay, dijalankan terhadap penyimpanan memori dan SQLite.

mod common;

use std::io::{Read, Write};
use std::net::TcpStream;
use std::time::{Duration, Instant};

use clip_core::auth::LoginProof;
use clip_core::envelope::MAX_ENVELOPE;
use clip_core::ids::{BlobId, DeviceId, Time};
use clip_core::list::{DeviceList, seal_list};
use common::*;

/// Jalankan tiap test dua kali, sekali per penyimpanan.
macro_rules! both_stores {
    ($($name:ident)*) => {
        mod memori { $(#[test] fn $name() { super::$name(super::Kind::Memory) })* }
        mod sqlite { $(#[test] fn $name() { super::$name(super::Kind::Sqlite) })* }
    };
}

both_stores! {
    tantangan_login_hanya_sekali_pakai
    login_yang_salah_ditolak
    banjir_tantangan_tidak_menghalangi_login
    token_berlaku_15_menit
    token_perangkat_yang_dicabut_langsung_mati
    orang_asing_tidak_bisa_mendaftarkan_mac
    acl_hanya_dari_mac_dan_tidak_mundur
    antrean_simpan_serahkan_ack_hapus
    antrean_orang_lain_tidak_terjangkau
    permintaan_yang_menunggu_dibangunkan_item_baru
    antrean_kosong_menjawab_setelah_batas_tunggu
    daftar_hanya_dari_mac_dan_hanya_naik
    daftar_baru_membangunkan_yang_menunggu
    amplop_yang_tidak_pantas_ditolak
    antrean_penuh_tidak_menghalangi_perangkat_lain
    item_hidup_24_jam
    blob_bolak_balik
    id_blob_yang_sudah_ada_tidak_bisa_ditimpa
    unggahan_putus_tidak_menyisakan_apa_pun
    unggahan_macet_dilepas
    unggahan_tanpa_ukuran_atau_terlalu_besar_ditolak
    kuota_dipesan_sebelum_byte_pertama
    kuota_penuh_menolak_yang_baru_dan_menjaga_yang_lama
    blob_tak_diklaim_hilang_setelah_15_menit
    blob_yang_diklaim_hidup_25_jam
    item_dengan_blob_yang_hilang_ditolak
    blob_grup_lain_tidak_terjangkau
    ruang_pairing_empat_pesan_dua_menit
    ruang_pairing_hanya_dibuka_mac
    klien_lambat_tidak_membekukan_yang_lain
    hanya_alamat_pwa_yang_boleh_dari_browser
}

fn tantangan_login_hanya_sekali_pakai(kind: Kind) {
    let s = start(kind);
    let g = group(&s);
    let proof = LoginProof::new(&g.iphone.keys, g.iphone.id, &s.host(), s.challenge()).unwrap();
    assert!(s.login_with(&proof).is_ok());
    assert_eq!(s.login_with(&proof), Err(401));
    // Tantangan buatan sendiri, dan tantangan yang sudah basi.
    let own = LoginProof::new(&g.iphone.keys, g.iphone.id, &s.host(), [7; 32]).unwrap();
    assert_eq!(s.login_with(&own), Err(401));
    let old = LoginProof::new(&g.iphone.keys, g.iphone.id, &s.host(), s.challenge()).unwrap();
    s.advance(61);
    assert_eq!(s.login_with(&old), Err(401));
}

fn login_yang_salah_ditolak(kind: Kind) {
    let s = start(kind);
    let g = group(&s);
    let stranger = Dev::new(9, "asing");
    assert_eq!(s.login(&stranger).unwrap_err(), 401);
    // Kunci orang lain untuk nomor iPhone.
    let proof = LoginProof::new(&stranger.keys, g.iphone.id, &s.host(), s.challenge()).unwrap();
    assert_eq!(s.login_with(&proof), Err(401));
    // Tanda tangan untuk relay lain.
    let proof = LoginProof::new(&g.iphone.keys, g.iphone.id, "relay.lain", s.challenge()).unwrap();
    assert_eq!(s.login_with(&proof), Err(401));
    assert_eq!(s.call("POST", "/v1/login", None, b"sampah").status, 400);
    for path in ["/v1/inbox?wait=0", "/v1/list?after=0"] {
        assert_eq!(s.call("GET", path, None, &[]).status, 401);
        assert_eq!(s.get(path, "token-palsu").status, 401);
    }
}

/// Siapa pun boleh meminta tantangan. Orang asing yang memintanya terus-menerus tidak boleh membuat
/// perangkat sah gagal login.
fn banjir_tantangan_tidak_menghalangi_login(kind: Kind) {
    let s = start(kind);
    let g = group(&s);
    for _ in 0..1100 {
        s.challenge();
    }
    assert!(s.login(&g.iphone).is_ok());
}

fn token_berlaku_15_menit(kind: Kind) {
    let s = start(kind);
    let g = group(&s);
    s.advance(15 * 60 - 1);
    assert_eq!(s.get("/v1/list?after=0", &g.iphone_token).status, 204);
    s.advance(1);
    assert_eq!(s.get("/v1/list?after=0", &g.iphone_token).status, 401);
}

fn token_perangkat_yang_dicabut_langsung_mati(kind: Kind) {
    let s = start(kind);
    let g = group(&s);
    let raw = g.text(&g.mac, 1, "untuk semua");
    assert_eq!(s.call("POST", "/v1/items", Some(&g.mac_token), &raw).status, 202);
    let without = g.list.without(&g.matepad.id).unwrap();
    assert_eq!(s.put_acl(&without, &g.mac, None), 204);
    assert_eq!(s.get("/v1/inbox?wait=0", &g.matepad_token).status, 401);
    assert_eq!(s.login(&g.matepad), Err(401));
    // Antreannya ikut dihapus: kalau nomornya didaftarkan lagi, isinya kosong.
    assert_eq!(s.put_acl(&without.with(g.matepad.entry()).unwrap(), &g.mac, None), 204);
    let token = s.login(&g.matepad).unwrap();
    assert!(s.oldest(&token).is_none());
    assert!(s.oldest(&g.iphone_token).is_some());
}

fn orang_asing_tidak_bisa_mendaftarkan_mac(kind: Kind) {
    let s = start(kind);
    let mac = Dev::new(1, "macbook");
    let list = DeviceList::new(mac.entry());
    assert_eq!(s.put_acl(&list, &mac, None), 401);
    assert_eq!(s.put_acl(&list, &mac, Some("tebakan")), 401);
    assert_eq!(s.put_acl(&list, &mac, Some(TOKEN)), 204);
    // Mendaftar ulang dengan isi yang sama boleh: `clip init` yang terputus bisa diulang.
    assert_eq!(s.put_acl(&list, &mac, Some(TOKEN)), 204);
    // Pemegang token pun tidak bisa mengambil alih nomor yang sudah terdaftar.
    let thief = Dev::new(1, "macbook");
    assert_eq!(s.put_acl(&DeviceList::new(thief.entry()), &thief, Some(TOKEN)), 401);
    let other_mac = Dev::new(8, "mac lain");
    let steals = DeviceList::new(other_mac.entry()).with(mac.entry());
    assert_eq!(steals.map(|l| s.put_acl(&l, &other_mac, Some(TOKEN))), Ok(409));
}

fn acl_hanya_dari_mac_dan_tidak_mundur(kind: Kind) {
    let s = start(kind);
    let g = group(&s);
    assert_eq!(s.put_acl(&g.list, &g.iphone, None), 401);
    let old = DeviceList::new(g.mac.entry());
    assert_eq!(s.put_acl(&old, &g.mac, None), 409);
    assert!(s.login(&g.iphone).is_ok());
}

fn antrean_simpan_serahkan_ack_hapus(kind: Kind) {
    let s = start(kind);
    let g = group(&s);
    let raws: Vec<_> = (1..=3).map(|n| g.text(&g.matepad, n, &format!("item {n}"))).collect();
    for raw in &raws {
        assert_eq!(s.call("POST", "/v1/items", Some(&g.matepad_token), raw).status, 202);
    }
    // Tanpa ack, amplop yang sama diberikan lagi.
    let (id, first) = s.oldest(&g.mac_token).unwrap();
    assert_eq!(s.oldest(&g.mac_token).unwrap(), (id.clone(), first.clone()));
    assert_eq!(first, raws[0]);
    assert_eq!(s.ack(&g.mac_token, &id), 204);
    assert_eq!(s.ack(&g.mac_token, &id), 204, "ack dua kali tidak apa-apa");
    let (id, second) = s.oldest(&g.mac_token).unwrap();
    assert_eq!(second, raws[1]);
    s.ack(&g.mac_token, &id);
    let (id, third) = s.oldest(&g.mac_token).unwrap();
    assert_eq!(third, raws[2]);
    s.ack(&g.mac_token, &id);
    assert!(s.oldest(&g.mac_token).is_none());
    // Antrean iPhone tidak terpengaruh, dan pengirimnya sendiri tidak menerima apa-apa.
    assert_eq!(s.oldest(&g.iphone_token).unwrap().1, raws[0]);
    assert!(s.oldest(&g.matepad_token).is_none());
}

fn antrean_orang_lain_tidak_terjangkau(kind: Kind) {
    let s = start(kind);
    let g = group(&s);
    s.call("POST", "/v1/items", Some(&g.mac_token), &g.text(&g.mac, 1, "x"));
    let (id, _) = s.oldest(&g.iphone_token).unwrap();
    s.ack(&g.matepad_token, &id);
    assert!(s.oldest(&g.iphone_token).is_some(), "MatePad tidak bisa menghapus milik iPhone");
    assert_eq!(s.call("POST", "/v1/ack?id=abc", Some(&g.iphone_token), &[]).status, 400);
}

fn permintaan_yang_menunggu_dibangunkan_item_baru(kind: Kind) {
    let s = start_with(kind, |c| c.limits.long_poll = Duration::from_secs(10));
    let g = group(&s);
    let raw = g.text(&g.matepad, 1, "cepat");
    std::thread::scope(|t| {
        let waiting = t.spawn(|| {
            let started = Instant::now();
            (s.get("/v1/inbox", &g.mac_token), started.elapsed())
        });
        std::thread::sleep(Duration::from_millis(300));
        s.call("POST", "/v1/items", Some(&g.matepad_token), &raw);
        let (reply, took) = waiting.join().unwrap();
        assert_eq!((reply.status, reply.body), (200, raw.clone()));
        assert!(took < Duration::from_secs(3), "{took:?}");
    });
}

fn antrean_kosong_menjawab_setelah_batas_tunggu(kind: Kind) {
    let s = start(kind);
    let g = group(&s);
    let started = Instant::now();
    let reply = s.get("/v1/inbox", &g.mac_token);
    assert_eq!((reply.status, reply.list_version()), (204, Some(0)));
    assert!(started.elapsed() >= Duration::from_millis(400));
}

fn daftar_hanya_dari_mac_dan_hanya_naik(kind: Kind) {
    let s = start(kind);
    let g = group(&s);
    assert_eq!(s.get("/v1/list?after=0", &g.iphone_token).status, 204);
    assert_eq!(s.put_list(&g.iphone_token, &g.list, &g.iphone).status, 403);
    assert_eq!(s.put_list(&g.mac_token, &g.list, &g.mac).status, 204);

    let raw = s.get("/v1/list?after=2", &g.iphone_token);
    assert_eq!((raw.status, raw.list_version()), (200, Some(3)));
    assert!(clip_core::envelope::Envelope::parse(&raw.body).is_ok());
    assert_eq!(s.get("/v1/list?after=3", &g.iphone_token).status, 204);

    // Versi yang sama atau lebih rendah ditolak, dan jawabannya menyebut versi yang tersimpan.
    let again = s.put_list(&g.mac_token, &g.list, &g.mac);
    assert_eq!((again.status, again.list_version()), (409, Some(3)));
    assert_eq!(s.put_list(&g.mac_token, &DeviceList::new(g.mac.entry()), &g.mac).status, 409);
    // Setiap jawaban inbox menyebut versi terbaru, dan daftar tidak punya TTL.
    assert_eq!(s.get("/v1/inbox?wait=0", &g.iphone_token).list_version(), Some(3));
    s.advance(48 * 3600);
    let token = s.login(&g.iphone).unwrap();
    assert_eq!(s.get("/v1/list?after=0", &token).status, 200);
}

fn daftar_baru_membangunkan_yang_menunggu(kind: Kind) {
    let s = start_with(kind, |c| c.limits.long_poll = Duration::from_secs(10));
    let g = group(&s);
    std::thread::scope(|t| {
        let waiting = t.spawn(|| {
            let started = Instant::now();
            (s.get("/v1/inbox?seen=0", &g.iphone_token), started.elapsed())
        });
        std::thread::sleep(Duration::from_millis(300));
        s.put_list(&g.mac_token, &g.list, &g.mac);
        let (reply, took) = waiting.join().unwrap();
        assert_eq!((reply.status, reply.list_version()), (204, Some(3)));
        assert!(took < Duration::from_secs(3), "{took:?}");
    });
    // Yang baru datang dengan pengetahuan lama langsung dijawab.
    let started = Instant::now();
    assert_eq!(s.get("/v1/inbox?seen=2", &g.iphone_token).list_version(), Some(3));
    assert!(started.elapsed() < Duration::from_secs(3));
}

fn amplop_yang_tidak_pantas_ditolak(kind: Kind) {
    let s = start(kind);
    let g = group(&s);
    let post = |token: &str, raw: &[u8]| s.call("POST", "/v1/items", Some(token), raw).status;
    assert_eq!(post(&g.mac_token, b"sampah"), 400);
    // Pengirim di amplop harus sama dengan yang login.
    assert_eq!(post(&g.iphone_token, &g.text(&g.mac, 1, "x")), 403);
    // Daftar perangkat punya jalurnya sendiri.
    assert_eq!(post(&g.mac_token, &seal_list(&g.mac.keys, &g.list, Time(START)).unwrap()), 400);
    assert_eq!(s.call("PUT", "/v1/list", Some(&g.mac_token), &g.text(&g.mac, 1, "x")).status, 400);
    let big = vec![0; MAX_ENVELOPE + 1];
    assert_eq!(post(&g.mac_token, &big), 413);
    assert!(s.oldest(&g.iphone_token).is_none());
}

/// MatePad mati berhari-hari sampai antreannya penuh. Mac dan iPhone harus tetap lancar.
fn antrean_penuh_tidak_menghalangi_perangkat_lain(kind: Kind) {
    let s = start_with(kind, |c| c.limits.queue = 5);
    let g = group(&s);
    for n in 1..=8 {
        let reply = s.call("POST", "/v1/items", Some(&g.mac_token), &g.text(&g.mac, n, "x"));
        assert_eq!(reply.status, 202);
        assert_eq!(reply.header("x-clip-full"), Some(if n > 5 { "1" } else { "0" }));
        let (id, _) = s.oldest(&g.iphone_token).unwrap();
        s.ack(&g.iphone_token, &id);
    }
    // Antrean MatePad berisi lima item pertama, tidak ada yang tergusur.
    let mut got = 0;
    while let Some((id, raw)) = s.oldest(&g.matepad_token) {
        got += 1;
        assert_eq!(clip_core::envelope::Envelope::parse(&raw).unwrap().header().seq.0, got);
        s.ack(&g.matepad_token, &id);
    }
    assert_eq!(got, 5);
    // Kalau semua antrean penuh, pengirim diberi tahu supaya mencoba lagi nanti.
    for n in 9..=13 {
        s.call("POST", "/v1/items", Some(&g.mac_token), &g.text(&g.mac, n, "x"));
    }
    assert_eq!(s.call("POST", "/v1/items", Some(&g.mac_token), &g.text(&g.mac, 14, "x")).status, 507);
}

fn item_hidup_24_jam(kind: Kind) {
    let s = start(kind);
    let g = group(&s);
    s.call("POST", "/v1/items", Some(&g.mac_token), &g.text(&g.mac, 1, "x"));
    s.advance(24 * 3600 - 1);
    assert!(s.oldest(&s.login(&g.iphone).unwrap()).is_some());
    s.advance(1);
    assert!(s.oldest(&s.login(&g.iphone).unwrap()).is_none());
}

fn blob_bolak_balik(kind: Kind) {
    let s = start(kind);
    let g = group(&s);
    // Di atas 2 MB, yaitu batas bawaan axum untuk isi yang dibaca sekaligus.
    let data: Vec<u8> = (0..5_000_000u32).map(|i| (i % 251) as u8).collect();
    let id = BlobId([1; 16]);
    assert_eq!(s.put_blob(&g.mac_token, id, &data), 201);
    let reply = s.get(&format!("/v1/blob/{id}"), &g.iphone_token);
    assert_eq!((reply.status, reply.header("content-length")), (200, Some("5000000")));
    assert!(reply.body == data);
    assert_eq!(s.get(&format!("/v1/blob/{}", BlobId([2; 16])), &g.iphone_token).status, 404);
    assert_eq!(s.get("/v1/blob/..%2F..%2Frelay.db", &g.iphone_token).status, 400);
    assert_eq!(s.call("GET", &format!("/v1/blob/{id}"), None, &[]).status, 401);
}

fn id_blob_yang_sudah_ada_tidak_bisa_ditimpa(kind: Kind) {
    let s = start(kind);
    let g = group(&s);
    let id = BlobId([1; 16]);
    assert_eq!(s.put_blob(&g.mac_token, id, b"asli"), 201);
    assert_eq!(s.put_blob(&g.mac_token, id, b"lain"), 409);
    assert_eq!(s.put_blob(&g.iphone_token, id, b"lain"), 409);
    assert_eq!(s.get(&format!("/v1/blob/{id}"), &g.iphone_token).body, b"asli");
}

/// Mulai unggahan lewat soket mentah, supaya bisa diputus di tengah jalan.
fn begin_upload(s: &Server, token: &str, id: BlobId, claimed: usize, sent: usize) -> TcpStream {
    let mut sock = TcpStream::connect(s.host()).unwrap();
    write!(
        sock,
        "PUT /v1/blob/{id} HTTP/1.1\r\nhost: x\r\nauthorization: Bearer {token}\r\ncontent-length: {claimed}\r\n\r\n"
    )
    .unwrap();
    sock.write_all(&vec![7; sent]).unwrap();
    sock
}

fn eventually(what: &str, mut check: impl FnMut() -> bool) {
    let started = Instant::now();
    while !check() {
        assert!(started.elapsed() < Duration::from_secs(5), "tidak terjadi: {what}");
        std::thread::sleep(Duration::from_millis(20));
    }
}

fn unggahan_putus_tidak_menyisakan_apa_pun(kind: Kind) {
    let s = start(kind);
    let g = group(&s);
    let id = BlobId([1; 16]);
    let sock = begin_upload(&s, &g.mac_token, id, 1_000_000, 300_000);
    eventually("berkas sementara muncul", || s.files().len() == 1);
    drop(sock);
    eventually("berkas sementara hilang", || s.files().is_empty());
    assert_eq!(s.get(&format!("/v1/blob/{id}"), &g.iphone_token).status, 404);
    // ID dan kuotanya bebas lagi.
    assert_eq!(s.put_blob(&g.mac_token, id, b"ulang"), 201);
}

fn unggahan_macet_dilepas(kind: Kind) {
    let s = start_with(kind, |c| c.limits.upload_idle = Duration::from_millis(200));
    let g = group(&s);
    let mut sock = begin_upload(&s, &g.mac_token, BlobId([1; 16]), 1_000_000, 1000);
    let mut reply = String::new();
    sock.read_to_string(&mut reply).unwrap();
    assert!(reply.starts_with("HTTP/1.1 408"), "{reply}");
    assert!(s.files().is_empty());
}

fn unggahan_tanpa_ukuran_atau_terlalu_besar_ditolak(kind: Kind) {
    let s = start_with(kind, |c| c.limits.blob_max = 1000);
    let g = group(&s);
    assert_eq!(s.put_blob(&g.mac_token, BlobId([1; 16]), &[0; 1000]), 201);
    let mut sock = begin_upload(&s, &g.mac_token, BlobId([2; 16]), 1001, 0);
    let mut reply = [0; 12];
    sock.read_exact(&mut reply).unwrap();
    assert_eq!(&reply, b"HTTP/1.1 413");
    let mut sock = TcpStream::connect(s.host()).unwrap();
    let id = BlobId([3; 16]);
    write!(
        sock,
        "PUT /v1/blob/{id} HTTP/1.1\r\nhost: x\r\nauthorization: Bearer {}\r\ntransfer-encoding: chunked\r\n\r\n",
        g.mac_token
    )
    .unwrap();
    sock.read_exact(&mut reply).unwrap();
    assert_eq!(&reply, b"HTTP/1.1 411");
}

/// Dua unggahan serentak yang masing-masing muat, tetapi bersama-sama tidak.
fn kuota_dipesan_sebelum_byte_pertama(kind: Kind) {
    let s = start_with(kind, |c| c.limits.blob_quota = 1000);
    let g = group(&s);
    let first = begin_upload(&s, &g.mac_token, BlobId([1; 16]), 600, 10);
    eventually("unggahan pertama tercatat", || s.files().len() == 1);
    assert_eq!(s.put_blob(&g.iphone_token, BlobId([2; 16]), &[0; 600]), 507);
    // ID yang sedang diunggah juga tidak bisa direbut.
    assert_eq!(s.put_blob(&g.iphone_token, BlobId([1; 16]), &[0; 10]), 409);
    assert_eq!(s.put_blob(&g.iphone_token, BlobId([2; 16]), &[0; 400]), 201);
    drop(first);
    eventually("pesanan dilepas", || s.put_blob(&g.iphone_token, BlobId([3; 16]), &[0; 600]) == 201);
}

fn kuota_penuh_menolak_yang_baru_dan_menjaga_yang_lama(kind: Kind) {
    let s = start_with(kind, |c| c.limits.blob_quota = 1000);
    let g = group(&s);
    assert_eq!(s.put_blob(&g.mac_token, BlobId([1; 16]), &[1; 700]), 201);
    assert_eq!(s.put_blob(&g.mac_token, BlobId([2; 16]), &[2; 301]), 507);
    assert_eq!(s.get(&format!("/v1/blob/{}", BlobId([1; 16])), &g.iphone_token).body, [1; 700]);
    assert_eq!(s.put_blob(&g.mac_token, BlobId([2; 16]), &[2; 300]), 201);
    assert_eq!(s.files().len(), 2);
}

fn blob_tak_diklaim_hilang_setelah_15_menit(kind: Kind) {
    let s = start(kind);
    let g = group(&s);
    let id = BlobId([1; 16]);
    s.put_blob(&g.mac_token, id, b"x");
    s.advance(15 * 60 - 1);
    assert_eq!(s.get(&format!("/v1/blob/{id}"), &s.login(&g.iphone).unwrap()).status, 200);
    s.advance(1);
    let token = s.login(&g.iphone).unwrap();
    assert_eq!(s.get(&format!("/v1/blob/{id}"), &token).status, 404);
    s.relay.as_ref().unwrap().sweep();
    assert!(s.files().is_empty(), "berkasnya ikut terhapus");
}

/// Kirim item file yang mengklaim `blob`. Relay tidak bisa membaca manifestnya, jadi isinya bebas.
fn claim(s: &Server, g: &Group, seq: u64, blob: &str) -> u16 {
    use clip_core::envelope::{Header, Kind as ItemKind, seal};
    use clip_core::ids::{ListVersion, Seq};
    let header = Header {
        kind: ItemKind::File,
        sender: g.mac.id,
        seq: Seq(seq),
        list_version: ListVersion(3),
        time: Time(START),
    };
    let raw = seal(&g.mac.keys, header, &g.list.recipients(g.mac.id), b"manifest").unwrap();
    let token = s.login(&g.mac).unwrap();
    s.call("POST", &format!("/v1/items{blob}"), Some(&token), &raw).status
}

fn blob_yang_diklaim_hidup_25_jam(kind: Kind) {
    let s = start(kind);
    let g = group(&s);
    let id = BlobId([1; 16]);
    s.put_blob(&g.mac_token, id, b"x");
    s.advance(10 * 60);
    assert_eq!(claim(&s, &g, 1, &format!("?blob={id}")), 202);
    // Satu menit sebelum itemnya kedaluwarsa, manifest masih bisa diambil; file-nya masih ada satu jam lagi.
    s.advance(24 * 3600 - 60);
    let token = s.login(&g.iphone).unwrap();
    assert!(s.oldest(&token).is_some());
    s.advance(3600 + 59);
    let token = s.login(&g.iphone).unwrap();
    assert_eq!(s.get(&format!("/v1/blob/{id}"), &token).status, 200);
    s.advance(1);
    assert_eq!(s.get(&format!("/v1/blob/{id}"), &token).status, 404);
}

fn item_dengan_blob_yang_hilang_ditolak(kind: Kind) {
    let s = start(kind);
    let g = group(&s);
    let id = BlobId([1; 16]);
    assert_eq!(claim(&s, &g, 1, &format!("?blob={id}")), 410, "belum pernah diunggah");
    assert_eq!(claim(&s, &g, 1, ""), 400, "item file harus menyebut blob-nya");
    s.put_blob(&g.mac_token, id, b"x");
    s.advance(15 * 60);
    assert_eq!(claim(&s, &g, 1, &format!("?blob={id}")), 410, "sudah kedaluwarsa");
    assert!(s.oldest(&s.login(&g.iphone).unwrap()).is_none());
}

fn blob_grup_lain_tidak_terjangkau(kind: Kind) {
    let s = start(kind);
    let g = group(&s);
    let other = Dev::new(8, "mac lain");
    assert_eq!(s.put_acl(&DeviceList::new(other.entry()), &other, Some(TOKEN)), 204);
    let token = s.login(&other).unwrap();
    let id = BlobId([1; 16]);
    s.put_blob(&g.mac_token, id, b"x");
    assert_eq!(s.get(&format!("/v1/blob/{id}"), &token).status, 404);
    // Amplop dari grup lain yang menyebut iPhone sebagai penerima tidak masuk antreannya.
    let mixed = DeviceList::new(other.entry()).with(g.iphone.entry()).unwrap();
    let raw =
        clip_core::item::seal_text(&other.keys, other.id, &mixed, clip_core::ids::Seq(1), Time(START), "x").unwrap();
    s.call("POST", "/v1/items", Some(&token), &raw);
    assert!(s.oldest(&g.iphone_token).is_none());
}

fn ruang_pairing_empat_pesan_dua_menit(kind: Kind) {
    let s = start(kind);
    let g = group(&s);
    let room = "ab".repeat(16);
    let at = |n: u32| format!("/v1/pair/{room}?n={n}");
    assert_eq!(s.call("POST", &at(0), None, b"halo").status, 404, "ruangnya belum dibuka");
    assert_eq!(s.call("PUT", &format!("/v1/pair/{room}"), Some(&g.mac_token), &[]).status, 201);
    for n in 0..4 {
        assert_eq!(s.call("GET", &format!("{}&wait=0", at(n)), None, &[]).status, 204);
        assert_eq!(s.call("POST", &at(n), None, &[n as u8; 48]).status, 201);
        assert_eq!(s.call("POST", &at(n), None, b"timpa").status, 409);
        assert_eq!(s.call("GET", &at(n), None, &[]).body, [n as u8; 48]);
    }
    assert_eq!(s.call("POST", &at(4), None, b"kelima").status, 400);
    s.advance(121);
    assert_eq!(s.call("GET", &at(0), None, &[]).status, 404);
}

fn ruang_pairing_hanya_dibuka_mac(kind: Kind) {
    let s = start(kind);
    let g = group(&s);
    let room = format!("/v1/pair/{}", "ab".repeat(16));
    assert_eq!(s.call("PUT", &room, None, &[]).status, 401);
    assert_eq!(s.call("PUT", &room, Some(&g.iphone_token), &[]).status, 403);
    assert_eq!(s.call("PUT", &room, Some(&g.mac_token), &[]).status, 201);
    assert_eq!(s.call("PUT", &room, Some(&g.mac_token), &[]).status, 409);
    // Satu grup hanya punya satu ruang: QR baru menutup yang lama.
    let next = format!("/v1/pair/{}", "cd".repeat(16));
    assert_eq!(s.call("PUT", &next, Some(&g.mac_token), &[]).status, 201);
    assert_eq!(s.call("POST", &format!("{room}?n=0"), None, b"x").status, 404);
    let huge = vec![0; 70_000];
    assert_eq!(s.call("POST", &format!("{next}?n=0"), None, &huge).status, 413);
}

/// Unggahan yang menggantung tidak boleh memegang kunci yang dibutuhkan permintaan lain.
fn klien_lambat_tidak_membekukan_yang_lain(kind: Kind) {
    let s = start(kind);
    let g = group(&s);
    let _stuck: Vec<_> = (1..=8).map(|n| begin_upload(&s, &g.mac_token, BlobId([n; 16]), 1000, 1)).collect();
    eventually("semua unggahan menggantung", || s.files().len() == 8);
    let started = Instant::now();
    for n in 1..=20 {
        assert_eq!(s.call("POST", "/v1/items", Some(&g.mac_token), &g.text(&g.mac, n, "x")).status, 202);
        assert!(s.oldest(&g.iphone_token).is_some());
    }
    assert!(started.elapsed() < Duration::from_secs(5), "{:?}", started.elapsed());
}

fn hanya_alamat_pwa_yang_boleh_dari_browser(kind: Kind) {
    let s = start_with(kind, |c| c.allowed_origin = Some("https://pwa.example".into()));
    let preflight = |origin: &str| {
        let req = ureq::http::Request::builder()
            .method("OPTIONS")
            .uri(s.url("/v1/items"))
            .header("origin", origin)
            .header("access-control-request-method", "POST")
            .header("access-control-request-headers", "authorization");
        s.finish(req, &[])
    };
    let ok = preflight("https://pwa.example");
    assert_eq!(ok.header("access-control-allow-origin"), Some("https://pwa.example"));
    assert!(ok.header("access-control-allow-headers").unwrap().contains("authorization"));
    let bad = preflight("https://jahat.example");
    assert_ne!(bad.header("access-control-allow-origin"), Some("https://jahat.example"));
    assert_ne!(bad.header("access-control-allow-origin"), Some("*"));
    let req =
        ureq::http::Request::builder().method("GET").uri(s.url("/v1/login")).header("origin", "https://pwa.example");
    let reply = s.finish(req, &[]);
    let exposed = reply.header("access-control-expose-headers").unwrap().to_owned();
    assert!(exposed.contains("x-clip-id") && exposed.contains("x-clip-list-version"), "{exposed}");
}

/// Tahap 7: relay dinyalakan ulang, antrean dan daftar perangkatnya masih ada.
#[test]
fn sqlite_bertahan_setelah_dinyalakan_ulang() {
    let mut s = start(Kind::Sqlite);
    let g = group(&s);
    let id = BlobId([1; 16]);
    let raw = g.text(&g.mac, 1, "bertahan");
    s.call("POST", "/v1/items", Some(&g.mac_token), &raw);
    s.put_list(&g.mac_token, &g.list, &g.mac);
    s.put_blob(&g.mac_token, id, b"blob");
    // Sisa unggahan dari relay yang mati mendadak, dan blob yang tidak sempat dicatat.
    std::fs::write(s.dir.path().join("sementara/unggah-sisa"), b"x").unwrap();
    std::fs::write(s.dir.path().join("blob").join("ff".repeat(16)), b"x").unwrap();
    s.restart();
    let token = s.login(&g.iphone).unwrap();
    assert_eq!(s.oldest(&token).unwrap().1, raw);
    assert_eq!(s.get("/v1/list?after=0", &token).list_version(), Some(3));
    assert_eq!(s.get(&format!("/v1/blob/{id}"), &token).body, b"blob");
    assert_eq!(s.files().len(), 1, "sisa yang tidak tercatat dibersihkan");
    assert_eq!(s.get("/v1/inbox?wait=0", &g.iphone_token).status, 401, "token lama hangus");
}

#[test]
fn nomor_yang_aneh_tidak_membuat_panic() {
    let s = start(Kind::Sqlite);
    let g = group(&s);
    for path in [
        "/v1/list?after=18446744073709551615",
        "/v1/list?after=-1",
        "/v1/list",
        "/v1/inbox?wait=999999&seen=x",
        "/v1/blob/x",
        "/v1/tidak-ada",
    ] {
        let status = s.get(path, &g.mac_token).status;
        assert!((200..500).contains(&status), "{path}: {status}");
    }
    let huge = format!("/v1/ack?id={}", u64::MAX);
    assert!(s.call("POST", &huge, Some(&g.mac_token), &[]).status < 500);
    let _ = DeviceId([0; 16]);
}
