//! Bagian dalam perintah `clip`, dipisah dari `main.rs` supaya bisa dijalankan dari test.
//!
//! - [`Profile`]: kunci dan state satu perangkat di disk
//! - [`Relay`] dan [`Session`]: percakapan HTTP dengan relay
//! - [`Client`]: merangkai keduanya mengikuti urutan di laporan
//! - [`Clipboard`]: satu-satunya tempat clipboard sistem disentuh

#![forbid(unsafe_code)]

mod client;
mod clipboard;
mod error;
mod http;
mod profile;

pub use client::{Client, Event, FileProblem};
pub use clipboard::{Clipboard, FileClipboard, SystemClipboard};
pub use error::CliError;
pub use http::{Inbox, NetError, Relay, Session};
pub use profile::{Lock, Profile};
