//! Tahap 3: relay tidak bisa menyelipkan perangkat.

mod common;

use clip_core::Error;
use clip_core::ids::{DeviceId, RelayUrl, RoomId, Time};
use clip_core::keys::Identity;
use clip_core::list::DeviceList;
use clip_core::names::DeviceName;
use clip_core::pairing::{JoinHello, MacOffer, PATTERN, QrPayload, WINDOW};
use common::{Dev, NOW, list_of, trio};
use proptest::prelude::*;

fn relay() -> RelayUrl {
    RelayUrl::parse("https://relay.example").unwrap()
}

fn offer() -> (QrPayload, MacOffer) {
    MacOffer::new(relay(), NOW).unwrap()
}

/// QR yang sama, tetapi satu bagiannya diganti.
fn altered(qr: &QrPayload, change: impl FnOnce(&mut Vec<u8>)) -> QrPayload {
    let mut raw = data_encoding::BASE64URL_NOPAD.decode(qr.to_text().as_bytes()).unwrap();
    change(&mut raw);
    QrPayload::from_text(&data_encoding::BASE64URL_NOPAD.encode(&raw)).unwrap()
}

/// 1 versi + 4 panjang + alamat, lalu ruang 16, rahasia 32, public key 32.
fn field(at: usize) -> usize {
    1 + 4 + relay().as_str().len() + at
}

fn later(secs: u64) -> Time {
    Time(NOW.0 + secs)
}

#[test]
fn perangkat_baru_masuk_ke_daftar() {
    let (mac, iphone, _) = trio();
    let list = list_of(&mac, &[&iphone]);
    let (qr, offer) = offer();
    // Perangkat baru membaca QR sebagai teks, seperti dari kamera.
    let qr = QrPayload::from_text(&qr.to_text()).unwrap();
    let me = Identity::generate().unwrap();

    let (msg1, join) = JoinHello::new(&qr, DeviceName::clean("matepad")).unwrap();
    let (msg2, proven) = offer.on_hello(later(1), &msg1).unwrap();
    let (msg3, code, waiting) = join.on_proof(&me, &msg2).unwrap();
    let asking = proven.on_intro(later(2), &msg3).unwrap();
    assert_eq!(asking.name().as_str(), "matepad");
    let approved = asking.check_code(later(20), &code.to_string()).unwrap();

    let device = approved.device().clone();
    assert_eq!(device.keys(), me.public());
    let new_list = list.with(device.clone()).unwrap();
    let msg4 = approved.welcome(&new_list).unwrap();
    let welcome = waiting.on_welcome(&me, &msg4).unwrap();
    assert_eq!(welcome.id, device.id);
    assert_eq!(welcome.list, new_list);
    assert_eq!(welcome.list.mac().keys(), mac.keys.public());
}

/// Jalankan pairing dengan QR yang dibaca perangkat baru mungkin berbeda dari yang dibuat Mac.
fn hello_with(change: impl FnOnce(&mut Vec<u8>)) -> Result<(), Error> {
    let (qr, offer) = offer();
    let (msg1, _) = JoinHello::new(&altered(&qr, change), DeviceName::clean("x")).unwrap();
    offer.on_hello(NOW, &msg1).map(|_| ())
}

#[test]
fn rahasia_ruang_atau_public_key_berbeda_menggagalkan_handshake() {
    assert_eq!(hello_with(|_| ()), Ok(()));
    assert_eq!(hello_with(|raw| raw[field(0)] ^= 1), Err(Error::Handshake), "ruang");
    assert_eq!(hello_with(|raw| raw[field(16)] ^= 1), Err(Error::Handshake), "rahasia");
    assert_eq!(hello_with(|raw| raw[field(48)] ^= 1), Err(Error::Handshake), "public key");
}

/// Relay tidak melihat QR. Ia hanya tahu nomor ruang, dan mencoba menebak sisanya.
#[test]
fn ikut_pairing_tanpa_qr_gagal() {
    let (qr, offer) = offer();
    let room = qr.room();
    let mut noise = snow::Builder::new(PATTERN.parse().unwrap())
        .psk(0, &[0; 32])
        .unwrap()
        .prologue(&room.0)
        .unwrap()
        .remote_public_key(&[9; 32])
        .unwrap()
        .build_initiator()
        .unwrap();
    let mut msg1 = vec![0; 200];
    let n = noise.write_message(&[], &mut msg1).unwrap();
    assert_eq!(offer.on_hello(NOW, &msg1[..n]).map(|_| ()), Err(Error::Handshake));
}

