//! Tahap 6, gerbang utama: satu test untuk setiap baris tabel "Uji serangan" di laporan.
//!
//! Nomor di nama test adalah nomor barisnya. Selain hasilnya, tiap test memeriksa **alasannya**:
//! amplop yang ditolak karena alasan yang salah biasanya menyembunyikan bug lain.

mod common;

use std::io::Write;
use std::net::TcpStream;
use std::sync::atomic::Ordering::SeqCst;
use std::sync::{Arc, mpsc};
use std::time::{Duration, Instant};

use clip_cli::{CliError, Client, Event, FileProblem, Relay};
use clip_core::Error;
use clip_core::codec::{Decode, Encode};
use clip_core::envelope::{Envelope, Header, Kind, seal};
use clip_core::file::{CHUNK, Manifest, encrypt_file};
use clip_core::ids::{BlobId, ListVersion, RoomId, Seq};
use clip_core::item::{Content, open, seal_file, seal_text};
use clip_core::keys::{Domain, Identity, verify};
use clip_core::names::DeviceName;
use clip_core::pairing::{PATTERN, QrPayload};
use clip_evil::{BlobTrick, Trick};
use common::*;

/// Item dari perangkat terinfeksi, dengan header sesuka hatinya.
fn craft(from: &Infected, as_sender: clip_core::ids::DeviceId, seq: u64, version: u64, text: &str) -> Vec<u8> {
    let header =
        Header { kind: Kind::Text, sender: as_sender, seq: Seq(seq), list_version: ListVersion(version), time: now() };
    seal(&from.keys, header, &from.list.recipients(from.id), text.as_bytes()).unwrap()
}

fn resign(mut raw: Vec<u8>, by: &Identity) -> Vec<u8> {
    let at = raw.len() - 64;
    let sig = by.sign(Domain::ITEM, &raw[..at]);
    raw[at..].copy_from_slice(&sig);
    raw
}

// ---------------------------------------------------------------------------
// Amplop
// ---------------------------------------------------------------------------

#[test]
fn ulah_01_mengintip_isi_amplop() {
    let (w, mut mac, mut iphone) = World::duo();
    let secret = "sandi wifi: kucing-oranye-77";
    iphone.send_text(secret).unwrap();
    let path = w.file("rencana-rahasia.txt", b"isi file yang tidak boleh terbaca");
    iphone.send_file(&path).unwrap();
    // Sampai dengan utuh, jadi yang diperiksa di bawah memang lalu lintas yang berhasil.
    let got = drain(&mut mac);
    assert_eq!(texts(&got), [secret]);
    assert_eq!(w.files_of("macbook"), ["rencana-rahasia.txt"]);

    let seen = w.evil.traffic();
    assert!(contains(&seen, b"/v1/items") && contains(&seen, b"CLP1"), "relay memang merekam");
    for hidden in [secret, "kucing-oranye", "rencana-rahasia", "isi file yang tidak", "iphone", "macbook"] {
        assert!(!contains(&seen, hidden.as_bytes()), "{hidden:?} terlihat oleh relay");
    }
    // Kode OTP dan kalimat pendek tidak bisa dibedakan dari ukurannya.
    iphone.send_text("123456").unwrap();
    iphone.send_text(&"x".repeat(200)).unwrap();
    let sizes: Vec<usize> = w.evil.items().iter().rev().take(2).map(Vec::len).collect();
    assert_eq!(sizes[0], sizes[1]);
}

#[test]
fn ulah_02_mengubah_satu_bit_di_posisi_mana_pun() {
    let (w, mut mac, mut iphone) = World::duo();
    iphone.send_text("kode 123456").unwrap();
    let raw = w.evil.items().pop().unwrap();
    // Satu bit di setiap byte. Semua bit satu per satu sudah diuji di `clip-core/tests/item.rs`.
    for at in 0..raw.len() {
        let mut bad = raw.clone();
        bad[at] ^= 1 << (at % 8);
        w.evil.inject(w.id("macbook"), bad);
    }
    let got = drain(&mut mac);
    assert_eq!(rejected(&got), raw.len());
    // Yang asli ada di ujung belakang antrean, dan masih diterima: 500 lebih amplop palsu tadi tidak
    // meninggalkan bekas apa pun.
    assert_eq!(texts(&got), ["kode 123456"]);
    let too_late = [Error::BadWrap, Error::BadBody, Error::BadPadding].map(|e| e.to_string());
    let reasons = w.reasons("macbook");
    assert!(reasons.iter().all(|r| !too_late.contains(r)), "semuanya ditolak sebelum dekripsi");
    assert!(reasons.iter().filter(|r| **r == Error::BadSignature.to_string()).count() > raw.len() / 2);
}

#[test]
fn ulah_03_memotong_atau_menambah_byte() {
    let (w, mut mac, mut iphone) = World::duo();
    for trick in [Trick::Cut(1), Trick::Cut(64), Trick::Cut(300), Trick::Cut(10_000), Trick::Pad(1), Trick::Pad(300)] {
        w.evil.on(trick);
        iphone.send_text("halo").unwrap();
        let got = drain(&mut mac);
        assert_eq!((rejected(&got), texts(&got).len()), (1, 0));
        w.evil.off();
    }
    iphone.send_text("utuh").unwrap();
    assert_eq!(texts(&drain(&mut mac)), ["utuh"]);
}

#[test]
fn ulah_04_mengirim_ulang_amplop_lama() {
    let (w, mut mac, mut iphone) = World::duo();
    w.evil.on(Trick::Repeat(3));
    iphone.send_text("sekali saja").unwrap();
    assert_eq!(texts(&drain(&mut mac)), ["sekali saja"]);
    // Juga jauh sesudahnya, dan setelah programnya dinyalakan ulang.
    w.evil.off();
    let old = w.evil.items().pop().unwrap();
    w.evil.inject(w.id("macbook"), old);
    let mut mac = w.dress(Client::open(w.profile("macbook")).unwrap(), "macbook");
    assert!(texts(&drain(&mut mac)).is_empty());
    assert_eq!(w.reasons("macbook").len(), 3);
    w.assert_only_reason_is_replay("macbook");
}

