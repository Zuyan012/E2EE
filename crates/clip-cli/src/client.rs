//! Merangkai aturan di `clip-core` dengan relay dan disk, mengikuti urutan di laporan.
//!
//! Satu pola berulang di sini: ubah state lewat [`Profile::update`] (yang menyimpan ke disk),
//! baru bicara dengan relay, baru memakai isinya. Yang perlu diketahui pengguna dikumpulkan
//! sebagai [`Event`] dan diambil dengan [`Client::take_events`].

use std::collections::BTreeSet;
use std::fmt;
use std::io::Read;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use clip_core::Error;
use clip_core::auth::Acl;
use clip_core::file::{MAX_FILE, Manifest, ciphertext_len, decrypt_file, encrypt_file};
use clip_core::ids::{BlobId, DeviceId, ListVersion, RelayUrl, RoomId, Seq, Time};
use clip_core::item::Content;
use clip_core::keys::Identity;
use clip_core::list::DeviceList;
use clip_core::names::{DeviceName, safe_name};
use clip_core::pairing::{Code, JoinHello, MacOffer, QrPayload, WINDOW};
use clip_core::state::{ListGate, Received, State};
use zeroize::Zeroizing;

use crate::http::{NetError, Relay, Session};
use crate::{CliError, Profile};

type Result<T> = std::result::Result<T, CliError>;

/// Akhiran berkas unduhan yang belum lolos semua pemeriksaan.
const PARTIAL: &str = ".sebagian";

/// Yang perlu diketahui pengguna.
pub enum Event {
    Text {
        from: DeviceName,
        text: Zeroizing<String>,
        sent: Time,
    },
    File {
        from: DeviceName,
        path: PathBuf,
        size: u64,
    },
    FileFailed {
        from: DeviceName,
        name: String,
        why: FileProblem,
    },
    /// Relay membuang sekian item, atau itemnya kedaluwarsa.
    Missing {
        from: DeviceName,
        count: u64,
    },
    /// Ditolak. Alasannya hanya masuk log.
    Rejected,
    /// Menunggu daftar perangkat yang lebih baru.
    Held {
        from: DeviceName,
        claimed: ListVersion,
    },
    /// Pengirimnya belum memakai daftar terbaru.
    OlderList {
        from: DeviceName,
    },
    ListChanged {
        added: Vec<DeviceName>,
        removed: Vec<DeviceName>,
    },
    /// Item di kotak keluar yang batal karena salah satu penerimanya dicabut.
    Unsent {
        count: usize,
    },
    /// File yang tidak jadi terkirim karena unggahannya sudah dibersihkan relay.
    UploadLost,
    /// Sudah satu menit, dan daftar yang disebut pengirim ini belum datang.
    OverdueClaim {
        from: DeviceName,
        claimed: ListVersion,
    },
    /// Relay menyebut versi daftar yang tidak pernah dibuat Mac ini.
    RelayAhead {
        relay: ListVersion,
        mine: ListVersion,
    },
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FileProblem {
    /// Sudah tidak ada di relay.
    Gone,
    /// Isinya bukan yang dibuat pengirim.
    Damaged,
    TooBig,
}

/// Isi teks tidak ikut tercetak.
impl fmt::Debug for Event {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Event::Text { from, .. } => write!(f, "Text dari {from}"),
            Event::File { from, size, .. } => write!(f, "File dari {from}, {size} byte"),
            Event::FileFailed { from, why, .. } => write!(f, "FileFailed dari {from}: {why:?}"),
            Event::Missing { from, count } => write!(f, "Missing {count} dari {from}"),
            Event::Rejected => write!(f, "Rejected"),
            Event::Held { from, claimed } => write!(f, "Held dari {from}, versi {}", claimed.0),
            Event::OlderList { from } => write!(f, "OlderList dari {from}"),
            Event::ListChanged { added, removed } => write!(f, "ListChanged +{added:?} -{removed:?}"),
            Event::Unsent { count } => write!(f, "Unsent {count}"),
            Event::UploadLost => write!(f, "UploadLost"),
            Event::OverdueClaim { from, claimed } => write!(f, "OverdueClaim {from}, versi {}", claimed.0),
            Event::RelayAhead { relay, mine } => write!(f, "RelayAhead {} > {}", relay.0, mine.0),
        }
    }
}

