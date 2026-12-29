//! State satu perangkat, dan semua keputusan yang bergantung padanya.
//!
//! Semua fungsi di sini mengambil `&self` dan mengembalikan [`Change`]: state baru yang **belum
//! tersimpan**, beserta hasilnya. Hasil itu hanya bisa dikeluarkan lewat [`Change::commit`], yang
//! menyimpan lebih dulu. Jadi aturan 4 di laporan, "simpan nomor urut sebelum dipakai", dijaga
//! compiler: isi item yang state-nya belum tersimpan tidak bisa disentuh.
//!
//! Daftar perangkat, nomor urut, kotak tunggu, dan kotak keluar ada di satu nilai, jadi selalu
//! tersimpan dalam satu tulisan dan tidak ada yang tertinggal.

use std::collections::BTreeMap;
use std::fmt;

use crate::Error;
use crate::codec::{Decode, Encode, Reader, Writer};
use crate::envelope::{Envelope, Kind};
use crate::file::Manifest;
use crate::ids::{BlobId, DeviceId, ListVersion, RelayUrl, Seq, Time};
use crate::item::{Content, Opened, open, reopen, seal_file, seal_text};
use crate::keys::Identity;
use crate::list::{Device, DeviceList, open_list, seal_list};
use crate::names::DeviceName;
use crate::pairing::Welcome;

/// Isi kotak tunggu paling banyak. Selebihnya ditolak.
pub const MAX_HOLD: usize = 10;
/// Amplop diterima yang masih disimpan, per jenis (file dan teks).
pub const MAX_KEPT: usize = 20;
/// Item yang boleh menunggu dikirim.
pub const MAX_OUTBOX: usize = 50;
/// Setelah sekian detik, klaim yang daftarnya belum datang ditampilkan ke pengguna.
const CLAIM_PATIENCE: u64 = 60;
/// Setelah daftar ditolak, tunggu sekian detik sebelum mengambilnya lagi.
const LIST_RETRY: u64 = 60;

/// Tempat state disimpan. Penerapannya ada di luar crate ini: berkas di Mac, IndexedDB di
/// browser, memori di test. `save` baru boleh mengembalikan `Ok` setelah tulisannya selamat.
pub trait Storage {
    type Error;
    fn save(&mut self, state: &State) -> Result<(), Self::Error>;
}

/// Perubahan yang belum tersimpan.
#[must_use = "belum tersimpan: panggil commit()"]
pub struct Change<T> {
    state: State,
    value: T,
}

impl<T> Change<T> {
    /// Simpan, lalu serahkan state baru dan hasilnya. Kalau penyimpanan gagal, keduanya hilang dan
    /// state lama tetap berlaku.
    pub fn commit<S: Storage + ?Sized>(self, storage: &mut S) -> Result<(State, T), S::Error> {
        storage.save(&self.state)?;
        Ok((self.state, self.value))
    }
}

/// Pengirim mengaku memakai versi daftar yang belum kupunya.
#[derive(Clone, Copy)]
struct Claim {
    version: ListVersion,
    since: Time,
}

/// Amplop jadi yang menunggu diterima relay. Kalau gagal, byte yang sama persis dikirim lagi.
#[derive(Clone)]
pub struct Outgoing {
    seq: Seq,
    blob: Option<BlobId>,
    raw: Vec<u8>,
}

impl Outgoing {
    pub fn seq(&self) -> Seq {
        self.seq
    }

    /// Untuk file: blob yang harus diklaim item ini di relay.
    pub fn blob(&self) -> Option<BlobId> {
        self.blob
    }

    pub fn raw(&self) -> &[u8] {
        &self.raw
    }

    fn only_for_members_of(&self, list: &DeviceList) -> bool {
        Envelope::parse(&self.raw).is_ok_and(|env| env.recipients().all(|id| list.get(&id).is_some()))
    }
}

/// Hanya ada di Mac: daftar terbaru yang sudah tertutup, siap diunggah lagi kapan saja.
#[derive(Clone)]
struct Master {
    envelope: Vec<u8>,
    /// Versi terakhir yang sudah dikonfirmasi relay, daftar maupun ACL-nya.
    published: ListVersion,
}