#[test]
fn ulah_05_menukar_urutan_dua_amplop() {
    let (w, mut mac, mut iphone) = World::duo();
    iphone.send_text("titik awal").unwrap();
    drain(&mut mac);
    w.evil.on(Trick::SwapPairs);
    iphone.send_text("lebih dulu").unwrap();
    iphone.send_text("belakangan").unwrap();
    let got = drain(&mut mac);
    assert_eq!(texts(&got), ["belakangan"]);
    assert_eq!(missing(&got), [1], "pengguna tahu ada yang tidak sampai");
    w.assert_only_reason_is_replay("macbook");
}

#[test]
fn ulah_06_membuang_amplop() {
    let (w, mut mac, mut iphone) = World::duo();
    w.evil.on(Trick::Drop { skip: 1, count: 2 });
    for n in 1..=5 {
        iphone.send_text(&format!("item {n}")).unwrap();
    }
    let got = drain(&mut mac);
    assert_eq!(texts(&got), ["item 1", "item 4", "item 5"]);
    assert_eq!(missing(&got), [2]);
}

#[test]
fn ulah_07_mengirim_amplop_dari_perangkat_asing() {
    let (w, mut mac, _) = World::duo();
    // Relay tahu nomor Mac, tetapi tidak tahu kunci X25519-nya. Ia memakai miliknya sendiri.
    let stranger = Identity::generate().unwrap();
    let id = clip_core::ids::DeviceId::random().unwrap();
    let header = Header { kind: Kind::Text, sender: id, seq: Seq(1), list_version: ListVersion(2), time: now() };
    let raw = seal(&stranger, header, &[(w.id("macbook"), stranger.public().kem_pk)], b"halo").unwrap();
    w.evil.inject(w.id("macbook"), raw);
    assert_eq!(rejected(&drain(&mut mac)), 1);
    w.assert_only_reason("macbook", Error::UnknownSender);
}

#[test]
fn ulah_08_perangkat_sah_menyamar_sebagai_perangkat_lain() {
    let (w, mut mac, mut iphone, _) = World::trio();
    let matepad = w.infected("matepad");
    let raw = craft(&matepad, w.id("iphone"), 50, 3, "ini iPhone, sungguh");
    w.evil.inject(w.id("macbook"), raw);
    iphone.send_text("ini iPhone asli").unwrap();
    let got = drain(&mut mac);
    assert_eq!(texts(&got), ["ini iPhone asli"]);
    w.assert_only_reason("macbook", Error::BadSignature);
}

#[test]
fn ulah_09_perangkat_sah_mengaku_menulis_item_milik_perangkat_lain() {
    let (w, mut mac, mut iphone, _) = World::trio();
    iphone.send_text("ditulis iPhone").unwrap();
    let matepad = w.infected("matepad");
    // MatePad mengganti nama pengirimnya, lalu menandatangani ulang dengan kuncinya sendiri.
    let mut raw = w.evil.items().pop().unwrap();
    raw[5..21].copy_from_slice(&matepad.id.0);
    w.evil.inject(w.id("macbook"), resign(raw, &matepad.keys));
    let got = drain(&mut mac);
    assert_eq!(texts(&got), ["ditulis iPhone"], "hanya yang asli");
    w.assert_only_reason("macbook", Error::BadWrap);
}

#[test]
fn ulah_10_amplop_palsu_bernomor_raksasa() {
    let (w, mut mac, mut iphone) = World::duo();
    iphone.send_text("satu").unwrap();
    let mut raw = w.evil.items().pop().unwrap();
    raw[21..29].copy_from_slice(&u64::MAX.to_be_bytes());
    w.evil.inject(w.id("macbook"), raw);
    iphone.send_text("dua").unwrap();
    let got = drain(&mut mac);
    assert_eq!(texts(&got), ["satu", "dua"], "pengirim asli tidak terblokir");
    w.assert_only_reason("macbook", Error::BadSignature);
}

#[test]
fn ulah_11_tantangan_login_berisi_item_palsu() {
    let (w, mut mac, iphone) = World::duo();
    drop(iphone);
    let id = w.id("iphone");
    let attacker = Identity::generate().unwrap();
    let header = Header { kind: Kind::Text, sender: id, seq: Seq(9), list_version: ListVersion(2), time: now() };
    let forged = seal(&attacker, header, &[(w.id("macbook"), attacker.public().kem_pk)], b"palsu").unwrap();
    let fresh = || w.dress(Client::open(w.profile("iphone")).unwrap(), "iphone");
    let before = w.evil.proofs().len();

    // a. Seluruh item palsu sebagai tantangan: panjangnya bukan 32 byte, jadi tidak ditandatangani.
    w.evil.on(Trick::Challenge(forged[..forged.len() - 64].to_vec()));
    assert!(matches!(try_drain(&mut fresh()), Err(CliError::Offline(_))));
    assert_eq!(w.evil.proofs().len(), before, "klien tidak mengirim tanda tangan apa pun");
    w.evil.off();

    // b. Potongan 32 byte. Klien menandatanganinya, dan relay mencoba memakainya sebagai tanda tangan item.
    w.evil.on(Trick::Challenge(forged[..32].to_vec()));
    assert!(matches!(try_drain(&mut fresh()), Err(CliError::LoginRejected)));
    w.evil.off();
    let proof = w.evil.proofs().pop().unwrap();
    assert_eq!(proof.challenge, forged[..32]);
    let host = w.evil.url().replace("http://", "");
    let signed = [&[host.len() as u8], host.as_bytes(), &proof.challenge].concat();
    let pk = w.infected("iphone").keys.public().sign_pk;
    assert_eq!(verify(Domain::AUTH, &pk, &signed, &proof.sig), Ok(()), "ini memang tanda tangan iPhone");
    assert_eq!(verify(Domain::ITEM, &pk, &signed, &proof.sig), Err(Error::BadSignature));
    let raw = [&forged[..forged.len() - 64], &proof.sig].concat();
    w.evil.inject(w.id("macbook"), raw);
    assert!(texts(&drain(&mut mac)).is_empty());
    w.assert_only_reason("macbook", Error::BadSignature);
}

