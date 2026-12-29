//! Bagian "Menerima teks" di laporan: urutan langkah dan tujuh aturan tambahannya.

mod common;

use clip_core::Error;
use clip_core::codec::{Decode, Encode};
use clip_core::envelope::{Envelope, Header, Kind, seal};
use clip_core::file::{Manifest, encrypt_file};
use clip_core::ids::{BlobId, DeviceId, ListVersion, RelayUrl, Seq, Time};
use clip_core::item::{Content, seal_text};
use clip_core::list::{DeviceList, seal_list};
use clip_core::names::DeviceName;
use clip_core::pairing::Welcome;
use clip_core::state::{Change, ListGate, MAX_HOLD, MAX_KEPT, MAX_OUTBOX, Received, State, Storage};
use common::{Dev, NOW, trio};

/// Disk buatan: mencatat tulisan terakhir, dan bisa dibuat gagal.
#[derive(Default)]
struct Disk {
    saved: Vec<u8>,
    writes: usize,
    broken: bool,
}

impl Storage for Disk {
    type Error = &'static str;
    fn save(&mut self, state: &State) -> Result<(), Self::Error> {
        if self.broken {
            return Err("disk penuh");
        }
        self.saved = state.to_bytes();
        self.writes += 1;
        Ok(())
    }
}

/// Satu perangkat lengkap dengan state dan disknya.
struct Client {
    dev: Dev,
    state: State,
    disk: Disk,
}

impl Client {
    fn commit<T>(&mut self, change: Change<T>) -> T {
        let (state, value) = change.commit(&mut self.disk).unwrap();
        self.state = state;
        value
    }

    fn receive(&mut self, raw: &[u8]) -> Received {
        self.receive_at(raw, NOW)
    }

    fn receive_at(&mut self, raw: &[u8], now: Time) -> Received {
        let change = self.state.receive(&self.dev.keys, now, raw);
        self.commit(change)
    }

    fn take_list(&mut self, list: &DeviceList, mac: &Client) -> Result<Vec<Received>, Error> {
        let raw = seal_list(&mac.dev.keys, list, NOW).unwrap();
        let change = self.state.accept_list(&self.dev.keys, NOW, &raw)?;
        Ok(self.commit(change).released)
    }

    /// Kirim lewat state, lalu anggap relay sudah menerimanya.
    fn send(&mut self, text: &str) -> Vec<u8> {
        let change = self.state.send_text(&self.dev.keys, NOW, text).unwrap();
        let seq = self.commit(change);
        let raw = self.state.next_outgoing().unwrap().raw().to_vec();
        let change = self.state.delivered(seq);
        self.commit(change);
        raw
    }
}

fn relay() -> RelayUrl {
    RelayUrl::parse("https://relay.example").unwrap()
}

/// Mac, iPhone, dan MatePad, semuanya memakai daftar versi 3 yang sudah diterima relay.
fn group() -> (Client, Client, Client) {
    let (mut mac, iphone, matepad) = trio();
    let state = State::new_group(&mac.keys, relay(), DeviceName::clean(mac.name), NOW).unwrap();
    mac.id = state.my_id();
    let mut mac = Client { dev: mac, state, disk: Disk::default() };
    for dev in [&iphone, &matepad] {
        let change = mac.state.add_device(&mac.dev.keys, NOW, dev.entry()).unwrap();
        mac.commit(change);
    }
    let change = mac.state.published(ListVersion(3));
    mac.commit(change);
    let phone = |dev: Dev| {
        let state = State::joined(relay(), Welcome { id: dev.id, list: mac.state.list().clone() }, false);
        Client { dev, state, disk: Disk::default() }
    };
    let (iphone, matepad) = (phone(iphone), phone(matepad));
    (mac, iphone, matepad)
}

fn accepted(r: Received) -> (String, u64) {
    match r {
        Received::Accepted { item, missing, .. } => match item.content {
            Content::Text(t) => (t.to_string(), missing),
            Content::File(m) => (m.name, missing),
        },
        other => panic!("seharusnya diterima: {other:?}"),
    }
}

