//! Satu relay lokal dan beberapa profil, seperti di laptop sungguhan.
#![allow(dead_code)]

use std::path::{Path, PathBuf};
use std::process::{Child, Command, Output, Stdio};
use std::sync::atomic::{AtomicU64, Ordering::SeqCst};
use std::sync::{Arc, mpsc};
use std::time::{Duration, Instant};

use clip_cli::{CliError, Client, Event, Profile, Relay, Session};
use clip_core::ids::Time;
use clip_relay::{Background, Config, SqliteStore};

pub const TOKEN: &str = "token-pemasangan-untuk-test";

pub struct World {
    pub relay: Option<Background>,
    pub dir: tempfile::TempDir,
    /// Tambahan detik di atas jam sungguhan, untuk relay dan semua klien sekaligus.
    pub skew: Arc<AtomicU64>,
    pub port: u16,
    wrap: fn(axum::Router) -> axum::Router,
}

impl World {
    pub fn new() -> World {
        World::wrapped(|router| router)
    }

    /// Dengan sesuatu yang disisipkan di depan relay.
    pub fn wrapped(wrap: fn(axum::Router) -> axum::Router) -> World {
        let mut w = World { relay: None, dir: tempfile::tempdir().unwrap(), skew: Arc::default(), port: 0, wrap };
        w.relay_up();
        w
    }

    pub fn relay_up(&mut self) {
        let data = self.dir.path().join("relay");
        std::fs::create_dir_all(&data).unwrap();
        let mut config = Config::new(TOKEN.into(), data.clone());
        let (real, skew) = (config.clock.clone(), self.skew.clone());
        config.clock = Arc::new(move || Time(real().0 + skew.load(SeqCst)));
        config.limits.long_poll = Duration::from_millis(300);
        let store = SqliteStore::open(&data.join("relay.db")).unwrap();
        let relay = Background::start_wrapped(("127.0.0.1", self.port), config, Box::new(store), self.wrap).unwrap();
        self.port = relay.port();
        self.relay = Some(relay);
    }

    pub fn relay_down(&mut self) {
        self.relay = None;
    }

    /// Hapus salinan daftar perangkat dari basis data relay yang sedang mati.
    pub fn forget_list(&self) {
        let db = rusqlite::Connection::open(self.dir.path().join("relay/relay.db")).unwrap();
        assert_eq!(db.execute("DELETE FROM daftar", []).unwrap(), 1);
    }

    /// Sambungan langsung ke relay dengan kunci satu profil, untuk mengirim yang tidak akan pernah
    /// dikirim klien jujur.
    pub fn raw_session(&self, name: &str) -> Session {
        let profile = self.profile(name);
        let state = profile.state().unwrap();
        Session::new(Relay::new(state.relay().clone()), Arc::new(profile.identity().unwrap()), state.my_id())
    }

    pub fn url(&self) -> String {
        format!("http://127.0.0.1:{}", self.port)
    }

    pub fn home(&self) -> PathBuf {
        self.dir.path().join("rumah")
    }

    pub fn profile(&self, name: &str) -> Profile {
        Profile::new(&self.home(), name).unwrap()
    }

