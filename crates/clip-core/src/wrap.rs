//! Membungkus kunci item untuk satu penerima, dengan HPKE mode Base (RFC 9180).
//!
//! Ciphersuite-nya DHKEM(X25519, HKDF-SHA256), HKDF-SHA256, ChaCha20Poly1305, sama dengan
//! Lampiran A.2 yang dilatih di `hpke-latihan`. Mode Base tidak membuktikan siapa pengirimnya;
//! itu tugas tanda tangan di luar amplop.

use std::fmt;

use hpke::aead::ChaCha20Poly1305;
use hpke::kdf::HkdfSha256;
use hpke::kem::X25519HkdfSha256;
use hpke::{Deserializable, Kem as _, OpModeR, OpModeS, Serializable};
use zeroize::Zeroizing;

use crate::Error;
use crate::keys::KemPk;
use crate::random::random;

type Kem = X25519HkdfSha256;
type PrivateKey = <Kem as hpke::Kem>::PrivateKey;
type PublicKey = <Kem as hpke::Kem>::PublicKey;
type EncappedKey = <Kem as hpke::Kem>::EncappedKey;

/// Label HPKE, dengan bentuk yang sama seperti domain tanda tangan.
const LABEL: &[u8] = b"clip/wrap/v1\0";

/// Kunci HPKE sekali pakai yang dikirim terbuka.
pub(crate) const ENC: usize = 32;
/// Kunci item 32 byte ditambah tag 16 byte.
pub(crate) const WRAPPED: usize = 48;

/// Kunci acak untuk satu item. Dihapus dari memori begitu tidak dipakai; ini usaha terbaik
/// saja, karena salinan di stack bisa tertinggal.
pub(crate) struct ItemKey(pub(crate) Zeroizing<[u8; 32]>);

impl ItemKey {
    pub(crate) fn random() -> Result<Self, Error> {
        random().map(|k| ItemKey(Zeroizing::new(k)))
    }
}

impl fmt::Debug for ItemKey {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("ItemKey(..)")
    }
}

/// Private key X25519 milik satu perangkat.
pub(crate) struct KemSk(PrivateKey);

impl KemSk {
    pub(crate) fn from_bytes(raw: &[u8; 32]) -> Result<Self, Error> {
        PrivateKey::from_bytes(raw).map(KemSk).map_err(|_| Error::BadValue)
    }

    pub(crate) fn to_bytes(&self) -> Zeroizing<[u8; 32]> {
        Zeroizing::new(self.0.to_bytes().into())
    }

    pub(crate) fn public(&self) -> KemPk {
        KemPk(Kem::sk_to_pk(&self.0).to_bytes().into())
    }
}

/// Bungkus `key` untuk pemilik `to`. `aad` mengikatnya ke satu amplop dan satu penerima.
pub(crate) fn wrap(key: &ItemKey, to: &KemPk, aad: &[u8]) -> Result<([u8; ENC], [u8; WRAPPED]), Error> {
    let pk = PublicKey::from_bytes(&to.0).map_err(|_| Error::BadWrap)?;
    let (enc, wrapped) =
        hpke::single_shot_seal::<ChaCha20Poly1305, HkdfSha256, Kem>(&OpModeS::Base, &pk, LABEL, key.0.as_slice(), aad)
            .map_err(|_| Error::BadWrap)?;
    let wrapped = wrapped.try_into().map_err(|_| Error::BadWrap)?;
    Ok((enc.to_bytes().into(), wrapped))
}

pub(crate) fn unwrap(enc: &[u8; ENC], wrapped: &[u8; WRAPPED], me: &KemSk, aad: &[u8]) -> Result<ItemKey, Error> {
    let enc = EncappedKey::from_bytes(enc).map_err(|_| Error::BadWrap)?;
    let key =
        hpke::single_shot_open::<ChaCha20Poly1305, HkdfSha256, Kem>(&OpModeR::Base, &me.0, &enc, LABEL, wrapped, aad)
            .map(Zeroizing::new)
            .map_err(|_| Error::BadWrap)?;
    let key: [u8; 32] = key.as_slice().try_into().map_err(|_| Error::BadWrap)?;
    Ok(ItemKey(Zeroizing::new(key)))
}

/// Apakah public key ini bisa dipakai membungkus?
///
/// Public key berorde kecil membuat HPKE gagal. Tanpa pemeriksaan ini, satu perangkat nakal bisa
/// mendaftarkan kunci seperti itu, dan semua pengirim lain gagal mengirim sampai ia dicabut.
pub(crate) fn is_usable(pk: &KemPk) -> bool {
    ItemKey::random().is_ok_and(|key| wrap(&key, pk, &[]).is_ok())
}
