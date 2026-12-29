//! Relay sungguhan di port acak, dengan jam yang bisa dimajukan.
#![allow(dead_code)]

use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering::SeqCst};
use std::time::Duration;

use clip_core::auth::{Acl, LoginProof};
use clip_core::codec::Encode;
use clip_core::ids::{BlobId, DeviceId, Seq, Time};
use clip_core::item::seal_text;
use clip_core::keys::Identity;
use clip_core::list::{Device, DeviceList, seal_list};
use clip_core::names::DeviceName;
use clip_relay::{Background, Config, MemStore, SqliteStore, Store};

pub const TOKEN: &str = "token-pemasangan-untuk-test";
pub const START: u64 = 1_798_500_000;

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Kind {
    Memory,
    Sqlite,
}

pub struct Dev {
    pub id: DeviceId,
    pub keys: Identity,
    pub name: &'static str,
}

impl Dev {
    pub fn new(n: u8, name: &'static str) -> Dev {
        Dev { id: DeviceId([n; 16]), keys: Identity::generate().unwrap(), name }
    }
    pub fn entry(&self) -> Device {
        let public = self.keys.public();
        Device { id: self.id, name: DeviceName::clean(self.name), sign_pk: public.sign_pk, kem_pk: public.kem_pk }
    }
}

pub struct Reply {
    pub status: u16,
    pub headers: ureq::http::HeaderMap,
    pub body: Vec<u8>,
}

impl Reply {
    pub fn header(&self, name: &str) -> Option<&str> {
        self.headers.get(name).and_then(|v| v.to_str().ok())
    }
    pub fn list_version(&self) -> Option<u64> {
        self.header("x-clip-list-version")?.parse().ok()
    }
}

pub struct Server {
    pub relay: Option<Background>,
    pub dir: tempfile::TempDir,
    pub clock: Arc<AtomicU64>,
    pub agent: ureq::Agent,
    kind: Kind,
    tweak: Arc<dyn Fn(&mut Config) + Send + Sync>,
    port: u16,
}

pub fn start(kind: Kind) -> Server {
    start_with(kind, |_| ())
}

pub fn start_with(kind: Kind, tweak: impl Fn(&mut Config) + Send + Sync + 'static) -> Server {
    let agent = ureq::Agent::config_builder()
        .http_status_as_error(false)
        .timeout_global(Some(Duration::from_secs(20)))
        .build()
        .into();
    let mut server = Server {
        relay: None,
        dir: tempfile::tempdir().unwrap(),
        clock: Arc::new(AtomicU64::new(START)),
        agent,
        kind,
        tweak: Arc::new(tweak),
        port: 0,
    };
    server.boot();
    server
}

impl Server {
    pub fn boot(&mut self) {
        let clock = self.clock.clone();
        let mut config = Config::new(TOKEN.into(), self.dir.path().to_owned());
        config.clock = Arc::new(move || Time(clock.load(SeqCst)));
        config.limits.long_poll = Duration::from_millis(400);
        (self.tweak)(&mut config);
        let store: Box<dyn Store> = match self.kind {
            Kind::Memory => Box::new(MemStore::default()),
            Kind::Sqlite => Box::new(SqliteStore::open(&self.dir.path().join("relay.db")).unwrap()),
        };
        let relay = Background::start(("127.0.0.1", self.port), config, store).unwrap();
        self.port = relay.port();
        self.relay = Some(relay);
    }

    /// Matikan lalu nyalakan lagi di folder dan port yang sama.
    pub fn restart(&mut self) {
        self.relay = None;
        self.boot();
    }

    pub fn host(&self) -> String {
        format!("127.0.0.1:{}", self.port)
    }

    pub fn url(&self, path: &str) -> String {
        format!("http://{}{path}", self.host())
    }

    pub fn advance(&self, secs: u64) {
        self.clock.fetch_add(secs, SeqCst);
    }

    pub fn call(&self, method: &str, path: &str, token: Option<&str>, body: &[u8]) -> Reply {
        let mut req = ureq::http::Request::builder().method(method).uri(self.url(path));
        if let Some(token) = token {
            req = req.header("authorization", format!("Bearer {token}"));
        }
        self.finish(req, body)
    }

