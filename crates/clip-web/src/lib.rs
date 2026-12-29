//! Jembatan antara `clip-core` dan JavaScript.
//!
//! Kunci tetap di memori WASM. JavaScript hanya menyentuhnya sekali saat menyimpan
//! ([`Client::secret_key`]) dan saat memuat ([`Client::load`]).
//!
//! Penyimpanan di browser bersifat asinkron, jadi jaminan "simpan dulu, baru pakai" dari
//! `clip_core::state::Change` diteruskan lewat [`Step`]: JavaScript hanya bisa membaca state yang
//! harus ia simpan. Isinya baru keluar dari [`Client::saved`], setelah JavaScript menyatakan
//! state itu sudah tersimpan. Selama satu langkah belum selesai, langkah lain ditolak, sehingga dua
//! perubahan tidak bisa berangkat dari state yang sama.

use clip_core::Error;
use clip_core::auth::LoginProof;
use clip_core::codec::{Decode, Encode};
use clip_core::file::{CHUNK, Decryptor, Encryptor, Manifest, SEALED_CHUNK, SealedFile, ciphertext_len};
use clip_core::ids::{BlobId, DeviceId, ListVersion, Seq, Time};
use clip_core::item::{Content, Opened};
use clip_core::keys::Identity;
use clip_core::names::{DeviceName, safe_name};
use clip_core::pairing::{JoinHello, JoinWaiting, QrPayload};
use clip_core::state::{Change, ListGate, MAX_KEPT, Received, State, Storage};
use wasm_bindgen::prelude::*;

type Result<T> = std::result::Result<T, JsError>;

/// Batas file di PWA: 25 MB, karena hasilnya harus muat di memori browser.
const MAX_WEB_FILE: u64 = 25 * 1024 * 1024;

/// Angka yang juga dibutuhkan JavaScript, supaya hanya ditulis di satu tempat.
#[wasm_bindgen]
pub fn limits() -> Limits {
    Limits {
        chunk: CHUNK as u32,
        sealed_chunk: SEALED_CHUNK as u32,
        max_file: MAX_WEB_FILE as f64,
        max_envelope: clip_core::envelope::MAX_ENVELOPE as u32,
        kept: MAX_KEPT as u32,
    }
}

#[wasm_bindgen]
#[derive(Clone, Copy)]
pub struct Limits {
    pub chunk: u32,
    pub sealed_chunk: u32,
    pub max_file: f64,
    pub max_envelope: u32,
    /// Teks yang masih tersimpan setelah halaman ditutup.
    pub kept: u32,
}

fn time(secs: f64) -> Time {
    Time(secs as u64)
}

/// Cari QR di satu gambar kamera (RGBA). `undefined` kalau belum ketemu.
#[wasm_bindgen]
pub fn scan_qr(width: usize, height: usize, rgba: &[u8]) -> Option<String> {
    // Hijau menyumbang paling banyak ke terang-gelap, dan satu warna sudah cukup untuk QR.
    let shade = |x: usize, y: usize| rgba.get((y * width + x) * 4 + 1).copied().unwrap_or(255);
    let mut image = rqrr::PreparedImage::prepare_from_greyscale(width, height, shade);
    image.detect_grids().iter().find_map(|grid| grid.decode().ok()).map(|(_, text)| text)
}

// ---------------------------------------------------------------------------
// Bergabung. Tiap langkah menghabiskan objeknya, seperti di `clip_core::pairing`.
// ---------------------------------------------------------------------------

/// Pesan pertama siap dikirim. Belum ada kode di sini.
#[wasm_bindgen]
pub struct Join {
    me: Identity,
    qr: QrPayload,
    step: JoinHello,
    message: Vec<u8>,
}

#[wasm_bindgen]
impl Join {
    #[wasm_bindgen(constructor)]
    pub fn new(qr: &str, name: &str) -> Result<Join> {
        let qr = QrPayload::from_text(qr)?;
        let (message, step) = JoinHello::new(&qr, DeviceName::clean(name))?;
        Ok(Join { me: Identity::generate()?, qr, step, message })
    }

    #[wasm_bindgen(getter)]
    pub fn relay(&self) -> String {
        self.qr.relay().as_str().to_owned()
    }

