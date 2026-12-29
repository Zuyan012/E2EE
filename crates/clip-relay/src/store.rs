//! Yang disimpan relay, di belakang satu trait supaya tempatnya bisa diganti.
//!
//! Semua fungsinya sinkron dan pendek. Relay memanggilnya dari satu tempat saja
//! (`Shared::db`), jadi kunci penyimpanan tidak pernah dipegang melewati `.await`.

use std::collections::{BTreeSet, HashMap, VecDeque};

use clip_core::auth::Acl;
use clip_core::ids::{BlobId, DeviceId, ListVersion, Time};
use clip_core::keys::SignPk;

#[derive(Debug)]
pub struct StoreError(pub String);

pub type Result<T> = std::result::Result<T, StoreError>;

/// Perangkat yang boleh login. Nomor grup adalah nomor Mac-nya.
#[derive(Clone, Copy, Debug)]
pub struct Member {
    pub device: DeviceId,
    pub group: DeviceId,
    pub sign_pk: SignPk,
}

impl Member {
    pub fn is_mac(&self) -> bool {
        self.device == self.group
    }
}

#[derive(Clone, Copy, Debug)]
pub struct Group {
    pub mac_pk: SignPk,
    pub acl_version: ListVersion,
}

/// Satu amplop yang akan ditaruh di antrean tiap penerima.
pub struct NewItem {
    pub group: DeviceId,
    /// Himpunan, jadi amplop yang menyebut satu penerima dua kali tetap masuk sekali.
    pub to: BTreeSet<DeviceId>,
    pub raw: Vec<u8>,
    pub expires: Time,
    pub max_queue: usize,
    pub now: Time,
    /// Blob yang diklaim item ini, dan umur barunya.
    pub blob: Option<(BlobId, Time)>,
}

#[derive(Debug, PartialEq, Eq)]
pub enum Pushed {
    /// Masuk ke minimal satu antrean. `full` antrean lain sedang penuh.
    Queued { full: usize },
    /// Semua antrean penuh. Pengirim menyimpan itemnya dan mencoba lagi nanti.
    AllFull,
    /// Blob yang disebut sudah tidak ada. Pengirim harus mengunggah ulang.
    BlobGone,
}

#[derive(Clone, Copy, Debug)]
pub struct Blob {
    pub group: DeviceId,
    pub size: u64,
    pub expires: Time,
    pub claimed: bool,
}

pub trait Store: Send {
    fn member(&self, device: &DeviceId) -> Result<Option<Member>>;
    fn group(&self, group: &DeviceId) -> Result<Option<Group>>;
    /// Ganti daftar yang boleh login. Antrean perangkat yang hilang ikut dihapus. `false` kalau
    /// salah satu nomornya sudah milik grup lain.
    fn put_acl(&mut self, mac_pk: SignPk, acl: &Acl) -> Result<bool>;

    /// Versi daftar perangkat yang tersimpan; 0 kalau belum ada.
    fn list_version(&self, group: &DeviceId) -> Result<ListVersion>;
    fn list(&self, group: &DeviceId) -> Result<Option<Vec<u8>>>;
    /// Hanya menerima versi yang naik. `false` kalau tidak.
    fn put_list(&mut self, group: &DeviceId, version: ListVersion, raw: &[u8]) -> Result<bool>;

    fn push(&mut self, item: &NewItem) -> Result<Pushed>;
    /// Amplop tertua beserta nomor ack-nya. Tetap ada sampai di-ack.
    fn oldest(&self, device: &DeviceId, now: Time) -> Result<Option<(u64, Vec<u8>)>>;
    fn ack(&mut self, device: &DeviceId, id: u64) -> Result<()>;

    fn blob(&self, id: &BlobId, now: Time) -> Result<Option<Blob>>;
    fn blob_usage(&self, group: &DeviceId) -> Result<u64>;
    fn add_blob(&mut self, id: &BlobId, blob: &Blob) -> Result<()>;
    fn all_blobs(&self) -> Result<Vec<BlobId>>;

    /// Hapus yang kedaluwarsa. Mengembalikan blob yang berkasnya harus ikut dihapus.
    fn expire(&mut self, now: Time) -> Result<Vec<BlobId>>;
}

/// Penyimpanan di memori: isinya hilang saat relay mati. Dipakai untuk test, dan sebagai contoh
/// perilaku yang harus ditiru SQLite.
#[derive(Default)]
pub struct MemStore {
    groups: HashMap<DeviceId, Group>,
    members: HashMap<DeviceId, Member>,
    lists: HashMap<DeviceId, (ListVersion, Vec<u8>)>,
    queues: HashMap<DeviceId, VecDeque<Queued>>,
    blobs: HashMap<BlobId, Blob>,
    last_id: u64,
}

