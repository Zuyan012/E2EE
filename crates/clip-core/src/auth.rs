//! Login ke relay, dan daftar public key yang boleh login.
//!
//! Login hanya mengurangi spam. Relay boleh berbohong soal siapa yang ia izinkan, jadi tidak ada
//! jaminan kerahasiaan yang bergantung pada berkas ini.

use crate::Error;
use crate::codec::{Decode, Encode, Reader, Writer};
use crate::ids::{DeviceId, ListVersion};
use crate::keys::{Domain, Identity, SIGNATURE, SignPk, verify};
use crate::list::DeviceList;

pub const CHALLENGE: usize = 32;

/// Jawaban atas tantangan login: "perangkat ini, di relay ini, untuk tantangan ini".
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LoginProof {
    pub device: DeviceId,
    pub challenge: [u8; CHALLENGE],
    pub sig: [u8; SIGNATURE],
}

impl LoginProof {
    pub fn new(me: &Identity, device: DeviceId, host: &str, challenge: [u8; CHALLENGE]) -> Result<Self, Error> {
        let sig = me.sign(Domain::AUTH, &message(host, &challenge)?);
        Ok(LoginProof { device, challenge, sig })
    }

    /// `host` harus nama yang diketahui relay tentang dirinya sendiri, bukan yang disebut klien.
    pub fn verify(&self, host: &str, pk: &SignPk) -> Result<(), Error> {
        verify(Domain::AUTH, pk, &message(host, &self.challenge)?, &self.sig)
    }
}

/// Panjang host, host, lalu tantangan dengan panjang tetap.
///
/// Panjang host ikut ditulis karena sambungan polos itu ambigu: `ab` + `c` dan `a` + `bc`
/// menghasilkan byte yang sama.
fn message(host: &str, challenge: &[u8; CHALLENGE]) -> Result<Vec<u8>, Error> {
    let len = u8::try_from(host.len()).map_err(|_| Error::TooLarge)?;
    Ok([&[len], host.as_bytes(), challenge].concat())
}

impl Encode for LoginProof {
    fn encode(&self, w: &mut Writer) {
        self.device.encode(w);
        w.bytes(&self.challenge).bytes(&self.sig);
    }
}

impl Decode for LoginProof {
    fn decode(r: &mut Reader<'_>) -> Result<Self, Error> {
        Ok(LoginProof { device: DeviceId::decode(r)?, challenge: r.array()?, sig: r.array()? })
    }
}

/// Siapa saja yang boleh login. Nama perangkat sengaja tidak ikut, karena relay tidak perlu tahu.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Acl {
    pub version: ListVersion,
    /// Nomor Mac, sekaligus nomor grup di relay.
    pub mac: DeviceId,
    pub members: Vec<(DeviceId, SignPk)>,
}

impl Acl {
    pub fn of(list: &DeviceList) -> Acl {
        Acl { version: list.version(), mac: list.mac().id, members: list.iter().map(|d| (d.id, d.sign_pk)).collect() }
    }

    /// Isi ACL diikuti tanda tangan Mac, untuk `PUT /v1/acl`.
    pub fn sign(&self, mac: &Identity) -> Vec<u8> {
        let body = self.to_bytes();
        let sig = mac.sign(Domain::ACL, &body);
        [body.as_slice(), &sig].concat()
    }
}

/// ACL yang bentuknya benar, tetapi tanda tangannya belum diperiksa.
pub struct SignedAcl<'a> {
    acl: Acl,
    signed: &'a [u8],
    sig: &'a [u8; SIGNATURE],
}

impl<'a> SignedAcl<'a> {
    pub fn parse(raw: &'a [u8]) -> Result<Self, Error> {
        let (signed, sig) = raw.split_last_chunk().ok_or(Error::Short)?;
        Ok(SignedAcl { acl: Acl::from_bytes(signed)?, signed, sig })
    }

    pub fn mac(&self) -> DeviceId {
        self.acl.mac
    }

    /// Kunci Mac menurut ACL itu sendiri. Hanya boleh dipercaya saat pendaftaran pertama, yang
    /// dijaga token pemasangan.
    pub fn claimed_mac_key(&self) -> Option<SignPk> {
        self.acl.members.iter().find(|(id, _)| *id == self.acl.mac).map(|(_, pk)| *pk)
    }

    pub fn verify(&self, mac: &SignPk) -> Result<&Acl, Error> {
        verify(Domain::ACL, mac, self.signed, self.sig)?;
        Ok(&self.acl)
    }
}

impl Encode for Acl {
    fn encode(&self, w: &mut Writer) {
        self.version.encode(w);
        self.mac.encode(w);
        w.u16(u16::try_from(self.members.len()).unwrap_or(u16::MAX));
        for (id, pk) in &self.members {
            id.encode(w);
            w.bytes(&pk.0);
        }
    }
}

impl Decode for Acl {
    fn decode(r: &mut Reader<'_>) -> Result<Self, Error> {
        let version = ListVersion::decode(r)?;
        let mac = DeviceId::decode(r)?;
        let count = r.u16()?;
        let members =
            (0..count).map(|_| Ok((DeviceId::decode(r)?, SignPk(r.array()?)))).collect::<Result<_, Error>>()?;
        Ok(Acl { version, mac, members })
    }
}