#[derive(Clone)]
pub struct State {
    relay: RelayUrl,
    my_id: DeviceId,
    list: DeviceList,
    /// Nomor urut terakhir yang kupakai.
    last_sent: Seq,
    /// Nomor urut terakhir yang diterima, per pengirim. Hanya naik, dan tidak pernah dihapus.
    last_seen: BTreeMap<DeviceId, Seq>,
    /// Kotak tunggu: item sah yang butuh daftar lebih baru.
    hold: Vec<Vec<u8>>,
    claims: BTreeMap<DeviceId, Claim>,
    /// Kotak keluar.
    outbox: Vec<Outgoing>,
    /// Amplop yang sudah diterima tetapi masih dibutuhkan. Tetap tertutup, jadi kunci file dan isi
    /// teks tidak pernah tertulis di disk.
    kept: Vec<Vec<u8>>,
    /// PWA menampilkan teks sampai disalin, jadi amplop teksnya ikut disimpan. CLI langsung
    /// memakainya, jadi hanya manifest file yang disimpan.
    keep_texts: bool,
    master: Option<Master>,
}

/// Nasib satu amplop. Ketiganya sama-sama harus di-ack setelah tersimpan.
#[derive(Debug)]
pub enum Received {
    Accepted {
        item: Opened,
        /// Berapa item sebelum ini yang tidak sampai: dibuang relay atau kedaluwarsa.
        missing: u64,
        /// Pengirimnya masih memakai daftar lama.
        older_list: bool,
    },
    /// Masuk kotak tunggu sampai daftar yang lebih baru datang.
    Held {
        sender: DeviceId,
        claimed: ListVersion,
    },
    Rejected(Error),
}

/// Hasil menerima daftar baru.
#[derive(Debug)]
pub struct ListAccepted {
    pub added: Vec<DeviceName>,
    pub removed: Vec<DeviceName>,
    /// Isi kotak tunggu yang diproses ulang, sesuai urutan datangnya.
    pub released: Vec<Received>,
    /// Item di kotak keluar yang dibatalkan, karena sudah dibungkus untuk perangkat yang dicabut.
    pub unsent: usize,
}

/// Klaim yang daftarnya tidak datang juga. Relay menahan daftar itu, atau pengirimnya berbohong.
#[derive(Debug, PartialEq, Eq)]
pub struct OverdueClaim {
    pub name: DeviceName,
    pub claimed: ListVersion,
}

// ---------------------------------------------------------------------------
// Membuat dan membaca
// ---------------------------------------------------------------------------

impl State {
    /// Mac pertama: grup baru yang hanya berisi dirinya.
    pub fn new_group(me: &Identity, relay: RelayUrl, name: DeviceName, now: Time) -> Result<State, Error> {
        let keys = me.public();
        let mac = Device { id: DeviceId::random()?, name, sign_pk: keys.sign_pk, kem_pk: keys.kem_pk };
        let list = DeviceList::new(mac);
        let master = Master { envelope: seal_list(me, &list, now)?, published: ListVersion(0) };
        Ok(State { master: Some(master), ..State::empty(relay, list.mac().id, list, false) })
    }

    /// Perangkat baru, setelah pairing selesai.
    pub fn joined(relay: RelayUrl, welcome: Welcome, keep_texts: bool) -> State {
        State::empty(relay, welcome.id, welcome.list, keep_texts)
    }

    fn empty(relay: RelayUrl, my_id: DeviceId, list: DeviceList, keep_texts: bool) -> State {
        State {
            relay,
            my_id,
            list,
            last_sent: Seq(0),
            last_seen: BTreeMap::new(),
            hold: Vec::new(),
            claims: BTreeMap::new(),
            outbox: Vec::new(),
            kept: Vec::new(),
            keep_texts,
            master: None,
        }
    }

    pub fn relay(&self) -> &RelayUrl {
        &self.relay
    }

    pub fn my_id(&self) -> DeviceId {
        self.my_id
    }

    pub fn list(&self) -> &DeviceList {
        &self.list
    }

    pub fn is_mac(&self) -> bool {
        self.master.is_some()
    }

    /// Nama pengirim menurut daftar milikku, untuk ditampilkan.
    pub fn name_of(&self, id: &DeviceId) -> Option<&DeviceName> {
        self.list.get(id).map(|d| &d.name)
    }
}

// ---------------------------------------------------------------------------
// Menerima
// ---------------------------------------------------------------------------

