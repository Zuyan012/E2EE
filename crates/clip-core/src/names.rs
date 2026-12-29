//! Nama yang datang dari orang lain, dibersihkan sebelum dicetak atau dipakai sebagai nama file.

use crate::Error;
use crate::codec::{Decode, Encode, Reader, Writer};

/// Karakter yang tidak terlihat tetapi mengubah tampilan: kode kontrol (termasuk ESC, yang bisa
/// memalsukan isi terminal) dan karakter format (misalnya pembalik arah teks, yang bisa membuat
/// `exe.pdf` terlihat seperti nama lain).
fn is_hidden(c: char) -> bool {
    c.is_control()
        || matches!(c,
            '\u{ad}' | '\u{61c}' | '\u{180e}' | '\u{200b}'..='\u{200f}' | '\u{2028}'..='\u{202e}'
            | '\u{2060}'..='\u{206f}' | '\u{feff}' | '\u{fff9}'..='\u{fffb}' | '\u{e0000}'..='\u{e007f}')
}

fn visible(raw: &str) -> String {
    raw.chars().filter(|c| !is_hidden(*c)).collect()
}

/// Nama perangkat yang sudah aman dicetak. Satu-satunya cara membuatnya adalah [`DeviceName::clean`].
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct DeviceName(String);

impl DeviceName {
    const MAX_CHARS: usize = 32;
    /// 32 karakter paling panjang 128 byte di UTF-8. Lebih dari itu ditolak sebelum dibaca.
    const MAX_BYTES: usize = 128;

    pub fn clean(raw: &str) -> Self {
        let name = visible(raw);
        let short: String = name.trim().chars().take(Self::MAX_CHARS).collect();
        let name = short.trim_end();
        DeviceName(if name.is_empty() { "perangkat" } else { name }.to_owned())
    }

    /// Nama yang sama dengan nomor di belakangnya, tetap di dalam batas panjang.
    pub(crate) fn numbered(&self, n: usize) -> Self {
        let suffix = format!(" {n}");
        let room = Self::MAX_CHARS.saturating_sub(suffix.len());
        let base: String = self.0.chars().take(room).collect();
        Self::clean(&format!("{}{suffix}", base.trim_end()))
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl std::fmt::Display for DeviceName {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.0)
    }
}

impl Encode for DeviceName {
    fn encode(&self, w: &mut Writer) {
        w.block(self.0.as_bytes());
    }
}

impl Decode for DeviceName {
    fn decode(r: &mut Reader<'_>) -> Result<Self, Error> {
        let raw = r.block(Self::MAX_BYTES)?;
        std::str::from_utf8(raw).map(Self::clean).map_err(|_| Error::BadValue)
    }
}

/// Batas umum satu nama file adalah 255 byte. Sisanya untuk akhiran seperti ` (2)`.
const MAX_FILE_NAME: usize = 200;

/// Ubah nama file dari jaringan menjadi satu nama biasa di dalam folder unduhan.
///
/// `../../.zshrc` menjadi `zshrc`: hanya bagian setelah garis miring terakhir yang dipakai, dan
/// titik di depan dibuang supaya tidak ada `..` maupun file tersembunyi.
pub fn safe_name(raw: &str) -> String {
    let last = raw.rsplit(['/', '\\']).next().unwrap_or_default();
    let name = visible(last);
    let short = shorten(trim(&name));
    match trim(&short) {
        "" => "file".to_owned(),
        name => name.to_owned(),
    }
}

fn trim(name: &str) -> &str {
    name.trim_matches(|c: char| c == '.' || c.is_whitespace())
}

/// Potong bagian depannya saja, supaya akhiran seperti `.pdf` tetap ada.
fn shorten(name: &str) -> String {
    let (stem, ext) = match name.rsplit_once('.') {
        Some((stem, ext)) if ext.len() <= 16 => (stem, format!(".{ext}")),
        _ => (name, String::new()),
    };
    let room = MAX_FILE_NAME.saturating_sub(ext.len());
    let cut = stem.floor_char_boundary(room);
    let (stem, _) = stem.split_at_checked(cut).unwrap_or((stem, ""));
    format!("{stem}{ext}")
}