struct Queued {
    id: u64,
    raw: Vec<u8>,
    expires: Time,
}

impl Store for MemStore {
    fn member(&self, device: &DeviceId) -> Result<Option<Member>> {
        Ok(self.members.get(device).copied())
    }

    fn group(&self, group: &DeviceId) -> Result<Option<Group>> {
        Ok(self.groups.get(group).copied())
    }

    fn put_acl(&mut self, mac_pk: SignPk, acl: &Acl) -> Result<bool> {
        let taken = |id: &DeviceId| self.members.get(id).is_some_and(|m| m.group != acl.mac);
        if acl.members.iter().any(|(id, _)| taken(id)) {
            return Ok(false);
        }
        let keep: BTreeSet<_> = acl.members.iter().map(|(id, _)| *id).collect();
        self.members.retain(|id, m| m.group != acl.mac || keep.contains(id));
        let members = &self.members;
        self.queues.retain(|id, _| members.contains_key(id));
        for (device, sign_pk) in &acl.members {
            self.members.insert(*device, Member { device: *device, group: acl.mac, sign_pk: *sign_pk });
        }
        self.groups.insert(acl.mac, Group { mac_pk, acl_version: acl.version });
        Ok(true)
    }

    fn list_version(&self, group: &DeviceId) -> Result<ListVersion> {
        Ok(self.lists.get(group).map_or(ListVersion(0), |(v, _)| *v))
    }

    fn list(&self, group: &DeviceId) -> Result<Option<Vec<u8>>> {
        Ok(self.lists.get(group).map(|(_, raw)| raw.clone()))
    }

    fn put_list(&mut self, group: &DeviceId, version: ListVersion, raw: &[u8]) -> Result<bool> {
        if version <= self.list_version(group)? {
            return Ok(false);
        }
        self.lists.insert(*group, (version, raw.to_vec()));
        Ok(true)
    }

    fn push(&mut self, item: &NewItem) -> Result<Pushed> {
        if let Some((id, _)) = &item.blob {
            let usable = self.blobs.get(id).is_some_and(|b| b.group == item.group && b.expires > item.now);
            if !usable {
                return Ok(Pushed::BlobGone);
            }
        }
        let known = |id: &&DeviceId| self.members.get(id).is_some_and(|m| m.group == item.group);
        let to: Vec<DeviceId> = item.to.iter().filter(known).copied().collect();
        let mut full = 0;
        for device in &to {
            let queue = self.queues.entry(*device).or_default();
            queue.retain(|q| q.expires > item.now);
            if queue.len() >= item.max_queue {
                full += 1;
                continue;
            }
            self.last_id += 1;
            queue.push_back(Queued { id: self.last_id, raw: item.raw.clone(), expires: item.expires });
        }
        if full > 0 && full == to.len() {
            return Ok(Pushed::AllFull);
        }
        if let Some(blob) = item.blob.as_ref().and_then(|(id, _)| self.blobs.get_mut(id)).filter(|b| !b.claimed) {
            blob.claimed = true;
            blob.expires = item.blob.as_ref().map_or(blob.expires, |(_, expires)| *expires);
        }
        Ok(Pushed::Queued { full })
    }

    fn oldest(&self, device: &DeviceId, now: Time) -> Result<Option<(u64, Vec<u8>)>> {
        let alive = self.queues.get(device).and_then(|q| q.iter().find(|i| i.expires > now));
        Ok(alive.map(|i| (i.id, i.raw.clone())))
    }

    fn ack(&mut self, device: &DeviceId, id: u64) -> Result<()> {
        if let Some(queue) = self.queues.get_mut(device) {
            queue.retain(|i| i.id != id);
        }
        Ok(())
    }

    fn blob(&self, id: &BlobId, now: Time) -> Result<Option<Blob>> {
        Ok(self.blobs.get(id).filter(|b| b.expires > now).copied())
    }

    fn blob_usage(&self, group: &DeviceId) -> Result<u64> {
        Ok(self.blobs.values().filter(|b| b.group == *group).map(|b| b.size).sum())
    }

    fn add_blob(&mut self, id: &BlobId, blob: &Blob) -> Result<()> {
        self.blobs.insert(*id, *blob);
        Ok(())
    }

    fn all_blobs(&self) -> Result<Vec<BlobId>> {
        Ok(self.blobs.keys().copied().collect())
    }

    fn expire(&mut self, now: Time) -> Result<Vec<BlobId>> {
        for queue in self.queues.values_mut() {
            queue.retain(|i| i.expires > now);
        }
        let dead: Vec<_> = self.blobs.iter().filter(|(_, b)| b.expires <= now).map(|(id, _)| *id).collect();
        for id in &dead {
            self.blobs.remove(id);
        }
        Ok(dead)
    }
}
