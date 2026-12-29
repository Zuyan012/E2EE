//! Kunci dan state satu perangkat di disk.
//!
//! ```text
//! <rumah>/<profil>/kunci     private key, ditulis sekali
//! <rumah>/<profil>/state     daftar, nomor urut, kotak tunggu, kotak keluar: selalu satu tulisan
//! <rumah>/<profil>/log       alasan rinci penolakan, tanpa isi item
//! <rumah>/<profil>/*.lock    supaya `clip watch` dan `clip send` tidak saling menimpa
//! ```

use std::fs::{DirBuilder, File, OpenOptions};
use std::io::Write;
use std::os::unix::fs::{DirBuilderExt, OpenOptionsExt, PermissionsExt};
use std::path::{Path, PathBuf};

use clip_core::Error;
use clip_core::codec::{Decode, Encode};
use clip_core::ids::Time;
use clip_core::keys::Identity;
use clip_core::state::{Change, State, Storage};
use zeroize::Zeroizing;

use crate::CliError;

const KEY: &str = "kunci";
const STATE: &str = "state";
const LOG: &str = "log";
const MAX_LOG: u64 = 1024 * 1024;

pub struct Profile {
    dir: PathBuf,
}

/// Dipegang selama nilainya hidup, dan dilepas sistem operasi walaupun prosesnya mati mendadak.
pub struct Lock {
    _file: File,
}

/// Menyimpan state dengan aman: berkas sementara, lalu ganti nama.
struct Disk<'a> {
    profile: &'a Profile,
    /// Yang ada di disk sekarang.
    current: Vec<u8>,
}

impl Storage for Disk<'_> {
    type Error = std::io::Error;

    fn save(&mut self, state: &State) -> std::io::Result<()> {
        let bytes = state.to_bytes();
        // Item yang ditolak tidak mengubah apa pun. Tanpa pengecualian ini, relay jahat bisa
        // membuat disk menulis terus-menerus dengan mengirim sampah.
        if bytes == self.current {
            return Ok(());
        }
        self.profile.write(STATE, &bytes)
    }
}

impl Profile {
    pub fn new(home: &Path, name: &str) -> Result<Self, CliError> {
        let ok = |b: u8| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-';
        if name.is_empty() || name.len() > 32 || !name.bytes().all(ok) {
            return Err(CliError::BadProfileName);
        }
        Ok(Profile { dir: home.join(name) })
    }

    pub fn dir(&self) -> &Path {
        &self.dir
    }

    pub fn exists(&self) -> bool {
        self.dir.join(STATE).exists()
    }

    /// Simpan perangkat baru. Kunci lebih dulu, karena tanpa state profil ini dianggap belum ada.
    pub fn create(&self, me: &Identity, state: &State) -> Result<(), CliError> {
        if self.exists() {
            return Err(CliError::ProfileExists);
        }
        DirBuilder::new().recursive(true).mode(0o700).create(&self.dir)?;
        self.write(KEY, &me.to_secret_bytes())?;
        self.write(STATE, &state.to_bytes())?;
        Ok(())
    }

    pub fn identity(&self) -> Result<Identity, CliError> {
        let path = self.dir.join(KEY);
        let raw = Zeroizing::new(read(&path)?);
        if std::fs::metadata(&path)?.permissions().mode() & 0o077 != 0 {
            return Err(CliError::KeyTooOpen(path));
        }
        Ok(Identity::from_secret_bytes(&raw)?)
    }

    pub fn state(&self) -> Result<State, CliError> {
        Ok(State::from_bytes(&read(&self.dir.join(STATE))?)?)
    }

    /// Satu perubahan state dari awal sampai akhir: kunci, baca, ubah, simpan, lepas.
    ///
    /// State selalu dibaca lagi dari disk, karena proses lain mungkin baru saja mengubahnya. Tanpa
    /// itu, `clip watch` dan `clip send` bisa memakai nomor urut yang sama.
    pub fn update<T>(&self, change: impl FnOnce(&State) -> Result<Change<T>, Error>) -> Result<(State, T), CliError> {
        let _lock = self.lock("state.lock")?;
        let current = read(&self.dir.join(STATE))?;
        let change = change(&State::from_bytes(&current)?)?;
        Ok(change.commit(&mut Disk { profile: self, current })?)
    }

    /// Tunggu sampai kunci ini bebas.
    pub fn lock(&self, name: &str) -> Result<Lock, CliError> {
        let file = self.lock_file(name)?;
        file.lock()?;
        Ok(Lock { _file: file })
    }

    /// Ambil kunci ini kalau bebas.
    pub fn try_lock(&self, name: &str) -> Result<Option<Lock>, CliError> {
        let file = self.lock_file(name)?;
        match file.try_lock() {
            Ok(()) => Ok(Some(Lock { _file: file })),
            Err(std::fs::TryLockError::WouldBlock) => Ok(None),
            Err(std::fs::TryLockError::Error(e)) => Err(e.into()),
        }
    }

    fn lock_file(&self, name: &str) -> std::io::Result<File> {
        OpenOptions::new().create(true).truncate(false).write(true).mode(0o600).open(self.dir.join(name))
    }

    /// Tulis ke berkas sementara berizin 0600, pastikan sampai di disk, lalu ganti nama. Listrik
    /// yang mati di tengah menyisakan isi lama atau isi baru, tidak pernah campurannya.
    fn write(&self, name: &str, data: &[u8]) -> std::io::Result<()> {
        let mut tmp = tempfile::Builder::new().prefix(".tulis-").tempfile_in(&self.dir)?;
        tmp.write_all(data)?;
        tmp.as_file().sync_all()?;
        tmp.persist(self.dir.join(name))?;
        File::open(&self.dir)?.sync_all()
    }

    /// Catat alasan rinci. Kegagalan mencatat tidak boleh menghentikan apa pun.
    pub fn log(&self, now: Time, line: &str) {
        let path = self.dir.join(LOG);
        if std::fs::metadata(&path).is_ok_and(|m| m.len() > MAX_LOG) {
            let _ = std::fs::rename(&path, self.dir.join("log.lama"));
        }
        let file = OpenOptions::new().create(true).append(true).mode(0o600).open(path);
        if let Ok(mut file) = file {
            let _ = writeln!(file, "{} {line}", now.0);
        }
    }
}

fn read(path: &Path) -> Result<Vec<u8>, CliError> {
    match std::fs::read(path) {
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Err(CliError::NoProfile),
        other => Ok(other?),
    }
}