// ---------------------------------------------------------------------------
// Pairing
// ---------------------------------------------------------------------------

/// Isi QR sebagai byte, seperti yang dilihat pemotretnya: ruang, rahasia, public key.
struct Photo {
    room: RoomId,
    secret: [u8; 32],
    pairing_pk: [u8; 32],
}

fn photo(qr: &str) -> Photo {
    let raw = data_encoding::BASE64URL_NOPAD.decode(qr.as_bytes()).unwrap();
    let tail: &[u8; 80] = raw.last_chunk().unwrap();
    Photo {
        room: RoomId(tail[..16].try_into().unwrap()),
        secret: tail[16..48].try_into().unwrap(),
        pairing_pk: tail[48..].try_into().unwrap(),
    }
}

/// Jalankan `mac.pair`, dan biarkan `attack` berjalan begitu QR tampil. `typed` adalah kode yang
/// diketik pengguna kalau Mac bertanya.
fn pair_under_attack<T: Send>(
    w: &World,
    mac: &mut Client,
    typed: &dyn Fn() -> String,
    attack: impl FnOnce(String) -> T + Send,
) -> (Result<DeviceName, CliError>, bool, T) {
    let (qr_out, qr_in) = mpsc::channel::<String>();
    let mut asked = false;
    std::thread::scope(|t| {
        let attacker = t.spawn(move || attack(qr_in.recv().unwrap()));
        let result = mac.pair(
            |qr| qr_out.send(qr.to_text().to_string()).unwrap(),
            |_| {
                asked = true;
                Ok(typed())
            },
        );
        // Mac sudah selesai, berhasil atau tidak. Lepaskan siapa pun yang masih menunggu di ruang itu.
        w.evil.on(Trick::CloseRooms);
        let value = attacker.join().unwrap();
        (result, asked, value)
    })
}

fn no_code() -> String {
    unreachable!("Mac tidak boleh sampai meminta kode")
}

#[test]
fn ulah_12_ikut_pairing_tanpa_melihat_qr() {
    let w = World::new();
    let mut mac = w.mac();
    let url = w.evil.url();
    let (result, asked, ()) = pair_under_attack(&w, &mut mac, &no_code, |qr| {
        // Relay hanya tahu nomor ruangnya. Public key pairing kita anggap bocor, karena memang bukan
        // rahasia. Yang tersisa untuk menahannya hanya rahasia 256 bit di QR.
        let Photo { room, pairing_pk, .. } = photo(&qr);
        let guess = [0x55; 32];
        let mut noise = initiator(&room, &guess, &pairing_pk);
        let mut hello = vec![0; 100];
        let n = noise.write_message(&[], &mut hello).unwrap();
        let relay = Relay::new(clip_core::ids::RelayUrl::parse(&url).unwrap());
        relay.put_message(room, 0, &hello[..n]).unwrap();
    });
    assert!(matches!(result, Err(CliError::Core(Error::Handshake))), "{result:?}");
    assert!(!asked);
    assert_eq!(w.version("macbook"), 1);
}

fn initiator(room: &RoomId, psk: &[u8; 32], mac_pk: &[u8]) -> snow::HandshakeState {
    snow::Builder::new(PATTERN.parse().unwrap())
        .prologue(&room.0)
        .and_then(|b| b.psk(0, psk))
        .and_then(|b| b.remote_public_key(mac_pk))
        .and_then(|b| b.build_initiator())
        .unwrap()
}

#[test]
fn ulah_13_memindahkan_pairing_ke_ruang_lain() {
    let w = World::new();
    let mut mac = w.mac();
    let (result, asked, joined) = pair_under_attack(&w, &mut mac, &no_code, |qr| {
        // Perangkat baru membaca QR yang nomor ruangnya diganti; rahasia dan public key-nya sama.
        // Relay menyambungkan ruang palsu itu ke ruang yang ditunggu Mac.
        let real = photo(&qr).room;
        let fake = RoomId([0x77; 16]);
        let mut raw = data_encoding::BASE64URL_NOPAD.decode(qr.as_bytes()).unwrap();
        let at = raw.len() - 80;
        raw[at..at + 16].copy_from_slice(&fake.0);
        w.evil.on(Trick::MoveRoom { from: fake, to: real });
        let moved = data_encoding::BASE64URL_NOPAD.encode(&raw);
        Client::join(w.profile("iphone"), &moved, "iphone", |_| panic!("kode tidak boleh tampil")).map(|_| ())
    });
    assert!(matches!(result, Err(CliError::Core(Error::Handshake))), "{result:?}");
    assert!(!asked && joined.is_err());
}

#[test]
fn ulah_14_menyamar_sebagai_mac_memakai_foto_qr() {
    let w = World::new();
    let mut mac = w.mac();
    let (result, asked, joined) = pair_under_attack(&w, &mut mac, &no_code, |qr| {
        let photo = photo(&qr);
        w.evil.on(Trick::FakeMac(Arc::new(move |hello| {
            // Pemotret punya rahasia dan ruangnya, tetapi harus memakai private key buatannya sendiri.
            let mut noise = snow::Builder::new(PATTERN.parse().unwrap())
                .prologue(&photo.room.0)
                .and_then(|b| b.psk(0, &photo.secret))
                .and_then(|b| b.local_private_key(&[7; 32]))
                .and_then(|b| b.build_responder())
                .unwrap();
            let mut buf = vec![0; 200];
            match noise.read_message(hello, &mut buf) {
                Ok(_) => {
                    let n = noise.write_message(&[], &mut buf).unwrap();
                    buf[..n].to_vec()
                }
                Err(_) => vec![0; 48],
            }
        })));
        let joined =
            Client::join(w.profile("iphone"), &qr, "iphone", |_| panic!("kode tidak boleh tampil")).map(|_| ());
        w.evil.on(Trick::CloseRooms);
        joined
    });
    assert!(matches!(joined, Err(CliError::Core(Error::Handshake))), "{joined:?}");
    assert!(result.is_err() && !asked);
    assert!(!w.profile("iphone").exists(), "tidak ada grup palsu yang tersimpan");
}

