//! Memasukkan perangkat baru, lewat relay yang tidak dipercaya.
//!
//! ```text
//! Mac                                             perangkat baru
//! MacOffer      -- QR di layar, lewat kamera -->  JoinHello::new
//!   on_hello    <-- 1. Noise: psk, e, es -------
//! MacProven     --- 2. Noise: e, ee ----------->    on_proof  (baru sekarang kode tampil)
//!   on_intro    <-- 3. kode, nama, kunci -------
//! MacAsking         kamu mengetik kode di Mac
//!   check_code
//! MacApproved   --- 4. nomor dan daftar ------->  JoinWaiting::on_welcome
//! ```
//!
//! Tiap langkah adalah tipe sendiri yang menghabiskan `self`. Setelah satu percobaan, berhasil
//! atau gagal, nilai lamanya sudah tidak ada. Jadi "satu QR hanya bisa dicoba sekali" dijaga
//! compiler, bukan oleh pemeriksaan yang bisa lupa ditulis.
//!
//! Tiga lawan ditahan oleh tiga hal yang berbeda:
//!
//! - relay tidak melihat QR, jadi tidak tahu rahasianya (`psk`);
//! - pemotret QR tidak punya private key pairing, jadi tidak bisa menyamar sebagai Mac (`es`);
//! - pemotret QR yang masuk duluan tidak bisa membuat perangkat aslimu menampilkan kodenya.

use std::fmt;

use snow::{Builder, HandshakeState, TransportState};
use subtle::ConstantTimeEq;
use zeroize::Zeroizing;

use crate::Error;
use crate::codec::{Decode, Encode, Reader, Writer};
use crate::ids::{DeviceId, RelayUrl, RoomId, Time};
use crate::keys::{Domain, Identity, PublicKeys, verify};
use crate::list::{Device, DeviceList};
use crate::names::DeviceName;
use crate::random::random;
use crate::wrap;

/// NK: perangkat baru sudah tahu public key Mac dari QR, sedangkan Mac belum tahu siapa yang datang.
/// psk0: rahasia QR dicampur sejak byte pertama, jadi pesan pertama dari yang tidak melihat QR
/// langsung gagal dibuka.
pub const PATTERN: &str = "Noise_NKpsk0_25519_ChaChaPoly_SHA256";

/// Umur satu QR, dalam detik.
pub const WINDOW: u64 = 120;

const HASH: usize = 32;
const TAG: usize = 16;

// ---------------------------------------------------------------------------
// Isi QR
// ---------------------------------------------------------------------------

/// Isi QR: alamat relay, nomor ruang, rahasia, dan public key pairing milik Mac.
pub struct QrPayload {
    relay: RelayUrl,
    room: RoomId,
    secret: Zeroizing<[u8; 32]>,
    pairing_pk: [u8; 32],
}

impl QrPayload {
    const VERSION: u8 = 1;

    pub fn relay(&self) -> &RelayUrl {
        &self.relay
    }

    pub fn room(&self) -> RoomId {
        self.room
    }

    pub fn to_text(&self) -> Zeroizing<String> {
        let raw = Zeroizing::new(self.to_bytes());
        Zeroizing::new(data_encoding::BASE64URL_NOPAD.encode(&raw))
    }

    /// Baca isi QR, dari kamera atau dari teks yang ditempel.
    pub fn from_text(text: &str) -> Result<Self, Error> {
        let text: Zeroizing<String> = Zeroizing::new(text.split_whitespace().collect());
        data_encoding::BASE64URL_NOPAD
            .decode(text.as_bytes())
            .map(Zeroizing::new)
            .ok()
            .and_then(|raw| Self::from_bytes(&raw).ok())
            .ok_or(Error::BadQr)
    }
}

impl fmt::Debug for QrPayload {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "QrPayload {{ relay: {:?}, room: {}, .. }}", self.relay, self.room)
    }
}

impl Encode for QrPayload {
    fn encode(&self, w: &mut Writer) {
        w.u8(Self::VERSION);
        self.relay.encode(w);
        self.room.encode(w);
        w.bytes(self.secret.as_slice()).bytes(&self.pairing_pk);
    }
}

