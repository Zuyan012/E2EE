//! Relay jahat: relay yang sama, dengan satu sakelar ([`Trick`]) untuk tiap ulah di laporan.
//!
//! Ia berdiri di depan `clip-relay` dan mengubah permintaan serta jawaban yang lewat. Yang ia tahu
//! hanya yang diketahui relay asli: byte yang lewat, nomor perangkat, dan public key di ACL.
//! Test yang memberinya kunci tidak membuktikan apa pun. Kalau sebuah ulah butuh perangkat yang
//! terinfeksi atau foto QR, kunci dan foto itu dipegang test-nya, bukan relay ini.

#![forbid(unsafe_code)]

use std::collections::{HashMap, VecDeque};
use std::path::Path;
use std::sync::atomic::{AtomicU64, Ordering::SeqCst};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::Duration;

use axum::Router;
use axum::body::{Body, Bytes, to_bytes};
use axum::extract::{Request, State};
use axum::http::{Method, StatusCode, Uri, header};
use axum::middleware::{Next, from_fn_with_state};
use axum::response::{IntoResponse, Response};
use clip_core::auth::LoginProof;
use clip_core::codec::Decode;
use clip_core::ids::{DeviceId, RoomId, Time};
use clip_relay::{Background, Config, MemStore};

/// Ukuran satu chunk file setelah dienkripsi. Relay bisa menghitungnya sendiri dari laporan.
const SEALED_CHUNK: usize = 64 * 1024 + 16;

type Forge = Arc<dyn Fn(&[u8]) -> Vec<u8> + Send + Sync>;

/// Ulah yang bisa dinyalakan. Komentarnya mengutip baris tabel di bagian "Uji serangan".
#[derive(Clone)]
pub enum Trick {
    /// Mengubah satu bit di posisi mana pun.
    FlipBit(usize),
    /// Memotong byte dari ujung amplop.
    Cut(usize),
    /// Menambah byte di ujung amplop.
    Pad(usize),
    /// Mengirim ulang amplop lama: setiap amplop diserahkan sebanyak ini.
    Repeat(usize),
    /// Menukar urutan dua amplop yang berdekatan.
    SwapPairs,
    /// Membuang amplop, dihitung sejak sakelar ini dinyalakan: lewatkan `skip`, buang `count`.
    Drop { skip: usize, count: usize },
    /// Menahan semua item untuk sementara.
    HoldItems,
    /// Menyembunyikan daftar baru dari satu perangkat, sambil tetap meneruskan item.
    HideList { from: DeviceId, pretend: u64 },
    /// Memberi daftar buatan sendiri: yang lama, yang rusak, atau yang bukan dari Mac.
    ServeList { version: u64, raw: Vec<u8> },
    /// Tantangan login pilihan relay.
    Challenge(Vec<u8>),
    /// Mengabaikan pencabutan: yang dicabut tetap boleh login.
    IgnoreAcl,
    /// Memindahkan pesan pairing dari satu ruang ke ruang lain.
    MoveRoom { from: RoomId, to: RoomId },
    /// Menjawab pesan pairing pertama sebagai Mac palsu.
    FakeMac(Forge),
    /// Menutup semua ruang pairing sebelum waktunya. Relay selalu bisa menggagalkan pairing.
    CloseRooms,
    /// Mengubah file yang diunduh.
    Blob(BlobTrick),
    /// Membanjiri klien dengan satu amplop sebesar ini.
    Flood { bytes: u64 },
}

#[derive(Clone)]
pub enum BlobTrick {
    CutLastByte,
    DropLastChunk,
    DropFirstChunk,
    SwapChunks,
    RepeatChunk,
    AddBytes,
    /// Mengganti seluruh isinya.
    Replace(Vec<u8>),
}

