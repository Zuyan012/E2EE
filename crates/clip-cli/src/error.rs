use std::fmt;
use std::path::PathBuf;

use clip_core::Error;
use clip_core::ids::RelayUrl;

use crate::http::NetError;

#[derive(Debug)]
pub enum CliError {
    /// Ditolak oleh aturan protokol.
    Core(Error),
    /// Relay tidak terjangkau, atau sambungannya putus.
    Offline(String),
    /// Itemnya tersimpan di kotak keluar, tetapi relay belum menerimanya.
    Queued,
    /// Relay tidak mengenali perangkat ini. Biasanya karena sudah dicabut.
    LoginRejected,
    InstallRejected,
    /// Relay menjawab dengan status yang tidak diharapkan.
    Relay(u16),
    /// Semua antrean penerima penuh.
    QueueFull,
    /// Kuota file di relay penuh.
    QuotaFull,
    NoProfile,
    ProfileExists,
    /// Profil ini sudah punya grup, tetapi di relay lain.
    OtherRelay {
        relay: RelayUrl,
        dir: PathBuf,
    },
    BadProfileName,
    KeyTooOpen(PathBuf),
    Io(std::io::Error),
    NotAFile,
    FileTooBig,
    EmptyText,
    QrUsed,
    Cancelled,
    WatchRunning,
    Clipboard(String),
    /// launchd menolak menyalakan `clip`.
    Launchd(String),
}

impl CliError {
    /// Masalah yang mungkin hilang sendiri kalau dicoba lagi nanti.
    pub fn is_temporary(&self) -> bool {
        matches!(self, CliError::Offline(_) | CliError::Queued | CliError::QueueFull | CliError::Relay(_))
    }
}

impl fmt::Display for CliError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            CliError::Core(e) => write!(f, "{e}"),
            CliError::Offline(why) => write!(f, "relay tidak terjangkau ({why})"),
            CliError::Queued => f.write_str("relay tidak terjangkau; item tersimpan dan dikirim saat tersambung lagi"),
            CliError::LoginRejected => f.write_str("relay menolak login; perangkat ini mungkin sudah dicabut"),
            CliError::InstallRejected => f.write_str("token pemasangan ditolak relay"),
            CliError::Relay(status) => write!(f, "relay menjawab dengan status {status}"),
            CliError::QueueFull => f.write_str("antrean semua penerima penuh; item tersimpan dan dicoba lagi nanti"),
            CliError::QuotaFull => f.write_str("kuota file di relay penuh; coba lagi setelah file lama kedaluwarsa"),
            CliError::NoProfile => {
                f.write_str("profil ini belum ada; jalankan `clip init` di Mac atau `clip join` di perangkat baru")
            }
            CliError::ProfileExists => f.write_str("profil ini sudah dipakai"),
            CliError::OtherRelay { relay, dir } => write!(
                f,
                "profil ini sudah punya grup di {}. Untuk membuat grup baru, pakai `--profile` lain, \
                 atau hapus folder \"{}\" kalau grup itu tidak dipakai lagi",
                relay.as_str(),
                dir.display()
            ),
            CliError::BadProfileName => f.write_str("nama profil hanya boleh huruf kecil, angka, dan tanda hubung"),
            CliError::KeyTooOpen(path) => {
                write!(f, "kunci bisa dibaca pengguna lain; jalankan: chmod 600 \"{}\"", path.display())
            }
            CliError::Io(e) => write!(f, "gagal membaca atau menulis: {e}"),
            CliError::NotAFile => f.write_str("itu bukan file biasa"),
            CliError::FileTooBig => f.write_str("file lebih besar dari 100 MB"),
            CliError::EmptyText => f.write_str("tidak ada teks untuk dikirim"),
            CliError::QrUsed => f.write_str("QR ini sudah pernah dipakai; buat QR baru di Mac dengan `clip pair`"),
            CliError::Cancelled => f.write_str("dibatalkan"),
            CliError::WatchRunning => f.write_str(
                "`clip watch` lain sedang berjalan untuk profil ini, mungkin yang dinyalakan `clip autostart`",
            ),
            CliError::Clipboard(why) => write!(f, "clipboard tidak bisa dipakai: {why}"),
            CliError::Launchd(why) => write!(f, "launchd menolak: {why}"),
        }
    }
}

impl std::error::Error for CliError {}

impl From<Error> for CliError {
    fn from(e: Error) -> Self {
        CliError::Core(e)
    }
}

impl From<std::io::Error> for CliError {
    fn from(e: std::io::Error) -> Self {
        CliError::Io(e)
    }
}

impl From<NetError> for CliError {
    fn from(e: NetError) -> Self {
        match e {
            NetError::Offline(why) => CliError::Offline(why),
            NetError::BadReply => CliError::Offline("jawabannya tidak masuk akal".into()),
            NetError::LoginRejected => CliError::LoginRejected,
            NetError::Status(status) => CliError::Relay(status),
        }
    }
}
