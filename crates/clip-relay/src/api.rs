//! Jalur HTTP, persis seperti tabel "Jalur relay" di laporan.
//!
//! Isi tubuh selalu byte mentah. Keterangan tambahannya lewat header: `x-clip-list-version`
//! menyebut versi daftar terbaru, dan `x-clip-id` menyebut nomor untuk ack.

use std::collections::BTreeSet;
use std::sync::Arc;
use std::sync::atomic::Ordering::SeqCst;
use std::time::Duration;

use axum::Router;
use axum::body::{Body, Bytes};
use axum::extract::{DefaultBodyLimit, MatchedPath, Path, Query, Request, State};
use axum::http::{HeaderMap, HeaderName, HeaderValue, Method, StatusCode, header};
use axum::middleware::{Next, from_fn};
use axum::response::{IntoResponse, Response};
use axum::routing::{get, post, put};
use clip_core::auth::{LoginProof, SignedAcl};
use clip_core::codec::Decode;
use clip_core::envelope::{Envelope, Kind, MAX_ENVELOPE};
use clip_core::ids::{BlobId, ListVersion, RoomId};
use futures_util::StreamExt;
use serde::Deserialize;
use subtle::ConstantTimeEq;
use tokio::io::AsyncWriteExt;
use tokio::time::{Instant, timeout, timeout_at};
use tower_http::cors::CorsLayer;

use crate::sessions::{ROOM_MESSAGES, RoomError, after};
use crate::store::{Blob, Member, NewItem, Pushed, StoreError};
use crate::{Config, Shared};

const LIST_VERSION: HeaderName = HeaderName::from_static("x-clip-list-version");
const ITEM_ID: HeaderName = HeaderName::from_static("x-clip-id");
const FULL_QUEUES: HeaderName = HeaderName::from_static("x-clip-full");
const INSTALL_TOKEN: HeaderName = HeaderName::from_static("x-clip-install");

/// Satu pesan Noise paling panjang 65.535 byte.
const MAX_PAIR_MESSAGE: usize = 65_535;

type S = State<Arc<Shared>>;

