//! Relay clip-sync: menyimpan ciphertext sampai diambil penerimanya, dan tidak punya kunci apa pun.
//!
//! Klien menganggap relay ini jahat. Jadi semua pemeriksaan di sini hanya untuk ketertiban (siapa
//! boleh menaruh apa, dan berapa banyak), bukan untuk kerahasiaan.

#![forbid(unsafe_code)]

mod api;
mod blobs;
mod sessions;
mod sqlite;
mod store;

use std::future::Future;
use std::net::{TcpListener, ToSocketAddrs};
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering::SeqCst};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use axum::Router;
use clip_core::ids::Time;
use tokio::sync::{Notify, oneshot};
use tokio::time::Instant;

pub use sqlite::SqliteStore;
pub use store::{Blob, Group, MemStore, Member, NewItem, Pushed, Store, StoreError};

const HOUR: u64 = 3600;
const MIB: u64 = 1024 * 1024;

#[derive(Clone, Debug)]
pub struct Limits {
    /// Amplop per antrean.
    pub queue: usize,
    pub item_ttl: u64,
    pub blob_max: u64,
    pub blob_quota: u64,
    pub blob_ttl: u64,
    /// Blob yang belum diklaim item mana pun hanya hidup selama ini.
    pub blob_claim: u64,
    pub token_ttl: u64,
    pub challenge_ttl: u64,
    pub room_ttl: u64,
    pub long_poll: Duration,
    /// Unggahan yang tidak mengirim apa pun selama ini dianggap putus, supaya kuotanya lepas.
    pub upload_idle: Duration,
}

impl Default for Limits {
    fn default() -> Self {
        Limits {
            queue: 200,
            item_ttl: 24 * HOUR,
            blob_max: 101 * MIB,
            blob_quota: 500 * MIB,
            blob_ttl: 25 * HOUR,
            blob_claim: 15 * 60,
            token_ttl: 15 * 60,
            challenge_ttl: 60,
            room_ttl: 120,
            long_poll: Duration::from_secs(25),
            upload_idle: Duration::from_secs(30),
        }
    }
}

pub type Clock = Arc<dyn Fn() -> Time + Send + Sync>;

pub struct Config {
    /// Nama host relay ini menurut klien, misalnya `relay.example`. Ikut diperiksa saat login.
    /// Kosong berarti memakai alamat lokal yang didengarkan.
    pub host: String,
    /// Dibutuhkan sekali untuk mendaftarkan Mac.
    pub install_token: String,
    pub data_dir: PathBuf,
    /// Alamat PWA, misalnya `https://clip.example`. Satu-satunya asal yang diizinkan CORS.
    pub allowed_origin: Option<String>,
    pub limits: Limits,
    pub clock: Clock,
}

impl Config {
    pub fn new(install_token: String, data_dir: PathBuf) -> Self {
        let clock = || Time(SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_secs()));
        Config {
            host: String::new(),
            install_token,
            data_dir,
            allowed_origin: None,
            limits: Limits::default(),
            clock: Arc::new(clock),
        }
    }
}

/// Semua yang dipakai bersama oleh permintaan-permintaan yang berjalan serentak.
pub(crate) struct Shared {
    config: Config,
    store: Arc<Mutex<Box<dyn Store>>>,
    blobs: blobs::BlobDir,
    uploads: blobs::Uploads,
    sessions: Mutex<sessions::Sessions>,
    rooms: Mutex<sessions::Rooms>,
    /// Dibunyikan setiap kali ada item, daftar, atau pesan pairing baru.
    changed: Notify,
    closing: AtomicBool,
}

fn lock<T: ?Sized>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

impl Shared {
    fn now(&self) -> Time {
        (self.config.clock)()
    }

    fn sessions(&self) -> MutexGuard<'_, sessions::Sessions> {
        lock(&self.sessions)
    }

    fn rooms(&self) -> MutexGuard<'_, sessions::Rooms> {
        lock(&self.rooms)
    }

    fn deadline(&self, wait: Option<u64>) -> Instant {
        let max = self.config.limits.long_poll;
        Instant::now() + wait.map_or(max, |secs| Duration::from_secs(secs).min(max))
    }

    /// Satu-satunya jalan ke penyimpanan. Kuncinya diambil dan dilepas di dalam `work`, yang tidak
    /// bisa memuat `.await`, jadi satu klien lambat tidak bisa membekukan yang lain.
    async fn db<T: Send + 'static>(
        &self,
        work: impl FnOnce(&mut dyn Store) -> Result<T, StoreError> + Send + 'static,
    ) -> Result<T, StoreError> {
        let store = self.store.clone();
        tokio::task::spawn_blocking(move || work(lock(&store).as_mut())).await.map_err(|e| StoreError(e.to_string()))?
    }

    /// Hapus item dan blob yang kedaluwarsa.
    fn sweep(&self) -> Result<(), StoreError> {
        let mut store = lock(&self.store);
        store.expire(self.now())?.iter().for_each(|id| self.blobs.remove(id));
        Ok(())
    }

    async fn sweep_async(self: &Arc<Self>) -> Result<(), StoreError> {
        let shared = self.clone();
        tokio::task::spawn_blocking(move || shared.sweep()).await.map_err(|e| StoreError(e.to_string()))?
    }
}