impl State {
    /// Proses satu amplop dari relay. Apa pun hasilnya, simpan dulu, lalu ack, baru pakai isinya.
    pub fn receive(&self, me: &Identity, now: Time, raw: &[u8]) -> Change<Received> {
        // Amplop yang sedang ditahan juga dihitung "sudah pernah datang". Kalau tidak, relay bisa
        // memenuhi kotak tunggu dengan salinan dari satu amplop yang sama.
        let last = Envelope::parse(raw).ok().and_then(|env| {
            let sender = env.header().sender;
            self.last_seen.get(&sender).copied().max(self.newest_held(&sender))
        });
        let mut next = self.clone();
        let value = next.take_in(me, now, raw, last);
        Change { state: next, value }
    }

    fn newest_held(&self, sender: &DeviceId) -> Option<Seq> {
        let headers = self.hold.iter().filter_map(|raw| Some(*Envelope::parse(raw).ok()?.header()));
        headers.filter(|h| h.sender == *sender).map(|h| h.seq).max()
    }

    /// `open` tidak mengubah apa pun, dan `self` baru disentuh setelah ia menyatakan tanda
    /// tangannya sah. Amplop palsu bernomor raksasa jadi tidak meninggalkan bekas.
    fn take_in(&mut self, me: &Identity, now: Time, raw: &[u8], last: Option<Seq>) -> Received {
        match open(me, self.my_id, &self.list, last, raw) {
            Ok(item) => self.accept(item, raw),
            Err(Error::NeedList(claimed)) => self.wait_for_list(raw, claimed, now),
            Err(reason) => Received::Rejected(reason),
        }
    }

    fn accept(&mut self, item: Opened, raw: &[u8]) -> Received {
        if let Err(reason) = self.keep(&item.content, raw) {
            return Received::Rejected(reason);
        }
        // Item pertama dari pengirim yang baru dikenal adalah titik awal, bukan lompatan.
        let missing = match self.last_seen.insert(item.sender, item.seq) {
            Some(last) => item.seq.0.saturating_sub(last.0).saturating_sub(1),
            None => 0,
        };
        let older_list = item.list_version < self.list.version();
        Received::Accepted { item, missing, older_list }
    }

    /// Hanya sampai di sini kalau tanda tangannya sah dan versinya memang di atas milikku.
    fn wait_for_list(&mut self, raw: &[u8], claimed: ListVersion, now: Time) -> Received {
        // Hanya Mac yang membuat daftar, jadi versi di atas miliknya pasti bohong.
        if self.is_mac() {
            return Received::Rejected(Error::ClaimAboveMac);
        }
        let sender = match Envelope::parse(raw) {
            Ok(env) => env.header().sender,
            Err(reason) => return Received::Rejected(reason),
        };
        // Klaim dicatat walaupun kotaknya penuh. Waktunya dihitung dari klaim pertama.
        self.claims
            .entry(sender)
            .and_modify(|c| c.version = c.version.max(claimed))
            .or_insert(Claim { version: claimed, since: now });
        if self.hold.len() >= MAX_HOLD {
            return Received::Rejected(Error::HoldFull);
        }
        self.hold.push(raw.to_vec());
        Received::Held { sender, claimed }
    }

    fn keep(&mut self, content: &Content, raw: &[u8]) -> Result<(), Error> {
        let kind = match content {
            Content::File(_) => Kind::File,
            Content::Text(_) if self.keep_texts => Kind::Text,
            Content::Text(_) => return Ok(()),
        };
        let same_kind = |raw: &Vec<u8>| Envelope::parse(raw).is_ok_and(|env| env.header().kind == kind);
        if self.kept.iter().filter(|raw| same_kind(raw)).count() >= MAX_KEPT {
            match (kind, self.kept.iter().position(same_kind)) {
                // Teks tertua mengalah. File tidak, karena yang tergusur akan hilang diam-diam.
                (Kind::Text, Some(oldest)) => {
                    self.kept.remove(oldest);
                }
                _ => return Err(Error::TooManyFiles),
            }
        }
        self.kept.push(raw.to_vec());
        Ok(())
    }

    /// Amplop yang tersimpan, dibuka lagi. Dipakai setelah program dinyalakan ulang: untuk
    /// mengulang unduhan yang putus, atau menampilkan teks yang belum disalin.
    pub fn kept_items(&self, me: &Identity) -> Vec<Opened> {
        self.kept.iter().filter_map(|raw| reopen(me, self.my_id, &self.list, raw).ok()).collect()
    }