/// Alasan penolakan. Teksnya tidak pernah memuat data dari permintaan.
#[derive(Debug)]
pub struct ApiError(StatusCode, &'static str);

const UNAUTHORIZED: ApiError = ApiError(StatusCode::UNAUTHORIZED, "login ditolak");
const ONLY_MAC: ApiError = ApiError(StatusCode::FORBIDDEN, "hanya Mac yang boleh");
const MALFORMED: ApiError = ApiError(StatusCode::BAD_REQUEST, "bentuk data salah");
const NO_ROOM: ApiError = ApiError(StatusCode::NOT_FOUND, "ruang tidak ada atau sudah ditutup");
const INTERNAL: ApiError = ApiError(StatusCode::INTERNAL_SERVER_ERROR, "relay sedang bermasalah");

impl IntoResponse for ApiError {
    fn into_response(self) -> Response {
        (self.0, self.1).into_response()
    }
}

impl From<StoreError> for ApiError {
    fn from(e: StoreError) -> Self {
        tracing::error!("penyimpanan gagal: {}", e.0);
        INTERNAL
    }
}

impl From<std::io::Error> for ApiError {
    fn from(e: std::io::Error) -> Self {
        tracing::error!("disk gagal: {}", e.kind());
        INTERNAL
    }
}

impl From<RoomError> for ApiError {
    fn from(e: RoomError) -> Self {
        match e {
            RoomError::Closed => NO_ROOM,
            RoomError::Taken => ApiError(StatusCode::CONFLICT, "sudah terisi"),
        }
    }
}

pub fn router(shared: Arc<Shared>) -> Router {
    let cors = cors(&shared.config);
    let envelope = DefaultBodyLimit::max(MAX_ENVELOPE);
    let mut app = Router::new()
        .route("/v1/login", get(challenge).post(login).layer(DefaultBodyLimit::max(1024)))
        .route("/v1/items", post(items).layer(envelope))
        .route("/v1/inbox", get(inbox))
        .route("/v1/ack", post(ack))
        .route("/v1/list", get(get_list).put(put_list).layer(envelope))
        .route("/v1/blob/{id}", get(get_blob).put(put_blob))
        .route(
            "/v1/pair/{room}",
            put(open_room).post(put_message).get(get_message).layer(DefaultBodyLimit::max(MAX_PAIR_MESSAGE)),
        )
        .route("/v1/acl", put(put_acl).layer(DefaultBodyLimit::max(64 * 1024)))
        .layer(from_fn(log));
    if let Some(cors) = cors {
        app = app.layer(cors);
    }
    app.with_state(shared)
}

/// Hanya alamat PWA yang boleh membaca jawaban dari browser.
fn cors(config: &Config) -> Option<CorsLayer> {
    let origin = HeaderValue::from_str(config.allowed_origin.as_deref()?).ok()?;
    let layer = CorsLayer::new()
        .allow_origin(origin)
        .allow_methods([Method::GET, Method::POST, Method::PUT])
        .allow_headers([header::AUTHORIZATION, header::CONTENT_TYPE])
        .expose_headers([LIST_VERSION, ITEM_ID, FULL_QUEUES])
        .max_age(Duration::from_secs(3600));
    Some(layer)
}

/// Catat pola jalurnya saja (`/v1/blob/{id}`), bukan alamat lengkap, header, atau isi.
async fn log(req: Request, next: Next) -> Response {
    let method = req.method().clone();
    let route = req.extensions().get::<MatchedPath>().map_or("?", MatchedPath::as_str).to_owned();
    let started = Instant::now();
    let res = next.run(req).await;
    tracing::info!("{method} {route} {} {} ms", res.status().as_u16(), started.elapsed().as_millis());
    res
}

/// Siapa pemilik token ini? Keanggotaannya diperiksa setiap kali, jadi token perangkat yang
/// dicabut langsung mati.
async fn who(s: &Shared, headers: &HeaderMap) -> Result<Member, ApiError> {
    let token = headers.get(header::AUTHORIZATION).and_then(|v| v.to_str().ok()?.strip_prefix("Bearer "));
    let device = token.and_then(|t| s.sessions().device_for(t, s.now())).ok_or(UNAUTHORIZED)?;
    s.db(move |store| store.member(&device)).await?.ok_or(UNAUTHORIZED)
}

async fn mac_only(s: &Shared, headers: &HeaderMap) -> Result<Member, ApiError> {
    let me = who(s, headers).await?;
    if me.is_mac() { Ok(me) } else { Err(ONLY_MAC) }
}

fn number(n: u64) -> HeaderValue {
    HeaderValue::from(n)
}

// --- Login -----------------------------------------------------------------

async fn challenge(State(s): S) -> Result<Vec<u8>, ApiError> {
    let challenge = s.sessions().new_challenge(s.now(), s.config.limits.challenge_ttl);
    challenge.map(|c| c.to_vec()).ok_or(INTERNAL)
}

async fn login(State(s): S, body: Bytes) -> Result<String, ApiError> {
    let proof = LoginProof::from_bytes(&body).map_err(|_| MALFORMED)?;
    let now = s.now();
    if !s.sessions().take_challenge(&proof.challenge, now) {
        return Err(UNAUTHORIZED);
    }
    let device = proof.device;
    let member = s.db(move |store| store.member(&device)).await?.ok_or(UNAUTHORIZED)?;
    // Host-nya dari konfigurasi, bukan dari header `Host` yang bisa ditulis siapa saja.
    proof.verify(&s.config.host, &member.sign_pk).map_err(|_| UNAUTHORIZED)?;
    s.sessions().new_token(device, now, s.config.limits.token_ttl).ok_or(INTERNAL)
}

/// Memperbarui daftar yang boleh login. Pendaftaran pertama butuh token pemasangan.
async fn put_acl(State(s): S, headers: HeaderMap, body: Bytes) -> Result<StatusCode, ApiError> {
    let install = headers.get(INSTALL_TOKEN).map(|v| v.as_bytes().to_vec()).unwrap_or_default();
    let may_install: bool = install.ct_eq(s.config.install_token.as_bytes()).into();
    s.db(move |store| {
        let Ok(signed) = SignedAcl::parse(&body) else { return Ok(Err(MALFORMED)) };
        let group = store.group(&signed.mac())?;
        let key = match &group {
            Some(group) => Some(group.mac_pk),
            None => signed.claimed_mac_key().filter(|_| may_install),
        };
        let Some(key) = key else { return Ok(Err(UNAUTHORIZED)) };
        let Ok(acl) = signed.verify(&key) else { return Ok(Err(UNAUTHORIZED)) };
        if signed.claimed_mac_key() != Some(key) {
            return Ok(Err(MALFORMED));
        }
        let stale = group.is_some_and(|g| acl.version < g.acl_version);
        if stale || !store.put_acl(key, acl)? {
            return Ok(Err(ApiError(StatusCode::CONFLICT, "versi mundur atau nomor sudah dipakai")));
        }
        Ok(Ok(()))
    })
    .await??;
    s.changed.notify_waiters();
    Ok(StatusCode::NO_CONTENT)
}

// --- Antrean ---------------------------------------------------------------

#[derive(Deserialize)]
struct ItemQuery {
    blob: Option<String>,
}

async fn items(State(s): S, Query(q): Query<ItemQuery>, headers: HeaderMap, body: Bytes) -> Result<Response, ApiError> {
    let me = who(&s, &headers).await?;
    let env = Envelope::parse(&body).map_err(|_| MALFORMED)?;
    let blob: Option<BlobId> = q.blob.map(|id| id.parse()).transpose().map_err(|_| MALFORMED)?;
    match (env.header().kind, blob) {
        (Kind::Text, None) | (Kind::File, Some(_)) => {}
        _ => return Err(MALFORMED),
    }
    if env.header().sender != me.device {
        return Err(ApiError(StatusCode::FORBIDDEN, "pengirimnya bukan kamu"));
    }
    let now = s.now();
    let limits = &s.config.limits;
    let item = NewItem {
        group: me.group,
        to: env.recipients().filter(|id| *id != me.device).collect::<BTreeSet<_>>(),
        expires: after(now, limits.item_ttl),
        max_queue: limits.queue,
        now,
        blob: blob.map(|id| (id, after(now, limits.blob_ttl))),
        raw: body.to_vec(),
    };
    match s.db(move |store| store.push(&item)).await? {
        Pushed::Queued { full } => {
            s.changed.notify_waiters();
            Ok((StatusCode::ACCEPTED, [(FULL_QUEUES, number(full as u64))]).into_response())
        }
        Pushed::AllFull => Err(ApiError(StatusCode::INSUFFICIENT_STORAGE, "semua antrean penuh")),
        Pushed::BlobGone => Err(ApiError(StatusCode::GONE, "file yang disebut sudah tidak ada")),
    }
}

#[derive(Deserialize)]
struct InboxQuery {
    /// Berapa detik klien mau menunggu.
    wait: Option<u64>,
    /// Versi daftar terakhir yang diketahui klien. Kalau relay punya versi lain, langsung dijawab.
    seen: Option<u64>,
}

async fn inbox(State(s): S, Query(q): Query<InboxQuery>, headers: HeaderMap) -> Result<Response, ApiError> {
    let me = who(&s, &headers).await?;
    let deadline = s.deadline(q.wait);
    let mut seen = q.seen;
    loop {
        // Mulai mendengarkan sebelum melihat antrean. Item yang masuk di antaranya tidak terlewat.
        let changed = s.changed.notified();
        tokio::pin!(changed);
        changed.as_mut().enable();

        let now = s.now();
        let (member, version, item) = s
            .db(move |store| {
                Ok((store.member(&me.device)?, store.list_version(&me.group)?, store.oldest(&me.device, now)?))
            })
            .await?;
        if member.is_none() {
            return Err(UNAUTHORIZED);
        }
        let version_header = (LIST_VERSION, number(version.0));
        if let Some((id, raw)) = item {
            return Ok(([version_header, (ITEM_ID, number(id))], raw).into_response());
        }
        let news = *seen.get_or_insert(version.0) != version.0;
        if news || s.closing.load(SeqCst) || timeout_at(deadline, changed).await.is_err() {
            return Ok((StatusCode::NO_CONTENT, [version_header]).into_response());
        }
    }
}

#[derive(Deserialize)]
struct AckQuery {
    id: u64,
}

async fn ack(State(s): S, Query(q): Query<AckQuery>, headers: HeaderMap) -> Result<StatusCode, ApiError> {
    let me = who(&s, &headers).await?;
    s.db(move |store| store.ack(&me.device, q.id)).await?;
    Ok(StatusCode::NO_CONTENT)
}

// --- Daftar perangkat ------------------------------------------------------

#[derive(Deserialize)]
struct ListQuery {
    after: u64,
}

async fn get_list(State(s): S, Query(q): Query<ListQuery>, headers: HeaderMap) -> Result<Response, ApiError> {
    let me = who(&s, &headers).await?;
    let (version, raw) = s.db(move |store| Ok((store.list_version(&me.group)?, store.list(&me.group)?))).await?;
    let version_header = [(LIST_VERSION, number(version.0))];
    Ok(match raw {
        Some(raw) if version.0 > q.after => (version_header, raw).into_response(),
        _ => (StatusCode::NO_CONTENT, version_header).into_response(),
    })
}

async fn put_list(State(s): S, headers: HeaderMap, body: Bytes) -> Result<Response, ApiError> {
    let me = mac_only(&s, &headers).await?;
    let header = *Envelope::parse(&body).map_err(|_| MALFORMED)?.header();
    if header.kind != Kind::List || header.sender != me.device {
        return Err(MALFORMED);
    }
    let (stored, version): (bool, ListVersion) = s
        .db(move |store| Ok((store.put_list(&me.group, header.list_version, &body)?, store.list_version(&me.group)?)))
        .await?;
    s.changed.notify_waiters();
    let status = if stored { StatusCode::NO_CONTENT } else { StatusCode::CONFLICT };
    Ok((status, [(LIST_VERSION, number(version.0))]).into_response())
}

// --- Blob ------------------------------------------------------------------

async fn put_blob(State(s): S, Path(id): Path<String>, headers: HeaderMap, body: Body) -> Result<StatusCode, ApiError> {
    let me = who(&s, &headers).await?;
    let id: BlobId = id.parse().map_err(|_| MALFORMED)?;
    let limits = s.config.limits.clone();
    let size: u64 = headers
        .get(header::CONTENT_LENGTH)
        .and_then(|v| v.to_str().ok()?.parse().ok())
        .ok_or(ApiError(StatusCode::LENGTH_REQUIRED, "ukurannya harus disebut di awal"))?;
    if size > limits.blob_max {
        return Err(ApiError(StatusCode::PAYLOAD_TOO_LARGE, "file terlalu besar"));
    }

    // Kuota dipesan sebelum byte pertama. Kalau baru dicek di akhir, dua unggahan serentak bisa
    // lolos bersama. Pesanannya dilepas sendiri begitu `_reservation` hilang, apa pun sebabnya.
    s.sweep_async().await?;
    let uploads = s.uploads.clone();
    let now = s.now();
    let _reservation = s
        .db(move |store| {
            if store.blob(&id, now)?.is_some() {
                return Ok(Err(ApiError(StatusCode::CONFLICT, "ID itu sudah dipakai")));
            }
            let used = store.blob_usage(&me.group)?.saturating_add(uploads.reserved(&me.group));
            if used.saturating_add(size) > limits.blob_quota {
                return Ok(Err(ApiError(StatusCode::INSUFFICIENT_STORAGE, "kuota penuh")));
            }
            Ok(uploads.reserve(id, me.group, size).ok_or(ApiError(StatusCode::CONFLICT, "ID itu sudah dipakai")))
        })
        .await??;

    let partial = s.blobs.begin()?;
    let mut file = tokio::fs::File::from_std(partial.reopen()?);
    let mut stream = body.into_data_stream();
    let mut got = 0u64;
    loop {
        let next = timeout(limits.upload_idle, stream.next());
        let chunk = match next.await.map_err(|_| ApiError(StatusCode::REQUEST_TIMEOUT, "unggahan macet"))? {
            Some(chunk) => chunk.map_err(|_| ApiError(StatusCode::BAD_REQUEST, "unggahan terputus"))?,
            None => break,
        };
        got = got.saturating_add(chunk.len() as u64);
        if got > size {
            return Err(MALFORMED);
        }
        file.write_all(&chunk).await?;
    }
    if got != size {
        return Err(ApiError(StatusCode::BAD_REQUEST, "unggahan terputus"));
    }
    file.sync_all().await?;

    let shared = s.clone();
    let blob = Blob { group: me.group, size, expires: after(s.now(), limits.blob_claim), claimed: false };
    s.db(move |store| {
        shared.blobs.finish(partial, &id).map_err(|e| StoreError(e.kind().to_string()))?;
        store.add_blob(&id, &blob).inspect_err(|_| shared.blobs.remove(&id))
    })
    .await?;
    Ok(StatusCode::CREATED)
}

async fn get_blob(State(s): S, Path(id): Path<String>, headers: HeaderMap) -> Result<Response, ApiError> {
    let me = who(&s, &headers).await?;
    let id: BlobId = id.parse().map_err(|_| MALFORMED)?;
    let now = s.now();
    let blob = s.db(move |store| store.blob(&id, now)).await?.filter(|b| b.group == me.group);
    let missing = ApiError(StatusCode::NOT_FOUND, "file tidak ada atau sudah kedaluwarsa");
    let Some(blob) = blob else { return Err(missing) };
    let Ok(file) = tokio::fs::File::open(s.blobs.path(&id)).await else { return Err(missing) };
    let body = Body::from_stream(tokio_util::io::ReaderStream::with_capacity(file, 64 * 1024));
    let headers = [
        (header::CONTENT_LENGTH, number(blob.size)),
        (header::CONTENT_TYPE, HeaderValue::from_static("application/octet-stream")),
    ];
    Ok((headers, body).into_response())
}

// --- Pairing ---------------------------------------------------------------

#[derive(Deserialize)]
struct SlotQuery {
    n: usize,
    wait: Option<u64>,
}

impl SlotQuery {
    fn slot(&self) -> Result<usize, ApiError> {
        if self.n < ROOM_MESSAGES { Ok(self.n) } else { Err(MALFORMED) }
    }
}

/// Hanya Mac yang membuka ruang, supaya orang asing tidak bisa menitipkan data di relay ini.
async fn open_room(State(s): S, Path(room): Path<String>, headers: HeaderMap) -> Result<StatusCode, ApiError> {
    let me = mac_only(&s, &headers).await?;
    let room: RoomId = room.parse().map_err(|_| MALFORMED)?;
    s.rooms().open(room, me.group, s.now(), s.config.limits.room_ttl)?;
    Ok(StatusCode::CREATED)
}

/// Tanpa login, karena perangkat baru belum terdaftar. Yang menjaganya nomor ruang 128 bit.
async fn put_message(
    State(s): S,
    Path(room): Path<String>,
    Query(q): Query<SlotQuery>,
    body: Bytes,
) -> Result<StatusCode, ApiError> {
    let room: RoomId = room.parse().map_err(|_| MALFORMED)?;
    s.rooms().put(&room, q.slot()?, s.now(), body.to_vec())?;
    s.changed.notify_waiters();
    Ok(StatusCode::CREATED)
}

async fn get_message(State(s): S, Path(room): Path<String>, Query(q): Query<SlotQuery>) -> Result<Response, ApiError> {
    let room: RoomId = room.parse().map_err(|_| MALFORMED)?;
    let slot = q.slot()?;
    let deadline = s.deadline(q.wait);
    loop {
        let changed = s.changed.notified();
        tokio::pin!(changed);
        changed.as_mut().enable();
        let message = s.rooms().get(&room, slot, s.now())?;
        if let Some(message) = message {
            return Ok(message.into_response());
        }
        if s.closing.load(SeqCst) || timeout_at(deadline, changed).await.is_err() {
            return Ok(StatusCode::NO_CONTENT.into_response());
        }
    }
}