    pub fn downloads(&self, name: &str) -> PathBuf {
        let dir = self.dir.path().join(format!("unduhan-{name}"));
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    /// Klien untuk profil yang sudah ada. Setiap panggilan seperti proses baru.
    pub fn client(&self, name: &str) -> Client {
        let mut c = Client::open(self.profile(name)).unwrap();
        self.dress(&mut c, name);
        c
    }

    fn dress(&self, c: &mut Client, name: &str) {
        c.set_downloads(self.downloads(name));
        let skew = self.skew.clone();
        let real = || std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_secs();
        c.set_clock(move || Time(real() + skew.load(SeqCst)));
    }

    pub fn init(&self, name: &str) -> Client {
        let mut c = Client::init(self.profile(name), &self.url(), TOKEN, name).unwrap();
        self.dress(&mut c, name);
        c
    }

    /// Pasangkan perangkat baru: Mac di satu thread, perangkat baru di thread lain, dan "mata
    /// pengguna" adalah dua saluran di antaranya.
    pub fn pair(&self, mac: &mut Client, name: &str) -> Client {
        let (qr_out, qr_in) = mpsc::channel::<String>();
        let (code_out, code_in) = mpsc::channel::<String>();
        let mut joined = std::thread::scope(|t| {
            let joiner = t.spawn(move || {
                let qr = qr_in.recv().unwrap();
                Client::join(self.profile(name), &qr, name, |code| code_out.send(code.to_string()).unwrap()).unwrap()
            });
            mac.pair(|qr| qr_out.send(qr.to_text().to_string()).unwrap(), |_| Ok(code_in.recv().unwrap())).unwrap();
            joiner.join().unwrap()
        });
        self.dress(&mut joined, name);
        joined
    }

    /// Mac `a` dan perangkat `b`, sudah berpasangan.
    pub fn two(&self) -> (Client, Client) {
        let mut a = self.init("a");
        let b = self.pair(&mut a, "b");
        (a, b)
    }
}

/// Ambil semua yang ada di antrean tanpa menunggu, lalu unduh file-nya.
pub fn try_drain(c: &mut Client) -> Result<Vec<Event>, CliError> {
    while c.poll(Some(0))? {}
    c.download_pending()?;
    Ok(c.take_events())
}

pub fn drain(c: &mut Client) -> Vec<Event> {
    try_drain(c).unwrap()
}

pub fn texts(events: &[Event]) -> Vec<String> {
    events
        .iter()
        .filter_map(|e| match e {
            Event::Text { text, .. } => Some(text.to_string()),
            _ => None,
        })
        .collect()
}

pub fn files(events: &[Event]) -> Vec<PathBuf> {
    events
        .iter()
        .filter_map(|e| match e {
            Event::File { path, .. } => Some(path.clone()),
            _ => None,
        })
        .collect()
}

/// Kejadian yang seharusnya tidak muncul di jalur normal.
pub fn alarms(events: &[Event]) -> Vec<String> {
    events
        .iter()
        .filter(|e| {
            matches!(
                e,
                Event::Missing { .. }
                    | Event::Rejected
                    | Event::Held { .. }
                    | Event::FileFailed { .. }
                    | Event::OlderList { .. }
            )
        })
        .map(|e| format!("{e:?}"))
        .collect()
}

pub fn names_in(dir: &Path) -> Vec<String> {
    let mut names: Vec<_> =
        std::fs::read_dir(dir).unwrap().map(|e| e.unwrap().file_name().into_string().unwrap()).collect();
    names.sort();
    names
}

// Program `clip` sebagai proses sungguhan, dengan berkas sebagai clipboard.

pub fn clip(w: &World, profile: &str) -> Command {
    let mut cmd = Command::new(env!("CARGO_BIN_EXE_clip"));
    cmd.env("CLIP_HOME", w.home())
        .env("CLIP_CLIPBOARD_FILE", w.dir.path().join(format!("clipboard-{profile}")))
        .env_remove("CLIP_PROFILE")
        .args(["--profile", profile]);
    cmd
}

pub fn run(cmd: &mut Command) -> Output {
    cmd.stdin(Stdio::null()).output().unwrap()
}

pub fn stdout(out: &Output) -> String {
    String::from_utf8_lossy(&out.stdout).into_owned()
}

pub fn clipboard(w: &World, profile: &str) -> Option<String> {
    std::fs::read_to_string(w.dir.path().join(format!("clipboard-{profile}"))).ok()
}

pub fn eventually(what: &str, mut check: impl FnMut() -> bool) {
    let started = Instant::now();
    while !check() {
        assert!(started.elapsed() < Duration::from_secs(10), "tidak terjadi: {what}");
        std::thread::sleep(Duration::from_millis(20));
    }
}

pub struct Killed(pub Child);
impl Drop for Killed {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}