fn rejected(r: Received) -> Error {
    match r {
        Received::Rejected(e) => e,
        other => panic!("seharusnya ditolak: {other:?}"),
    }
}

/// Item dengan header sembarang, ditandatangani `from`.
fn raw_item(from: &Dev, seq: u64, version: u64, to: &Dev) -> Vec<u8> {
    let header =
        Header { kind: Kind::Text, sender: from.id, seq: Seq(seq), list_version: ListVersion(version), time: NOW };
    seal(&from.keys, header, &[(to.id, to.keys.public().kem_pk)], b"x").unwrap()
}

#[test]
fn teks_dari_matepad_sampai_ke_mac() {
    let (mut mac, _, mut matepad) = group();
    let raw = matepad.send("halo");
    assert_eq!(accepted(mac.receive(&raw)), ("halo".into(), 0));
}

#[test]
fn amplop_yang_sama_hanya_diterima_sekali() {
    let (mut mac, _, mut matepad) = group();
    let raw = matepad.send("halo");
    accepted(mac.receive(&raw));
    assert_eq!(rejected(mac.receive(&raw)), Error::Replay);
    // Juga setelah program dinyalakan ulang dari disk.
    mac.state = State::from_bytes(&mac.disk.saved).unwrap();
    assert_eq!(rejected(mac.receive(&raw)), Error::Replay);
}

#[test]
fn urutan_yang_ditukar_yang_lama_ditolak() {
    let (mut mac, _, mut matepad) = group();
    let (first, second) = (matepad.send("satu"), matepad.send("dua"));
    assert_eq!(accepted(mac.receive(&second)).0, "dua");
    assert_eq!(rejected(mac.receive(&first)), Error::Replay);
}

/// Aturan 1 di laporan: state tidak berubah sebelum tanda tangan lolos.
#[test]
fn amplop_palsu_bernomor_raksasa_tidak_memblokir_pengirim_asli() {
    let (mut mac, _, mut matepad) = group();
    let thief = Dev { id: matepad.dev.id, keys: clip_core::keys::Identity::generate().unwrap(), name: "palsu" };
    let before = mac.state.to_bytes();
    for version in [3, 99] {
        let forged = raw_item(&thief, u64::MAX, version, &mac.dev);
        assert_eq!(rejected(mac.receive(&forged)), Error::BadSignature);
    }
    assert_eq!(mac.state.to_bytes(), before, "tidak ada satu byte pun yang berubah");
    assert_eq!(accepted(mac.receive(&matepad.send("asli"))).0, "asli");
}

#[test]
fn item_yang_ditolak_tidak_mengubah_state() {
    let (mut mac, iphone, mut matepad) = group();
    accepted(mac.receive(&matepad.send("satu")));
    let before = mac.state.to_bytes();
    let not_for_me = raw_item(&matepad.dev, 9, 3, &iphone.dev);
    assert_eq!(rejected(mac.receive(&not_for_me)), Error::NotForMe);
    assert_eq!(rejected(mac.receive(b"sampah")), Error::Short);
    assert_eq!(mac.state.to_bytes(), before);
}

#[test]
fn lompatan_nomor_urut_dihitung() {
    let (mut mac, _, mut matepad) = group();
    let raws: Vec<_> = (1..=5).map(|n| matepad.send(&format!("item {n}"))).collect();
    assert_eq!(accepted(mac.receive(&raws[0])).1, 0);
    assert_eq!(accepted(mac.receive(&raws[3])).1, 2, "item 2 dan 3 tidak sampai");
    assert_eq!(accepted(mac.receive(&raws[4])).1, 0);
}

#[test]
fn item_pertama_dari_pengirim_baru_adalah_titik_awal() {
    let (mut mac, _, mut matepad) = group();
    let raws: Vec<_> = (1..=6).map(|n| matepad.send(&format!("item {n}"))).collect();
    assert_eq!(accepted(mac.receive(&raws[4])).1, 0);
    assert_eq!(accepted(mac.receive(&raws[5])).1, 0);
}

