//! Mengubah nilai menjadi byte dan sebaliknya.
//!
//! Semua angka ditulis big-endian dengan lebar tetap, jadi satu nilai hanya punya satu
//! bentuk byte. Itu penting untuk tanda tangan: yang ditandatangani adalah byte.

use crate::Error;

/// Pembaca byte yang memeriksa panjang di setiap langkah.
///
/// Meminjam datanya (`'a`), jadi tidak ada yang disalin sampai benar-benar perlu.
/// Pembacaan yang gagal tidak memajukan posisi.
#[derive(Clone, Debug)]
pub struct Reader<'a> {
    rest: &'a [u8],
}

impl<'a> Reader<'a> {
    pub fn new(data: &'a [u8]) -> Self {
        Reader { rest: data }
    }

    /// Ambil `n` byte berikutnya.
    pub fn take(&mut self, n: usize) -> Result<&'a [u8], Error> {
        let (head, rest) = self.rest.split_at_checked(n).ok_or(Error::Short)?;
        self.rest = rest;
        Ok(head)
    }

    /// Ambil `N` byte berikutnya, tanpa menyalin.
    pub fn array_ref<const N: usize>(&mut self) -> Result<&'a [u8; N], Error> {
        let (head, rest) = self.rest.split_first_chunk().ok_or(Error::Short)?;
        self.rest = rest;
        Ok(head)
    }

    /// Ambil `N` byte berikutnya sebagai array. `N` diketahui compiler, bukan dari jaringan.
    pub fn array<const N: usize>(&mut self) -> Result<[u8; N], Error> {
        self.array_ref().copied()
    }

    pub fn u8(&mut self) -> Result<u8, Error> {
        self.array().map(u8::from_be_bytes)
    }

    pub fn u16(&mut self) -> Result<u16, Error> {
        self.array().map(u16::from_be_bytes)
    }

    pub fn u32(&mut self) -> Result<u32, Error> {
        self.array().map(u32::from_be_bytes)
    }

    pub fn u64(&mut self) -> Result<u64, Error> {
        self.array().map(u64::from_be_bytes)
    }

    /// Ambil potongan yang diawali panjangnya (4 byte).
    ///
    /// `max` diperiksa sebelum panjang itu dipakai untuk apa pun. Hasilnya pinjaman dari
    /// data yang sudah ada, jadi angka palsu tidak pernah memesan memori.
    pub fn block(&mut self, max: usize) -> Result<&'a [u8], Error> {
        let mut ahead = self.clone();
        let len = usize::try_from(ahead.u32()?).map_err(|_| Error::TooLarge)?;
        if len > max {
            return Err(Error::TooLarge);
        }
        let data = ahead.take(len)?;
        *self = ahead;
        Ok(data)
    }

    /// Pastikan tidak ada byte sisa. Mengambil `self`, jadi setelah ini tidak bisa membaca lagi.
    pub fn finish(self) -> Result<(), Error> {
        if self.rest.is_empty() { Ok(()) } else { Err(Error::Trailing) }
    }
}

/// Pasangan [`Reader`]: menyusun byte dari nilai.
#[derive(Default)]
pub struct Writer {
    out: Vec<u8>,
}

impl Writer {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn bytes(&mut self, data: &[u8]) -> &mut Self {
        self.out.extend_from_slice(data);
        self
    }

    pub fn u8(&mut self, n: u8) -> &mut Self {
        self.bytes(&n.to_be_bytes())
    }

    pub fn u16(&mut self, n: u16) -> &mut Self {
        self.bytes(&n.to_be_bytes())
    }

    pub fn u32(&mut self, n: u32) -> &mut Self {
        self.bytes(&n.to_be_bytes())
    }

    pub fn u64(&mut self, n: u64) -> &mut Self {
        self.bytes(&n.to_be_bytes())
    }

    /// Pasangan [`Reader::block`].
    pub fn block(&mut self, data: &[u8]) -> &mut Self {
        // Panjang yang tidak muat di 4 byte ditulis sebagai angka terbesar. Pembacanya pasti
        // menolak, jadi kesalahan di sini tidak bisa menjadi pesan yang salah arti.
        self.u32(u32::try_from(data.len()).unwrap_or(u32::MAX)).bytes(data)
    }

    pub fn into_vec(self) -> Vec<u8> {
        self.out
    }
}

/// Nilai yang punya bentuk byte.
pub trait Encode {
    fn encode(&self, w: &mut Writer);

    fn to_bytes(&self) -> Vec<u8> {
        let mut w = Writer::new();
        self.encode(&mut w);
        w.into_vec()
    }
}

/// Nilai yang bisa dibaca dari byte.
pub trait Decode: Sized {
    fn decode(r: &mut Reader<'_>) -> Result<Self, Error>;

    /// Baca satu nilai dari seluruh `data`. Byte sisa ditolak di sini, untuk semua tipe sekaligus.
    fn from_bytes(data: &[u8]) -> Result<Self, Error> {
        let mut r = Reader::new(data);
        let value = Self::decode(&mut r)?;
        r.finish()?;
        Ok(value)
    }
}