    pub fn finish(&self, req: ureq::http::request::Builder, body: &[u8]) -> Reply {
        let get = req.method_ref() == Some(&ureq::http::Method::GET);
        let mut res = if get {
            self.agent.run(req.body(()).unwrap()).unwrap()
        } else {
            self.agent.run(req.body(body).unwrap()).unwrap()
        };
        let body = res.body_mut().with_config().limit(200_000_000).read_to_vec().unwrap();
        Reply { status: res.status().as_u16(), headers: res.headers().clone(), body }
    }

    pub fn get(&self, path: &str, token: &str) -> Reply {
        self.call("GET", path, Some(token), &[])
    }

    pub fn put_acl(&self, list: &DeviceList, signer: &Dev, install: Option<&str>) -> u16 {
        let mut req = ureq::http::Request::builder().method("PUT").uri(self.url("/v1/acl"));
        if let Some(token) = install {
            req = req.header("x-clip-install", token);
        }
        self.finish(req, &Acl::of(list).sign(&signer.keys)).status
    }

    pub fn challenge(&self) -> [u8; 32] {
        let reply = self.call("GET", "/v1/login", None, &[]);
        assert_eq!(reply.status, 200);
        reply.body.try_into().unwrap()
    }

    pub fn login_with(&self, proof: &LoginProof) -> Result<String, u16> {
        let reply = self.call("POST", "/v1/login", None, &proof.to_bytes());
        if reply.status == 200 { Ok(String::from_utf8(reply.body).unwrap()) } else { Err(reply.status) }
    }

    pub fn login(&self, dev: &Dev) -> Result<String, u16> {
        self.login_with(&LoginProof::new(&dev.keys, dev.id, &self.host(), self.challenge()).unwrap())
    }

    pub fn put_list(&self, token: &str, list: &DeviceList, signer: &Dev) -> Reply {
        let raw = seal_list(&signer.keys, list, Time(START)).unwrap();
        self.call("PUT", "/v1/list", Some(token), &raw)
    }

    /// Amplop tertua beserta nomornya, tanpa menunggu.
    pub fn oldest(&self, token: &str) -> Option<(String, Vec<u8>)> {
        let reply = self.get("/v1/inbox?wait=0", token);
        match reply.status {
            200 => Some((reply.header("x-clip-id").unwrap().to_owned(), reply.body)),
            204 => None,
            other => panic!("status {other}"),
        }
    }

    pub fn ack(&self, token: &str, id: &str) -> u16 {
        self.call("POST", &format!("/v1/ack?id={id}"), Some(token), &[]).status
    }

    pub fn put_blob(&self, token: &str, id: BlobId, body: &[u8]) -> u16 {
        self.call("PUT", &format!("/v1/blob/{id}"), Some(token), body).status
    }

    /// Semua berkas blob dan sisa unggahan di disk relay.
    pub fn files(&self) -> Vec<PathBuf> {
        let mut out = Vec::new();
        for dir in ["blob", "sementara"] {
            let entries = std::fs::read_dir(self.dir.path().join(dir)).unwrap();
            out.extend(entries.map(|e| e.unwrap().path()));
        }
        out
    }
}

/// Mac, iPhone, dan MatePad yang sudah terdaftar dan sudah login.
pub struct Group {
    pub mac: Dev,
    pub iphone: Dev,
    pub matepad: Dev,
    pub list: DeviceList,
    pub mac_token: String,
    pub iphone_token: String,
    pub matepad_token: String,
}

pub fn group(server: &Server) -> Group {
    let (mac, iphone, matepad) = (Dev::new(1, "macbook"), Dev::new(2, "iphone"), Dev::new(3, "matepad"));
    let list = DeviceList::new(mac.entry()).with(iphone.entry()).unwrap().with(matepad.entry()).unwrap();
    assert_eq!(server.put_acl(&list, &mac, Some(TOKEN)), 204);
    let login = |d: &Dev| server.login(d).unwrap();
    let (mac_token, iphone_token, matepad_token) = (login(&mac), login(&iphone), login(&matepad));
    Group { mac, iphone, matepad, list, mac_token, iphone_token, matepad_token }
}

impl Group {
    pub fn text(&self, from: &Dev, seq: u64, text: &str) -> Vec<u8> {
        seal_text(&from.keys, from.id, &self.list, Seq(seq), Time(START), text).unwrap()
    }
}
