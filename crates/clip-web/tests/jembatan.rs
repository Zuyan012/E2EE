//! Jembatan WASM, dijalankan secara native: urutan pemanggilannya sama dengan di `www/app.js`.
//!
//! Hanya jalur yang berhasil yang bisa diuji di sini, karena `JsError` butuh browser. Penolakannya
//! diuji di `clip-core` dan `clip-evil`.

use clip_core::codec::{Decode, Encode};
use clip_core::file::{CHUNK, Manifest, decrypt_file, encrypt_file};
use clip_core::ids::{BlobId, RelayUrl, Time};
use clip_core::item::Content;
use clip_core::keys::Identity;
use clip_core::names::DeviceName;
use clip_core::pairing::MacOffer;
use clip_core::state::{Received, State, Storage};
use clip_web::{Client, Event, FileSealer, Join, Step, limits, scan_qr};

const NOW: f64 = 1_798_500_000.0;
const T: Time = Time(1_798_500_000);

#[derive(Default)]
struct Memory;
impl Storage for Memory {
    type Error = std::convert::Infallible;
    fn save(&mut self, _: &State) -> Result<(), Self::Error> {
        Ok(())
    }
}

struct Mac {
    keys: Identity,
    state: State,
}

impl Mac {
    /// Kirim lewat state Mac, dan kembalikan amplop yang akan diantar relay.
    fn send(&mut self, change: clip_core::state::Change<clip_core::ids::Seq>) -> Vec<u8> {
        let Ok((state, seq)) = change.commit(&mut Memory);
        let raw = state.next_outgoing().unwrap().raw().to_vec();
        let Ok((state, ())) = state.delivered(seq).commit(&mut Memory);
        self.state = state;
        raw
    }

    fn text(&mut self, text: &str) -> Vec<u8> {
        let change = self.state.send_text(&self.keys, T, text).unwrap();
        self.send(change)
    }

    fn receive(&mut self, raw: &[u8]) -> Content {
        let Ok((state, got)) = self.state.receive(&self.keys, T, raw).commit(&mut Memory);
        self.state = state;
        match got {
            Received::Accepted { item, missing: 0, older_list: false } => item.content,
            other => panic!("{other:?}"),
        }
    }
}

/// Pairing penuh: Mac dari `clip-core`, perangkat baru lewat jembatan.
fn paired() -> (Mac, Client) {
    let keys = Identity::generate().unwrap();
    let relay = RelayUrl::parse("https://relay.example").unwrap();
    let state = State::new_group(&keys, relay.clone(), DeviceName::clean("macbook"), T).unwrap();
    let (qr, offer) = MacOffer::new(relay, T).unwrap();

    let hello = Join::new(&qr.to_text(), "matepad").ok().unwrap();
    assert_eq!((hello.relay(), hello.room()), ("https://relay.example".to_owned(), qr.room().to_string()));
    let (proof, proven) = offer.on_hello(T, &hello.message()).unwrap();
    let code = hello.on_proof(&proof).ok().unwrap();
    let asking = proven.on_intro(T, &code.message()).unwrap();
    let approved = asking.check_code(T, &code.code()).unwrap();
    let Ok((state, _)) = state.add_device(&keys, T, approved.device().clone()).unwrap().commit(&mut Memory);
    let Ok((state, ())) = state.published(state.list().version()).commit(&mut Memory);
    let client = code.on_welcome(&approved.welcome(state.list()).unwrap()).ok().unwrap();
    (Mac { keys, state }, client)
}

fn contains(haystack: &[u8], needle: &str) -> bool {
    haystack.windows(needle.len()).any(|w| w == needle.as_bytes())
}

/// Yang dilakukan `change()` di `app.js`: simpan dulu, baru ambil isinya.
fn commit(client: &mut Client, disk: &mut Vec<u8>, step: Step) -> Vec<Event> {
    *disk = step.state();
    client.saved(step)
}

