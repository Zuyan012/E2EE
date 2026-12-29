//! Daftar perangkat: siapa yang boleh mengirim, dan untuk siapa kunci item dibungkus.
//!
//! Hanya Mac yang membuat daftar baru, dan versinya selalu naik. Pencabutan bukan perintah
//! khusus; ia hanya daftar baru tanpa perangkat itu.

use crate::Error;
use crate::codec::{Decode, Encode, Reader, Writer};
use crate::envelope::{Envelope, Header, Kind, seal};
use crate::ids::{DeviceId, ListVersion, Seq, Time};
use crate::keys::{Identity, KemPk, PublicKeys, SignPk};
use crate::names::DeviceName;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Device {
    pub id: DeviceId,
    pub name: DeviceName,
    pub sign_pk: SignPk,
    pub kem_pk: KemPk,
}

impl Device {
    pub fn keys(&self) -> PublicKeys {
        PublicKeys { sign_pk: self.sign_pk, kem_pk: self.kem_pk }
    }
}

/// Mac disimpan terpisah dari perangkat lain, jadi daftar tanpa Mac tidak bisa ditulis sama sekali.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DeviceList {
    version: ListVersion,
    mac: Device,
    others: Vec<Device>,
}

impl DeviceList {
    /// Daftar pertama: versi 1, hanya berisi Mac.
    pub fn new(mac: Device) -> Self {
        DeviceList { version: ListVersion(1), mac, others: Vec::new() }
    }

    pub fn version(&self) -> ListVersion {
        self.version
    }

    /// Identitas Mac yang disematkan saat pairing.
    pub fn mac(&self) -> &Device {
        &self.mac
    }

    /// Semua perangkat, Mac lebih dulu.
    pub fn iter(&self) -> impl Iterator<Item = &Device> {
        std::iter::once(&self.mac).chain(&self.others)
    }

    pub fn get(&self, id: &DeviceId) -> Option<&Device> {
        self.iter().find(|d| d.id == *id)
    }

    pub fn by_name(&self, name: &str) -> Option<&Device> {
        self.iter().find(|d| d.name.as_str() == name)
    }

    /// Semua perangkat selain `me`: merekalah penerima setiap item.
    pub fn recipients(&self, me: DeviceId) -> Vec<(DeviceId, KemPk)> {
        self.iter().filter(|d| d.id != me).map(|d| (d.id, d.kem_pk)).collect()
    }

    /// Daftar baru dengan satu perangkat tambahan.
    pub fn with(&self, device: Device) -> Result<Self, Error> {
        let mut others = self.others.clone();
        others.push(device);
        self.next(others)
    }

    /// Daftar baru tanpa `id`.
    pub fn without(&self, id: &DeviceId) -> Result<Self, Error> {
        if *id == self.mac.id {
            return Err(Error::CannotRevokeMac);
        }
        let others: Vec<_> = self.others.iter().filter(|d| d.id != *id).cloned().collect();
        if others.len() == self.others.len() {
            return Err(Error::NoSuchDevice);
        }
        self.next(others)
    }

    fn next(&self, others: Vec<Device>) -> Result<Self, Error> {
        let version = self.version.next().ok_or(Error::BadList)?;
        DeviceList { version, mac: self.mac.clone(), others }.checked()
    }

    /// Nomor, nama, dan kedua kunci harus unik. Kalau dua perangkat berbagi kunci tanda tangan,
    /// yang satu bisa menyamar sebagai yang lain.
    fn checked(self) -> Result<Self, Error> {
        let mut seen: Vec<&Device> = Vec::new();
        for d in self.iter() {
            let clash =
                |x: &&Device| x.id == d.id || x.name == d.name || x.sign_pk == d.sign_pk || x.kem_pk == d.kem_pk;
            if seen.iter().any(clash) {
                return Err(Error::BadList);
            }
            seen.push(d);
        }
        // Jumlah penerima ditulis dalam satu byte di amplop.
        if self.others.len() > usize::from(u8::MAX) {
            return Err(Error::BadList);
        }
        Ok(self)
    }
}

/// Bungkus daftar dalam satu amplop jenis 3 untuk semua perangkat selain Mac.
pub fn seal_list(mac: &Identity, list: &DeviceList, now: Time) -> Result<Vec<u8>, Error> {
    let header = Header { kind: Kind::List, sender: list.mac.id, seq: Seq(0), list_version: list.version, time: now };
    seal(mac, header, &list.recipients(list.mac.id), &list.to_bytes())
}

/// Aturan terima daftar: harus dari Mac yang disematkan, versinya harus naik, dan identitas Mac
/// di dalamnya tidak boleh berubah.
///
/// `current` adalah daftar yang sudah dipercaya. Mac di dalamnya berasal dari pairing, dan setiap
/// daftar yang lolos di sini membawa Mac yang sama, jadi sematannya tidak pernah lepas.
pub fn open_list(me: &Identity, my_id: DeviceId, current: &DeviceList, raw: &[u8]) -> Result<DeviceList, Error> {
    let env = Envelope::parse(raw)?;
    let header = env.header();
    if header.kind != Kind::List {
        return Err(Error::BadKind);
    }
    if header.sender != current.mac.id {
        return Err(Error::NotFromMac);
    }
    env.verify(&current.mac.sign_pk)?;
    if header.seq != Seq(0) {
        return Err(Error::BadValue);
    }
    if header.list_version <= current.version {
        return Err(Error::StaleList);
    }
    // Mac membungkus kunci untuk semua perangkat yang tersisa. Tidak ada slot untukku, padahal
    // tanda tangannya sah dan versinya lebih baru, berarti aku sudah dicabut.
    let body = env.decrypt(me, my_id).map_err(|e| match e {
        Error::NotForMe => Error::Revoked,
        other => other,
    })?;
    let list = DeviceList::from_bytes(&body)?;
    let my_entry_is_right = list.get(&my_id).is_some_and(|d| d.keys() == me.public());
    if list.version != header.list_version || list.mac != current.mac || !my_entry_is_right {
        return Err(Error::BadList);
    }
    Ok(list)
}

impl Encode for Device {
    fn encode(&self, w: &mut Writer) {
        self.id.encode(w);
        self.name.encode(w);
        self.keys().encode(w);
    }
}

impl Decode for Device {
    fn decode(r: &mut Reader<'_>) -> Result<Self, Error> {
        let id = DeviceId::decode(r)?;
        let name = DeviceName::decode(r)?;
        let PublicKeys { sign_pk, kem_pk } = PublicKeys::decode(r)?;
        Ok(Device { id, name, sign_pk, kem_pk })
    }
}

impl Encode for DeviceList {
    fn encode(&self, w: &mut Writer) {
        self.version.encode(w);
        self.mac.encode(w);
        // `checked` menjamin jumlahnya muat di satu byte.
        w.u8(u8::try_from(self.others.len()).unwrap_or(u8::MAX));
        self.others.iter().for_each(|d| d.encode(w));
    }
}

impl Decode for DeviceList {
    fn decode(r: &mut Reader<'_>) -> Result<Self, Error> {
        let version = ListVersion::decode(r)?;
        let mac = Device::decode(r)?;
        let count = r.u8()?;
        let others = (0..count).map(|_| Device::decode(r)).collect::<Result<_, _>>()?;
        DeviceList { version, mac, others }.checked()
    }
}