pub struct Client {
    profile: Profile,
    me: Arc<Identity>,
    session: Session,
    gate: ListGate,
    /// Versi daftar terakhir yang disebut relay.
    seen: ListVersion,
    /// Klaim yang sudah pernah ditampilkan, supaya peringatannya tidak berulang.
    told: BTreeSet<(DeviceName, ListVersion)>,
    events: Vec<Event>,
    /// Berapa amplop terakhir yang berturut-turut ditolak.
    junk: u32,
    downloads: PathBuf,
    clock: Box<dyn Fn() -> Time + Send>,
}

pub fn system_time() -> Time {
    Time(SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_secs()))
}

impl Client {
    pub fn open(profile: Profile) -> Result<Client> {
        let me = Arc::new(profile.identity()?);
        let state = profile.state()?;
        let session = Session::new(Relay::new(state.relay().clone()), me.clone(), state.my_id());
        let home = std::env::var_os("HOME").map(PathBuf::from).unwrap_or_default();
        Ok(Client {
            profile,
            me,
            session,
            gate: ListGate::default(),
            seen: state.list().version(),
            told: BTreeSet::new(),
            events: Vec::new(),
            junk: 0,
            downloads: home.join("Downloads"),
            clock: Box::new(system_time),
        })
    }

    pub fn set_downloads(&mut self, dir: PathBuf) {
        self.downloads = dir;
    }

    /// Ganti jamnya. Untuk test.
    pub fn set_clock(&mut self, clock: impl Fn() -> Time + Send + 'static) {
        self.clock = Box::new(clock);
    }

    pub fn state(&self) -> Result<State> {
        self.profile.state()
    }

    pub fn profile(&self) -> &Profile {
        &self.profile
    }

    /// Ambil kejadian yang belum ditampilkan. Panggil juga setelah `Err`, karena teks yang sudah
    /// diterima sebelum masalahnya terjadi ada di sini.
    pub fn take_events(&mut self) -> Vec<Event> {
        std::mem::take(&mut self.events)
    }

    pub fn junk_in_a_row(&self) -> u32 {
        self.junk
    }

    fn now(&self) -> Time {
        (self.clock)()
    }

    fn log(&self, line: &str) {
        self.profile.log(self.now(), line);
    }
}

// ---------------------------------------------------------------------------
// Mac: grup, pairing, pencabutan
// ---------------------------------------------------------------------------

impl Client {
    /// Buat grup baru dengan Mac ini sebagai induknya, lalu daftarkan ke relay. Kalau terputus di
    /// tengah, perintah yang sama melanjutkannya.
    pub fn init(profile: Profile, relay: &str, token: &str, name: &str) -> Result<Client> {
        let relay = RelayUrl::parse(relay)?;
        if !profile.exists() {
            let me = Identity::generate()?;
            // Token diperiksa relay sebelum apa pun ditulis, supaya salah ketik tidak meninggalkan profil.
            let state = State::new_group(&me, relay, DeviceName::clean(name), system_time())?;
            install(&me, &state, token)?;
            profile.create(&me, &state)?;
        } else {
            let state = profile.state()?;
            if !state.is_mac() {
                return Err(CliError::ProfileExists);
            }
            // Token ini untuk relay yang baru saja disebut, jadi tidak boleh terkirim ke relay lain.
            if *state.relay() != relay {
                return Err(CliError::OtherRelay { relay: state.relay().clone(), dir: profile.dir().to_owned() });
            }
            install(&profile.identity()?, &state, token)?;
        }
        let mut client = Client::open(profile)?;
        client.publish()?;
        Ok(client)
    }