/// Pemotret QR tahu ruang, rahasia, dan public key Mac, tetapi tidak private key-nya.
#[test]
fn mac_palsu_dari_foto_qr_tidak_pernah_melihat_kode() {
    let (qr, real_mac) = offer();
    let me = Identity::generate().unwrap();
    let join = || JoinHello::new(&qr, DeviceName::clean("korban")).unwrap();
    let raw = data_encoding::BASE64URL_NOPAD.decode(qr.to_text().as_bytes()).unwrap();
    let secret: [u8; 32] = raw[field(16)..field(48)].try_into().unwrap();

    // a. Ia menjalankan sisi Mac dengan private key buatannya sendiri.
    let (msg1, victim) = join();
    let mut fake = snow::Builder::new(PATTERN.parse().unwrap())
        .psk(0, &secret)
        .unwrap()
        .prologue(&qr.room().0)
        .unwrap()
        .local_private_key(&[7; 32])
        .unwrap()
        .build_responder()
        .unwrap();
    let mut buf = vec![0; 300];
    let read = fake.read_message(&msg1, &mut buf);
    let msg2 = match read {
        // Kalau pesan pertama terbaca, ia bisa membalas seperti Mac sungguhan.
        Ok(_) => {
            let n = fake.write_message(&[], &mut buf).unwrap();
            buf[..n].to_vec()
        }
        Err(_) => vec![0; msg1.len()],
    };
    assert_eq!(victim.on_proof(&me, &msg2).map(|_| ()), Err(Error::Handshake));

    // b. Ia menyambung ke Mac asli sebagai perangkat baru, lalu meneruskan balasan Mac ke korban.
    let (_, victim) = join();
    let (attacker_msg1, _) = join();
    let (real_msg2, _) = real_mac.on_hello(NOW, &attacker_msg1).unwrap();
    assert_eq!(victim.on_proof(&me, &real_msg2).map(|_| ()), Err(Error::Handshake));

    // c. Byte sembarang.
    let (_, victim) = join();
    assert_eq!(victim.on_proof(&me, &[]).map(|_| ()), Err(Error::Handshake));
}

/// Penyusup masuk lebih dulu dengan foto QR. Handshake-nya sah, tetapi kode yang diketik
/// pengguna berasal dari layar perangkat asli.
#[test]
fn penyusup_yang_masuk_duluan_kalah_di_kode() {
    let (qr, offer) = offer();
    let thief = Identity::generate().unwrap();
    let (msg1, join) = JoinHello::new(&qr, DeviceName::clean("iphone")).unwrap();
    let (msg2, proven) = offer.on_hello(NOW, &msg1).unwrap();
    let (msg3, thief_code, _) = join.on_proof(&thief, &msg2).unwrap();
    let asking = proven.on_intro(NOW, &msg3).unwrap();
    // Kode dari perangkat lain: digit terakhirnya digeser satu supaya pasti berbeda.
    let mut typed = thief_code.to_string().into_bytes();
    typed[5] = b'0' + (typed[5] - b'0' + 1) % 10;
    let typed = String::from_utf8(typed).unwrap();
    assert_eq!(asking.check_code(NOW, &typed).map(|_| ()), Err(Error::WrongCode));
    // `asking` sudah habis dipakai: percobaan kedua untuk QR yang sama tidak bisa ditulis.
}

#[test]
fn kode_yang_bentuknya_salah_ditolak() {
    for typed in ["", "12345", "1234567", "abcdef", "١٢٣٤٥٦"] {
        let (qr, offer) = offer();
        let me = Identity::generate().unwrap();
        let (msg1, join) = JoinHello::new(&qr, DeviceName::clean("x")).unwrap();
        let (msg2, proven) = offer.on_hello(NOW, &msg1).unwrap();
        let (msg3, _, _) = join.on_proof(&me, &msg2).unwrap();
        let asking = proven.on_intro(NOW, &msg3).unwrap();
        assert_eq!(asking.check_code(NOW, typed).map(|_| ()), Err(Error::WrongCode), "{typed:?}");
    }
}

#[test]
fn spasi_di_kode_boleh() {
    let (qr, offer) = offer();
    let me = Identity::generate().unwrap();
    let (msg1, join) = JoinHello::new(&qr, DeviceName::clean("x")).unwrap();
    let (msg2, proven) = offer.on_hello(NOW, &msg1).unwrap();
    let (msg3, code, _) = join.on_proof(&me, &msg2).unwrap();
    let code = code.to_string();
    let typed = format!(" {} {}\n", &code[..3], &code[3..]);
    assert!(proven.on_intro(NOW, &msg3).unwrap().check_code(NOW, &typed).is_ok());
}

