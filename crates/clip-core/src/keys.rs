//! Kunci jangka panjang satu perangkat, dan tanda tangan berdomain.

use std::fmt;

use ed25519_dalek::{Signature, Signer, SigningKey, VerifyingKey};
use zeroize::Zeroizing;

use crate::Error;
use crate::codec::{Decode, Encode, Reader, Writer};
use crate::random::random;
use crate::wrap::KemSk;

/// Awalan yang memisahkan tanda tangan untuk tujuan yang berbeda.
///
/// Relay memilih sendiri tantangan login. Tanpa domain, ia bisa menitipkan isi item palsu
/// sebagai tantangan, lalu memakai tanda tangan yang ia dapat sebagai tanda tangan item.
///
/// Field-nya privat: di luar modul ini tidak ada cara menandatangani tanpa memilih salah satu
/// dari empat domain di bawah. Byte nol di ujung membuat tidak ada domain yang menjadi awalan
/// domain lain.
#[derive(Clone, Copy)]
pub struct Domain(&'static [u8]);

impl Domain {
    pub const ITEM: Domain = Domain(b"clip/item/v1\0");
    pub const AUTH: Domain = Domain(b"clip/auth/v1\0");
    pub const PAIR: Domain = Domain(b"clip/pair/v1\0");
    pub const ACL: Domain = Domain(b"clip/acl/v1\0");

    fn message(self, msg: &[u8]) -> Vec<u8> {
        [self.0, msg].concat()
    }
}

/// Public key Ed25519, untuk memeriksa tanda tangan.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct SignPk(pub [u8; 32]);

/// Public key X25519, untuk membungkus kunci item. Tipenya beda dari [`SignPk`] supaya
/// compiler menolak kalau keduanya tertukar.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct KemPk(pub [u8; 32]);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct PublicKeys {
    pub sign_pk: SignPk,
    pub kem_pk: KemPk,
}

pub const SIGNATURE: usize = 64;

/// Kedua private key milik satu perangkat. Tidak pernah keluar dari perangkat itu.
pub struct Identity {
    sign: SigningKey,
    kem: KemSk,
    public: PublicKeys,
}

impl Identity {
    const MAGIC: [u8; 4] = *b"CLK1";

    pub fn generate() -> Result<Self, Error> {
        let sign = Zeroizing::new(random()?);
        let kem = Zeroizing::new(random()?);
        Self::from_seeds(&sign, &kem)
    }

    fn from_seeds(sign: &[u8; 32], kem: &[u8; 32]) -> Result<Self, Error> {
        let sign = SigningKey::from_bytes(sign);
        let kem = KemSk::from_bytes(kem)?;
        let public = PublicKeys { sign_pk: SignPk(sign.verifying_key().to_bytes()), kem_pk: kem.public() };
        Ok(Identity { sign, kem, public })
    }

    pub fn public(&self) -> PublicKeys {
        self.public
    }

    pub(crate) fn kem(&self) -> &KemSk {
        &self.kem
    }

    /// Tanda tangani `msg` untuk satu tujuan. Yang ditandatangani harus byte yang dikirim, apa adanya.
    pub fn sign(&self, domain: Domain, msg: &[u8]) -> [u8; SIGNATURE] {
        self.sign.sign(&domain.message(msg)).to_bytes()
    }

    /// Bentuk untuk disimpan. Ini rahasia: hanya boleh ditulis ke tempat yang hanya bisa dibaca
    /// pemiliknya.
    pub fn to_secret_bytes(&self) -> Zeroizing<Vec<u8>> {
        // Kapasitasnya pas sejak awal, supaya Vec tidak pindah dan meninggalkan salinan kunci.
        let mut out = Zeroizing::new(Vec::with_capacity(68));
        out.extend_from_slice(&Self::MAGIC);
        out.extend_from_slice(self.sign.as_bytes());
        out.extend_from_slice(self.kem.to_bytes().as_slice());
        out
    }

    pub fn from_secret_bytes(data: &[u8]) -> Result<Self, Error> {
        let mut r = Reader::new(data);
        if r.array()? != Self::MAGIC {
            return Err(Error::BadVersion);
        }
        let sign = Zeroizing::new(r.array()?);
        let kem = Zeroizing::new(r.array()?);
        r.finish()?;
        Self::from_seeds(&sign, &kem)
    }
}

/// Rahasia tidak boleh tercetak, termasuk lewat `{:?}` di tengah mencari bug.
impl fmt::Debug for Identity {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("Identity(..)")
    }
}

/// Periksa tanda tangan atas `msg` untuk satu tujuan.
///
/// `verify_strict` juga menolak public key berorde kecil, yang bisa membuat satu tanda tangan
/// sah untuk banyak pesan.
pub fn verify(domain: Domain, pk: &SignPk, msg: &[u8], sig: &[u8; SIGNATURE]) -> Result<(), Error> {
    VerifyingKey::from_bytes(&pk.0)
        .and_then(|key| key.verify_strict(&domain.message(msg), &Signature::from_bytes(sig)))
        .map_err(|_| Error::BadSignature)
}

impl Encode for PublicKeys {
    fn encode(&self, w: &mut Writer) {
        w.bytes(&self.sign_pk.0).bytes(&self.kem_pk.0);
    }
}

impl Decode for PublicKeys {
    fn decode(r: &mut Reader<'_>) -> Result<Self, Error> {
        Ok(PublicKeys { sign_pk: SignPk(r.array()?), kem_pk: KemPk(r.array()?) })
    }
}