#[test]
fn ulah_15_masuk_duluan_memakai_foto_qr() {
    let w = World::new();
    let mut mac = w.mac();
    let (code_out, code_in) = mpsc::channel::<String>();
    // Pengguna mengetik kode dari layar perangkat aslinya, yang pasti berbeda dari kode si pencuri.
    let typed = || if code_in.recv().unwrap() == "482913" { "482914".into() } else { "482913".into() };
    let (result, asked, stolen) = pair_under_attack(&w, &mut mac, &typed, |qr| {
        Client::join(w.profile("pencuri"), &qr, "iphone", |c| code_out.send(c.to_string()).unwrap()).map(|_| ())
    });
    assert!(asked, "handshake-nya memang sah; yang menahan hanya kodenya");
    assert!(matches!(result, Err(CliError::Core(Error::WrongCode))), "{result:?}");
    assert!(stolen.is_err() && !w.profile("pencuri").exists());
    assert_eq!(w.version("macbook"), 1);
}

#[test]
fn ulah_16_memakai_qr_dua_kali_atau_terlambat_atau_dengan_kode_salah() {
    let w = World::new();
    let mut mac = w.mac();
    // a. Lewat dua menit. Relay jahat sengaja tidak menutup ruangnya, jadi Mac yang harus menolak.
    let (result, asked, joined) = pair_under_attack(&w, &mut mac, &no_code, |qr| {
        w.evil.skew.fetch_add(121, SeqCst);
        Client::join(w.profile("a"), &qr, "a", |_| panic!("kode tidak boleh tampil")).map(|_| ())
    });
    assert!(matches!(result, Err(CliError::Core(Error::PairingExpired))), "{result:?}");
    assert!(!asked && joined.is_err());
    w.evil.off();

    // b. Kode salah, lalu QR yang sama dicoba lagi di ruang yang dikosongkan relay.
    let (seen_out, seen_in) = mpsc::channel::<String>();
    let (code_out, code_in) = mpsc::channel::<String>();
    let typed = || if code_in.recv().unwrap() == "000000" { "000001".into() } else { "000000".into() };
    let (result, _, _) = pair_under_attack(&w, &mut mac, &typed, |qr| {
        seen_out.send(qr.clone()).unwrap();
        Client::join(w.profile("b"), &qr, "b", |c| code_out.send(c.to_string()).unwrap()).map(|_| ())
    });
    assert!(matches!(result, Err(CliError::Core(Error::WrongCode))), "{result:?}");
    w.evil.off();
    let used = seen_in.recv().unwrap();
    let again = std::thread::scope(|t| {
        let retry = t.spawn(|| {
            // Ruang baru di relay, tetapi rahasia dan private key pairing di Mac sudah tidak ada.
            let room = RoomId([0x31; 16]);
            w.infected("macbook").session.open_room(room).unwrap();
            w.evil.on(Trick::MoveRoom { from: photo(&used).room, to: room });
            Client::join(w.profile("b"), &used, "b", |_| panic!("kode tidak boleh tampil")).map(|_| ())
        });
        std::thread::sleep(Duration::from_millis(600));
        assert!(!retry.is_finished(), "pesannya terkirim, tetapi tidak ada Mac yang menjawab");
        w.evil.on(Trick::CloseRooms);
        retry.join().unwrap()
    });
    assert!(again.is_err());
    assert_eq!(w.version("macbook"), 1, "tidak ada yang masuk daftar");
}

#[test]
fn ulah_17_mendaftarkan_public_key_milik_perangkat_lain() {
    let (w, mut mac, _) = World::duo();
    let victim = w.infected("macbook").list.by_name("iphone").unwrap().keys();
    let url = w.evil.url();
    let (result, asked, ()) = pair_under_attack(&w, &mut mac, &no_code, |qr| {
        let photo = photo(&qr);
        let relay = Relay::new(clip_core::ids::RelayUrl::parse(&url).unwrap());
        let mut noise = initiator(&photo.room, &photo.secret, &photo.pairing_pk);
        let mut buf = vec![0; 500];
        let n = noise.write_message(&[], &mut buf).unwrap();
        relay.put_message(photo.room, 0, &buf[..n]).unwrap();
        let proof = loop {
            if let Some(m) = relay.get_message(photo.room, 1).unwrap() {
                break m;
            }
        };
        noise.read_message(&proof, &mut buf).unwrap();
        let hash = noise.get_handshake_hash().to_vec();
        // Kunci tanda tangan korban diketahui dari ACL, tetapi tanda tangannya dari kunci pencuri.
        let thief = Identity::generate().unwrap();
        let sig = thief.sign(Domain::PAIR, &[hash.as_slice(), &victim.kem_pk.0].concat());
        let body = [b"123456".as_slice(), &DeviceName::clean("iphone").to_bytes(), &victim.to_bytes(), &sig].concat();
        let mut transport = noise.into_transport_mode().unwrap();
        let n = transport.write_message(&body, &mut buf).unwrap();
        relay.put_message(photo.room, 2, &buf[..n]).unwrap();
    });
    assert!(matches!(result, Err(CliError::Core(Error::BadSignature))), "{result:?}");
    assert!(!asked);
    assert_eq!(w.version("macbook"), 2);
}

// ---------------------------------------------------------------------------
// Daftar perangkat dan pencabutan
// ---------------------------------------------------------------------------

#[test]
fn ulah_18_memutar_ulang_daftar_perangkat_lama() {
    let (w, _mac, mut iphone, _) = World::trio();
    // Versi 2 pernah sah untuk iPhone. Relay menyebutnya versi 99 supaya diambil.
    let old = w.evil.lists().into_iter().find(|raw| version_of(raw) == 2).unwrap();
    w.evil.on(Trick::ServeList { version: 99, raw: old });
    drain(&mut iphone);
    assert_eq!(w.version("iphone"), 3);
    w.assert_only_reason("iphone", Error::StaleList);
}