#[derive(Default)]
struct Known {
    tricks: Vec<Trick>,
    /// Token login milik siapa. Relay asli juga tahu ini.
    tokens: HashMap<String, DeviceId>,
    /// Antrean yang dikendalikan sepenuhnya oleh relay jahat.
    queues: HashMap<DeviceId, VecDeque<(u64, Vec<u8>)>>,
    held: HashMap<DeviceId, Vec<Vec<u8>>>,
    list_version: u64,
    next_id: u64,
    /// Berapa amplop yang sudah dilihat ulah `Drop`.
    counted: usize,
    items: Vec<Vec<u8>>,
    lists: Vec<Vec<u8>>,
    proofs: Vec<LoginProof>,
    messages: HashMap<(RoomId, usize), Vec<u8>>,
    calls: HashMap<String, usize>,
    /// Semua byte yang pernah lewat: jalur, header, dan isi, ke dua arah.
    traffic: Vec<u8>,
}

#[derive(Default)]
struct Brain(Mutex<Known>);

impl Brain {
    fn lock(&self) -> MutexGuard<'_, Known> {
        self.0.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

pub struct EvilRelay {
    relay: Background,
    brain: Arc<Brain>,
    /// Detik tambahan di atas jam sungguhan.
    pub skew: Arc<AtomicU64>,
}

impl EvilRelay {
    pub fn start(data_dir: &Path, install_token: &str) -> std::io::Result<EvilRelay> {
        let mut config = Config::new(install_token.to_owned(), data_dir.to_owned());
        // Relay jahat tidak menutup ruang pairing setelah dua menit. Mac harus menolaknya sendiri.
        config.limits.room_ttl = 24 * 3600;
        config.limits.long_poll = Duration::from_millis(200);
        let skew = Arc::new(AtomicU64::new(0));
        let (real, extra) = (config.clock.clone(), skew.clone());
        config.clock = Arc::new(move || Time(real().0 + extra.load(SeqCst)));

        let brain = Arc::new(Brain::default());
        let layer = from_fn_with_state(brain.clone(), meddle);
        // Relay asli menjadi layanan di belakang router kosong, supaya penyela bisa mengganti alamat
        // permintaan sebelum jalurnya dipilih.
        let wrap = |inner: Router| Router::new().fallback_service(inner).layer(layer);
        let relay = Background::start_wrapped("127.0.0.1:0", config, Box::new(MemStore::default()), wrap)?;
        Ok(EvilRelay { relay, brain, skew })
    }

    pub fn url(&self) -> String {
        format!("http://127.0.0.1:{}", self.relay.port())
    }

    /// Nyalakan satu sakelar. Beberapa ulah boleh menyala bersamaan.
    pub fn on(&self, trick: Trick) {
        let mut k = self.brain.lock();
        k.counted = 0;
        k.tricks.push(trick);
    }

    /// Matikan semua sakelar. Item yang ditahan kembali ke antrean.
    pub fn off(&self) {
        let mut k = self.brain.lock();
        k.tricks.clear();
        for (device, raws) in std::mem::take(&mut k.held) {
            raws.into_iter().for_each(|raw| k.enqueue(device, raw));
        }
    }

    /// Taruh amplop buatan di ujung depan antrean satu perangkat.
    pub fn inject(&self, device: DeviceId, raw: Vec<u8>) {
        let mut k = self.brain.lock();
        let id = k.new_id();
        k.queues.entry(device).or_default().push_front((id, raw));
    }

    /// Semua item yang pernah lewat, sesuai urutan datangnya.
    pub fn items(&self) -> Vec<Vec<u8>> {
        self.brain.lock().items.clone()
    }

    /// Semua daftar perangkat yang pernah diunggah.
    pub fn lists(&self) -> Vec<Vec<u8>> {
        self.brain.lock().lists.clone()
    }

    /// Semua bukti login yang pernah diterima.
    pub fn proofs(&self) -> Vec<LoginProof> {
        self.brain.lock().proofs.clone()
    }

    pub fn traffic(&self) -> Vec<u8> {
        self.brain.lock().traffic.clone()
    }

    /// Berapa kali satu jalur dipanggil, misalnya `GET /v1/list`.
    pub fn calls(&self, route: &str) -> usize {
        self.brain.lock().calls.get(route).copied().unwrap_or(0)
    }
}

impl Known {
    fn new_id(&mut self) -> u64 {
        self.next_id += 1;
        self.next_id
    }