    /// Unggah daftar terbaru, lalu ACL. Setelah keduanya diterima, Mac boleh mengirim lagi.
    pub fn publish(&mut self) -> Result<()> {
        let state = self.profile.state()?;
        let mine = state.list().version();
        let raw = state.list_envelope().ok_or(Error::OnlyMac)?;
        let stored = self.session.put_list(raw)?;
        if stored > mine {
            self.events.push(Event::RelayAhead { relay: stored, mine });
        }
        self.session.put_acl(&Acl::of(state.list()).sign(&self.me))?;
        self.profile.update(|s| Ok(s.published(mine)))?;
        Ok(())
    }

    /// Pasangkan satu perangkat. `show` menampilkan QR, dan `ask` meminta pengguna mengetik kode
    /// yang tampil di perangkat baru.
    pub fn pair(
        &mut self,
        show: impl FnOnce(&QrPayload),
        ask: impl FnOnce(&DeviceName) -> Result<String>,
    ) -> Result<DeviceName> {
        let state = self.profile.state()?;
        if !state.is_mac() {
            return Err(Error::OnlyMac.into());
        }
        let (qr, offer) = MacOffer::new(state.relay().clone(), self.now())?;
        self.session.open_room(qr.room())?;
        show(&qr);

        let relay = Relay::new(state.relay().clone());
        let hello = wait_for(&relay, qr.room(), 0)?;
        let (proof, proven) = offer.on_hello(self.now(), &hello)?;
        relay.put_message(qr.room(), 1, &proof)?;
        let intro = wait_for(&relay, qr.room(), 2)?;
        let asking = proven.on_intro(self.now(), &intro)?;
        let typed = ask(asking.name())?;
        let approved = asking.check_code(self.now(), &typed)?;

        // Daftar baru diunggah lebih dulu, baru dikirim ke perangkat barunya.
        let now = self.now();
        let (state, device) = self.profile.update(|s| s.add_device(&self.me, now, approved.device().clone()))?;
        let delivered = self.publish().and_then(|()| {
            let welcome = approved.welcome(state.list())?;
            Ok(relay.put_message(qr.room(), 3, &welcome)?)
        });
        if let Err(e) = delivered {
            // Perangkat itu tidak akan pernah tahu nomornya, jadi keluarkan lagi dari daftar.
            self.profile.update(|s| s.revoke(&self.me, now, device.name.as_str()))?;
            let _ = self.publish();
            return Err(e);
        }
        Ok(device.name)
    }

    /// Cabut satu perangkat: simpan daftar baru, unggah, lalu perbarui ACL.
    pub fn revoke(&mut self, name: &str) -> Result<()> {
        let now = self.now();
        let (_, unsent) = self.profile.update(|s| s.revoke(&self.me, now, name))?;
        if unsent > 0 {
            self.events.push(Event::Unsent { count: unsent });
        }
        self.publish()
    }
}

fn install(me: &Identity, state: &State, token: &str) -> Result<()> {
    let acl = Acl::of(state.list()).sign(me);
    match Relay::new(state.relay().clone()).install(&acl, token) {
        Err(NetError::Status(401)) => Err(CliError::InstallRejected),
        other => Ok(other?),
    }
}

/// Tunggu pesan pairing ke-`n`. Relay menutup ruangnya setelah dua menit, dan klien berhenti
/// menunggu sendiri kalau relay itu tidak melakukannya.
fn wait_for(relay: &Relay, room: RoomId, n: usize) -> Result<Vec<u8>> {
    let started = Instant::now();
    loop {
        match relay.get_message(room, n) {
            Ok(Some(message)) => return Ok(message),
            Ok(None) if started.elapsed() > Duration::from_secs(WINDOW) => return Err(Error::PairingExpired.into()),
            Ok(None) => {}
            Err(NetError::Status(404)) => return Err(Error::PairingExpired.into()),
            Err(e) => return Err(e.into()),
        }
    }
}

// ---------------------------------------------------------------------------
// Perangkat baru
// ---------------------------------------------------------------------------

