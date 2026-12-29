//! Mac, iPhone, dan MatePad sungguhan (memakai kode `clip`), tersambung ke relay jahat.
#![allow(dead_code)]

use std::path::PathBuf;
use std::sync::atomic::Ordering::SeqCst;
use std::sync::{Arc, mpsc};
use std::time::{SystemTime, UNIX_EPOCH};

use clip_cli::{CliError, Client, Event, Profile, Relay, Session};
use clip_core::Error;
use clip_core::ids::{DeviceId, Time};
use clip_core::keys::Identity;
use clip_core::list::DeviceList;
use clip_evil::EvilRelay;

pub const TOKEN: &str = "token-pemasangan-untuk-test";

pub struct World {
    pub evil: EvilRelay,
    pub dir: tempfile::TempDir,
}

/// Kunci dan daftar satu perangkat, untuk berperan sebagai perangkat yang terinfeksi.
pub struct Infected {
    pub id: DeviceId,
    pub keys: Identity,
    pub list: DeviceList,
    pub session: Session,
}

pub fn now() -> Time {
    Time(SystemTime::now().duration_since(UNIX_EPOCH).unwrap().as_secs())
}

impl World {
    pub fn new() -> World {
        let dir = tempfile::tempdir().unwrap();
        let data = dir.path().join("relay");
        std::fs::create_dir_all(&data).unwrap();
        World { evil: EvilRelay::start(&data, TOKEN).unwrap(), dir }
    }

    pub fn profile(&self, name: &str) -> Profile {
        Profile::new(&self.dir.path().join("rumah"), name).unwrap()
    }

    /// Dua tingkat di dalam folder test, jadi `../../.zshrc` pun masih jatuh di dalamnya kalau
    /// `safe_name` sengaja dimatikan.
    pub fn downloads(&self, name: &str) -> PathBuf {
        let dir = self.dir.path().join("unduhan").join(name).join("masuk");
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    pub fn dress(&self, mut c: Client, name: &str) -> Client {
        c.set_downloads(self.downloads(name));
        let skew = self.evil.skew.clone();
        c.set_clock(move || Time(now().0 + skew.load(SeqCst)));
        c
    }

    pub fn mac(&self) -> Client {
        self.dress(Client::init(self.profile("macbook"), &self.evil.url(), TOKEN, "macbook").unwrap(), "macbook")
    }

    pub fn pair(&self, mac: &mut Client, name: &str) -> Client {
        let (qr_out, qr_in) = mpsc::channel::<String>();
        let (code_out, code_in) = mpsc::channel::<String>();
        let joined = std::thread::scope(|t| {
            let joiner = t.spawn(move || {
                let qr = qr_in.recv().unwrap();
                Client::join(self.profile(name), &qr, name, |c| code_out.send(c.to_string()).unwrap()).unwrap()
            });
            mac.pair(|qr| qr_out.send(qr.to_text().to_string()).unwrap(), |_| Ok(code_in.recv().unwrap())).unwrap();
            joiner.join().unwrap()
        });
        self.dress(joined, name)
    }

    /// Grup dengan dua perangkat.
    pub fn duo() -> (World, Client, Client) {
        let w = World::new();
        let mut mac = w.mac();
        let iphone = w.pair(&mut mac, "iphone");
        (w, mac, iphone)
    }

    /// Grup dengan tiga perangkat, semuanya sudah memegang daftar versi 3.
    pub fn trio() -> (World, Client, Client, Client) {
        let (w, mut mac, mut iphone) = World::duo();
        let matepad = w.pair(&mut mac, "matepad");
        drain(&mut iphone);
        assert_eq!(w.version("iphone"), 3);
        (w, mac, iphone, matepad)
    }

    pub fn id(&self, name: &str) -> DeviceId {
        self.profile(name).state().unwrap().my_id()
    }

    pub fn version(&self, name: &str) -> u64 {
        self.profile(name).state().unwrap().list().version().0
    }

    pub fn infected(&self, name: &str) -> Infected {
        let profile = self.profile(name);
        let state = profile.state().unwrap();
        let session =
            Session::new(Relay::new(state.relay().clone()), Arc::new(profile.identity().unwrap()), state.my_id());
        Infected { id: state.my_id(), keys: profile.identity().unwrap(), list: state.list().clone(), session }
    }

    /// Alasan penolakan yang tercatat di log satu perangkat, sesuai urutan.
    pub fn reasons(&self, name: &str) -> Vec<String> {
        let log = std::fs::read_to_string(self.dir.path().join("rumah").join(name).join("log")).unwrap_or_default();
        log.lines().filter_map(|l| Some(l.split_once(": ")?.1.to_owned())).collect()
    }

    /// Satu-satunya alasan yang tercatat harus `why`.
    #[track_caller]
    pub fn assert_only_reason(&self, name: &str, why: Error) {
        let reasons = self.reasons(name);
        assert!(!reasons.is_empty(), "tidak ada yang ditolak");
        assert!(reasons.iter().all(|r| *r == why.to_string()), "mengharapkan \"{why}\", tercatat {reasons:?}");
    }

    #[track_caller]
    pub fn assert_only_reason_is_replay(&self, name: &str) {
        let reasons = self.reasons(name);
        assert!(!reasons.is_empty() && reasons.iter().all(|r| r == "kiriman ulang"), "{reasons:?}");
    }

    pub fn file(&self, name: &str, data: &[u8]) -> PathBuf {
        let path = self.dir.path().join(name);
        std::fs::write(&path, data).unwrap();
        path
    }

    pub fn files_of(&self, name: &str) -> Vec<String> {
        let entries = std::fs::read_dir(self.downloads(name)).unwrap();
        entries.map(|e| e.unwrap().file_name().into_string().unwrap()).collect()
    }
}

pub fn try_drain(c: &mut Client) -> Result<Vec<Event>, CliError> {
    let mut rounds = 0;
    while c.poll(Some(0))? {
        rounds += 1;
        assert!(rounds < 3000, "antreannya tidak pernah habis: ada amplop yang tidak di-ack");
    }
    c.download_pending()?;
    Ok(c.take_events())
}

#[track_caller]
pub fn drain(c: &mut Client) -> Vec<Event> {
    try_drain(c).unwrap()
}

pub fn texts(events: &[Event]) -> Vec<String> {
    let text = |e: &Event| if let Event::Text { text, .. } = e { Some(text.to_string()) } else { None };
    events.iter().filter_map(text).collect()
}

pub fn rejected(events: &[Event]) -> usize {
    events.iter().filter(|e| matches!(e, Event::Rejected)).count()
}

pub fn missing(events: &[Event]) -> Vec<u64> {
    let count = |e: &Event| if let Event::Missing { count, .. } = e { Some(*count) } else { None };
    events.iter().filter_map(count).collect()
}

pub fn contains(haystack: &[u8], needle: &[u8]) -> bool {
    let Some(first) = needle.first() else { return true };
    let starts = haystack.iter().enumerate().filter(|(_, b)| *b == first);
    starts.into_iter().any(|(at, _)| haystack[at..].starts_with(needle))
}
