//! Percakapan HTTP dengan relay. Semua jawabannya dianggap input musuh: ukurannya dibatasi, dan
//! isinya baru dipercaya setelah lolos `clip-core`.

use std::io::Read;
use std::sync::Arc;
use std::time::Duration;

use clip_core::auth::LoginProof;
use clip_core::codec::Encode;
use clip_core::envelope::MAX_ENVELOPE;
use clip_core::ids::{BlobId, DeviceId, ListVersion, RelayUrl, RoomId};
use clip_core::keys::Identity;
use ureq::http::{Request, Response, request};
use ureq::{Agent, Body, SendBody};

#[derive(Debug)]
pub enum NetError {
    /// Tidak tersambung, atau putus di tengah jalan.
    Offline(String),
    /// Relay menjawab, tetapi bentuknya salah.
    BadReply,
    LoginRejected,
    Status(u16),
}

type Result<T> = std::result::Result<T, NetError>;

impl From<ureq::Error> for NetError {
    fn from(e: ureq::Error) -> Self {
        NetError::Offline(e.to_string())
    }
}

/// Jalur yang tidak butuh login.
pub struct Relay {
    agent: Agent,
    url: RelayUrl,
}

impl Relay {
    pub fn new(url: RelayUrl) -> Self {
        let agent = Agent::config_builder()
            .http_status_as_error(false)
            // Relay jahat tidak boleh bisa mengalihkan permintaan ke tempat lain.
            .max_redirects(0)
            .max_redirects_will_error(false)
            .user_agent("clip")
            .timeout_connect(Some(Duration::from_secs(10)))
            // Batas diam, bukan batas total: file besar boleh lama asal terus mengalir. Harus di atas
            // 25 detik, karena relay memang diam selama itu saat antreannya kosong.
            .timeout_per_read(Some(Duration::from_secs(40)))
            .timeout_per_write(Some(Duration::from_secs(40)))
            .build();
        Relay { agent: agent.into(), url }
    }

    fn request(&self, method: &str, path: &str, token: Option<&str>) -> request::Builder {
        let req = Request::builder().method(method).uri(format!("{}{path}", self.url.as_str()));
        match token {
            Some(token) => req.header("authorization", format!("Bearer {token}")),
            None => req,
        }
    }

    fn get(&self, path: &str, token: Option<&str>) -> Result<Response<Body>> {
        let req = self.request("GET", path, token).body(()).map_err(|_| NetError::BadReply)?;
        Ok(self.agent.run(req)?)
    }

    fn send(&self, req: request::Builder, body: SendBody<'_>) -> Result<Response<Body>> {
        let req = req.body(body).map_err(|_| NetError::BadReply)?;
        Ok(self.agent.run(req)?)
    }

    fn login(&self, me: &Identity, id: DeviceId) -> Result<String> {
        let reply = expect(self.get("/v1/login", None)?, &[200])?;
        let challenge = small_body(reply, 32)?.try_into().map_err(|_| NetError::BadReply)?;
        let proof = LoginProof::new(me, id, self.url.host(), challenge).map_err(|_| NetError::BadReply)?;
        let req = self.request("POST", "/v1/login", None);
        match expect(self.send(req, SendBody::from_reader(&mut proof.to_bytes().as_slice()))?, &[200]) {
            Err(NetError::Status(401)) => Err(NetError::LoginRejected),
            other => String::from_utf8(small_body(other?, 200)?).map_err(|_| NetError::BadReply),
        }
    }

    /// Daftarkan Mac untuk pertama kali, dengan token pemasangan.
    pub fn install(&self, acl: &[u8], token: &str) -> Result<()> {
        let req = self.request("PUT", "/v1/acl", None).header("x-clip-install", token);
        expect(self.send(req, SendBody::from_reader(&mut &*acl))?, &[204]).map(drop)
    }