fn version_of(raw: &[u8]) -> u64 {
    Envelope::parse(raw).unwrap().header().list_version.0
}

#[test]
fn ulah_19_mengirim_daftar_dari_selain_mac() {
    let (w, _mac, mut iphone, _) = World::trio();
    let matepad = w.infected("matepad");
    // MatePad membuat daftar versi berikutnya, berisi perangkat milik pencuri.
    let thief = clip_core::list::Device {
        id: clip_core::ids::DeviceId([9; 16]),
        name: DeviceName::clean("pencuri"),
        sign_pk: Identity::generate().unwrap().public().sign_pk,
        kem_pk: Identity::generate().unwrap().public().kem_pk,
    };
    let list = matepad.list.with(thief).unwrap();
    let to = [(w.id("iphone"), w.infected("iphone").keys.public().kem_pk)];
    let forge = |sender| {
        let header = Header { kind: Kind::List, sender, seq: Seq(0), list_version: list.version(), time: now() };
        seal(&matepad.keys, header, &to, &list.to_bytes()).unwrap()
    };
    for (sender, why) in [(matepad.id, Error::NotFromMac), (w.id("macbook"), Error::BadSignature)] {
        w.evil.on(Trick::ServeList { version: 4, raw: forge(sender) });
        drain(&mut iphone);
        w.evil.off();
        assert_eq!(w.reasons("iphone").last(), Some(&why.to_string()));
        // Setelah satu daftar ditolak, klien menunggu 60 detik.
        w.evil.skew.fetch_add(60, SeqCst);
    }
    assert_eq!(w.version("iphone"), 3);
    assert!(w.infected("iphone").list.by_name("pencuri").is_none());
}

#[test]
fn ulah_20_perangkat_yang_dicabut_membaca_atau_mengirim() {
    let (w, mut mac, mut iphone, mut matepad) = World::trio();
    // Relay membiarkan MatePad tetap login, dan menyembunyikan pencabutannya.
    w.evil.on(Trick::IgnoreAcl);
    w.evil.on(Trick::HideList { from: w.id("matepad"), pretend: 3 });
    mac.revoke("matepad").unwrap();
    drain(&mut iphone);

    mac.send_text("rahasia baru").unwrap();
    iphone.send_text("rahasia dari iPhone").unwrap();
    for raw in w.evil.items().iter().rev().take(2) {
        // Relay menyerahkan salinannya ke MatePad, yang mencoba membukanya dengan semua kuncinya.
        let m = w.infected("matepad");
        assert_eq!(Envelope::parse(raw).unwrap().decrypt(&m.keys, m.id).unwrap_err(), Error::NotForMe);
        w.evil.inject(m.id, raw.clone());
    }
    assert!(texts(&drain(&mut matepad)).is_empty());

    // Sekarang sebaliknya: MatePad mengirim.
    matepad = w.dress(Client::open(w.profile("matepad")).unwrap(), "matepad");
    let blocked = matepad.send_text("masih di sini");
    assert!(matches!(blocked, Err(CliError::Core(Error::Blocked))), "ia tahu ada daftar baru: {blocked:?}");
    let mut m = w.infected("matepad");
    let raw = seal_text(&m.keys, m.id, &m.list, Seq(77), now(), "masih di sini").unwrap();
    m.session.send(&raw, None).unwrap();
    for (client, name) in [(&mut mac, "macbook"), (&mut iphone, "iphone")] {
        let got = drain(client);
        assert!(!texts(&got).contains(&"masih di sini".to_owned()));
        assert_eq!(rejected(&got), 1);
        w.assert_only_reason(name, Error::UnknownSender);
    }
}

#[test]
fn ulah_21_menyembunyikan_daftar_baru_sambil_meneruskan_item_yang_memakainya() {
    let (w, mut mac, mut iphone, mut matepad) = World::trio();
    matepad.send_text("memakai daftar versi 3").unwrap();
    w.evil.on(Trick::HideList { from: w.id("iphone"), pretend: 3 });
    let mut ipad = w.pair(&mut mac, "ipad");
    // Mac dan MatePad sudah tahu versi 4.
    mac.send_text("versi 4: satu").unwrap();
    mac.send_text("versi 4: dua").unwrap();
    ipad.send_text("dari perangkat asing?").unwrap();

    let got = drain(&mut iphone);
    assert_eq!(texts(&got), ["memakai daftar versi 3"], "item lain tetap sampai");
    assert_eq!(got.iter().filter(|e| matches!(e, Event::Held { .. })).count(), 2);
    // iPad belum dikenal, jadi itemnya ditolak, bukan ditahan.
    w.assert_only_reason("iphone", Error::UnknownSender);

    w.evil.off();
    let got = drain(&mut iphone);
    assert_eq!(texts(&got), ["versi 4: satu", "versi 4: dua"], "terbuka berurutan");
    assert!(missing(&got).is_empty(), "tanpa peringatan palsu: {got:?}");
}

#[test]
fn ulah_22_menahan_kabar_pencabutan_dari_satu_perangkat() {
    let (w, mut mac, mut iphone, _) = World::trio();
    w.evil.on(Trick::HideList { from: w.id("iphone"), pretend: 3 });
    mac.revoke("matepad").unwrap();
    // iPhone belum tahu apa-apa, jadi ia masih mengirim. Ini batas yang tertulis di README.
    iphone.send_text("belum tahu").unwrap();
    let got = drain(&mut mac);
    assert_eq!(texts(&got), ["belum tahu"]);
    assert!(got.iter().any(|e| matches!(e, Event::OlderList { .. })), "Mac melihat iPhone tertinggal");
    // Satu item sah dengan versi baru sudah cukup untuk menghentikannya.
    mac.send_text("memakai daftar baru").unwrap();
    assert!(matches!(&drain(&mut iphone)[..], [Event::Held { claimed: ListVersion(4), .. }]));
    let blocked = iphone.send_text("tidak boleh terkirim");
    assert!(matches!(blocked, Err(CliError::Core(Error::Blocked))), "{blocked:?}");
}