pub struct Relay {
    shared: Arc<Shared>,
}

impl Relay {
    /// Siapkan relay, dan bersihkan sisa dari relay yang mati mendadak.
    pub fn new(config: Config, store: Box<dyn Store>) -> std::io::Result<Self> {
        let blobs = blobs::BlobDir::open(&config.data_dir)?;
        let known = store.all_blobs().map_err(|e| std::io::Error::other(e.0))?;
        blobs.clean(&known)?;
        let shared = Shared {
            config,
            store: Arc::new(Mutex::new(store)),
            blobs,
            uploads: Default::default(),
            sessions: Default::default(),
            rooms: Default::default(),
            changed: Notify::new(),
            closing: AtomicBool::new(false),
        };
        Ok(Relay { shared: Arc::new(shared) })
    }

    pub fn router(&self) -> Router {
        api::router(self.shared.clone())
    }

    /// Layani sampai `stop` selesai. Permintaan yang sedang menunggu item langsung dijawab.
    pub async fn serve(
        self,
        listener: TcpListener,
        stop: impl Future<Output = ()> + Send + 'static,
    ) -> std::io::Result<()> {
        listener.set_nonblocking(true)?;
        let listener = tokio::net::TcpListener::from_std(listener)?;
        let sweeper = tokio::spawn({
            let shared = self.shared.clone();
            async move {
                loop {
                    tokio::time::sleep(Duration::from_secs(60)).await;
                    if let Err(e) = shared.sweep_async().await {
                        tracing::error!("pembersihan gagal: {}", e.0);
                    }
                }
            }
        });
        let router = self.router();
        let shared = self.shared;
        let stop = async move {
            stop.await;
            shared.closing.store(true, SeqCst);
            shared.changed.notify_waiters();
        };
        let result = axum::serve(listener, router).with_graceful_shutdown(stop).await;
        sweeper.abort();
        result
    }
}

/// Relay yang berjalan di thread sendiri, untuk test. Berhenti saat nilainya dibuang.
pub struct Background {
    port: u16,
    shared: Arc<Shared>,
    stop: Option<oneshot::Sender<()>>,
    thread: Option<std::thread::JoinHandle<()>>,
}

impl Background {
    pub fn start(addr: impl ToSocketAddrs, config: Config, store: Box<dyn Store>) -> std::io::Result<Self> {
        Self::start_wrapped(addr, config, store, |router| router)
    }

    /// Seperti [`Background::start`], tetapi `wrap` boleh menyisipkan sesuatu di depan relay.
    /// Relay jahat memakainya untuk mengubah jawaban.
    pub fn start_wrapped(
        addr: impl ToSocketAddrs,
        mut config: Config,
        store: Box<dyn Store>,
        wrap: impl FnOnce(Router) -> Router,
    ) -> std::io::Result<Self> {
        let listener = TcpListener::bind(addr)?;
        let port = listener.local_addr()?.port();
        if config.host.is_empty() {
            config.host = format!("127.0.0.1:{port}");
        }
        let relay = Relay::new(config, store)?;
        let shared = relay.shared.clone();
        let router = wrap(relay.router());
        let (stop, stopped) = oneshot::channel::<()>();
        let runtime = tokio::runtime::Builder::new_multi_thread().worker_threads(2).enable_all().build()?;
        let thread = std::thread::spawn(move || {
            runtime.block_on(async {
                let Ok(listener) =
                    listener.set_nonblocking(true).and_then(|()| tokio::net::TcpListener::from_std(listener))
                else {
                    return;
                };
                // Berhenti mendadak, seperti relay yang mati: sambungan yang menggantung ikut diputus.
                tokio::select! {
                    _ = axum::serve(listener, router) => {}
                    _ = stopped => {}
                }
            });
            runtime.shutdown_timeout(Duration::from_millis(500));
        });
        Ok(Background { port, shared, stop: Some(stop), thread: Some(thread) })
    }

    pub fn port(&self) -> u16 {
        self.port
    }

    /// Jalankan pembersihan sekarang, tanpa menunggu satu menit.
    pub fn sweep(&self) {
        let _ = self.shared.sweep();
    }
}

impl Drop for Background {
    fn drop(&mut self) {
        drop(self.stop.take());
        if let Some(thread) = self.thread.take() {
            let _ = thread.join();
        }
    }
}