impl Decode for QrPayload {
    fn decode(r: &mut Reader<'_>) -> Result<Self, Error> {
        if r.u8()? != Self::VERSION {
            return Err(Error::BadVersion);
        }
        Ok(QrPayload {
            relay: RelayUrl::decode(r)?,
            room: RoomId::decode(r)?,
            secret: Zeroizing::new(r.array()?),
            pairing_pk: r.array()?,
        })
    }
}

// ---------------------------------------------------------------------------
// Kode 6 digit
// ---------------------------------------------------------------------------

/// Kode acak yang tampil di perangkat baru dan diketik di Mac.
///
/// Kode ini tidak diturunkan dari apa pun. Potongan hash atau public key bisa dicari lawan sampai
/// cocok; kode acak tidak.
pub struct Code([u8; 6]);

impl Code {
    pub fn random() -> Result<Self, Error> {
        // 2^32 bukan kelipatan 10^6. Angka di atas kelipatan terakhir dibuang, supaya semua kode
        // sama mungkinnya.
        const LIMIT: u32 = u32::MAX - u32::MAX % 1_000_000;
        loop {
            let n = u32::from_be_bytes(random()?);
            if n < LIMIT {
                let text = format!("{:06}", n % 1_000_000);
                return text.into_bytes().try_into().map(Code).map_err(|_| Error::Random);
            }
        }
    }

    /// Bandingkan tanpa membocorkan digit mana yang salah lewat waktu.
    fn matches(&self, typed: &str) -> bool {
        let typed: String = typed.split_whitespace().collect();
        self.0.ct_eq(typed.as_bytes()).into()
    }
}

/// Dicetak hanya di layar perangkat baru.
impl fmt::Display for Code {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        self.0.iter().try_for_each(|b| write!(f, "{}", char::from(*b)))
    }
}

// ---------------------------------------------------------------------------
// Potongan yang dipakai kedua sisi
// ---------------------------------------------------------------------------

/// Nomor ruang masuk sebagai prologue: kedua sisi harus sepakat soal ruangnya, atau handshake gagal.
fn builder<'a>(room: &'a RoomId, secret: &'a [u8; 32]) -> Result<Builder<'a>, snow::Error> {
    Builder::new(PATTERN.parse()?).prologue(&room.0)?.psk(0, secret)
}

fn write_step(noise: &mut HandshakeState) -> Result<Vec<u8>, Error> {
    // Pesan 1 dan 2 sama besarnya: satu public key dan satu tag.
    let mut out = vec![0; 32 + TAG];
    let n = noise.write_message(&[], &mut out).map_err(|_| Error::Handshake)?;
    out.truncate(n);
    Ok(out)
}

fn read_step(noise: &mut HandshakeState, msg: &[u8]) -> Result<(), Error> {
    let mut payload = vec![0; msg.len()];
    match noise.read_message(msg, &mut payload) {
        Ok(0) => Ok(()),
        _ => Err(Error::Handshake),
    }
}

/// Hash handshake harus diambil sebelum pindah ke mode transport, karena setelah itu objek
/// handshake-nya habis dipakai.
fn finish(noise: HandshakeState) -> Result<([u8; HASH], TransportState), Error> {
    let hash = noise.get_handshake_hash().try_into().map_err(|_| Error::Handshake)?;
    let transport = noise.into_transport_mode().map_err(|_| Error::Handshake)?;
    Ok((hash, transport))
}

fn send(noise: &mut TransportState, body: &[u8]) -> Result<Vec<u8>, Error> {
    let mut out = vec![0; body.len().saturating_add(TAG)];
    let n = noise.write_message(body, &mut out).map_err(|_| Error::Handshake)?;
    out.truncate(n);
    Ok(out)
}

fn receive(noise: &mut TransportState, msg: &[u8]) -> Result<Zeroizing<Vec<u8>>, Error> {
    let mut body = Zeroizing::new(vec![0; msg.len()]);
    let n = noise.read_message(msg, &mut body).map_err(|_| Error::Handshake)?;
    body.truncate(n);
    Ok(body)
}

/// Yang ditandatangani perangkat baru: hash handshake ini dan public key X25519-nya. Hash itu
/// berbeda untuk tiap pairing, jadi tanda tangannya tidak bisa dipakai ulang di pairing lain.
fn intro_message(hash: &[u8; HASH], keys: &PublicKeys) -> Vec<u8> {
    [hash.as_slice(), &keys.kem_pk.0].concat()
}

// ---------------------------------------------------------------------------
// Sisi Mac
// ---------------------------------------------------------------------------