    /// Unduhan selesai, atau pengguna menghapus itemnya.
    pub fn forget(&self, sender: DeviceId, seq: Seq) -> Change<()> {
        let mut next = self.clone();
        next.kept.retain(|raw| {
            Envelope::parse(raw).is_ok_and(|env| (env.header().sender, env.header().seq) != (sender, seq))
        });
        Change { state: next, value: () }
    }

    /// Klaim yang sudah lewat satu menit dan daftarnya belum datang juga.
    pub fn overdue_claims(&self, now: Time) -> Vec<OverdueClaim> {
        let late = self.claims.iter().filter(|(_, c)| now.since(c.since).is_some_and(|age| age >= CLAIM_PATIENCE));
        late.filter_map(|(id, c)| Some(OverdueClaim { name: self.name_of(id)?.clone(), claimed: c.version })).collect()
    }
}

// ---------------------------------------------------------------------------
// Daftar perangkat
// ---------------------------------------------------------------------------

impl State {
    /// Terima daftar baru dari `/v1/list`, lalu proses ulang kotak tunggu mulai dari mencari
    /// pengirimnya, karena pengirim itu mungkin baru saja dicabut.
    pub fn accept_list(&self, me: &Identity, now: Time, raw: &[u8]) -> Result<Change<ListAccepted>, Error> {
        let list = open_list(me, self.my_id, &self.list, raw)?;
        let missing_from = |a: &DeviceList, b: &DeviceList| -> Vec<DeviceName> {
            a.iter().filter(|d| b.get(&d.id).is_none()).map(|d| d.name.clone()).collect()
        };
        let added = missing_from(&list, &self.list);
        let removed = missing_from(&self.list, &list);

        let mut next = self.clone();
        let unsent = next.replace_list(list);
        let waiting = std::mem::take(&mut next.hold);
        let released = waiting
            .iter()
            .map(|raw| {
                let sender = Envelope::parse(raw).ok().map(|env| env.header().sender);
                let last = sender.and_then(|id| next.last_seen.get(&id).copied());
                next.take_in(me, now, raw, last)
            })
            .collect();
        Ok(Change { state: next, value: ListAccepted { added, removed, released, unsent } })
    }

    /// Pasang daftar baru dan buang semua yang bergantung pada perangkat yang sudah tidak ada.
    fn replace_list(&mut self, list: DeviceList) -> usize {
        self.claims.retain(|id, c| c.version > list.version() && list.get(id).is_some());
        self.kept.retain(|raw| Envelope::parse(raw).is_ok_and(|env| list.get(&env.header().sender).is_some()));
        // Amplop di kotak keluar sudah terlanjur dibungkus. Kalau salah satu penerimanya dicabut,
        // mengirimnya sekarang berarti memberi perangkat itu item baru.
        let before = self.outbox.len();
        self.outbox.retain(|out| out.only_for_members_of(&list));
        self.list = list;
        before.saturating_sub(self.outbox.len())
    }

    /// Mac: tambahkan perangkat yang lolos pairing. Nama yang sudah dipakai mendapat nomor.
    pub fn add_device(&self, me: &Identity, now: Time, mut device: Device) -> Result<Change<Device>, Error> {
        let numbered = (2..).map(|n| device.name.numbered(n));
        let free =
            std::iter::once(device.name.clone()).chain(numbered).find(|n| self.list.by_name(n.as_str()).is_none());
        device.name = free.ok_or(Error::BadList)?;
        let (state, _) = self.change_list(me, now, self.list.with(device.clone())?)?;
        Ok(Change { state, value: device })
    }

    /// Mac: buat daftar baru tanpa perangkat ini. Hasilnya jumlah item di kotak keluar yang batal.
    pub fn revoke(&self, me: &Identity, now: Time, name: &str) -> Result<Change<usize>, Error> {
        if !self.is_mac() {
            return Err(Error::OnlyMac);
        }
        let id = self.list.by_name(name).ok_or(Error::NoSuchDevice)?.id;
        let (state, unsent) = self.change_list(me, now, self.list.without(&id)?)?;
        Ok(Change { state, value: unsent })
    }