    #[wasm_bindgen(getter)]
    pub fn room(&self) -> String {
        self.qr.room().to_string()
    }

    #[wasm_bindgen(getter)]
    pub fn message(&self) -> Vec<u8> {
        self.message.clone()
    }

    /// Balasan Mac. Kode baru dibuat setelah lawan bicaranya terbukti Mac.
    #[wasm_bindgen(js_name = onProof)]
    pub fn on_proof(self, message: &[u8]) -> Result<JoinCode> {
        let (message, code, step) = self.step.on_proof(&self.me, message)?;
        Ok(JoinCode { me: self.me, qr: self.qr, step, message, code: code.to_string() })
    }
}

/// Kode boleh ditampilkan. Pesan ketiga siap dikirim.
#[wasm_bindgen]
pub struct JoinCode {
    me: Identity,
    qr: QrPayload,
    step: JoinWaiting,
    message: Vec<u8>,
    code: String,
}

#[wasm_bindgen]
impl JoinCode {
    #[wasm_bindgen(getter)]
    pub fn message(&self) -> Vec<u8> {
        self.message.clone()
    }

    #[wasm_bindgen(getter)]
    pub fn code(&self) -> String {
        self.code.clone()
    }

    #[wasm_bindgen(js_name = onWelcome)]
    pub fn on_welcome(self, message: &[u8]) -> Result<Client> {
        let welcome = self.step.on_welcome(&self.me, message)?;
        // Teks ikut disimpan (tetap tertutup), karena PWA menampilkannya sampai disalin.
        Ok(Client::new(self.me, State::joined(self.qr.relay().clone(), welcome, true)))
    }
}

// ---------------------------------------------------------------------------
// Klien
// ---------------------------------------------------------------------------

/// Satu kejadian untuk ditampilkan.
#[wasm_bindgen(getter_with_clone)]
#[derive(Clone, Default)]
pub struct Event {
    /// `teks`, `file`, `tidak-sampai`, `ditolak`, `ditahan`, `daftar-lama`, `perangkat-baru`,
    /// `perangkat-dicabut`, `batal-terkirim`, `daftar-terlambat`, atau `masuk-antrean`.
    pub kind: String,
    pub from: String,
    /// Nomor pengirim dan nomor urut, untuk [`Client::forget`] dan [`Client::open_file`].
    pub id: String,
    pub text: Option<String>,
    /// Nama file yang sudah dibersihkan.
    pub name: Option<String>,
    pub size: f64,
    pub time: f64,
    pub count: f64,
}

fn event(kind: &str, from: &DeviceName) -> Event {
    Event { kind: kind.to_owned(), from: from.to_string(), ..Event::default() }
}

fn item_event(state: &State, item: Opened) -> Event {
    let unknown = DeviceName::clean("?");
    let from = state.name_of(&item.sender).unwrap_or(&unknown);
    let base = Event { id: format!("{}:{}", item.sender, item.seq.0), time: item.time.0 as f64, ..event("", from) };
    match item.content {
        Content::Text(text) => Event { kind: "teks".into(), text: Some(text.to_string()), ..base },
        Content::File(m) => Event { kind: "file".into(), name: Some(safe_name(&m.name)), size: m.size as f64, ..base },
    }
}

fn parse_id(id: &str) -> std::result::Result<(DeviceId, Seq), Error> {
    let (sender, seq) = id.split_once(':').ok_or(Error::BadValue)?;
    Ok((sender.parse()?, Seq(seq.parse().map_err(|_| Error::BadValue)?)))
}

fn received_events(state: &State, got: Received) -> Vec<Event> {
    let unknown = DeviceName::clean("?");
    match got {
        Received::Accepted { item, missing, older_list } => {
            let from = state.name_of(&item.sender).unwrap_or(&unknown).clone();
            let mut out = Vec::new();
            if missing > 0 {
                out.push(Event { count: missing as f64, ..event("tidak-sampai", &from) });
            }
            if older_list {
                out.push(event("daftar-lama", &from));
            }
            out.push(item_event(state, item));
            out
        }
        Received::Held { sender, claimed } => {
            let from = state.name_of(&sender).unwrap_or(&unknown);
            vec![Event { count: claimed.0 as f64, ..event("ditahan", from) }]
        }
        // Kiriman ulang itu wajar kalau ack-nya hilang di jalan.
        Received::Rejected(Error::Replay) => Vec::new(),
        Received::Rejected(_) => vec![event("ditolak", &unknown)],
    }
}