    /// Titipkan pesan pairing ke-`n`.
    pub fn put_message(&self, room: RoomId, n: usize, body: &[u8]) -> Result<()> {
        let req = self.request("POST", &format!("/v1/pair/{room}?n={n}"), None);
        expect(self.send(req, SendBody::from_reader(&mut &*body))?, &[201]).map(drop)
    }

    /// Ambil pesan pairing ke-`n`, menunggu sampai 25 detik. `None` kalau belum ada.
    pub fn get_message(&self, room: RoomId, n: usize) -> Result<Option<Vec<u8>>> {
        let reply = expect(self.get(&format!("/v1/pair/{room}?n={n}"), None)?, &[200, 204])?;
        if reply.status() == 204 { Ok(None) } else { small_body(reply, 65_535).map(Some) }
    }
}

/// Jawaban `GET /v1/inbox`.
pub struct Inbox {
    pub list_version: ListVersion,
    /// Nomor untuk ack, dan amplopnya. Yang melebihi batas terpotong satu byte di atas batas itu,
    /// jadi `clip-core` menolaknya karena ukurannya.
    pub item: Option<(u64, Vec<u8>)>,
}

/// Jalur yang butuh login. Token diminta sendiri saat dibutuhkan.
pub struct Session {
    relay: Relay,
    me: Arc<Identity>,
    id: DeviceId,
    token: Option<String>,
}

impl Session {
    pub fn new(relay: Relay, me: Arc<Identity>, id: DeviceId) -> Self {
        Session { relay, me, id, token: None }
    }

    pub fn relay(&self) -> &Relay {
        &self.relay
    }

    /// Jalankan `ask` dengan token. Kalau tokennya sudah lewat 15 menit, login lagi sekali.
    fn with_token<T>(&mut self, mut ask: impl FnMut(&Relay, &str) -> Result<T>) -> Result<T> {
        if let Some(token) = &self.token {
            match ask(&self.relay, token) {
                Err(NetError::Status(401)) => {}
                other => return other,
            }
        }
        let token = self.relay.login(&self.me, self.id)?;
        let result = ask(&self.relay, &token);
        self.token = Some(token);
        match result {
            Err(NetError::Status(401)) => Err(NetError::LoginRejected),
            other => other,
        }
    }

    /// `wait` detik, atau 25 detik kalau kosong. `seen` adalah versi daftar terakhir yang disebut
    /// relay ini; kalau berubah, ia menjawab tanpa menunggu.
    pub fn inbox(&mut self, wait: Option<u64>, seen: ListVersion) -> Result<Inbox> {
        let wait = wait.map(|secs| format!("&wait={secs}")).unwrap_or_default();
        self.with_token(|relay, token| {
            let reply = relay.get(&format!("/v1/inbox?seen={}{wait}", seen.0), Some(token))?;
            let reply = expect(reply, &[200, 204])?;
            let list_version = ListVersion(number(&reply, "x-clip-list-version")?);
            let item = if reply.status() == 200 {
                Some((number(&reply, "x-clip-id")?, limited(reply, MAX_ENVELOPE + 1)?))
            } else {
                None
            };
            Ok(Inbox { list_version, item })
        })
    }

    pub fn ack(&mut self, id: u64) -> Result<()> {
        self.with_token(|relay, token| {
            let req = relay.request("POST", &format!("/v1/ack?id={id}"), Some(token));
            expect(relay.send(req, SendBody::none())?, &[204]).map(drop)
        })
    }

    /// Versi daftar di relay, dan amplopnya kalau lebih baru dari `after`.
    pub fn list(&mut self, after: ListVersion) -> Result<(ListVersion, Option<Vec<u8>>)> {
        self.with_token(|relay, token| {
            let reply = relay.get(&format!("/v1/list?after={}", after.0), Some(token))?;
            let reply = expect(reply, &[200, 204])?;
            let version = ListVersion(number(&reply, "x-clip-list-version")?);
            let raw = if reply.status() == 200 { Some(limited(reply, MAX_ENVELOPE + 1)?) } else { None };
            Ok((version, raw))
        })
    }