#[test]
fn ulah_23_perangkat_sah_mengaku_memakai_versi_daftar_yang_tidak_ada() {
    let (w, mut mac, mut iphone, _) = World::trio();
    let mut matepad = w.infected("matepad");
    let raw = craft(&matepad, matepad.id, 1, 1_000_000, "bohong");
    matepad.session.send(&raw, None).unwrap();

    // Mac tahu itu bohong, karena hanya Mac yang membuat daftar.
    assert_eq!(rejected(&drain(&mut mac)), 1);
    w.assert_only_reason("macbook", Error::ClaimAboveMac);
    mac.send_text("Mac tetap jalan").unwrap();

    let got = drain(&mut iphone);
    assert_eq!(texts(&got), ["Mac tetap jalan"]);
    assert!(matches!(iphone.send_text("x"), Err(CliError::Core(Error::Blocked))));
    iphone.take_events();
    // Semenit kemudian, nama pengakunya ditampilkan supaya kamu tahu siapa yang harus dicabut.
    w.evil.skew.fetch_add(60, SeqCst);
    let got = drain(&mut iphone);
    assert!(
        matches!(&got[..], [Event::OverdueClaim { from, claimed: ListVersion(1_000_000) }] if from.as_str() == "matepad"),
        "{got:?}"
    );
    mac.revoke("matepad").unwrap();
    drain(&mut iphone);
    iphone.send_text("jalan lagi").unwrap();
    assert_eq!(texts(&drain(&mut mac)), ["jalan lagi"]);
}

#[test]
fn ulah_24_menahan_item_sampai_pengirimnya_dicabut() {
    let (w, mut mac, mut iphone, _) = World::trio();
    let mut matepad = w.infected("matepad");
    // Satu item ditahan relay; satu lagi sudah di kotak tunggu iPhone karena mengaku memakai versi 4.
    let waiting = craft(&matepad, matepad.id, 1, 4, "di kotak tunggu");
    matepad.session.send(&waiting, None).unwrap();
    assert!(drain(&mut iphone).iter().any(|e| matches!(e, Event::Held { .. })));
    w.evil.on(Trick::HoldItems);
    let late = craft(&matepad, matepad.id, 2, 3, "ditahan relay");
    matepad.session.send(&late, None).unwrap();
    drain(&mut iphone);

    mac.revoke("matepad").unwrap();
    let released = drain(&mut iphone);
    assert_eq!(w.version("iphone"), 4);
    w.evil.off();
    let after = drain(&mut iphone);
    assert!(texts(&released).is_empty() && texts(&after).is_empty());
    assert_eq!((rejected(&released), rejected(&after)), (1, 1));
    w.assert_only_reason("iphone", Error::UnknownSender);
}

#[test]
fn ulah_25_memberi_daftar_perangkat_yang_rusak() {
    let (w, mut mac, mut iphone, _) = World::trio();
    let mut broken = w.evil.lists().pop().unwrap();
    let middle = broken.len() / 2;
    broken[middle] ^= 1;
    for n in 1..=3 {
        mac.send_text(&format!("item {n}")).unwrap();
    }
    w.evil.on(Trick::ServeList { version: 50, raw: broken });
    let before = w.evil.calls("GET /v1/list");
    assert_eq!(texts(&drain(&mut iphone)), ["item 1", "item 2", "item 3"], "item tetap sampai");
    w.assert_only_reason("iphone", Error::BadSignature);
    // Daftar rusak tidak diunduh terus-menerus: berikutnya baru setelah 60 detik.
    assert_eq!(w.evil.calls("GET /v1/list") - before, 1);
    w.evil.skew.fetch_add(60, SeqCst);
    drain(&mut iphone);
    assert_eq!(w.evil.calls("GET /v1/list") - before, 2);
    assert_eq!(w.version("iphone"), 3);
}

#[test]
fn ulah_26_menaruh_amplop_rusak_di_depan_antrean() {
    let (w, mut mac, mut iphone) = World::duo();
    iphone.send_text("di belakang sampah").unwrap();
    let mac_id = w.id("macbook");
    for junk in [vec![], vec![0; 10], b"CLP1".to_vec(), vec![0xff; 5000], vec![7; 131_073]] {
        w.evil.inject(mac_id, junk);
    }
    let got = drain(&mut mac);
    assert_eq!(rejected(&got), 5);
    assert_eq!(texts(&got), ["di belakang sampah"]);
    // Semuanya sudah di-ack, jadi tidak ada yang datang lagi.
    assert!(drain(&mut mac).is_empty());
}

// ---------------------------------------------------------------------------
// File
// ---------------------------------------------------------------------------

#[test]
fn ulah_27_memotong_menukar_menghilangkan_atau_menambah_chunk() {
    let (w, mut mac, mut iphone) = World::duo();
    let path = w.file("tiga-chunk.bin", &vec![5; 2 * CHUNK + 100]);
    let tricks = [
        BlobTrick::CutLastByte,
        BlobTrick::DropLastChunk,
        BlobTrick::DropFirstChunk,
        BlobTrick::SwapChunks,
        BlobTrick::RepeatChunk,
        BlobTrick::AddBytes,
        BlobTrick::Replace(vec![]),
    ];
    for trick in tricks {
        iphone.send_file(&path).unwrap();
        w.evil.on(Trick::Blob(trick));
        let got = drain(&mut mac);
        w.evil.off();
        assert!(matches!(&got[..], [Event::FileFailed { why: FileProblem::Damaged, .. }]), "{got:?}");
        assert!(w.files_of("macbook").is_empty(), "folder tujuan tetap kosong");
    }
    let chunk_errors = w.reasons("macbook").iter().filter(|r| **r == Error::BadChunk.to_string()).count();
    assert_eq!(chunk_errors, 7, "{:?}", w.reasons("macbook"));
    iphone.send_file(&path).unwrap();
    drain(&mut mac);
    assert_eq!(w.files_of("macbook"), ["tiga-chunk.bin"]);
}