/// Item masuk kotak keluar; `count` adalah nomor urutnya.
fn queued_event(_: &State, seq: Seq) -> Vec<Event> {
    vec![Event { kind: "masuk-antrean".into(), count: seq.0 as f64, ..Event::default() }]
}

/// Perubahan yang **belum tersimpan**. JavaScript hanya bisa membaca [`Step::state`].
#[wasm_bindgen]
pub struct Step {
    bytes: Vec<u8>,
    state: State,
    events: Vec<Event>,
}

#[wasm_bindgen]
impl Step {
    /// Byte yang harus disimpan sebelum memanggil [`Client::saved`].
    #[wasm_bindgen(getter)]
    pub fn state(&self) -> Vec<u8> {
        self.bytes.clone()
    }
}

/// Menampung state yang akan disimpan JavaScript.
#[derive(Default)]
struct Outbox(Vec<u8>);

impl Storage for Outbox {
    type Error = std::convert::Infallible;
    fn save(&mut self, state: &State) -> std::result::Result<(), Self::Error> {
        self.0 = state.to_bytes();
        Ok(())
    }
}

/// Amplop yang menunggu dikirim.
#[wasm_bindgen(getter_with_clone)]
pub struct Outgoing {
    pub seq: u64,
    pub blob: Option<String>,
    pub raw: Vec<u8>,
}

#[wasm_bindgen(getter_with_clone)]
pub struct DeviceInfo {
    pub name: String,
    pub is_mac: bool,
    pub is_me: bool,
}

#[wasm_bindgen]
pub struct Client {
    me: Identity,
    state: State,
    gate: ListGate,
    /// Ada [`Step`] yang belum selesai.
    busy: bool,
}

impl Client {
    fn new(me: Identity, state: State) -> Client {
        Client { me, state, gate: ListGate::default(), busy: false }
    }

    fn free(&self) -> Result<()> {
        if self.busy { Err(JsError::new("langkah sebelumnya belum tersimpan")) } else { Ok(()) }
    }

    fn step<T>(&mut self, change: Change<T>, events: impl FnOnce(&State, T) -> Vec<Event>) -> Step {
        let mut out = Outbox::default();
        let Ok((state, value)) = change.commit(&mut out);
        let events = events(&state, value);
        self.busy = true;
        Step { bytes: out.0, state, events }
    }
}

#[wasm_bindgen]
impl Client {
    pub fn load(secret_key: &[u8], state: &[u8]) -> Result<Client> {
        Ok(Client::new(Identity::from_secret_bytes(secret_key)?, State::from_bytes(state)?))
    }

    /// Hanya untuk disimpan sekali, setelah bergabung.
    #[wasm_bindgen(js_name = secretKey)]
    pub fn secret_key(&self) -> Vec<u8> {
        self.me.to_secret_bytes().to_vec()
    }

    #[wasm_bindgen(js_name = stateBytes)]
    pub fn state_bytes(&self) -> Vec<u8> {
        self.state.to_bytes()
    }

    #[wasm_bindgen(getter)]
    pub fn relay(&self) -> String {
        self.state.relay().as_str().to_owned()
    }

    #[wasm_bindgen(getter, js_name = listVersion)]
    pub fn list_version(&self) -> u64 {
        self.state.list().version().0
    }

    pub fn devices(&self) -> Vec<DeviceInfo> {
        let mac = self.state.list().mac().id;
        let info = |d: &clip_core::list::Device| DeviceInfo {
            name: d.name.to_string(),
            is_mac: d.id == mac,
            is_me: d.id == self.state.my_id(),
        };
        self.state.list().iter().map(info).collect()
    }