#[test]
fn lewat_dua_menit_ditolak_di_setiap_langkah() {
    assert_eq!(WINDOW, 120);
    let me = Identity::generate().unwrap();
    let run = |at: [u64; 3]| -> Result<(), Error> {
        let (qr, offer) = offer();
        let (msg1, join) = JoinHello::new(&qr, DeviceName::clean("x")).unwrap();
        let (msg2, proven) = offer.on_hello(later(at[0]), &msg1)?;
        let (msg3, code, _) = join.on_proof(&me, &msg2).unwrap();
        proven.on_intro(later(at[1]), &msg3)?.check_code(later(at[2]), &code.to_string())?;
        Ok(())
    };
    assert_eq!(run([120, 120, 120]), Ok(()));
    assert_eq!(run([121, 121, 121]), Err(Error::PairingExpired));
    assert_eq!(run([10, 121, 121]), Err(Error::PairingExpired));
    assert_eq!(run([10, 20, 121]), Err(Error::PairingExpired));
}

#[test]
fn jam_yang_mundur_dianggap_kedaluwarsa() {
    let (qr, offer) = offer();
    let (msg1, _) = JoinHello::new(&qr, DeviceName::clean("x")).unwrap();
    assert_eq!(offer.on_hello(Time(NOW.0 - 1), &msg1).map(|_| ()), Err(Error::PairingExpired));
}

/// Pesan ketiga yang ditulis tangan, untuk mencoba isi yang tidak akan dibuat perangkat jujur.
fn intro(
    sign_pk: [u8; 32],
    kem_pk: [u8; 32],
    signer: &Identity,
    signed_kem: [u8; 32],
    wrong_hash: bool,
) -> Result<(), Error> {
    let (qr, offer) = offer();
    let raw = data_encoding::BASE64URL_NOPAD.decode(qr.to_text().as_bytes()).unwrap();
    let secret: [u8; 32] = raw[field(16)..field(48)].try_into().unwrap();
    let mut noise = snow::Builder::new(PATTERN.parse().unwrap())
        .psk(0, &secret)
        .unwrap()
        .prologue(&qr.room().0)
        .unwrap()
        .remote_public_key(&raw[field(48)..])
        .unwrap()
        .build_initiator()
        .unwrap();
    let mut buf = vec![0; 1000];
    let n = noise.write_message(&[], &mut buf).unwrap();
    let (msg2, proven) = offer.on_hello(NOW, &buf[..n]).unwrap();
    noise.read_message(&msg2, &mut buf).unwrap();
    let mut hash = noise.get_handshake_hash().to_vec();
    if wrong_hash {
        hash[0] ^= 1;
    }
    let mut transport = noise.into_transport_mode().unwrap();
    let sig = signer.sign(clip_core::keys::Domain::PAIR, &[hash.as_slice(), &signed_kem].concat());
    let body = [b"123456".as_slice(), &[0, 0, 0, 4], b"nama", &sign_pk, &kem_pk, &sig].concat();
    let n = transport.write_message(&body, &mut buf).unwrap();
    proven.on_intro(NOW, &buf[..n]).map(|_| ())
}

#[test]
fn public_key_milik_perangkat_lain_ditolak() {
    let thief = Identity::generate().unwrap();
    let victim = Identity::generate().unwrap().public();
    let own = thief.public();
    // Perkenalan yang jujur diterima, jadi penolakan di bawah bukan karena bentuknya.
    assert_eq!(intro(own.sign_pk.0, own.kem_pk.0, &thief, own.kem_pk.0, false), Ok(()));
    // Mendaftarkan kunci tanda tangan korban: ia tidak bisa menandatangani atas nama korban.
    assert_eq!(intro(victim.sign_pk.0, own.kem_pk.0, &thief, own.kem_pk.0, false), Err(Error::BadSignature));
    // Tanda tangan untuk kunci X25519 lain, atau untuk pairing lain, juga tidak berlaku.
    assert_eq!(intro(own.sign_pk.0, victim.kem_pk.0, &thief, own.kem_pk.0, false), Err(Error::BadSignature));
    assert_eq!(intro(own.sign_pk.0, own.kem_pk.0, &thief, own.kem_pk.0, true), Err(Error::BadSignature));
}