#[test]
fn ulah_28_menukar_isi_file_memakai_kunci_file_yang_bocor() {
    let (w, mut mac, _, matepad) = World::trio();
    let mut iphone = w.dress(Client::open(w.profile("iphone")).unwrap(), "iphone");
    drop(matepad);
    let path = w.file("kontrak.txt", b"bayar 100 ribu");
    iphone.send_file(&path).unwrap();
    // MatePad penerima yang sah, jadi ia tahu kunci file-nya. Ia bersekongkol dengan relay.
    let m = w.infected("matepad");
    let raw = w.evil.items().pop().unwrap();
    let Content::File(manifest) = open(&m.keys, m.id, &m.list, None, &raw).unwrap().content else { panic!() };
    let enc = aead_stream::EncryptorBE32::<chacha20poly1305::XChaCha20Poly1305>::new(
        manifest.key.as_bytes().into(),
        (&manifest.nonce).into(),
    );
    let forged = enc.encrypt_last(b"bayar 900 ribu".as_slice()).unwrap();
    w.evil.on(Trick::Blob(BlobTrick::Replace(forged)));
    let got = drain(&mut mac);
    assert!(matches!(&got[..], [Event::FileFailed { why: FileProblem::Damaged, .. }]), "{got:?}");
    assert!(w.reasons("macbook").contains(&Error::BadHash.to_string()), "{:?}", w.reasons("macbook"));
    assert!(w.files_of("macbook").is_empty());
}

#[test]
fn ulah_29_nama_file_yang_mencoba_keluar_folder() {
    let (w, mut mac, _) = World::duo();
    let mut iphone = w.infected("iphone");
    for (n, (name, want)) in
        [("../../.zshrc", "zshrc"), ("/tidak-ada/x/../kunci.txt", "kunci.txt")].into_iter().enumerate()
    {
        let mut blob = tempfile::tempfile().unwrap();
        let manifest: Manifest =
            encrypt_file(&mut &b"jahat"[..], &mut blob).unwrap().into_manifest(BlobId([n as u8; 16]), name);
        iphone.session.put_blob(manifest.blob, &mut blob, 21).unwrap();
        let raw = seal_file(&iphone.keys, iphone.id, &iphone.list, Seq(n as u64 + 1), now(), &manifest).unwrap();
        iphone.session.send(&raw, Some(manifest.blob)).unwrap();
        let got = drain(&mut mac);
        assert!(
            matches!(&got[..], [Event::File { path, .. }] if *path == w.downloads("macbook").join(want)),
            "{got:?}"
        );
    }
    assert!(!w.dir.path().join("unduhan/.zshrc").exists());
}

// ---------------------------------------------------------------------------
// Pembaca dan batas relay
// ---------------------------------------------------------------------------

#[test]
fn ulah_30_input_acak_ke_semua_fungsi_baca() {
    let (w, _, _) = World::duo();
    let me = w.infected("macbook");
    let mut x = 0x1234_5678_9abc_def0u64;
    let mut random = |n: usize| -> Vec<u8> {
        let mut byte = || {
            x ^= x << 13;
            x ^= x >> 7;
            x ^= x << 17;
            (x >> 24) as u8
        };
        (0..n).map(|_| byte()).collect()
    };
    for n in 0..60_000 {
        let mut raw = random(n % 300);
        if n % 3 == 0 {
            raw.splice(0..raw.len().min(5), *b"CLP1\x01");
        }
        assert!(open(&me.keys, me.id, &me.list, None, &raw).is_err());
        assert!(clip_core::list::open_list(&me.keys, me.id, &me.list, &raw).is_err());
        assert!(clip_core::list::DeviceList::from_bytes(&raw).is_err());
        assert!(clip_core::state::State::from_bytes(&raw).is_err());
        assert!(Manifest::from_bytes(&raw).is_err());
        assert!(clip_core::pairing::Welcome::from_bytes(&raw).is_err());
        assert!(clip_core::auth::SignedAcl::parse(&raw).is_err());
        assert!(QrPayload::from_text(&String::from_utf8_lossy(&raw)).is_err());
    }
}

// Baris 31, membanjiri klien dengan amplop besar, ada di `banjir.rs` karena butuh penghitung memori.

fn eventually(what: &str, mut check: impl FnMut() -> bool) {
    let started = Instant::now();
    while !check() {
        assert!(started.elapsed() < Duration::from_secs(5), "tidak terjadi: {what}");
        std::thread::sleep(Duration::from_millis(10));
    }
}

#[test]
fn ulah_32_memutus_unggahan_file_di_tengah_jalan() {
    // Ulah ini datang dari klien, jadi yang diuji relay jujur (`clip-relay/tests/api.rs` mengujinya
    // terhadap kedua penyimpanan). Di sini klien sungguhan yang diputus.
    let relay = honest_relay();
    let mut upload = relay.half_upload(1_000_000, 300_000);
    eventually("berkas sementara muncul", || relay.files() == 1);
    upload.flush().unwrap();
    drop(upload);
    eventually("tidak ada sisa di disk relay", || relay.files() == 0);
}

#[test]
fn ulah_33_mengunggah_ke_id_blob_yang_sudah_dipakai() {
    let (w, _, _) = World::duo();
    let mut s = w.infected("iphone").session;
    let put = |s: &mut clip_cli::Session, data: &[u8]| {
        let mut f = tempfile::tempfile().unwrap();
        f.write_all(data).unwrap();
        s.put_blob(BlobId([4; 16]), &mut f, data.len() as u64)
    };
    put(&mut s, b"file lama").unwrap();
    assert!(matches!(put(&mut s, b"file baru"), Err(clip_cli::NetError::Status(409))));
    let mut got = Vec::new();
    std::io::Read::read_to_end(&mut s.get_blob(BlobId([4; 16])).unwrap(), &mut got).unwrap();
    assert_eq!(got, b"file lama");
}

