//! Clipboard. `arboard` hanya disebut di berkas ini.

use std::path::PathBuf;

use crate::CliError;

pub trait Clipboard {
    fn read(&mut self) -> Result<String, CliError>;
    fn write(&mut self, text: &str) -> Result<(), CliError>;
}

/// Clipboard sistem.
pub struct SystemClipboard(arboard::Clipboard);

fn failed(e: arboard::Error) -> CliError {
    CliError::Clipboard(e.to_string())
}

impl SystemClipboard {
    pub fn new() -> Result<Self, CliError> {
        arboard::Clipboard::new().map(SystemClipboard).map_err(failed)
    }
}

impl Clipboard for SystemClipboard {
    fn read(&mut self) -> Result<String, CliError> {
        match self.0.get_text() {
            // Isinya gambar, atau memang kosong.
            Err(arboard::Error::ContentNotAvailable) => Err(CliError::EmptyText),
            other => other.map_err(failed),
        }
    }

    fn write(&mut self, text: &str) -> Result<(), CliError> {
        self.0.set_text(text).map_err(failed)
    }
}

/// Berkas biasa yang berpura-pura menjadi clipboard, supaya test tidak menimpa clipboard aslimu.
pub struct FileClipboard(pub PathBuf);

impl Clipboard for FileClipboard {
    fn read(&mut self) -> Result<String, CliError> {
        Ok(std::fs::read_to_string(&self.0)?)
    }

    fn write(&mut self, text: &str) -> Result<(), CliError> {
        Ok(std::fs::write(&self.0, text)?)
    }
}