/// "Simpan dulu, baru pakai": kalau disk gagal, isi item tidak pernah keluar dari `Change`.
#[test]
fn disk_gagal_berarti_isi_tidak_keluar() {
    let (mut mac, _, mut matepad) = group();
    let raw = matepad.send("halo");
    mac.disk.broken = true;
    let change = mac.state.receive(&mac.dev.keys, NOW, &raw);
    assert_eq!(change.commit(&mut mac.disk).map(|_| ()), Err("disk penuh"));
    // State di memori juga masih yang lama, jadi amplop yang sama bisa dicoba lagi.
    mac.disk.broken = false;
    assert_eq!(accepted(mac.receive(&raw)).0, "halo");
}

#[test]
fn nomor_urut_dan_amplop_tersimpan_dalam_satu_tulisan() {
    let (_, _, mut matepad) = group();
    let change = matepad.state.send_text(&matepad.dev.keys, NOW, "halo").unwrap();
    let writes = matepad.disk.writes;
    let seq = matepad.commit(change);
    assert_eq!(matepad.disk.writes, writes + 1);
    // Program mati di sini. Dari disk, amplopnya masih ada dan byte-nya sama persis.
    let again = State::from_bytes(&matepad.disk.saved).unwrap();
    let out = again.next_outgoing().unwrap();
    assert_eq!((out.seq(), out.raw()), (seq, matepad.state.next_outgoing().unwrap().raw()));
    // Item berikutnya memakai nomor baru, bukan nomor yang sama.
    let next = again.send_text(&matepad.dev.keys, NOW, "lagi").unwrap();
    assert_eq!(matepad.commit(next), Seq(seq.0 + 1));
}

#[test]
fn daftar_yang_terlambat_hanya_menahan_item_yang_membutuhkannya() {
    let (mac, mut iphone, mut matepad) = group();
    let extra = Dev::new(4, "ipad");
    let v4 = mac.state.list().with(extra.entry()).unwrap();
    // MatePad sudah punya versi 4, iPhone belum.
    matepad.take_list(&v4, &mac).unwrap();
    let (a, b) = (matepad.send("butuh v4: satu"), matepad.send("butuh v4: dua"));
    for raw in [&a, &b] {
        assert!(
            matches!(iphone.receive(raw), Received::Held { sender, claimed: ListVersion(4) } if sender == matepad.dev.id)
        );
    }
    // Item dari Mac yang masih memakai versi 3 tidak ikut tertahan.
    let old = seal_text(&mac.dev.keys, mac.dev.id, mac.state.list(), Seq(1), NOW, "dari Mac").unwrap();
    assert_eq!(accepted(iphone.receive(&old)).0, "dari Mac");
    // Daftarnya datang: keduanya terbuka, berurutan, tanpa lompatan palsu.
    let opened: Vec<_> = iphone.take_list(&v4, &mac).unwrap().into_iter().map(accepted).collect();
    assert_eq!(opened, [("butuh v4: satu".to_owned(), 0), ("butuh v4: dua".to_owned(), 0)]);
    // Item pertama dari perangkat baru langsung diterima.
    let raw = seal_text(&extra.keys, extra.id, &v4, Seq(1), NOW, "aku baru").unwrap();
    assert_eq!(accepted(iphone.receive(&raw)).0, "aku baru");
}

#[test]
fn satu_amplop_tertahan_menghentikan_pengiriman() {
    let (mac, mut iphone, matepad) = group();
    assert!(iphone.state.send_text(&iphone.dev.keys, NOW, "boleh").is_ok());
    // iPhone punya satu item yang belum sempat terkirim.
    let change = iphone.state.send_text(&iphone.dev.keys, NOW, "menunggu").unwrap();
    iphone.commit(change);
    iphone.receive(&raw_item(&matepad.dev, 1, 4, &iphone.dev));
    let blocked = iphone.state.send_text(&iphone.dev.keys, NOW, "jangan").map(|_| ());
    assert_eq!(blocked, Err(Error::Blocked));
    assert!(iphone.state.next_outgoing().is_none(), "kotak keluar juga ditahan");
    // Setelah daftarnya datang, mengirim boleh lagi.
    let v4 = mac.state.list().with(Dev::new(4, "ipad").entry()).unwrap();
    iphone.take_list(&v4, &mac).unwrap();
    assert!(iphone.state.next_outgoing().is_some());
    assert!(iphone.state.send_text(&iphone.dev.keys, NOW, "boleh lagi").is_ok());
}