struct Deadline(Time);

impl Deadline {
    /// Jam yang mundur juga dianggap lewat, supaya mengubah jam tidak memperpanjang umur QR.
    fn check(&self, now: Time) -> Result<(), Error> {
        match now.since(self.0) {
            Some(age) if age <= WINDOW => Ok(()),
            _ => Err(Error::PairingExpired),
        }
    }
}

/// QR sudah tampil, menunggu pesan pertama.
pub struct MacOffer {
    room: RoomId,
    secret: Zeroizing<[u8; 32]>,
    /// Khusus untuk pairing ini, supaya kunci HPKE milik Mac tidak dipakai juga di dalam Noise.
    pairing_sk: Zeroizing<Vec<u8>>,
    deadline: Deadline,
}

impl MacOffer {
    pub fn new(relay: RelayUrl, now: Time) -> Result<(QrPayload, MacOffer), Error> {
        let room = RoomId::random()?;
        let secret = Zeroizing::new(random()?);
        let pair = builder(&room, &secret).and_then(|b| b.generate_keypair()).map_err(|_| Error::Handshake)?;
        let pairing_pk = pair.public.try_into().map_err(|_| Error::Handshake)?;
        let qr = QrPayload { relay, room, secret: secret.clone(), pairing_pk };
        let offer = MacOffer { room, secret, pairing_sk: Zeroizing::new(pair.private), deadline: Deadline(now) };
        Ok((qr, offer))
    }

    /// Pesan 1 masuk, pesan 2 keluar. Rahasia dan private key pairing ikut hilang bersama `self`.
    pub fn on_hello(self, now: Time, msg: &[u8]) -> Result<(Vec<u8>, MacProven), Error> {
        self.deadline.check(now)?;
        let mut noise = builder(&self.room, &self.secret)
            .and_then(|b| b.local_private_key(&self.pairing_sk))
            .and_then(Builder::build_responder)
            .map_err(|_| Error::Handshake)?;
        read_step(&mut noise, msg)?;
        let reply = write_step(&mut noise)?;
        let (hash, transport) = finish(noise)?;
        Ok((reply, MacProven { hash, transport, deadline: self.deadline }))
    }
}

/// Mac sudah membuktikan dirinya, menunggu perkenalan perangkat baru.
pub struct MacProven {
    hash: [u8; HASH],
    transport: TransportState,
    deadline: Deadline,
}

impl MacProven {
    /// Pesan 3: periksa bahwa perangkat ini benar memegang kunci yang ia daftarkan.
    pub fn on_intro(mut self, now: Time, msg: &[u8]) -> Result<MacAsking, Error> {
        self.deadline.check(now)?;
        let body = receive(&mut self.transport, msg)?;
        let mut r = Reader::new(&body);
        let code = Code(r.array()?);
        let name = DeviceName::decode(&mut r)?;
        let keys = PublicKeys::decode(&mut r)?;
        let sig = r.array_ref()?;
        r.finish()?;

        verify(Domain::PAIR, &keys.sign_pk, &intro_message(&self.hash, &keys), sig)?;
        if !wrap::is_usable(&keys.kem_pk) {
            return Err(Error::BadValue);
        }
        let device = Device { id: DeviceId::random()?, name, sign_pk: keys.sign_pk, kem_pk: keys.kem_pk };
        Ok(MacAsking { code, device, transport: self.transport, deadline: self.deadline })
    }
}

/// Menunggu kamu mengetik kode. Tidak ada cara membaca kodenya dari sini: kalau kode tampil di
/// kedua layar, orang mudah menekan setuju tanpa membandingkan.
pub struct MacAsking {
    code: Code,
    device: Device,
    transport: TransportState,
    deadline: Deadline,
}

impl MacAsking {
    /// Nama menurut perangkat itu sendiri, sudah dibersihkan.
    pub fn name(&self) -> &DeviceName {
        &self.device.name
    }

    /// Satu kesempatan. Kode yang salah menghabiskan `self`, jadi QR baru harus dibuat.
    pub fn check_code(self, now: Time, typed: &str) -> Result<MacApproved, Error> {
        self.deadline.check(now)?;
        if !self.code.matches(typed) {
            return Err(Error::WrongCode);
        }
        Ok(MacApproved { device: self.device, transport: self.transport })
    }
}