#[test]
fn teks_dua_arah_dan_tetap_ada_setelah_dimuat_ulang() {
    let (mut mac, mut pad) = paired();
    let mut disk = pad.state_bytes();
    let secret = pad.secret_key();

    let step = pad.receive(NOW, &mac.text("sandi: kucing-oranye")).ok().unwrap();
    assert!(!contains(&step.state(), "kucing-oranye"), "yang disimpan tetap tertutup");
    let events = commit(&mut pad, &mut disk, step);
    assert_eq!(events.len(), 1);
    assert_eq!((events[0].kind.as_str(), events[0].from.as_str()), ("teks", "macbook"));
    assert_eq!(events[0].text.as_deref(), Some("sandi: kucing-oranye"));

    // Halaman ditutup lalu dibuka lagi: teksnya masih ada, dan amplop yang sama tidak masuk dua kali.
    let mut pad = Client::load(&secret, &disk).ok().unwrap();
    assert_eq!(pad.kept()[0].text.as_deref(), Some("sandi: kucing-oranye"));
    let id = pad.kept()[0].id.clone();
    let step = pad.forget(&id).ok().unwrap();
    commit(&mut pad, &mut disk, step);
    assert!(pad.kept().is_empty());

    assert!(pad.why_blocked().is_none());
    let step = pad.send_text(NOW, "balasan").ok().unwrap();
    let queued = commit(&mut pad, &mut disk, step);
    let out = pad.next_outgoing().unwrap();
    assert_eq!((queued[0].kind.as_str(), queued[0].count as u64), ("masuk-antrean", out.seq));
    assert!(matches!(mac.receive(&out.raw), Content::Text(t) if t.as_str() == "balasan"));
    let step = pad.delivered(out.seq).ok().unwrap();
    commit(&mut pad, &mut disk, step);
    assert!(pad.next_outgoing().is_none());
}

/// Penyimpanan gagal: isinya tidak pernah keluar, dan amplop yang sama bisa dicoba lagi.
#[test]
fn langkah_yang_dibuang_tidak_meninggalkan_bekas() {
    let (mut mac, mut pad) = paired();
    let raw = mac.text("halo");
    let before = pad.state_bytes();
    let step = pad.receive(NOW, &raw).ok().unwrap();
    pad.discard(step);
    assert_eq!(pad.state_bytes(), before);
    let step = pad.receive(NOW, &raw).ok().unwrap();
    assert_eq!(pad.saved(step)[0].text.as_deref(), Some("halo"));
}

#[test]
fn file_per_chunk_dua_arah() {
    let (mut mac, mut pad) = paired();
    let data: Vec<u8> = (0..2 * CHUNK + 777).map(|i| (i % 251) as u8).collect();
    assert_eq!(limits().chunk as usize, CHUNK);

    // PWA mengirim: chunk penuh lewat `next`, sisanya lewat `last`.
    let mut sealer = FileSealer::new().ok().unwrap();
    let mut blob = Vec::new();
    let (full, rest) = data.split_at(2 * CHUNK);
    for chunk in full.chunks(CHUNK) {
        blob.extend(sealer.next(chunk).ok().unwrap());
    }
    let upload = sealer.last(rest, "../../laporan.pdf").ok().unwrap();
    blob.extend(upload.sealed());
    let step = pad.send_file(NOW, &upload).ok().unwrap();
    pad.saved(step);
    let out = pad.next_outgoing().unwrap();
    assert_eq!(out.blob, Some(upload.blob()));
    let Content::File(manifest) = mac.receive(&out.raw) else { panic!("bukan file") };
    let mut plain = Vec::new();
    decrypt_file(&manifest, &mut blob.as_slice(), &mut plain).unwrap();
    assert!(plain == data);

    // PWA menerima: kunci file tetap di dalam WASM, JavaScript hanya melihat nama dan ukurannya.
    let mut sealed = Vec::new();
    let manifest: Manifest =
        encrypt_file(&mut data.as_slice(), &mut sealed).unwrap().into_manifest(BlobId([5; 16]), "../../foto.jpg");
    let change = mac.state.send_file(&mac.keys, T, &manifest).unwrap();
    let raw = mac.send(change);
    let step = pad.receive(NOW, &raw).ok().unwrap();
    let event = pad.saved(step).remove(0);
    assert_eq!((event.kind.as_str(), event.name.as_deref()), ("file", Some("foto.jpg")));
    assert_eq!(event.size as usize, data.len());
    let mut opener = pad.open_file(&event.id).ok().unwrap();
    assert_eq!((opener.blob(), opener.sealed_size() as usize), (manifest.blob.to_string(), sealed.len()));
    let mut plain = Vec::new();
    let size = limits().sealed_chunk as usize;
    let (full, rest) = sealed.split_at(2 * size);
    for chunk in full.chunks(size) {
        plain.extend(opener.next(chunk).ok().unwrap());
    }
    plain.extend(opener.last(rest).ok().unwrap());
    assert!(plain == data);
}