    /// Jawaban untuk tantangan login. Selain 32 byte ditolak.
    pub fn login(&self, challenge: &[u8]) -> Result<Vec<u8>> {
        let challenge = challenge.try_into().map_err(|_| Error::BadValue)?;
        Ok(LoginProof::new(&self.me, self.state.my_id(), self.state.relay().host(), challenge)?.to_bytes())
    }

    /// State yang diusulkan `step` sudah tersimpan. Baru sekarang isinya keluar.
    pub fn saved(&mut self, step: Step) -> Vec<Event> {
        self.state = step.state;
        self.busy = false;
        step.events
    }

    /// Penyimpanan gagal: buang perubahannya. State lama tetap berlaku.
    pub fn discard(&mut self, step: Step) {
        drop(step);
        self.busy = false;
    }

    // --- Menerima ---

    pub fn receive(&mut self, now: f64, raw: &[u8]) -> Result<Step> {
        self.free()?;
        let change = self.state.receive(&self.me, time(now), raw);
        Ok(self.step(change, received_events))
    }

    #[wasm_bindgen(js_name = shouldFetchList)]
    pub fn should_fetch_list(&self, relay_says: u64, now: f64) -> bool {
        self.gate.should_fetch(&self.state, ListVersion(relay_says), time(now))
    }

    /// `undefined` kalau daftarnya ditolak; berikutnya baru boleh diambil 60 detik lagi. Melempar
    /// error kalau Mac sudah mencabut perangkat ini.
    #[wasm_bindgen(js_name = acceptList)]
    pub fn accept_list(&mut self, now: f64, raw: &[u8]) -> Result<Option<Step>> {
        self.free()?;
        match self.state.accept_list(&self.me, time(now), raw) {
            Ok(change) => Ok(Some(self.step(change, |state, list| {
                let mut out: Vec<Event> = Vec::new();
                out.extend(list.added.iter().map(|name| event("perangkat-baru", name)));
                out.extend(list.removed.iter().map(|name| event("perangkat-dicabut", name)));
                if list.unsent > 0 {
                    out.push(Event { kind: "batal-terkirim".into(), count: list.unsent as f64, ..Event::default() });
                }
                out.extend(list.released.into_iter().flat_map(|got| received_events(state, got)));
                out
            }))),
            Err(Error::Revoked) => Err(Error::Revoked.into()),
            Err(_) => {
                self.gate.rejected(time(now));
                Ok(None)
            }
        }
    }

    /// Item yang tersimpan, dibuka lagi setelah aplikasi dinyalakan.
    pub fn kept(&self) -> Vec<Event> {
        self.state.kept_items(&self.me).into_iter().map(|item| item_event(&self.state, item)).collect()
    }

    pub fn forget(&mut self, id: &str) -> Result<Step> {
        self.free()?;
        let (sender, seq) = parse_id(id)?;
        let change = self.state.forget(sender, seq);
        Ok(self.step(change, |_, ()| Vec::new()))
    }

    /// Klaim versi yang daftarnya belum datang juga setelah satu menit.
    pub fn overdue(&self, now: f64) -> Vec<Event> {
        let late = self.state.overdue_claims(time(now));
        late.iter().map(|c| Event { count: c.claimed.0 as f64, ..event("daftar-terlambat", &c.name) }).collect()
    }

    // --- Mengirim ---

    /// Kenapa belum boleh mengirim, atau `undefined` kalau boleh.
    #[wasm_bindgen(js_name = whyBlocked)]
    pub fn why_blocked(&self) -> Option<String> {
        self.state.ready_to_send().err().map(|e| e.to_string())
    }

    #[wasm_bindgen(js_name = sendText)]
    pub fn send_text(&mut self, now: f64, text: &str) -> Result<Step> {
        self.free()?;
        let change = self.state.send_text(&self.me, time(now), text)?;
        Ok(self.step(change, queued_event))
    }

    /// Kirim manifest untuk file yang sudah selesai diunggah.
    #[wasm_bindgen(js_name = sendFile)]
    pub fn send_file(&mut self, now: f64, file: &SealedUpload) -> Result<Step> {
        self.free()?;
        let change = self.state.send_file(&self.me, time(now), &file.manifest)?;
        Ok(self.step(change, queued_event))
    }