/// Kode cocok. Perangkat ini boleh masuk daftar.
pub struct MacApproved {
    device: Device,
    transport: TransportState,
}

impl MacApproved {
    pub fn device(&self) -> &Device {
        &self.device
    }

    /// Pesan 4: nomor perangkat dan daftar baru. Unggah daftarnya ke relay sebelum mengirim ini.
    pub fn welcome(mut self, list: &DeviceList) -> Result<Vec<u8>, Error> {
        let welcome = Welcome { id: self.device.id, list: list.clone() };
        send(&mut self.transport, &welcome.to_bytes())
    }
}

// ---------------------------------------------------------------------------
// Sisi perangkat baru
// ---------------------------------------------------------------------------

/// Pesan 1 sudah dikirim, menunggu bukti dari Mac. Belum ada kode di sini.
pub struct JoinHello {
    noise: HandshakeState,
    name: DeviceName,
}

impl JoinHello {
    pub fn new(qr: &QrPayload, name: DeviceName) -> Result<(Vec<u8>, JoinHello), Error> {
        let mut noise = builder(&qr.room, &qr.secret)
            .and_then(|b| b.remote_public_key(&qr.pairing_pk))
            .and_then(Builder::build_initiator)
            .map_err(|_| Error::Handshake)?;
        let msg = write_step(&mut noise)?;
        Ok((msg, JoinHello { noise, name }))
    }

    /// Pesan 2 yang sah hanya bisa dibuat pemegang private key di balik QR, jadi baru sekarang
    /// kode dibuat dan boleh ditampilkan. Pesan 3 ikut keluar bersamanya.
    pub fn on_proof(mut self, me: &Identity, msg: &[u8]) -> Result<(Vec<u8>, Code, JoinWaiting), Error> {
        read_step(&mut self.noise, msg)?;
        let (hash, mut transport) = finish(self.noise)?;

        let keys = me.public();
        let code = Code::random()?;
        let mut w = Writer::new();
        w.bytes(&code.0);
        self.name.encode(&mut w);
        keys.encode(&mut w);
        w.bytes(&me.sign(Domain::PAIR, &intro_message(&hash, &keys)));
        let body = Zeroizing::new(w.into_vec());
        let reply = send(&mut transport, &body)?;
        Ok((reply, code, JoinWaiting { transport }))
    }
}

/// Kode sudah tampil, menunggu kamu mengetiknya di Mac.
pub struct JoinWaiting {
    transport: TransportState,
}

impl JoinWaiting {
    /// Pesan 4. Mac di dalam daftar ini disematkan: daftar berikutnya hanya diterima darinya.
    pub fn on_welcome(mut self, me: &Identity, msg: &[u8]) -> Result<Welcome, Error> {
        let welcome = Welcome::from_bytes(&receive(&mut self.transport, msg)?)?;
        let mine = welcome.list.get(&welcome.id);
        let is_me = mine.is_some_and(|d| d.keys() == me.public());
        if is_me && welcome.id != welcome.list.mac().id { Ok(welcome) } else { Err(Error::BadList) }
    }
}

/// Yang diterima perangkat baru di akhir pairing.
#[derive(Debug, PartialEq, Eq)]
pub struct Welcome {
    pub id: DeviceId,
    pub list: DeviceList,
}

impl Encode for Welcome {
    fn encode(&self, w: &mut Writer) {
        self.id.encode(w);
        self.list.encode(w);
    }
}

impl Decode for Welcome {
    fn decode(r: &mut Reader<'_>) -> Result<Self, Error> {
        Ok(Welcome { id: DeviceId::decode(r)?, list: DeviceList::decode(r)? })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Capaian Tahap 3: rahasia yang benar menghasilkan hash handshake yang sama di kedua sisi.
    #[test]
    fn hash_handshake_sama_di_kedua_sisi() {
        let now = Time(1000);
        let relay = RelayUrl::parse("https://relay.example").unwrap();
        let (qr, offer) = MacOffer::new(relay, now).unwrap();
        let (msg1, mut join) = JoinHello::new(&qr, DeviceName::clean("x")).unwrap();
        let (msg2, proven) = offer.on_hello(now, &msg1).unwrap();
        read_step(&mut join.noise, &msg2).unwrap();
        let (hash, _) = finish(join.noise).unwrap();
        assert_eq!(hash, proven.hash);
        assert_ne!(hash, [0; HASH]);
    }
}