/// Public key X25519 berorde kecil membuat HPKE gagal untuk semua pengirim, jadi Mac menolaknya
/// di pintu masuk.
#[test]
fn public_key_yang_tidak_bisa_dipakai_ditolak() {
    let thief = Identity::generate().unwrap();
    for bad in [[0; 32], {
        let mut one = [0; 32];
        one[0] = 1;
        one
    }] {
        assert_eq!(intro(thief.public().sign_pk.0, bad, &thief, bad, false), Err(Error::BadValue));
    }
}

/// Setelah kode ditampilkan, daftar yang diterima harus benar-benar memuat perangkat ini.
#[test]
fn sambutan_yang_tidak_memuat_perangkat_ini_ditolak() {
    let (mac, iphone, _) = trio();
    let list = list_of(&mac, &[&iphone]);
    let me = Identity::generate().unwrap();
    let run = |pick: &dyn Fn(&DeviceList, clip_core::list::Device) -> DeviceList| {
        let (qr, offer) = offer();
        let (msg1, join) = JoinHello::new(&qr, DeviceName::clean("x")).unwrap();
        let (msg2, proven) = offer.on_hello(NOW, &msg1).unwrap();
        let (msg3, code, waiting) = join.on_proof(&me, &msg2).unwrap();
        let approved = proven.on_intro(NOW, &msg3).unwrap().check_code(NOW, &code.to_string()).unwrap();
        let sent = pick(&list, approved.device().clone());
        let msg4 = approved.welcome(&sent).unwrap();
        waiting.on_welcome(&me, &msg4).map(|_| ())
    };
    assert_eq!(run(&|list, d| list.with(d).unwrap()), Ok(()));
    assert_eq!(run(&|list, _| list.clone()), Err(Error::BadList));
    let other = Dev::new(8, "lain");
    assert_eq!(
        run(&|list, mut d| {
            d.kem_pk = other.keys.public().kem_pk;
            list.with(d).unwrap()
        }),
        Err(Error::BadList)
    );
}

#[test]
fn isi_qr_rusak_ditolak() {
    let (qr, _) = offer();
    let text = qr.to_text();
    assert!(QrPayload::from_text(&format!("  {}\n", *text)).is_ok(), "spasi di pinggir boleh");
    for bad in ["", "bukan qr!", &text[..text.len() - 4], &format!("{}AAAA", *text)] {
        assert_eq!(QrPayload::from_text(bad).map(|_| ()), Err(Error::BadQr), "{bad:?}");
    }
}

#[test]
fn rahasia_pairing_tidak_tercetak() {
    let (qr, _) = offer();
    assert_eq!(format!("{qr:?}"), format!("QrPayload {{ relay: {:?}, room: {}, .. }}", relay(), qr.room()));
}

/// Kode 6 digit harus merata. Digit pertama yang condong akan memperkecil ruang tebakan.
#[test]
fn kode_selalu_enam_digit_dan_merata() {
    let mut first = [0u32; 10];
    for _ in 0..5000 {
        let code = clip_core::pairing::Code::random().unwrap().to_string();
        assert!(code.len() == 6 && code.bytes().all(|b| b.is_ascii_digit()), "{code}");
        first[usize::from(code.as_bytes()[0] - b'0')] += 1;
    }
    // Harapannya 500 per digit dengan simpangan baku 21; ±130 berarti lebih dari enam simpangan.
    assert!(first.iter().all(|n| (370..=630).contains(n)), "{first:?}");
}

proptest! {
    #[test]
    fn qr_acak_tidak_pernah_panic(text in ".{0,300}", raw in prop::collection::vec(any::<u8>(), 0..200)) {
        let _ = QrPayload::from_text(&text);
        let _ = QrPayload::from_text(&data_encoding::BASE64URL_NOPAD.encode(&raw));
    }

    #[test]
    fn pesan_acak_tidak_pernah_panic(raw in prop::collection::vec(any::<u8>(), 0..200)) {
        let (qr, offer) = offer();
        prop_assert!(offer.on_hello(NOW, &raw).is_err());
        let me = Identity::generate().unwrap();
        let (_, join) = JoinHello::new(&qr, DeviceName::clean("x")).unwrap();
        prop_assert!(join.on_proof(&me, &raw).is_err());
    }
}

#[test]
fn nomor_ruang_ikut_di_qr() {
    let (qr, _) = offer();
    assert_ne!(qr.room(), RoomId([0; 16]));
    assert_ne!(qr.room(), offer().0.room());
    assert_eq!(qr.relay(), &relay());
    let _ = DeviceId::random().unwrap();
}