    fn enqueue(&mut self, device: DeviceId, raw: Vec<u8>) {
        let id = self.new_id();
        self.queues.entry(device).or_default().push_back((id, raw));
    }

    fn find<T>(&self, pick: impl FnMut(&Trick) -> Option<T>) -> Option<T> {
        self.tricks.iter().find_map(pick)
    }

    /// Terapkan semua ulah antrean pada satu amplop yang baru datang.
    fn arrive(&mut self, device: DeviceId, raw: Vec<u8>) {
        let mut copies = vec![raw];
        for trick in self.tricks.clone() {
            match trick {
                Trick::FlipBit(bit) => copies.iter_mut().for_each(|raw| {
                    let at = bit % (raw.len() * 8);
                    raw[at / 8] ^= 1 << (at % 8);
                }),
                Trick::Cut(n) => copies.iter_mut().for_each(|raw| raw.truncate(raw.len().saturating_sub(n))),
                Trick::Pad(n) => copies.iter_mut().for_each(|raw| raw.extend(vec![0; n])),
                Trick::Repeat(n) => copies = copies.iter().flat_map(|raw| vec![raw.clone(); n]).collect(),
                Trick::Drop { skip, count } => {
                    self.counted += 1;
                    if (skip + 1..=skip + count).contains(&self.counted) {
                        copies.clear();
                    }
                }
                Trick::HoldItems => self.held.entry(device).or_default().append(&mut copies),
                _ => {}
            }
        }
        copies.into_iter().for_each(|raw| self.enqueue(device, raw));
        let queue = self.queues.entry(device).or_default();
        if self.tricks.iter().any(|t| matches!(t, Trick::SwapPairs))
            && queue.len() >= 2
            && queue.len().is_multiple_of(2)
        {
            let last = queue.len() - 1;
            queue.swap(last - 1, last);
        }
    }
}

fn tamper(blob: Vec<u8>, trick: &BlobTrick) -> Vec<u8> {
    let mut chunks: Vec<&[u8]> = blob.chunks(SEALED_CHUNK).collect();
    match trick {
        BlobTrick::CutLastByte => return blob[..blob.len() - 1].to_vec(),
        BlobTrick::AddBytes => return [blob.as_slice(), &[0; 100]].concat(),
        BlobTrick::Replace(other) => return other.clone(),
        BlobTrick::DropLastChunk => drop(chunks.pop()),
        BlobTrick::DropFirstChunk => drop(chunks.remove(0)),
        BlobTrick::SwapChunks => chunks.swap(0, 1),
        BlobTrick::RepeatChunk => chunks.insert(1, chunks[0]),
    }
    chunks.concat()
}

fn token(req: &Request) -> Option<String> {
    let value = req.headers().get(header::AUTHORIZATION)?.to_str().ok()?;
    value.strip_prefix("Bearer ").map(str::to_owned)
}

fn query(uri: &Uri, name: &str) -> Option<u64> {
    uri.query()?.split('&').find_map(|pair| pair.strip_prefix(name)?.strip_prefix('=')?.parse().ok())
}

async fn read(body: Body) -> Bytes {
    to_bytes(body, usize::MAX).await.unwrap_or_default()
}

/// Kosongkan antrean relay asli ke antrean relay jahat, dan kembalikan versi daftarnya.
async fn take_over(next: &Next, token: &str) -> Result<(u64, Vec<Vec<u8>>), Response> {
    let ask = |method: Method, path: String| {
        let req = Request::builder().method(method).uri(path).header(header::AUTHORIZATION, format!("Bearer {token}"));
        next.clone().run(req.body(Body::empty()).expect("permintaannya konstan"))
    };
    let number = |res: &Response, name: &str| -> u64 {
        res.headers().get(name).and_then(|v| v.to_str().ok()?.parse().ok()).unwrap_or(0)
    };
    let mut taken = Vec::new();
    loop {
        let res = ask(Method::GET, "/v1/inbox?wait=0".into()).await;
        let version = number(&res, "x-clip-list-version");
        match res.status() {
            StatusCode::OK => {
                let id = number(&res, "x-clip-id");
                taken.push(read(res.into_body()).await.to_vec());
                ask(Method::POST, format!("/v1/ack?id={id}")).await;
            }
            StatusCode::NO_CONTENT => return Ok((version, taken)),
            _ => return Err(res),
        }
    }
}

/// Setiap permintaan lewat di sini.
async fn meddle(State(brain): State<Arc<Brain>>, req: Request, next: Next) -> Response {
    let (method, path) = (req.method().clone(), req.uri().path().to_owned());
    let route = format!("{method} {path}");
    let uri = req.uri().clone();
    let (parts, body) = req.into_parts();
    let body = read(body).await;
    {
        let mut k = brain.lock();
        *k.calls.entry(route.clone()).or_default() += 1;
        k.traffic.extend(format!("{method} {uri} {:?}\n", parts.headers).bytes());
        k.traffic.extend_from_slice(&body);
    }
    let req = Request::from_parts(parts, Body::from(body.clone()));
    let res = act(&brain, &route, &uri, req, &body, next).await;

    let (parts, body) = res.into_parts();
    // Jawaban banjir tidak direkam, karena panjangnya sengaja tidak masuk akal.
    if parts.headers.contains_key("x-clip-flood") {
        return Response::from_parts(parts, body);
    }
    let body = read(body).await;
    let mut k = brain.lock();
    k.traffic.extend(format!("{} {:?}\n", parts.status, parts.headers).bytes());
    k.traffic.extend_from_slice(&body);
    Response::from_parts(parts, Body::from(body))
}

async fn act(brain: &Brain, route: &str, uri: &Uri, req: Request, body: &[u8], next: Next) -> Response {
    let who = token(&req).and_then(|t| Some((brain.lock().tokens.get(&t).copied()?, t)));
    match (route, who) {
        ("GET /v1/login", _) => {
            let chosen = brain.lock().find(|t| if let Trick::Challenge(raw) = t { Some(raw.clone()) } else { None });
            match chosen {
                Some(raw) => raw.into_response(),
                None => next.run(req).await,
            }
        }
        ("POST /v1/login", _) => {
            let proof = LoginProof::from_bytes(body).ok();
            let res = next.run(req).await;
            let (parts, answer) = res.into_parts();
            let answer = read(answer).await;
            let mut k = brain.lock();
            if let Some(proof) = proof {
                if parts.status == StatusCode::OK {
                    k.tokens.insert(String::from_utf8_lossy(&answer).into_owned(), proof.device);
                }
                k.proofs.push(proof);
            }
            Response::from_parts(parts, Body::from(answer))
        }
        ("PUT /v1/acl", _) if brain.lock().tricks.iter().any(|t| matches!(t, Trick::IgnoreAcl)) => {
            StatusCode::NO_CONTENT.into_response()
        }
        ("POST /v1/items", _) => {
            brain.lock().items.push(body.to_vec());
            next.run(req).await
        }
        ("PUT /v1/list", _) => {
            brain.lock().lists.push(body.to_vec());
            next.run(req).await
        }
        ("GET /v1/inbox", Some((device, token))) => inbox(brain, device, &token, uri, next).await,
        ("POST /v1/ack", Some((device, _))) => {
            let id = query(uri, "id");
            let mut k = brain.lock();
            k.queues.entry(device).or_default().retain(|(have, _)| Some(*have) != id);
            StatusCode::NO_CONTENT.into_response()
        }
        ("GET /v1/list", Some((device, _))) => {
            let (hidden, served) = {
                let k = brain.lock();
                (k.hidden_from(device), k.served_list())
            };
            match (hidden, served) {
                (Some(version), _) => {
                    (StatusCode::NO_CONTENT, [("x-clip-list-version", version.to_string())]).into_response()
                }
                (_, Some((version, raw))) => ([("x-clip-list-version", version.to_string())], raw).into_response(),
                _ => next.run(req).await,
            }
        }
        _ if route.starts_with("GET /v1/blob/") => {
            let trick = brain.lock().find(|t| if let Trick::Blob(b) = t { Some(b.clone()) } else { None });
            let res = next.run(req).await;
            match trick {
                Some(trick) if res.status() == StatusCode::OK => {
                    tamper(read(res.into_body()).await.to_vec(), &trick).into_response()
                }
                _ => res,
            }
        }
        _ if route.contains(" /v1/pair/") => pairing(brain, uri, req, body, next).await,
        _ => next.run(req).await,
    }
}

impl Known {
    fn hidden_from(&self, device: DeviceId) -> Option<u64> {
        self.find(|t| match t {
            Trick::HideList { from, pretend } if *from == device => Some(*pretend),
            _ => None,
        })
    }

