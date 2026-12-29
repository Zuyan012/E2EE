//! Tipe kecil yang dipisah supaya compiler menolak kalau tertukar.
//!
//! `Seq` dan `ListVersion` sama-sama `u64`. Tanpa tipe sendiri, `if seq > version` lolos
//! kompilasi padahal tidak ada artinya.

use std::fmt;
use std::str::FromStr;

use crate::Error;
use crate::codec::{Decode, Encode, Reader, Writer};
use crate::random::random;

/// Membuat tipe nomor acak 16 byte. Ketiganya sama bentuknya, tetapi tidak bisa saling menggantikan.
macro_rules! id16 {
    ($(#[$doc:meta])* $name:ident) => {
        $(#[$doc])*
        #[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
        pub struct $name(pub [u8; 16]);

        impl $name {
            pub fn random() -> Result<Self, Error> {
                random().map(Self)
            }
        }

        impl Encode for $name {
            fn encode(&self, w: &mut Writer) {
                w.bytes(&self.0);
            }
        }

        impl Decode for $name {
            fn decode(r: &mut Reader<'_>) -> Result<Self, Error> {
                r.array().map(Self)
            }
        }

        /// Hex huruf kecil, 32 karakter. Dipakai di URL dan log.
        impl fmt::Display for $name {
            fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
                self.0.iter().try_for_each(|b| write!(f, "{b:02x}"))
            }
        }

        impl fmt::Debug for $name {
            fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
                write!(f, concat!(stringify!($name), "({})"), self)
            }
        }

        impl FromStr for $name {
            type Err = Error;

            fn from_str(text: &str) -> Result<Self, Error> {
                let raw = data_encoding::HEXLOWER
                    .decode(text.as_bytes())
                    .map_err(|_| Error::BadValue)?;
                raw.try_into().map(Self).map_err(|_| Error::BadValue)
            }
        }
    };
}

id16!(
    /// Nomor perangkat. Diberikan Mac saat pairing, dan tidak pernah dipakai ulang.
    DeviceId
);
id16!(
    /// Nomor ruang pairing di relay.
    RoomId
);
id16!(
    /// Nomor file terenkripsi di relay.
    BlobId
);

/// Membuat tipe angka 8 byte.
macro_rules! number {
    ($(#[$doc:meta])* $name:ident) => {
        $(#[$doc])*
        #[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
        pub struct $name(pub u64);

        impl Encode for $name {
            fn encode(&self, w: &mut Writer) {
                w.u64(self.0);
            }
        }

        impl Decode for $name {
            fn decode(r: &mut Reader<'_>) -> Result<Self, Error> {
                r.u64().map(Self)
            }
        }
    };
}

number!(
    /// Nomor urut item, per pengirim. Item pertama bernomor 1; daftar perangkat selalu 0.
    Seq
);
number!(
    /// Versi daftar perangkat. Hanya Mac yang menaikkannya.
    ListVersion
);
number!(
    /// Detik sejak 1970. Selalu datang dari luar sebagai argumen.
    Time
);

impl Seq {
    /// Nomor berikutnya. `None` setelah 2^64 - 1 item, yang tidak akan pernah terjadi.
    pub fn next(self) -> Option<Self> {
        self.0.checked_add(1).map(Self)
    }
}

impl ListVersion {
    pub fn next(self) -> Option<Self> {
        self.0.checked_add(1).map(Self)
    }
}

impl Time {
    /// Berapa detik sejak `earlier`. `None` kalau jamnya mundur.
    pub fn since(self, earlier: Time) -> Option<u64> {
        self.0.checked_sub(earlier.0)
    }
}

/// Alamat relay, misalnya `https://relay.example` atau `http://127.0.0.1:8787`.
///
/// Bentuknya diseragamkan (huruf kecil, tanpa garis miring di ujung), karena bagian
/// host-nya ikut ditandatangani saat login dan harus sama di kedua sisi.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RelayUrl(String);

impl RelayUrl {
    /// Cukup panjang untuk nama domain apa pun, dan panjang host tetap muat di satu byte.
    const MAX: usize = 200;

    pub fn parse(text: &str) -> Result<Self, Error> {
        let text = text.strip_suffix('/').unwrap_or(text).to_ascii_lowercase();
        if text.len() > Self::MAX {
            return Err(Error::BadValue);
        }
        let url = RelayUrl(text);
        let host = url.host();
        let clean = host.bytes().all(|b| b.is_ascii_alphanumeric() || b".-:[]".contains(&b));
        let safe_scheme = url.0.starts_with("https://") || (url.0.starts_with("http://") && is_loopback(host));
        if host.is_empty() || !clean || !safe_scheme {
            return Err(Error::BadValue);
        }
        Ok(url)
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }

    /// Nama host beserta port-nya. Inilah yang ikut ditandatangani saat login.
    pub fn host(&self) -> &str {
        self.0.split_once("://").map_or("", |(_, host)| host)
    }
}

/// Tanpa TLS hanya boleh ke komputer sendiri, untuk mencoba-coba.
fn is_loopback(host: &str) -> bool {
    let name = match host.rsplit_once(':') {
        Some((name, port)) if port.bytes().all(|b| b.is_ascii_digit()) => name,
        _ => host,
    };
    matches!(name, "127.0.0.1" | "localhost" | "[::1]")
}

impl Encode for RelayUrl {
    fn encode(&self, w: &mut Writer) {
        w.block(self.0.as_bytes());
    }
}

impl Decode for RelayUrl {
    fn decode(r: &mut Reader<'_>) -> Result<Self, Error> {
        let raw = r.block(Self::MAX)?;
        let text = std::str::from_utf8(raw).map_err(|_| Error::BadValue)?;
        let url = Self::parse(text)?;
        // Hanya bentuk yang sudah seragam yang diterima, supaya satu alamat punya satu bentuk byte.
        if url.0 == text { Ok(url) } else { Err(Error::BadValue) }
    }
}
