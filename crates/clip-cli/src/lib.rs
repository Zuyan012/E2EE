//! Bagian dalam perintah `clip`, dipisah dari `main.rs` supaya bisa dijalankan dari test.
//!
//! - [`Profile`]: kunci dan state satu perangkat di disk
//! - [`Relay`] dan [`Session`]: percakapan HTTP dengan relay
//! - [`Client`]: merangkai keduanya mengikuti urutan di laporan
//! - [`Clipboard`]: satu-satunya tempat clipboard sistem disentuh
//! - [`Seen`] dan [`send_copies`]: mengirim otomatis yang baru disalin
//! - [`Autostart`]: menyala sendiri setiap kali pengguna login

#![forbid(unsafe_code)]

mod auto;
mod autostart;
mod client;
mod clipboard;
mod error;
mod http;
mod notify;
mod profile;

pub use auto::{Seen, send_copies};
pub use autostart::{Autostart, Job, Status};
pub use client::{Client, Event, FileProblem, system_time};
pub use clipboard::{Clipboard, FileClipboard, Kind, SystemClipboard};
pub use error::CliError;
pub use http::{Inbox, NetError, Relay, Session};
pub use notify::Notifier;
pub use profile::{Lock, Profile};