    #[wasm_bindgen(js_name = nextOutgoing)]
    pub fn next_outgoing(&self) -> Option<Outgoing> {
        let out = self.state.next_outgoing()?;
        Some(Outgoing { seq: out.seq().0, blob: out.blob().map(|id| id.to_string()), raw: out.raw().to_vec() })
    }

    pub fn delivered(&mut self, seq: u64) -> Result<Step> {
        self.free()?;
        let change = self.state.delivered(Seq(seq));
        Ok(self.step(change, |_, ()| Vec::new()))
    }

    // --- File ---

    /// Siapkan pembuka untuk satu file yang diterima. Kuncinya tetap di dalam WASM.
    #[wasm_bindgen(js_name = openFile)]
    pub fn open_file(&self, id: &str) -> Result<FileOpener> {
        let wanted = parse_id(id)?;
        let item = self.state.kept_items(&self.me).into_iter().find(|item| (item.sender, item.seq) == wanted);
        match item.map(|item| item.content) {
            Some(Content::File(m)) if m.size > MAX_WEB_FILE => {
                Err(JsError::new("file ini lebih besar dari 25 MB; ambil lewat Mac"))
            }
            Some(Content::File(m)) => Ok(FileOpener {
                blob: m.blob.to_string(),
                sealed_size: ciphertext_len(m.size) as f64,
                decryptor: Decryptor::new(&m),
            }),
            _ => Err(JsError::new("file ini sudah tidak ada")),
        }
    }
}

// ---------------------------------------------------------------------------
// File per chunk, supaya memori WASM tidak membesar seiring ukuran file
// ---------------------------------------------------------------------------

/// Enkripsi satu file dengan kunci baru. Unggahan yang diulang harus membuat objek baru.
#[wasm_bindgen]
pub struct FileSealer {
    encryptor: Encryptor,
}

#[wasm_bindgen]
impl FileSealer {
    #[wasm_bindgen(constructor)]
    pub fn new() -> Result<FileSealer> {
        Ok(FileSealer { encryptor: Encryptor::new()? })
    }

    /// Satu chunk penuh yang bukan terakhir.
    pub fn next(&mut self, chunk: &[u8]) -> Result<Vec<u8>> {
        Ok(self.encryptor.next(chunk)?)
    }

    /// Chunk terakhir, boleh pendek. Menghabiskan objek ini.
    pub fn last(self, chunk: &[u8], name: &str) -> Result<SealedUpload> {
        let (sealed, file): (Vec<u8>, SealedFile) = self.encryptor.last(chunk)?;
        Ok(SealedUpload { sealed, manifest: file.into_manifest(BlobId::random()?, name) })
    }
}

/// File yang sudah terenkripsi seluruhnya, siap diunggah.
#[wasm_bindgen]
pub struct SealedUpload {
    sealed: Vec<u8>,
    manifest: Manifest,
}

#[wasm_bindgen]
impl SealedUpload {
    /// Ciphertext chunk terakhir.
    #[wasm_bindgen(getter)]
    pub fn sealed(&self) -> Vec<u8> {
        self.sealed.clone()
    }

    #[wasm_bindgen(getter)]
    pub fn blob(&self) -> String {
        self.manifest.blob.to_string()
    }
}

#[wasm_bindgen]
pub struct FileOpener {
    blob: String,
    sealed_size: f64,
    decryptor: Decryptor,
}

#[wasm_bindgen]
impl FileOpener {
    #[wasm_bindgen(getter)]
    pub fn blob(&self) -> String {
        self.blob.clone()
    }

    /// Ukuran ciphertext yang dijanjikan manifest.
    #[wasm_bindgen(getter, js_name = sealedSize)]
    pub fn sealed_size(&self) -> f64 {
        self.sealed_size
    }

    pub fn next(&mut self, sealed: &[u8]) -> Result<Vec<u8>> {
        Ok(self.decryptor.next(sealed)?)
    }

    /// Chunk terakhir, lalu ukuran, lalu hash. File baru boleh ditawarkan kalau ini berhasil.
    pub fn last(self, sealed: &[u8]) -> Result<Vec<u8>> {
        Ok(self.decryptor.last(sealed)?)
    }
}