    /// Unggah daftar baru. Hasilnya versi yang sekarang tersimpan di relay.
    pub fn put_list(&mut self, raw: &[u8]) -> Result<ListVersion> {
        self.with_token(|relay, token| {
            let req = relay.request("PUT", "/v1/list", Some(token));
            let reply = expect(relay.send(req, SendBody::from_reader(&mut &*raw))?, &[204, 409])?;
            number(&reply, "x-clip-list-version").map(ListVersion)
        })
    }

    pub fn put_acl(&mut self, raw: &[u8]) -> Result<()> {
        let req = self.relay.request("PUT", "/v1/acl", None);
        expect(self.relay.send(req, SendBody::from_reader(&mut &*raw))?, &[204]).map(drop)
    }

    /// Kirim satu amplop. Untuk file, sebut juga blob yang diklaimnya.
    pub fn send(&mut self, raw: &[u8], blob: Option<BlobId>) -> Result<()> {
        let query = blob.map(|id| format!("?blob={id}")).unwrap_or_default();
        self.with_token(|relay, token| {
            let req = relay.request("POST", &format!("/v1/items{query}"), Some(token));
            expect(relay.send(req, SendBody::from_reader(&mut &*raw))?, &[202]).map(drop)
        })
    }

    /// Unggah `len` byte dari awal `file`.
    pub fn put_blob(&mut self, id: BlobId, file: &mut std::fs::File, len: u64) -> Result<()> {
        use std::io::Seek;
        self.with_token(|relay, token| {
            file.rewind().map_err(|e| NetError::Offline(e.to_string()))?;
            let req = relay
                .request("PUT", &format!("/v1/blob/{id}"), Some(token))
                .header("content-length", len)
                // Tunggu izin relay sebelum mengirim isinya, supaya penolakan kuota datang lebih dulu.
                .header("expect", "100-continue");
            expect(relay.send(req, SendBody::from_reader(file))?, &[201]).map(drop)
        })
    }

    pub fn get_blob(&mut self, id: BlobId) -> Result<impl Read + use<>> {
        self.with_token(|relay, token| {
            let reply = relay.get(&format!("/v1/blob/{id}"), Some(token))?;
            Ok(expect(reply, &[200])?.into_body().into_reader())
        })
    }

    pub fn open_room(&mut self, room: RoomId) -> Result<()> {
        self.with_token(|relay, token| {
            let req = relay.request("PUT", &format!("/v1/pair/{room}"), Some(token));
            expect(relay.send(req, SendBody::none())?, &[201]).map(drop)
        })
    }
}

fn expect(reply: Response<Body>, wanted: &[u16]) -> Result<Response<Body>> {
    let status = reply.status().as_u16();
    if wanted.contains(&status) { Ok(reply) } else { Err(NetError::Status(status)) }
}

fn number(reply: &Response<Body>, name: &str) -> Result<u64> {
    let text = reply.headers().get(name).and_then(|v| v.to_str().ok());
    text.and_then(|t| t.parse().ok()).ok_or(NetError::BadReply)
}

/// Baca paling banyak `max` byte. Sisanya tidak pernah masuk memori.
fn limited(reply: Response<Body>, max: usize) -> Result<Vec<u8>> {
    let mut out = Vec::new();
    let mut body = reply.into_body().into_reader().take(max as u64);
    body.read_to_end(&mut out).map_err(|e| NetError::Offline(e.to_string()))?;
    Ok(out)
}

/// Jawaban yang seharusnya tidak pernah melebihi `max` byte.
fn small_body(reply: Response<Body>, max: usize) -> Result<Vec<u8>> {
    let body = limited(reply, max + 1)?;
    if body.len() > max { Err(NetError::BadReply) } else { Ok(body) }
}
