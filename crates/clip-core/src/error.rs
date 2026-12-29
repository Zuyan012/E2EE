//! Semua alasan penolakan.
//!
//! Alasannya sengaja rinci, karena test harus bisa membedakan "ditolak karena tanda
//! tangan" dari "ditolak karena hal lain". Pengguna cukup melihat "item ditolak";
//! rinciannya masuk log lokal, dan tidak satu pun varian ini membawa isi item.

use crate::ids::ListVersion;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Error {
    // --- Bentuk data ---
    /// Datanya habis sebelum waktunya.
    Short,
    /// Masih ada byte setelah pesan seharusnya selesai.
    Trailing,
    /// Melewati batas ukuran.
    TooLarge,
    /// Versi format tidak dikenal.
    BadVersion,
    /// Jenis amplop tidak dikenal, atau datang lewat jalur yang salah.
    BadKind,
    /// Bentuknya benar, tetapi nilainya tidak masuk akal.
    BadValue,

    // --- Item ---
    /// Pengirimnya tidak ada di daftar perangkat milikku.
    UnknownSender,
    /// Tanda tangannya tidak sah.
    BadSignature,
    /// Nomor urutnya tidak lebih besar dari yang terakhir diterima.
    Replay,
    /// Pengirim memakai daftar yang lebih baru dari milikku.
    NeedList(ListVersion),
    /// Mac menerima klaim versi di atas miliknya, padahal hanya Mac yang membuat daftar.
    ClaimAboveMac,
    /// Tidak ada kunci untuk perangkat ini di dalam amplop.
    NotForMe,
    /// Kunci item tidak bisa dibuka (HPKE).
    BadWrap,
    /// Isi item tidak bisa dibuka (AEAD).
    BadBody,
    /// Padding-nya tidak sah.
    BadPadding,
    /// Kotak tunggu sudah penuh.
    HoldFull,
    /// Terlalu banyak file yang belum selesai diunduh.
    TooManyFiles,

    // --- Daftar perangkat ---
    /// Daftar ini tidak dibuat oleh Mac yang disematkan saat pairing.
    NotFromMac,
    /// Versinya tidak lebih baru dari milikku.
    StaleList,
    /// Isi daftar tidak konsisten, atau mencoba mengganti identitas Mac.
    BadList,
    /// Mac membuat daftar baru tanpa perangkat ini.
    Revoked,

    // --- Pairing ---
    /// Isi QR tidak bisa dibaca.
    BadQr,
    /// Handshake Noise gagal: rahasia, ruang, atau public key-nya berbeda.
    Handshake,
    /// Lebih dari dua menit sejak QR dibuat.
    PairingExpired,
    /// Kode yang diketik tidak sama dengan yang dikirim perangkat baru.
    WrongCode,

    // --- File ---
    /// Chunk rusak, tertukar, hilang, atau berlebih.
    BadChunk,
    /// Ukuran akhirnya tidak sama dengan yang tertulis di manifest.
    BadSize,
    /// Ciphertext-nya bukan yang dibuat pengirim.
    BadHash,
    /// Gagal membaca atau menulis selagi mengolah file.
    Io(std::io::ErrorKind),

    // --- Mengirim dan mengatur ---
    /// Ada item sah yang menyebut daftar lebih baru, jadi mengirim dihentikan dulu.
    Blocked,
    /// Belum ada perangkat lain di daftar.
    NoRecipients,
    /// Terlalu banyak item yang menunggu dikirim.
    OutboxFull,
    /// Daftar terbaru belum diterima relay, jadi Mac belum boleh mengirim.
    ListNotPublished,
    /// Hanya Mac yang boleh mengubah daftar perangkat.
    OnlyMac,
    /// Tidak ada perangkat dengan nama itu.
    NoSuchDevice,
    /// Mac tidak bisa mencabut dirinya sendiri.
    CannotRevokeMac,

    // --- Sistem ---
    /// Sumber angka acak sistem operasi gagal.
    Random,
}

impl std::fmt::Display for Error {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let text = match self {
            Error::Short => "data terlalu pendek",
            Error::Trailing => "ada byte sisa di akhir data",
            Error::TooLarge => "melewati batas ukuran",
            Error::BadVersion => "versi format tidak dikenal",
            Error::BadKind => "jenis amplop tidak dikenal atau salah jalur",
            Error::BadValue => "nilai tidak masuk akal",
            Error::UnknownSender => "pengirim tidak ada di daftar perangkat",
            Error::BadSignature => "tanda tangan tidak sah",
            Error::Replay => "nomor urut sudah pernah dipakai",
            Error::NeedList(v) => {
                return write!(f, "butuh daftar perangkat versi {}", v.0);
            }
            Error::ClaimAboveMac => "menyebut versi daftar di atas milik Mac",
            Error::NotForMe => "bukan untuk perangkat ini",
            Error::BadWrap => "kunci item tidak bisa dibuka",
            Error::BadBody => "isi item tidak bisa dibuka",
            Error::BadPadding => "padding tidak sah",
            Error::HoldFull => "kotak tunggu penuh",
            Error::TooManyFiles => "terlalu banyak file yang belum diunduh",
            Error::NotFromMac => "daftar ini bukan dari Mac",
            Error::StaleList => "daftar ini tidak lebih baru",
            Error::BadList => "isi daftar perangkat tidak konsisten",
            Error::Revoked => "perangkat ini sudah dicabut",
            Error::BadQr => "isi QR tidak bisa dibaca",
            Error::Handshake => "handshake pairing gagal",
            Error::PairingExpired => "QR sudah lewat dua menit",
            Error::WrongCode => "kode tidak cocok",
            Error::BadChunk => "potongan file rusak atau tertukar",
            Error::BadSize => "ukuran file tidak cocok",
            Error::BadHash => "isi file bukan yang dibuat pengirim",
            Error::Io(kind) => return write!(f, "gagal membaca atau menulis: {kind}"),
            Error::Blocked => "ada daftar perangkat yang lebih baru, jadi mengirim dihentikan dulu",
            Error::NoRecipients => "belum ada perangkat lain di daftar",
            Error::OutboxFull => "terlalu banyak item yang menunggu dikirim",
            Error::ListNotPublished => "daftar perangkat terbaru belum diterima relay",
            Error::OnlyMac => "hanya Mac yang boleh mengubah daftar perangkat",
            Error::NoSuchDevice => "tidak ada perangkat dengan nama itu",
            Error::CannotRevokeMac => "Mac tidak bisa mencabut dirinya sendiri",
            Error::Random => "sumber angka acak gagal",
        };
        f.write_str(text)
    }
}

impl std::error::Error for Error {}

impl From<std::io::Error> for Error {
    fn from(e: std::io::Error) -> Self {
        Error::Io(e.kind())
    }
}