    fn served_list(&self) -> Option<(u64, Vec<u8>)> {
        self.find(|t| if let Trick::ServeList { version, raw } = t { Some((*version, raw.clone())) } else { None })
    }
}

async fn inbox(brain: &Brain, device: DeviceId, token: &str, uri: &Uri, next: Next) -> Response {
    let flood = brain.lock().find(|t| if let Trick::Flood { bytes } = t { Some(*bytes) } else { None });
    if let Some(bytes) = flood {
        // Satu potongan 64 KiB yang sama, dikirim berulang-ulang.
        static ZEROS: [u8; 65_536] = [0; 65_536];
        let chunks = (0..bytes.div_ceil(65_536)).map(|_| Ok::<_, std::io::Error>(Bytes::from_static(&ZEROS)));
        let id = brain.lock().new_id();
        let headers =
            [("x-clip-list-version", "0".to_owned()), ("x-clip-id", id.to_string()), ("x-clip-flood", "1".to_owned())];
        return (headers, Body::from_stream(futures_util::stream::iter(chunks))).into_response();
    }
    let (version, arrived) = match take_over(&next, token).await {
        Ok(taken) => taken,
        Err(res) => return res,
    };
    let (version, front) = {
        let mut k = brain.lock();
        k.list_version = version;
        arrived.into_iter().for_each(|raw| k.arrive(device, raw));
        let shown = k.hidden_from(device).or_else(|| k.served_list().map(|(v, _)| v)).unwrap_or(version);
        (shown, k.queues.entry(device).or_default().front().cloned())
    };
    let version = ("x-clip-list-version", version.to_string());
    match front {
        Some((id, raw)) => ([version, ("x-clip-id", id.to_string())], raw).into_response(),
        None => {
            if query(uri, "wait") != Some(0) {
                tokio::time::sleep(Duration::from_millis(50)).await;
            }
            (StatusCode::NO_CONTENT, [version]).into_response()
        }
    }
}

async fn pairing(brain: &Brain, uri: &Uri, req: Request, body: &[u8], next: Next) -> Response {
    let room: Option<RoomId> = uri.path().rsplit('/').next().and_then(|r| r.parse().ok());
    let slot = query(uri, "n").unwrap_or(0) as usize;
    let Some(room) = room else { return next.run(req).await };
    if req.method() == Method::POST {
        brain.lock().messages.insert((room, slot), body.to_vec());
    }
    let (closed, moved, forge) = {
        let k = brain.lock();
        let closed = k.tricks.iter().any(|t| matches!(t, Trick::CloseRooms));
        let moved = k.find(|t| match t {
            Trick::MoveRoom { from, to } if *from == room => Some(*to),
            _ => None,
        });
        (closed, moved, k.find(|t| if let Trick::FakeMac(f) = t { Some(f.clone()) } else { None }))
    };
    if closed {
        return StatusCode::NOT_FOUND.into_response();
    }
    if let Some(forge) = forge.filter(|_| req.method() == Method::GET && slot == 1) {
        let hello = brain.lock().messages.get(&(room, 0)).cloned().unwrap_or_default();
        return forge(&hello).into_response();
    }
    if let Some(to) = moved {
        let (mut parts, body) = req.into_parts();
        let path = uri.to_string().replace(&room.to_string(), &to.to_string());
        parts.uri = path.parse().unwrap_or(parts.uri);
        return next.run(Request::from_parts(parts, body)).await;
    }
    next.run(req).await
}