    fn change_list(&self, me: &Identity, now: Time, list: DeviceList) -> Result<(State, usize), Error> {
        let mut next = self.clone();
        let master = next.master.as_mut().ok_or(Error::OnlyMac)?;
        master.envelope = seal_list(me, &list, now)?;
        let unsent = next.replace_list(list);
        Ok((next, unsent))
    }

    /// Mac: amplop jenis 3 berisi daftar terbaru, untuk `PUT /v1/list`.
    pub fn list_envelope(&self) -> Option<&[u8]> {
        self.master.as_ref().map(|m| m.envelope.as_slice())
    }

    /// Mac: apakah daftar harus diunggah? Ya kalau belum pernah berhasil, atau kalau relay menyebut
    /// versi yang lebih rendah karena salinannya hilang.
    pub fn should_publish(&self, relay_says: ListVersion) -> bool {
        let mine = self.list.version();
        self.master.as_ref().is_some_and(|m| m.published < mine || relay_says < mine)
    }

    /// Mac: relay sudah menerima daftar dan ACL versi ini.
    pub fn published(&self, version: ListVersion) -> Change<()> {
        let mut next = self.clone();
        if let Some(master) = &mut next.master {
            master.published = master.published.max(version);
        }
        Change { state: next, value: () }
    }
}

// ---------------------------------------------------------------------------
// Mengirim
// ---------------------------------------------------------------------------

impl State {
    /// Boleh mengirim sekarang?
    pub fn ready_to_send(&self) -> Result<(), Error> {
        // Satu item sah yang menyebut daftar lebih baru sudah cukup untuk berhenti: daftar yang
        // belum kupunya mungkin berisi pencabutan.
        if !self.claims.is_empty() {
            return Err(Error::Blocked);
        }
        if self.master.as_ref().is_some_and(|m| m.published < self.list.version()) {
            return Err(Error::ListNotPublished);
        }
        if self.list.recipients(self.my_id).is_empty() {
            return Err(Error::NoRecipients);
        }
        if self.outbox.len() >= MAX_OUTBOX {
            return Err(Error::OutboxFull);
        }
        Ok(())
    }

    pub fn send_text(&self, me: &Identity, now: Time, text: &str) -> Result<Change<Seq>, Error> {
        self.send(None, |seq| seal_text(me, self.my_id, &self.list, seq, now, text))
    }

    /// Kirim manifest untuk file yang sudah selesai diunggah.
    pub fn send_file(&self, me: &Identity, now: Time, manifest: &Manifest) -> Result<Change<Seq>, Error> {
        self.send(Some(manifest.blob), |seq| seal_file(me, self.my_id, &self.list, seq, now, manifest))
    }

    /// Nomor urut dan amplop jadinya masuk kotak keluar dalam satu perubahan. Program yang mati
    /// setelah ini mengirim ulang byte yang sama; yang mati sebelumnya tidak memakai nomor apa pun.
    fn send(
        &self,
        blob: Option<BlobId>,
        seal: impl FnOnce(Seq) -> Result<Vec<u8>, Error>,
    ) -> Result<Change<Seq>, Error> {
        self.ready_to_send()?;
        let seq = self.last_sent.next().ok_or(Error::BadValue)?;
        let raw = seal(seq)?;
        let mut next = self.clone();
        next.last_sent = seq;
        next.outbox.push(Outgoing { seq, blob, raw });
        Ok(Change { state: next, value: seq })
    }

    /// Amplop tertua yang belum diterima relay. Selama pengiriman dihentikan, tidak ada.
    pub fn next_outgoing(&self) -> Option<&Outgoing> {
        self.outbox.first().filter(|_| self.claims.is_empty())
    }

    /// Relay sudah menerima item ini, atau item ini dibatalkan.
    pub fn delivered(&self, seq: Seq) -> Change<()> {
        let mut next = self.clone();
        next.outbox.retain(|out| out.seq != seq);
        Change { state: next, value: () }
    }
}

/// Kapan boleh mengambil daftar dari relay. Tidak perlu disimpan ke disk.
#[derive(Debug, Default)]
pub struct ListGate {
    rejected_at: Option<Time>,
}

impl ListGate {
    pub fn should_fetch(&self, state: &State, relay_says: ListVersion, now: Time) -> bool {
        let waited = |at: Time| now.since(at).is_none_or(|age| age >= LIST_RETRY);
        !state.is_mac() && relay_says > state.list().version() && self.rejected_at.is_none_or(waited)
    }