#[test]
fn daftar_baru_dan_login() {
    let (mut mac, mut pad) = paired();
    assert!(!pad.should_fetch_list(2, NOW) && pad.should_fetch_list(3, NOW));
    let other = Identity::generate().unwrap().public();
    let entry = clip_core::list::Device {
        id: clip_core::ids::DeviceId([9; 16]),
        name: DeviceName::clean("iphone"),
        sign_pk: other.sign_pk,
        kem_pk: other.kem_pk,
    };
    let Ok((state, _)) = mac.state.add_device(&mac.keys, T, entry).unwrap().commit(&mut Memory);
    mac.state = state;
    let step = pad.accept_list(NOW, mac.state.list_envelope().unwrap()).ok().unwrap().unwrap();
    let events = pad.saved(step);
    assert_eq!((events[0].kind.as_str(), events[0].from.as_str()), ("perangkat-baru", "iphone"));
    assert_eq!(pad.list_version(), 3);
    let names: Vec<_> = pad.devices().into_iter().map(|d| (d.name, d.is_mac, d.is_me)).collect();
    assert_eq!(
        names,
        [("macbook".into(), true, false), ("matepad".into(), false, true), ("iphone".into(), false, false)]
    );

    // Daftar rusak ditolak tanpa error, dan berikutnya baru boleh diambil 60 detik lagi.
    assert!(pad.accept_list(NOW, b"rusak").ok().unwrap().is_none());
    assert!(!pad.should_fetch_list(4, NOW + 59.0) && pad.should_fetch_list(4, NOW + 60.0));

    let proof = clip_core::auth::LoginProof::from_bytes(&pad.login(&[7; 32]).ok().unwrap()).unwrap();
    let me = mac.state.list().by_name("matepad").unwrap();
    assert_eq!((proof.device, proof.verify("relay.example", &me.sign_pk)), (me.id, Ok(())));
}

#[test]
fn qr_terbaca_dari_gambar_kamera() {
    let relay = RelayUrl::parse("https://relay.example").unwrap();
    let (qr, _) = MacOffer::new(relay, T).unwrap();
    let text = qr.to_text().to_string();
    let code = qrcode::QrCode::with_error_correction_level(&text, qrcode::EcLevel::L).unwrap();
    let (n, colors) = (code.width(), code.to_colors());
    let (scale, margin) = (6, 40);
    let side = n * scale + 2 * margin;
    let mut rgba = vec![255u8; side * side * 4];
    for y in 0..n * scale {
        for x in 0..n * scale {
            if colors[(y / scale) * n + x / scale] == qrcode::Color::Dark {
                let at = ((y + margin) * side + x + margin) * 4;
                rgba[at..at + 3].fill(0);
            }
        }
    }
    assert_eq!(scan_qr(side, side, &rgba), Some(text));
    // Gambar kosong, atau ukurannya tidak cocok dengan datanya, tidak membuat panic.
    assert_eq!(scan_qr(side, side, &vec![255; side * side * 4]), None);
    assert_eq!(scan_qr(640, 480, &[0; 10]), None);
    let _ = qr.to_bytes();
}