impl Client {
    /// Gabung ke grup lewat isi QR. `show_code` dipanggil setelah lawan bicaranya terbukti Mac.
    pub fn join(profile: Profile, qr: &str, name: &str, show_code: impl FnOnce(&Code)) -> Result<Client> {
        if profile.exists() {
            return Err(CliError::ProfileExists);
        }
        let qr = QrPayload::from_text(qr)?;
        let relay = Relay::new(qr.relay().clone());
        let me = Identity::generate()?;
        let (hello, join) = JoinHello::new(&qr, DeviceName::clean(name))?;
        match relay.put_message(qr.room(), 0, &hello) {
            Err(NetError::Status(409)) => return Err(CliError::QrUsed),
            Err(NetError::Status(404)) => return Err(Error::PairingExpired.into()),
            other => other?,
        }
        let proof = wait_for(&relay, qr.room(), 1)?;
        let (intro, code, waiting) = join.on_proof(&me, &proof)?;
        relay.put_message(qr.room(), 2, &intro)?;
        show_code(&code);
        let welcome = waiting.on_welcome(&me, &wait_for(&relay, qr.room(), 3)?)?;
        profile.create(&me, &State::joined(qr.relay().clone(), welcome, false))?;
        Client::open(profile)
    }
}

// ---------------------------------------------------------------------------
// Mengirim
// ---------------------------------------------------------------------------

impl Client {
    pub fn send_text(&mut self, text: &str) -> Result<()> {
        if text.is_empty() {
            return Err(CliError::EmptyText);
        }
        // 1. Pastikan daftarku terbaru. Tanpa jaringan, itemnya tetap masuk kotak keluar; daftarnya
        //    diperiksa lagi sebelum kotak itu dikosongkan.
        let online = match self.refresh_list() {
            Err(CliError::Offline(_)) => false,
            other => other.map(|()| true)?,
        };
        // 2 sampai 6. Nomor urut dan amplop jadi tersimpan dalam satu tulisan.
        let now = self.now();
        self.profile.update(|s| s.send_text(&self.me, now, text))?;
        // 7. Kirim, lalu hapus dari kotak keluar.
        if !online {
            return Err(CliError::Queued);
        }
        self.flush().map(drop).map_err(queued)
    }

    pub fn send_file(&mut self, path: &Path) -> Result<()> {
        let meta = std::fs::metadata(path)?;
        if !meta.is_file() {
            return Err(CliError::NotAFile);
        }
        if meta.len() > MAX_FILE {
            return Err(CliError::FileTooBig);
        }
        self.refresh_list()?;
        // Diperiksa sebelum mengunggah, supaya 100 MB tidak terkirim percuma.
        self.profile.state()?.ready_to_send()?;
        for _ in 0..3 {
            let manifest = self.upload(path)?;
            let now = self.now();
            let (_, seq) = self.profile.update(|s| s.send_file(&self.me, now, &manifest))?;
            let lost = self.flush().map_err(queued)?;
            if !lost.contains(&seq) {
                return Ok(());
            }
            // Relay sudah membersihkan blob itu. Ulangi dari awal, dengan kunci dan ID baru.
        }
        Err(CliError::Relay(410))
    }

    /// Enkripsi dengan kunci baru ke berkas sementara, lalu unggah dengan ID baru. Memorinya tetap,
    /// dan ukuran akhirnya diketahui sebelum unggahan dimulai.
    fn upload(&mut self, path: &Path) -> Result<Manifest> {
        let mut source = std::fs::File::open(path)?;
        let mut sealed_file = tempfile::tempfile()?;
        let sealed = encrypt_file(&mut source, &mut sealed_file)?;
        let blob = BlobId::random()?;
        match self.session.put_blob(blob, &mut sealed_file, ciphertext_len(sealed.size)) {
            Err(NetError::Status(507)) => return Err(CliError::QuotaFull),
            other => other?,
        }
        let name = path.file_name().unwrap_or_default().to_string_lossy();
        Ok(sealed.into_manifest(blob, &name))
    }