#[test]
fn kotak_tunggu_paling_banyak_10_amplop() {
    let (_, mut iphone, matepad) = group();
    assert_eq!(MAX_HOLD, 10);
    for seq in 1..=10 {
        assert!(matches!(iphone.receive(&raw_item(&matepad.dev, seq, 9, &iphone.dev)), Received::Held { .. }));
    }
    assert_eq!(rejected(iphone.receive(&raw_item(&matepad.dev, 11, 9, &iphone.dev))), Error::HoldFull);
}

/// Relay hanya punya satu amplop yang butuh daftar baru, lalu mengirimnya berkali-kali.
#[test]
fn amplop_tertahan_tidak_bisa_digandakan_untuk_memenuhi_kotak() {
    let (_, mut iphone, matepad) = group();
    let raw = raw_item(&matepad.dev, 5, 9, &iphone.dev);
    assert!(matches!(iphone.receive(&raw), Received::Held { .. }));
    assert_eq!(rejected(iphone.receive(&raw)), Error::Replay);
    assert_eq!(rejected(iphone.receive(&raw_item(&matepad.dev, 4, 9, &iphone.dev))), Error::Replay);
}

#[test]
fn klaim_muncul_setelah_satu_menit_dengan_nama_pengirimnya() {
    let (_, mut iphone, matepad) = group();
    iphone.receive(&raw_item(&matepad.dev, 1, 7, &iphone.dev));
    // Klaim kedua dari pengirim yang sama tidak mengulang hitungan waktunya.
    iphone.receive_at(&raw_item(&matepad.dev, 2, 8, &iphone.dev), Time(NOW.0 + 50));
    assert!(iphone.state.overdue_claims(Time(NOW.0 + 59)).is_empty());
    let late = iphone.state.overdue_claims(Time(NOW.0 + 60));
    assert_eq!(late.len(), 1);
    assert_eq!((late[0].name.as_str(), late[0].claimed), ("matepad", ListVersion(8)));
}

#[test]
fn klaim_perangkat_yang_dicabut_ikut_gugur() {
    let (mac, mut iphone, matepad) = group();
    // MatePad terinfeksi dan mengaku memakai versi yang tidak ada.
    iphone.receive(&raw_item(&matepad.dev, 1, 1_000_000, &iphone.dev));
    // Daftar baru yang masih memuat MatePad tidak cukup: klaimnya masih di atas versi itu.
    let v4 = mac.state.list().with(Dev::new(4, "ipad").entry()).unwrap();
    iphone.take_list(&v4, &mac).unwrap();
    assert_eq!(iphone.state.ready_to_send(), Err(Error::Blocked));
    // Begitu ia dicabut, klaimnya gugur dan amplopnya ditolak.
    let v5 = v4.without(&matepad.dev.id).unwrap();
    let released = iphone.take_list(&v5, &mac).unwrap();
    assert_eq!(released.into_iter().map(rejected).collect::<Vec<_>>(), [Error::UnknownSender]);
    assert_eq!(iphone.state.ready_to_send(), Ok(()));
}

#[test]
fn mac_langsung_menolak_klaim_di_atas_miliknya() {
    let (mut mac, _, matepad) = group();
    assert_eq!(rejected(mac.receive(&raw_item(&matepad.dev, 1, 4, &mac.dev))), Error::ClaimAboveMac);
    assert_eq!(mac.state.ready_to_send(), Ok(()));
}

/// Relay menahan item sampai pengirimnya dicabut, lalu berharap item itu lolos.
#[test]
fn item_yang_ditahan_sampai_pengirimnya_dicabut_ditolak() {
    let (mac, mut iphone, mut matepad) = group();
    let v4 = mac.state.list().with(Dev::new(4, "ipad").entry()).unwrap();
    matepad.take_list(&v4, &mac).unwrap();
    let raw = matepad.send("ditahan");
    iphone.receive(&raw);
    let v5 = v4.without(&matepad.dev.id).unwrap();
    let released = iphone.take_list(&v5, &mac).unwrap();
    assert_eq!(released.into_iter().map(rejected).collect::<Vec<_>>(), [Error::UnknownSender]);
}

