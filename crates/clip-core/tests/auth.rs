//! Login: relay memilih tantangannya, jadi tanda tangannya tidak boleh berarti apa pun di luar login.

mod common;

use clip_core::Error;
use clip_core::auth::{Acl, CHALLENGE, LoginProof, SignedAcl};
use clip_core::codec::{Decode, Encode};
use clip_core::envelope::Envelope;
use clip_core::ids::{DeviceId, ListVersion, Seq};
use clip_core::item::seal_text;
use clip_core::keys::{Domain, Identity, verify};
use common::{NOW, list_of, trio};

const HOST: &str = "relay.example";

#[test]
fn login_yang_sah() {
    let me = Identity::generate().unwrap();
    let proof = LoginProof::new(&me, DeviceId([1; 16]), HOST, [5; CHALLENGE]).unwrap();
    let proof = LoginProof::from_bytes(&proof.to_bytes()).unwrap();
    assert_eq!(proof.verify(HOST, &me.public().sign_pk), Ok(()));
}

#[test]
fn login_untuk_host_atau_tantangan_lain_ditolak() {
    let me = Identity::generate().unwrap();
    let pk = me.public().sign_pk;
    let proof = LoginProof::new(&me, DeviceId([1; 16]), HOST, [5; CHALLENGE]).unwrap();
    assert_eq!(proof.verify("relay.jahat", &pk), Err(Error::BadSignature));
    let other = LoginProof { challenge: [6; CHALLENGE], ..proof.clone() };
    assert_eq!(other.verify(HOST, &pk), Err(Error::BadSignature));
    assert_eq!(proof.verify(HOST, &Identity::generate().unwrap().public().sign_pk), Err(Error::BadSignature));
}

/// `ab` + `c...` dan `a` + `bc...` menghasilkan sambungan yang sama kalau panjang host tidak ditulis.
#[test]
fn panjang_host_mencegah_sambungan_ambigu() {
    let me = Identity::generate().unwrap();
    let mut challenge = [b'x'; CHALLENGE];
    challenge[0] = b'c';
    let proof = LoginProof::new(&me, DeviceId([1; 16]), "ab", challenge).unwrap();
    // Geser satu byte dari host ke tantangan. Tanpa awalan panjang, isinya sama persis kecuali ujungnya.
    let mut shifted = [b'x'; CHALLENGE];
    shifted[0] = b'b';
    shifted[1] = b'c';
    let shifted = LoginProof { challenge: shifted, ..proof };
    assert_eq!(shifted.verify("a", &me.public().sign_pk), Err(Error::BadSignature));
    let long = "a".repeat(256);
    assert_eq!(LoginProof::new(&me, DeviceId([1; 16]), &long, challenge).map(|_| ()), Err(Error::TooLarge));
}

/// Relay menitipkan potongan item palsu sebagai tantangan, lalu mencoba memakai tanda tangannya.
#[test]
fn tanda_tangan_login_tidak_berlaku_untuk_item() {
    let (mac, iphone, _) = trio();
    let list = list_of(&mac, &[&iphone]);
    let raw = seal_text(&mac.keys, mac.id, &list, Seq(1), NOW, "x").unwrap();
    let signed = &raw[..raw.len() - 64];
    let sig = mac.keys.sign(Domain::AUTH, signed);
    let forged = [signed, &sig].concat();
    let env = Envelope::parse(&forged).unwrap();
    assert_eq!(env.verify(&mac.keys.public().sign_pk), Err(Error::BadSignature));
    // Empat domain, empat tujuan: tidak ada yang saling berlaku.
    let all = [Domain::ITEM, Domain::AUTH, Domain::PAIR, Domain::ACL];
    for (i, a) in all.into_iter().enumerate() {
        let sig = mac.keys.sign(a, b"pesan");
        for (j, b) in all.into_iter().enumerate() {
            assert_eq!(verify(b, &mac.keys.public().sign_pk, b"pesan", &sig).is_ok(), i == j);
        }
    }
}

/// Public key berorde kecil membuat satu "tanda tangan" sah untuk pesan apa pun. Pemeriksaan biasa
/// menerimanya; `verify_strict` tidak. Tanpa itu, perangkat nakal bisa mendaftarkan kunci seperti
/// ini, lalu siapa pun bisa menulis atas namanya.
#[test]
fn public_key_berorde_kecil_tidak_bisa_menandatangani_apa_pun() {
    let mut identity = [0; 32];
    identity[0] = 1; // titik netral di kurva
    let mut sig = [0; 64];
    sig[0] = 1; // R = titik netral, s = 0
    let loose = ed25519_dalek::VerifyingKey::from_bytes(&identity).unwrap();
    for msg in [b"pesan apa pun".as_slice(), b"pesan lain"] {
        let lax = ed25519_dalek::Verifier::verify(&loose, msg, &ed25519_dalek::Signature::from_bytes(&sig));
        assert!(lax.is_ok(), "serangannya nyata: pemeriksaan biasa menerimanya");
        assert_eq!(verify(Domain::ITEM, &clip_core::keys::SignPk(identity), msg, &sig), Err(Error::BadSignature));
    }
}

#[test]
fn acl_hanya_sah_dengan_tanda_tangan_mac() {
    let (mac, iphone, matepad) = trio();
    let list = list_of(&mac, &[&iphone, &matepad]);
    let raw = Acl::of(&list).sign(&mac.keys);
    let signed = SignedAcl::parse(&raw).unwrap();
    assert_eq!(signed.claimed_mac_key(), Some(mac.keys.public().sign_pk));
    let acl = signed.verify(&mac.keys.public().sign_pk).unwrap();
    assert_eq!((acl.version, acl.mac, acl.members.len()), (ListVersion(3), mac.id, 3));
    assert_eq!(acl.members[1], (iphone.id, iphone.keys.public().sign_pk));

    assert_eq!(signed.verify(&iphone.keys.public().sign_pk).map(|_| ()), Err(Error::BadSignature));
    let by_phone = Acl::of(&list).sign(&iphone.keys);
    assert_eq!(
        SignedAcl::parse(&by_phone).unwrap().verify(&mac.keys.public().sign_pk).map(|_| ()),
        Err(Error::BadSignature)
    );
    let mut bad = raw.clone();
    bad[3] ^= 1;
    assert_eq!(
        SignedAcl::parse(&bad).unwrap().verify(&mac.keys.public().sign_pk).map(|_| ()),
        Err(Error::BadSignature)
    );
    assert!(SignedAcl::parse(&raw[..raw.len() - 1]).is_err());
}

/// Relay hanya perlu tahu nomor dan kunci tanda tangan. Nama perangkat tetap di dalam daftar terenkripsi.
#[test]
fn acl_tidak_memuat_nama() {
    let (mac, iphone, _) = trio();
    let raw = Acl::of(&list_of(&mac, &[&iphone])).sign(&mac.keys);
    for name in ["macbook", "iphone"] {
        assert!(!raw.windows(name.len()).any(|w| w == name.as_bytes()));
    }
}