    /// Kosongkan kotak keluar, tertua lebih dulu. Hasilnya nomor item yang file-nya sudah tidak ada
    /// di relay.
    ///
    /// Kuncinya mencegah dua proses mengirim isi kotak yang sama: kalau urutannya tertukar, item
    /// yang tersalip akan ditolak penerima sebagai item lama.
    pub fn flush(&mut self) -> Result<Vec<Seq>> {
        let mut lost = Vec::new();
        if self.profile.state()?.next_outgoing().is_none() {
            return Ok(lost);
        }
        let _lock = self.profile.lock("keluar.lock")?;
        loop {
            let state = self.profile.state()?;
            let Some(out) = state.next_outgoing() else { return Ok(lost) };
            match self.session.send(out.raw(), out.blob()) {
                Ok(()) => {}
                Err(NetError::Status(410)) => lost.push(out.seq()),
                Err(NetError::Status(507)) => return Err(CliError::QueueFull),
                Err(e) => return Err(e.into()),
            }
            self.profile.update(|s| Ok(s.delivered(out.seq())))?;
        }
    }
}

fn queued(e: CliError) -> CliError {
    match e {
        CliError::Offline(_) => CliError::Queued,
        other => other,
    }
}

// ---------------------------------------------------------------------------
// Daftar perangkat
// ---------------------------------------------------------------------------

impl Client {
    fn refresh_list(&mut self) -> Result<()> {
        let mine = self.profile.state()?.list().version();
        let (relay_says, raw) = self.session.list(mine)?;
        self.seen = relay_says;
        self.sync_list(relay_says, raw)
    }

    /// Relay baru saja menyebut versi daftarnya. Perangkat biasa mengambil yang lebih baru; Mac
    /// mengunggah ulang kalau punya relay tertinggal.
    fn sync_list(&mut self, relay_says: ListVersion, raw: Option<Vec<u8>>) -> Result<()> {
        let state = self.profile.state()?;
        let mine = state.list().version();
        if state.is_mac() {
            if state.should_publish(relay_says) {
                self.publish()?;
            } else if relay_says > mine && self.told.insert((state.list().mac().name.clone(), relay_says)) {
                self.events.push(Event::RelayAhead { relay: relay_says, mine });
            }
            return Ok(());
        }
        let now = self.now();
        if !self.gate.should_fetch(&state, relay_says, now) {
            return Ok(());
        }
        let raw = match raw {
            Some(raw) => Some(raw),
            None => self.session.list(mine)?.1,
        };
        // Relay menyebut versi baru tetapi tidak memberikannya: perlakukan seperti daftar rusak.
        let Some(raw) = raw else {
            self.gate.rejected(now);
            return Ok(());
        };
        match self.profile.update(|s| s.accept_list(&self.me, now, &raw)) {
            Ok((state, list)) => {
                self.events.push(Event::ListChanged { added: list.added, removed: list.removed });
                if list.unsent > 0 {
                    self.events.push(Event::Unsent { count: list.unsent });
                }
                list.released.into_iter().for_each(|got| self.report(state.list(), got));
                Ok(())
            }
            Err(CliError::Core(Error::Revoked)) => Err(Error::Revoked.into()),
            Err(CliError::Core(why)) => {
                self.gate.rejected(now);
                self.log(&format!("daftar perangkat ditolak: {why}"));
                Ok(())
            }
            Err(other) => Err(other),
        }
    }
}

// ---------------------------------------------------------------------------
// Menerima
// ---------------------------------------------------------------------------

impl Client {
    /// Satu putaran: ambil paling banyak satu amplop. `true` kalau ada.
    ///
    /// Pakai [`Client::take_events`] setelah setiap putaran, bukan setelah semuanya selesai. Item
    /// yang sudah di-ack tidak akan dikirim lagi, jadi program yang mati sebelum memakainya
    /// kehilangan semua yang belum diambil.
    pub fn poll(&mut self, wait: Option<u64>) -> Result<bool> {
        self.flush_quietly()?;
        let inbox = self.session.inbox(wait, self.seen)?;
        self.seen = inbox.list_version;
        // Daftar lebih dulu. Tanpa itu, item dari perangkat yang baru ditambahkan akan ditolak.
        self.sync_list(inbox.list_version, None)?;
        let found = inbox.item.is_some();
        if let Some((id, raw)) = inbox.item {
            // Simpan ke disk, kirim ack, baru pakai isinya. Kalau ack-nya gagal, isinya tetap
            // dipakai: nomornya sudah tercatat, jadi kiriman ulangnya akan ditolak.
            let now = self.now();
            let (state, got) = self.profile.update(|s| Ok(s.receive(&self.me, now, &raw)))?;
            let acked = self.session.ack(id);
            self.report(state.list(), got);
            acked?;
        }
        self.report_overdue_claims()?;
        Ok(found)
    }