    /// Daftarnya ditolak. Tanpa jeda, relay bisa membuat klien mengunduh daftar rusak terus-menerus.
    pub fn rejected(&mut self, now: Time) {
        self.rejected_at = Some(now);
    }
}

// ---------------------------------------------------------------------------
// Bentuk di disk
// ---------------------------------------------------------------------------

impl fmt::Debug for State {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "State {{ my_id: {}, list_version: {}, .. }}", self.my_id, self.list.version().0)
    }
}

const MAGIC: [u8; 4] = *b"CLS1";

fn write_many<T>(w: &mut Writer, items: impl ExactSizeIterator<Item = T>, mut each: impl FnMut(&mut Writer, T)) {
    w.u32(u32::try_from(items.len()).unwrap_or(u32::MAX));
    items.for_each(|item| each(w, item));
}

/// Tidak memesan memori dari angka yang dibaca. Tiap putaran memakan minimal satu byte, jadi angka
/// palsu berhenti di `Error::Short`.
fn read_many<T, C: FromIterator<T>>(
    r: &mut Reader<'_>,
    mut each: impl FnMut(&mut Reader<'_>) -> Result<T, Error>,
) -> Result<C, Error> {
    let count = r.u32()?;
    (0..count).map(|_| each(r)).collect()
}

fn read_envelope(r: &mut Reader<'_>) -> Result<Vec<u8>, Error> {
    r.block(crate::envelope::MAX_ENVELOPE).map(<[u8]>::to_vec)
}

fn read_flag(r: &mut Reader<'_>) -> Result<bool, Error> {
    match r.u8()? {
        0 => Ok(false),
        1 => Ok(true),
        _ => Err(Error::BadValue),
    }
}

impl Encode for State {
    fn encode(&self, w: &mut Writer) {
        w.bytes(&MAGIC);
        self.relay.encode(w);
        self.my_id.encode(w);
        self.list.encode(w);
        self.last_sent.encode(w);
        w.u8(u8::from(self.keep_texts));
        write_many(w, self.last_seen.iter(), |w, (id, seq)| {
            id.encode(w);
            seq.encode(w);
        });
        write_many(w, self.claims.iter(), |w, (id, claim)| {
            id.encode(w);
            claim.version.encode(w);
            claim.since.encode(w);
        });
        write_many(w, self.hold.iter(), |w, raw| {
            w.block(raw);
        });
        write_many(w, self.outbox.iter(), |w, out| {
            out.seq.encode(w);
            w.u8(u8::from(out.blob.is_some()));
            out.blob.iter().for_each(|id| id.encode(w));
            w.block(&out.raw);
        });
        write_many(w, self.kept.iter(), |w, raw| {
            w.block(raw);
        });
        w.u8(u8::from(self.master.is_some()));
        if let Some(master) = &self.master {
            w.block(&master.envelope);
            master.published.encode(w);
        }
    }
}

impl Decode for State {
    fn decode(r: &mut Reader<'_>) -> Result<Self, Error> {
        if r.array()? != MAGIC {
            return Err(Error::BadVersion);
        }
        Ok(State {
            relay: RelayUrl::decode(r)?,
            my_id: DeviceId::decode(r)?,
            list: DeviceList::decode(r)?,
            last_sent: Seq::decode(r)?,
            keep_texts: read_flag(r)?,
            last_seen: read_many(r, |r| Ok((DeviceId::decode(r)?, Seq::decode(r)?)))?,
            claims: read_many(r, |r| {
                let id = DeviceId::decode(r)?;
                let claim = Claim { version: ListVersion::decode(r)?, since: Time::decode(r)? };
                Ok((id, claim))
            })?,
            hold: read_many(r, read_envelope)?,
            outbox: read_many(r, |r| {
                let seq = Seq::decode(r)?;
                let blob = if read_flag(r)? { Some(BlobId::decode(r)?) } else { None };
                Ok(Outgoing { seq, blob, raw: read_envelope(r)? })
            })?,
            kept: read_many(r, read_envelope)?,
            master: if read_flag(r)? {
                Some(Master { envelope: read_envelope(r)?, published: ListVersion::decode(r)? })
            } else {
                None
            },
        })
    }
}
