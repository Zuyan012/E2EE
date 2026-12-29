//! Padding ke kelipatan 256 byte, supaya relay tidak bisa membedakan kode OTP dari kalimat pendek.
//!
//! Bentuknya `isi || 0x80 || 0x00...` (ISO/IEC 7816-4). Penanda 0x80 selalu ada, jadi isi yang
//! kebetulan berakhir dengan nol tetap bisa dikembalikan persis.

use zeroize::Zeroizing;

use crate::Error;

pub const BLOCK: usize = 256;
const MARK: u8 = 0x80;

pub fn pad(data: &[u8]) -> Zeroizing<Vec<u8>> {
    // Selalu menambah 1 sampai 256 byte, jadi kelipatan yang pas pun mendapat satu blok lagi.
    let total = data.len().saturating_add(1).checked_next_multiple_of(BLOCK).unwrap_or(usize::MAX);
    let mut out = Zeroizing::new(Vec::with_capacity(total));
    out.extend_from_slice(data);
    out.push(MARK);
    out.resize(total, 0);
    out
}

/// Kebalikan [`pad`]. Hanya satu bentuk padding yang sah untuk tiap isi.
pub fn unpad(padded: &[u8]) -> Result<&[u8], Error> {
    if !padded.len().is_multiple_of(BLOCK) {
        return Err(Error::BadPadding);
    }
    let mark = padded.iter().rposition(|&b| b != 0).ok_or(Error::BadPadding)?;
    let (data, tail) = padded.split_at_checked(mark).ok_or(Error::BadPadding)?;
    if tail.first() == Some(&MARK) && tail.len() <= BLOCK { Ok(data) } else { Err(Error::BadPadding) }
}