    /// Kotak keluar yang bermasalah tidak boleh menghentikan penerimaan, kecuali relay-nya memang
    /// tidak terjangkau.
    fn flush_quietly(&mut self) -> Result<()> {
        match self.flush() {
            Ok(lost) => {
                self.events.extend(lost.iter().map(|_| Event::UploadLost));
                Ok(())
            }
            Err(e @ (CliError::Offline(_) | CliError::LoginRejected | CliError::Io(_))) => Err(e),
            Err(e) => {
                self.log(&format!("kotak keluar tertunda: {e}"));
                Ok(())
            }
        }
    }

    fn report(&mut self, list: &DeviceList, got: Received) {
        self.junk = if matches!(got, Received::Rejected(_)) { self.junk.saturating_add(1) } else { 0 };
        let name = |id: &DeviceId| list.get(id).map_or_else(|| DeviceName::clean("?"), |d| d.name.clone());
        match got {
            Received::Accepted { item, missing, older_list } => {
                let from = name(&item.sender);
                if missing > 0 {
                    self.events.push(Event::Missing { from: from.clone(), count: missing });
                }
                if older_list {
                    self.events.push(Event::OlderList { from: from.clone() });
                }
                // File diunduh lewat `download_pending`, dari amplop yang tersimpan di state.
                if let Content::Text(text) = item.content {
                    self.events.push(Event::Text { from, text, sent: item.time });
                }
            }
            Received::Held { sender, claimed } => {
                self.events.push(Event::Held { from: name(&sender), claimed });
            }
            // Kiriman ulang itu wajar: relay mengirim lagi kalau ack-nya hilang di jalan. Cukup dicatat.
            Received::Rejected(Error::Replay) => self.log("item ditolak: kiriman ulang"),
            Received::Rejected(why) => {
                self.log(&format!("item ditolak: {why}"));
                self.events.push(Event::Rejected);
            }
        }
    }

    fn report_overdue_claims(&mut self) -> Result<()> {
        for late in self.profile.state()?.overdue_claims(self.now()) {
            if self.told.insert((late.name.clone(), late.claimed)) {
                self.events.push(Event::OverdueClaim { from: late.name, claimed: late.claimed });
            }
        }
        Ok(())
    }

    /// Adakah file yang manifestnya sudah diterima tetapi isinya belum diunduh?
    pub fn awaits_files(&self) -> Result<bool> {
        Ok(self.profile.state()?.kept_items(&self.me).iter().any(|item| matches!(item.content, Content::File(_))))
    }

    /// Unduh file yang manifestnya sudah diterima. Kalau sambungannya putus, manifestnya tetap
    /// tersimpan dan unduhannya diulang nanti.
    pub fn download_pending(&mut self) -> Result<()> {
        let state = self.profile.state()?;
        for item in state.kept_items(&self.me) {
            let Content::File(manifest) = item.content else { continue };
            let from = state.name_of(&item.sender).cloned().unwrap_or_else(|| DeviceName::clean("?"));
            let event = match self.download(&manifest)? {
                Ok(path) => Event::File { from, path, size: manifest.size },
                Err(why) => {
                    self.log(&format!("file ditolak: {why:?}"));
                    Event::FileFailed { from, name: safe_name(&manifest.name), why }
                }
            };
            self.profile.update(|s| Ok(s.forget(item.sender, item.seq)))?;
            self.events.push(event);
        }
        Ok(())
    }