/// Invarian 4. Amplop di kotak keluar sudah dibungkus untuk MatePad sebelum ia dicabut.
#[test]
fn kotak_keluar_untuk_perangkat_yang_dicabut_dibatalkan() {
    let (mac, mut iphone, matepad) = group();
    let change = iphone.state.send_text(&iphone.dev.keys, NOW, "rahasia").unwrap();
    iphone.commit(change);
    let v4 = mac.state.list().without(&matepad.dev.id).unwrap();
    let raw = seal_list(&mac.dev.keys, &v4, NOW).unwrap();
    let change = iphone.state.accept_list(&iphone.dev.keys, NOW, &raw).unwrap();
    let result = iphone.commit(change);
    assert_eq!(result.unsent, 1, "pengguna diberi tahu bahwa satu item batal");
    assert_eq!(result.removed, [DeviceName::clean("matepad")]);
    assert!(iphone.state.next_outgoing().is_none());
    // Nomornya tidak dipakai ulang.
    let change = iphone.state.send_text(&iphone.dev.keys, NOW, "baru").unwrap();
    assert_eq!(iphone.commit(change), Seq(2));
    let sent = iphone.state.next_outgoing().unwrap().raw();
    assert!(Envelope::parse(sent).unwrap().recipients().all(|id| id != matepad.dev.id));
}

#[test]
fn daftar_yang_ditolak_tidak_mengubah_apa_pun() {
    let (mac, mut iphone, matepad) = group();
    let before = iphone.state.to_bytes();
    assert_eq!(iphone.take_list(mac.state.list(), &mac).unwrap_err(), Error::StaleList);
    let v4 = mac.state.list().with(Dev::new(4, "ipad").entry()).unwrap();
    assert_eq!(iphone.take_list(&v4, &matepad).unwrap_err(), Error::BadSignature);
    assert_eq!(iphone.state.to_bytes(), before);
}

#[test]
fn setelah_daftar_ditolak_tunggu_60_detik() {
    let (mac, iphone, _) = group();
    let mut gate = ListGate::default();
    let at = |s| Time(NOW.0 + s);
    let newer = ListVersion(4);
    assert!(!gate.should_fetch(&iphone.state, ListVersion(3), at(0)), "versinya sama");
    assert!(gate.should_fetch(&iphone.state, newer, at(0)));
    gate.rejected(at(0));
    assert!(!gate.should_fetch(&iphone.state, newer, at(59)));
    assert!(gate.should_fetch(&iphone.state, newer, at(60)));
    // Mac tidak pernah mengambil daftar; ia yang membuatnya.
    assert!(!ListGate::default().should_fetch(&mac.state, newer, at(0)));
}

#[test]
fn hanya_mac_yang_bisa_mengubah_daftar() {
    let (mut mac, iphone, matepad) = group();
    let ipad = Dev::new(4, "ipad");
    assert_eq!(iphone.state.add_device(&iphone.dev.keys, NOW, ipad.entry()).map(|_| ()), Err(Error::OnlyMac));
    assert_eq!(iphone.state.revoke(&iphone.dev.keys, NOW, "matepad").map(|_| ()), Err(Error::OnlyMac));

    // Satu item Mac yang belum terkirim ikut batal, karena sudah dibungkus untuk MatePad.
    let change = mac.state.send_text(&mac.dev.keys, NOW, "belum terkirim").unwrap();
    mac.commit(change);
    let change = mac.state.revoke(&mac.dev.keys, NOW, "matepad").unwrap();
    assert_eq!(mac.commit(change), 1);
    assert_eq!(mac.state.list().version(), ListVersion(4));
    assert!(mac.state.list().get(&matepad.dev.id).is_none());
    assert_eq!(mac.state.revoke(&mac.dev.keys, NOW, "matepad").map(|_| ()), Err(Error::NoSuchDevice));
    assert_eq!(mac.state.revoke(&mac.dev.keys, NOW, "macbook").map(|_| ()), Err(Error::CannotRevokeMac));
}