#[test]
fn ulah_34_mengunggah_terus_sampai_kuota_penuh() {
    let relay = honest_relay_with(|c| c.limits.blob_quota = 1000);
    let mut s = relay.session();
    let put = |s: &mut clip_cli::Session, n: u8, len: usize| {
        let mut f = tempfile::tempfile().unwrap();
        f.write_all(&vec![n; len]).unwrap();
        s.put_blob(BlobId([n; 16]), &mut f, len as u64)
    };
    put(&mut s, 1, 400).unwrap();
    put(&mut s, 2, 400).unwrap();
    for n in 3..10 {
        assert!(matches!(put(&mut s, n, 400), Err(clip_cli::NetError::Status(507))));
    }
    for n in [1u8, 2] {
        let mut got = Vec::new();
        std::io::Read::read_to_end(&mut s.get_blob(BlobId([n; 16])).unwrap(), &mut got).unwrap();
        assert_eq!(got, [n; 400], "file lama tetap bisa diunduh");
    }
    // Dua unggahan serentak yang masing-masing muat tidak boleh lolos bersama.
    let _first = relay.half_upload(150, 10);
    eventually("unggahan pertama tercatat", || relay.files() == 3);
    assert!(matches!(put(&mut s, 20, 150), Err(clip_cli::NetError::Status(507))));
}

/// Relay jujur dengan satu Mac terdaftar, untuk ulah yang datang dari klien.
struct Honest {
    relay: clip_relay::Background,
    dir: tempfile::TempDir,
    keys: Arc<Identity>,
    id: clip_core::ids::DeviceId,
}

fn honest_relay() -> Honest {
    honest_relay_with(|_| ())
}

fn honest_relay_with(tweak: impl FnOnce(&mut clip_relay::Config)) -> Honest {
    let dir = tempfile::tempdir().unwrap();
    let mut config = clip_relay::Config::new(TOKEN.into(), dir.path().to_owned());
    tweak(&mut config);
    let store = clip_relay::SqliteStore::open(&dir.path().join("relay.db")).unwrap();
    let relay = clip_relay::Background::start("127.0.0.1:0", config, Box::new(store)).unwrap();
    let keys = Arc::new(Identity::generate().unwrap());
    let public = keys.public();
    let id = clip_core::ids::DeviceId([1; 16]);
    let mac =
        clip_core::list::Device { id, name: DeviceName::clean("mac"), sign_pk: public.sign_pk, kem_pk: public.kem_pk };
    let acl = clip_core::auth::Acl::of(&clip_core::list::DeviceList::new(mac)).sign(&keys);
    let honest = Honest { relay, dir, keys, id };
    Relay::new(honest.url()).install(&acl, TOKEN).unwrap();
    honest
}

impl Honest {
    fn url(&self) -> clip_core::ids::RelayUrl {
        clip_core::ids::RelayUrl::parse(&format!("http://127.0.0.1:{}", self.relay.port())).unwrap()
    }

    fn session(&self) -> clip_cli::Session {
        clip_cli::Session::new(Relay::new(self.url()), self.keys.clone(), self.id)
    }

    fn files(&self) -> usize {
        ["blob", "sementara"].map(|d| std::fs::read_dir(self.dir.path().join(d)).unwrap().count()).iter().sum()
    }

    /// Mulai unggahan lewat soket mentah, dengan token dari login biasa.
    fn half_upload(&self, claimed: usize, sent: usize) -> TcpStream {
        let host = format!("127.0.0.1:{}", self.relay.port());
        let ask = |request: Vec<u8>| -> Vec<u8> {
            let mut sock = TcpStream::connect(&host).unwrap();
            sock.write_all(&request).unwrap();
            let mut reply = Vec::new();
            std::io::Read::read_to_end(&mut sock, &mut reply).unwrap();
            let at = reply.windows(4).position(|w| w == b"\r\n\r\n").unwrap();
            reply[at + 4..].to_vec()
        };
        let challenge = ask(b"GET /v1/login HTTP/1.1\r\nhost: x\r\nconnection: close\r\n\r\n".to_vec());
        let proof =
            clip_core::auth::LoginProof::new(&self.keys, self.id, &host, challenge.try_into().unwrap()).unwrap();
        let head = b"POST /v1/login HTTP/1.1\r\nhost: x\r\nconnection: close\r\ncontent-length: 112\r\n\r\n";
        let token = String::from_utf8(ask([head.as_slice(), &proof.to_bytes()].concat())).unwrap();
        let mut sock = TcpStream::connect(&host).unwrap();
        let id = BlobId([0xee; 16]);
        write!(sock, "PUT /v1/blob/{id} HTTP/1.1\r\nhost: x\r\nauthorization: Bearer {token}\r\ncontent-length: {claimed}\r\n\r\n").unwrap();
        sock.write_all(&vec![1; sent]).unwrap();
        sock
    }
}

// ---------------------------------------------------------------------------
// Tambahan di luar tabel
// ---------------------------------------------------------------------------

/// Dengan semua sakelar mati, relay jahat berperilaku seperti relay biasa. Tanpa test ini, semua penolakan di atas bisa saja karena relay ini rusak.
#[test]
fn tanpa_ulah_semuanya_jalan() {
    let (w, mut mac, mut iphone, mut matepad) = World::trio();
    mac.send_text("dari Mac").unwrap();
    iphone.send_text("dari iPhone").unwrap();
    matepad.send_file(&w.file("a.txt", b"isi")).unwrap();
    assert_eq!(texts(&drain(&mut mac)), ["dari iPhone"]);
    assert_eq!(texts(&drain(&mut iphone)), ["dari Mac"]);
    assert_eq!(texts(&drain(&mut matepad)), ["dari Mac", "dari iPhone"]);
    for name in ["macbook", "iphone"] {
        assert_eq!(w.files_of(name), ["a.txt"]);
        assert!(w.reasons(name).is_empty());
    }
}