    /// Nama berkas sementara memuat nomor perangkat, karena beberapa profil bisa memakai folder yang sama.
    fn partial_prefix(&self) -> Result<String> {
        Ok(format!(".clip-{}-", self.profile.state()?.my_id()))
    }

    /// Buang sisa unduhan dari proses yang mati mendadak. Hanya milik profil ini, dan hanya aman
    /// dipanggil saat tidak ada `watch` lain untuk profil yang sama.
    pub fn clean_partial_downloads(&self) {
        let (Ok(prefix), Ok(entries)) = (self.partial_prefix(), std::fs::read_dir(&self.downloads)) else { return };
        for entry in entries.flatten() {
            let name = entry.file_name();
            if name.to_str().is_some_and(|n| n.starts_with(&prefix) && n.ends_with(PARTIAL)) {
                let _ = std::fs::remove_file(entry.path());
            }
        }
    }

    /// `Err` luar berarti boleh dicoba lagi. `Err` dalam berarti file ini tidak akan pernah beres.
    fn download(&mut self, manifest: &Manifest) -> Result<std::result::Result<PathBuf, FileProblem>> {
        if manifest.size > MAX_FILE {
            return Ok(Err(FileProblem::TooBig));
        }
        // Berkasnya dibuat dulu. Folder yang tidak boleh ditulisi tidak perlu menghabiskan jaringan.
        let prefix = self.partial_prefix()?;
        let mut tmp = tempfile::Builder::new().prefix(&prefix).suffix(PARTIAL).tempfile_in(&self.downloads)?;
        let body = match self.session.get_blob(manifest.blob) {
            Err(NetError::Status(404)) => return Ok(Err(FileProblem::Gone)),
            other => other?,
        };
        // Satu byte di atas yang dijanjikan sudah cukup untuk tahu bahwa isinya kelebihan.
        let limit = ciphertext_len(manifest.size).saturating_add(1);
        let mut body = Network { inner: body.take(limit), broken: None };
        match decrypt_file(manifest, &mut body, &mut tmp) {
            Ok(()) => {}
            Err(Error::Io(kind)) => {
                // `tmp` terhapus sendiri. Bedakan jaringan yang putus dari disk yang penuh.
                return Err(body.broken.map_or_else(|| CliError::Io(kind.into()), CliError::Offline));
            }
            Err(why) => {
                self.log(&format!("isi file ditolak: {why}"));
                return Ok(Err(FileProblem::Damaged));
            }
        }
        tmp.as_file().sync_all()?;
        Ok(Ok(self.reveal(tmp, &safe_name(&manifest.name))?))
    }

    /// Beri file yang sudah lolos semua pemeriksaan nama aslinya, tanpa menimpa yang sudah ada.
    fn reveal(&self, mut tmp: tempfile::NamedTempFile, name: &str) -> Result<PathBuf> {
        let (stem, ext) = match name.rsplit_once('.') {
            Some((stem, ext)) => (stem, format!(".{ext}")),
            None => (name, String::new()),
        };
        let numbered = (2..10_000).map(|n| format!("{stem} ({n}){ext}"));
        for candidate in std::iter::once(name.to_owned()).chain(numbered) {
            let path = self.downloads.join(candidate);
            match tmp.persist_noclobber(&path) {
                Ok(_) => return Ok(path),
                Err(e) if e.error.kind() == std::io::ErrorKind::AlreadyExists => tmp = e.file,
                Err(e) => return Err(e.error.into()),
            }
        }
        Err(CliError::Io(std::io::ErrorKind::AlreadyExists.into()))
    }
}

/// Mencatat kegagalan membaca dari jaringan, supaya tidak tertukar dengan kegagalan menulis ke disk.
struct Network<R> {
    inner: R,
    broken: Option<String>,
}

impl<R: Read> Read for Network<R> {
    fn read(&mut self, buf: &mut [u8]) -> std::io::Result<usize> {
        self.inner.read(buf).inspect_err(|e| self.broken = Some(e.to_string()))
    }
}
