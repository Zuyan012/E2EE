//! Berkas blob di disk.
//!
//! Unggahan ditulis ke folder `sementara/` dan baru dipindah ke `blob/` setelah utuh. Yang putus
//! di tengah terhapus sendiri saat [`NamedTempFile`]-nya hilang. Kalau relay mati mendadak,
//! sisanya dibersihkan saat relay menyala lagi.

use std::collections::{BTreeSet, HashMap};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, PoisonError};

use clip_core::ids::{BlobId, DeviceId};
use tempfile::NamedTempFile;

pub struct BlobDir {
    ready: PathBuf,
    partial: PathBuf,
}

impl BlobDir {
    pub fn open(data_dir: &Path) -> std::io::Result<Self> {
        let dir = BlobDir { ready: data_dir.join("blob"), partial: data_dir.join("sementara") };
        std::fs::create_dir_all(&dir.ready)?;
        std::fs::create_dir_all(&dir.partial)?;
        Ok(dir)
    }

    pub fn path(&self, id: &BlobId) -> PathBuf {
        self.ready.join(id.to_string())
    }

    pub fn begin(&self) -> std::io::Result<NamedTempFile> {
        tempfile::Builder::new().prefix("unggah-").tempfile_in(&self.partial)
    }

    /// Beri unggahan yang sudah utuh nama aslinya. Berkas yang sudah ada tidak pernah ditimpa.
    pub fn finish(&self, file: NamedTempFile, id: &BlobId) -> std::io::Result<()> {
        file.persist_noclobber(self.path(id))?;
        Ok(())
    }

    pub fn remove(&self, id: &BlobId) {
        // Kalau gagal, berkasnya menjadi yatim dan dihapus saat relay menyala lagi.
        let _ = std::fs::remove_file(self.path(id));
    }

    /// Dipanggil sekali saat relay menyala: buang sisa unggahan dan blob yang tidak tercatat.
    pub fn clean(&self, known: &[BlobId]) -> std::io::Result<()> {
        let known: BTreeSet<_> = known.iter().map(|id| self.path(id)).collect();
        for dir in [&self.partial, &self.ready] {
            for entry in std::fs::read_dir(dir)? {
                let path = entry?.path();
                if !known.contains(&path) {
                    std::fs::remove_file(path)?;
                }
            }
        }
        Ok(())
    }
}

/// Unggahan yang sedang berjalan: siapa memesan berapa byte.
#[derive(Clone, Default)]
pub struct Uploads(Arc<Mutex<HashMap<BlobId, (DeviceId, u64)>>>);

/// Pesanan kuota. Dilepas sendiri saat unggahannya selesai, gagal, atau kliennya hilang.
pub struct Reservation {
    uploads: Uploads,
    id: BlobId,
}

impl Uploads {
    fn lock(&self) -> std::sync::MutexGuard<'_, HashMap<BlobId, (DeviceId, u64)>> {
        self.0.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Berapa byte yang sedang dipesan satu grup.
    pub fn reserved(&self, group: &DeviceId) -> u64 {
        self.lock().values().filter(|(g, _)| g == group).map(|(_, size)| size).sum()
    }

    /// `None` kalau ID itu sedang diunggah orang lain.
    pub fn reserve(&self, id: BlobId, group: DeviceId, size: u64) -> Option<Reservation> {
        let mut map = self.lock();
        if map.contains_key(&id) {
            return None;
        }
        map.insert(id, (group, size));
        Some(Reservation { uploads: self.clone(), id })
    }
}

impl Drop for Reservation {
    fn drop(&mut self) {
        self.uploads.lock().remove(&self.id);
    }
}
