//! Semua aturan protokol clip-sync, tanpa jaringan, tanpa disk, dan tanpa jam.
//!
//! Waktu, penyimpanan, dan jaringan masuk sebagai argumen. Karena itu crate yang
//! sama jalan di Mac dan di browser (WASM), dan semua aturannya bisa diuji di memori.
//!
//! Urutan membaca yang disarankan:
//!
//! 1. [`codec`] dan [`ids`]: mengubah byte menjadi nilai, tanpa bisa panic
//! 2. [`keys`], [`pad`], `wrap`: potongan kripto terkecil
//! 3. [`envelope`] dan [`item`]: menyusun lalu membuka satu amplop
//! 4. [`names`] dan [`list`]: siapa saja yang dipercaya
//! 5. [`pairing`]: cara perangkat baru masuk ke daftar
//! 6. [`file`]: file besar dengan memori tetap
//! 7. [`state`]: merangkai semuanya, dengan aturan "simpan dulu, baru pakai"
//! 8. [`auth`]: login ke relay

#![forbid(unsafe_code)]
// Aturan 5 di laporan: anggap semua data jaringan sebagai serangan. Lint ini membuat
// compiler menolak indeks slice, unwrap, dan hitungan yang bisa meluap di crate ini.
#![cfg_attr(
    not(test),
    deny(
        clippy::indexing_slicing,
        clippy::unwrap_used,
        clippy::expect_used,
        clippy::panic,
        clippy::arithmetic_side_effects
    )
)]

pub mod auth;
pub mod codec;
pub mod envelope;
mod error;
pub mod file;
pub mod ids;
pub mod item;
pub mod keys;
pub mod list;
pub mod names;
pub mod pad;
pub mod pairing;
mod random;
pub mod state;
mod wrap;

pub use error::Error;