/// Langkah 5 di "Mencabut perangkat": Mac baru boleh mengirim setelah daftarnya diterima relay.
#[test]
fn mac_menunggu_daftarnya_terunggah_sebelum_mengirim() {
    let (mut mac, mut iphone, _) = group();
    let change = mac.state.revoke(&mac.dev.keys, NOW, "matepad").unwrap();
    mac.commit(change);
    assert_eq!(mac.state.ready_to_send(), Err(Error::ListNotPublished));
    // Yang diunggah adalah amplop jenis 3 yang bisa dibuka perangkat tersisa.
    let raw = mac.state.list_envelope().unwrap().to_vec();
    let change = iphone.state.accept_list(&iphone.dev.keys, NOW, &raw).unwrap();
    iphone.commit(change);
    assert_eq!(iphone.state.list(), mac.state.list());
    // Konfirmasi untuk versi lama tidak dihitung.
    let change = mac.state.published(ListVersion(3));
    mac.commit(change);
    assert_eq!(mac.state.ready_to_send(), Err(Error::ListNotPublished));
    let change = mac.state.published(ListVersion(4));
    mac.commit(change);
    assert_eq!(mac.state.ready_to_send(), Ok(()));
}

#[test]
fn mac_mengunggah_ulang_kalau_relay_kehilangan_daftarnya() {
    let (mac, iphone, _) = group();
    assert!(!mac.state.should_publish(ListVersion(3)));
    assert!(mac.state.should_publish(ListVersion(2)), "relay menyebut versi lebih rendah");
    assert!(!iphone.state.should_publish(ListVersion(0)), "hanya Mac yang mengunggah");
}

#[test]
fn nama_yang_sama_diberi_nomor() {
    let (mut mac, _, _) = group();
    for (n, want) in [(4, "iphone 2"), (5, "iphone 3")] {
        let change = mac.state.add_device(&mac.dev.keys, NOW, Dev::new(n, "iphone").entry()).unwrap();
        assert_eq!(mac.commit(change).name.as_str(), want);
    }
    // Nama yang sudah sepanjang batas tetap mendapat nomor yang terlihat.
    let long: &'static str = "x".repeat(32).leak();
    for (n, want) in [(6, "x".repeat(32)), (7, format!("{} 2", "x".repeat(30)))] {
        let change = mac.state.add_device(&mac.dev.keys, NOW, Dev::new(n, long).entry()).unwrap();
        assert_eq!(mac.commit(change).name.as_str(), want);
    }
}

#[test]
fn grup_baru_belum_punya_penerima() {
    let me = clip_core::keys::Identity::generate().unwrap();
    let state = State::new_group(&me, relay(), DeviceName::clean("macbook"), NOW).unwrap();
    assert!(state.is_mac());
    assert_eq!(state.list().version(), ListVersion(1));
    assert_eq!(state.ready_to_send(), Err(Error::ListNotPublished));
    let (state, ()) = state.published(ListVersion(1)).commit(&mut Disk::default()).unwrap();
    assert_eq!(state.ready_to_send(), Err(Error::NoRecipients));
}

fn manifest(n: u8) -> Manifest {
    let mut sink = Vec::new();
    encrypt_file(&mut &b"isi"[..], &mut sink).unwrap().into_manifest(BlobId([n; 16]), "a.txt")
}

#[test]
fn manifest_tersimpan_tertutup_sampai_unduhan_selesai() {
    let (mut mac, _, mut matepad) = group();
    let m = manifest(1);
    let change = matepad.state.send_file(&matepad.dev.keys, NOW, &m).unwrap();
    let seq = matepad.commit(change);
    let out = matepad.state.next_outgoing().unwrap();
    assert_eq!(out.blob(), Some(m.blob));
    let raw = out.raw().to_vec();

    accepted(mac.receive(&raw));
    // Kunci file tidak ada di disk, hanya amplopnya yang masih tertutup.
    let key = m.key.as_bytes();
    assert!(!mac.disk.saved.windows(32).any(|w| w == key));
    // Setelah program dinyalakan ulang, manifestnya masih bisa dibuka untuk mengulang unduhan.
    mac.state = State::from_bytes(&mac.disk.saved).unwrap();
    let kept = mac.state.kept_items(&mac.dev.keys);
    assert_eq!(kept.len(), 1);
    assert!(matches!(&kept[0].content, Content::File(again) if *again == m));
    let change = mac.state.forget(matepad.dev.id, seq);
    mac.commit(change);
    assert!(mac.state.kept_items(&mac.dev.keys).is_empty());
}

