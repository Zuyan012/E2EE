//! Latihan ini benar kalau semua nilai di RFC 9180 Lampiran A.2.1 cocok.

mod vektor;

use hpke_latihan::{Error, decap, derive_key_pair, encap_with, key_schedule, open_context, seal_context};
use vektor::*;

fn hex(s: &str) -> Vec<u8> {
    data_encoding::HEXLOWER.decode(s.as_bytes()).unwrap()
}
fn hex32(s: &str) -> [u8; 32] {
    hex(s).try_into().unwrap()
}

#[test]
fn pasangan_kunci_dari_ikm() {
    assert_eq!(derive_key_pair(&hex(IKM_E)), (hex32(SK_EM), hex32(PK_EM)));
    assert_eq!(derive_key_pair(&hex(IKM_R)), (hex32(SK_RM), hex32(PK_RM)));
}

#[test]
fn encap_dan_decap() {
    let (shared, enc) = encap_with(&hex32(SK_EM), &hex32(PK_RM)).unwrap();
    assert_eq!(enc, hex32(ENC));
    assert_eq!(shared, hex32(SHARED_SECRET));
    assert_eq!(decap(&hex32(ENC), &hex32(SK_RM)).unwrap(), hex32(SHARED_SECRET));
}

#[test]
fn jadwal_kunci() {
    let ks = key_schedule(&hex32(SHARED_SECRET), &hex(INFO));
    assert_eq!(ks.key_schedule_context, hex(KEY_SCHEDULE_CONTEXT));
    assert_eq!(ks.secret, hex32(SECRET));
    assert_eq!(ks.key, hex32(KEY));
    assert_eq!(ks.base_nonce.to_vec(), hex(BASE_NONCE));
    assert_eq!(ks.exporter_secret, hex32(EXPORTER_SECRET));
}

#[test]
fn enkripsi_dan_dekripsi_untuk_semua_nomor_urut() {
    let (mut sender, enc) = seal_context(&hex32(SK_EM), &hex32(PK_RM), &hex(INFO)).unwrap();
    let mut receiver = open_context(&enc, &hex32(SK_RM), &hex(INFO)).unwrap();
    let mut wanted = ENCRYPTIONS.iter().peekable();
    // Vektornya melompat (0, 1, 2, 4, 255, 256), jadi nomor di antaranya dipakai untuk pesan lain.
    for seq in 0..=256u64 {
        match wanted.next_if(|v| v.0 == seq) {
            Some((_, pt, aad, nonce, ct)) => {
                assert_eq!(sender.next_nonce().to_vec(), hex(nonce), "nonce {seq}");
                assert_eq!(sender.seal(&hex(aad), &hex(pt)).unwrap(), hex(ct), "ct {seq}");
                assert_eq!(receiver.open(&hex(aad), &hex(ct)).unwrap(), hex(pt), "pt {seq}");
            }
            None => {
                let ct = sender.seal(b"", b"pengisi").unwrap();
                receiver.open(b"", &ct).unwrap();
            }
        }
    }
    assert!(wanted.next().is_none(), "semua vektor harus terpakai");
}

#[test]
fn nilai_ekspor() {
    let (sender, _) = seal_context(&hex32(SK_EM), &hex32(PK_RM), &hex(INFO)).unwrap();
    for (context, len, value) in EXPORTS {
        assert_eq!(sender.export(&hex(context), *len), hex(value));
    }
}

#[test]
fn ciphertext_yang_diubah_ditolak() {
    let (mut sender, enc) = seal_context(&hex32(SK_EM), &hex32(PK_RM), &hex(INFO)).unwrap();
    let mut ct = sender.seal(b"aad", b"halo").unwrap();
    ct[0] ^= 1;
    let mut receiver = open_context(&enc, &hex32(SK_RM), &hex(INFO)).unwrap();
    assert_eq!(receiver.open(b"aad", &ct), Err(Error::Open));
}

#[test]
fn public_key_yang_menghasilkan_nol_ditolak() {
    // Titik berorde kecil: hasil Diffie-Hellman-nya selalu nol, apa pun private key-nya.
    assert_eq!(encap_with(&hex32(SK_EM), &[0; 32]).unwrap_err(), Error::ZeroSharedSecret);
    assert_eq!(decap(&[0; 32], &hex32(SK_RM)).unwrap_err(), Error::ZeroSharedSecret);
}

/// Hasil latihan bisa dibuka crate `hpke` yang dipakai program utama, dan sebaliknya.
#[test]
fn cocok_dengan_crate_hpke() {
    use hpke::{
        Deserializable, Kem, OpModeR, OpModeS, Serializable, aead::ChaCha20Poly1305, kdf::HkdfSha256,
        kem::X25519HkdfSha256,
    };
    type K = X25519HkdfSha256;

    let sk = <K as Kem>::PrivateKey::from_bytes(&hex(SK_RM)).unwrap();
    let pk = <K as Kem>::PublicKey::from_bytes(&hex(PK_RM)).unwrap();

    let (mut ours, enc) = seal_context(&hex32(SK_EM), &hex32(PK_RM), b"info").unwrap();
    let ct = ours.seal(b"aad", b"dari latihan").unwrap();
    let enc = <K as Kem>::EncappedKey::from_bytes(&enc).unwrap();
    let pt = hpke::single_shot_open::<ChaCha20Poly1305, HkdfSha256, K>(&OpModeR::Base, &sk, &enc, b"info", &ct, b"aad")
        .unwrap();
    assert_eq!(pt, b"dari latihan");

    let (enc, ct) =
        hpke::single_shot_seal::<ChaCha20Poly1305, HkdfSha256, K>(&OpModeS::Base, &pk, b"info", b"dari crate", b"aad")
            .unwrap();
    let enc: [u8; 32] = enc.to_bytes().into();
    let mut ours = open_context(&enc, &hex32(SK_RM), b"info").unwrap();
    assert_eq!(ours.open(b"aad", &ct).unwrap(), b"dari crate");
}