#[test]
fn teks_hanya_disimpan_kalau_diminta() {
    let (mut mac, mut iphone, _) = group();
    let raw = iphone.send("untuk Mac");
    accepted(mac.receive(&raw));
    assert!(mac.state.kept_items(&mac.dev.keys).is_empty(), "CLI langsung memakainya");

    // PWA menampilkan teks sampai disalin, jadi amplopnya ikut disimpan. Yang tertua dibuang.
    iphone.state = State::joined(relay(), Welcome { id: iphone.dev.id, list: mac.state.list().clone() }, true);
    for n in 0..MAX_KEPT + 3 {
        let raw = mac.send(&format!("teks {n}"));
        accepted(iphone.receive(&raw));
    }
    let kept = iphone.state.kept_items(&iphone.dev.keys);
    assert_eq!(kept.len(), MAX_KEPT);
    assert!(matches!(&kept[0].content, Content::Text(t) if t.as_str() == "teks 3"));
    assert!(!iphone.disk.saved.windows(6).any(|w| w == b"teks 5"), "yang tersimpan tetap tertutup");
}

#[test]
fn file_yang_menumpuk_dibatasi() {
    let (mut mac, _, mut matepad) = group();
    for n in 0..=MAX_KEPT {
        let change = matepad.state.send_file(&matepad.dev.keys, NOW, &manifest(n as u8)).unwrap();
        let seq = matepad.commit(change);
        let raw = matepad.state.next_outgoing().unwrap().raw().to_vec();
        let change = matepad.state.delivered(seq);
        matepad.commit(change);
        let got = mac.receive(&raw);
        if n < MAX_KEPT {
            accepted(got);
        } else {
            assert_eq!(rejected(got), Error::TooManyFiles);
        }
    }
}

#[test]
fn kotak_keluar_dibatasi() {
    let (_, _, mut matepad) = group();
    for _ in 0..MAX_OUTBOX {
        let change = matepad.state.send_text(&matepad.dev.keys, NOW, "x").unwrap();
        matepad.commit(change);
    }
    assert_eq!(matepad.state.ready_to_send(), Err(Error::OutboxFull));
}

#[test]
fn yang_dikirim_adalah_yang_tertua() {
    let (_, _, mut matepad) = group();
    for text in ["satu", "dua"] {
        let change = matepad.state.send_text(&matepad.dev.keys, NOW, text).unwrap();
        matepad.commit(change);
    }
    assert_eq!(matepad.state.next_outgoing().unwrap().seq(), Seq(1));
    let change = matepad.state.delivered(Seq(1));
    matepad.commit(change);
    assert_eq!(matepad.state.next_outgoing().unwrap().seq(), Seq(2));
}

#[test]
fn state_bolak_balik_dan_byte_rusak_ditolak() {
    let (mac, mut iphone, matepad) = group();
    let change = iphone.state.send_text(&iphone.dev.keys, NOW, "x").unwrap();
    iphone.commit(change);
    iphone.receive(&raw_item(&mac.dev, 1, 3, &iphone.dev));
    iphone.receive(&raw_item(&matepad.dev, 1, 9, &iphone.dev));
    for state in [&mac.state, &iphone.state] {
        let bytes = state.to_bytes();
        assert_eq!(State::from_bytes(&bytes).unwrap().to_bytes(), bytes);
        assert_eq!(State::from_bytes(&bytes[..bytes.len() - 1]).map(|_| ()), Err(Error::Short));
        assert_eq!(State::from_bytes(&[bytes.as_slice(), &[0]].concat()).map(|_| ()), Err(Error::Trailing));
    }
    assert_eq!(State::from_bytes(b"XXXX").map(|_| ()), Err(Error::BadVersion));
    let _ = DeviceId([0; 16]);
}
