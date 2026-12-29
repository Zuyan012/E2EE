//! Tahap 1: data dari jaringan tidak pernah membuat program panic.

use clip_core::Error;
use clip_core::codec::{Decode, Encode, Reader, Writer};
use clip_core::ids::{BlobId, DeviceId, ListVersion, RelayUrl, RoomId, Seq, Time};
use proptest::prelude::*;

#[test]
fn data_pendek_menjadi_error_biasa() {
    let mut r = Reader::new(&[1, 2, 3]);
    assert_eq!(r.u64(), Err(Error::Short));
    // Pembacaan yang gagal tidak memakan byte apa pun.
    assert_eq!(r.array::<3>(), Ok([1, 2, 3]));
    assert_eq!(r.finish(), Ok(()));
}

#[test]
fn byte_sisa_ditolak() {
    let mut bytes = Seq(7).to_bytes();
    assert_eq!(Seq::from_bytes(&bytes), Ok(Seq(7)));
    bytes.push(0);
    assert_eq!(Seq::from_bytes(&bytes), Err(Error::Trailing));
}

#[test]
fn panjang_dari_jaringan_dibatasi_sebelum_dipakai() {
    // Mengaku berisi 4 GiB, padahal datanya kosong.
    let mut r = Reader::new(&[0xff, 0xff, 0xff, 0xff]);
    assert_eq!(r.block(1024), Err(Error::TooLarge));
    // Di bawah batas, tetapi datanya tidak ada.
    let mut r = Reader::new(&[0, 0, 0, 9, 1, 2]);
    assert_eq!(r.block(1024), Err(Error::Short));
}

#[test]
fn angka_ditulis_big_endian() {
    let mut w = Writer::new();
    w.u8(1).u16(2).u32(3).u64(4).bytes(b"xy").block(b"z");
    assert_eq!(w.into_vec(), [1, 0, 2, 0, 0, 0, 3, 0, 0, 0, 0, 0, 0, 0, 4, b'x', b'y', 0, 0, 0, 1, b'z']);
}

#[test]
fn id_bolak_balik_lewat_hex() {
    let id = BlobId([0xab; 16]);
    let text = id.to_string();
    assert_eq!(text, "ab".repeat(16));
    assert_eq!(text.parse(), Ok(id));
    assert_eq!("ab".repeat(15).parse::<BlobId>(), Err(Error::BadValue));
    assert_eq!("zz".repeat(16).parse::<BlobId>(), Err(Error::BadValue));
    // Huruf besar ditolak, supaya satu id hanya punya satu ejaan di URL.
    assert_eq!("AB".repeat(16).parse::<BlobId>(), Err(Error::BadValue));
}

#[test]
fn alamat_relay_yang_boleh() {
    for ok in [
        "https://relay.example",
        "https://relay.example:8443",
        "http://127.0.0.1:8787",
        "http://localhost:1",
        "http://[::1]:8787",
    ] {
        assert_eq!(RelayUrl::parse(ok).unwrap().as_str(), ok);
    }
    // Garis miring di ujung dan huruf besar diseragamkan, karena host ikut ditandatangani saat login.
    assert_eq!(RelayUrl::parse("https://Relay.Example/").unwrap().as_str(), "https://relay.example");
    assert_eq!(RelayUrl::parse("https://relay.example:8443").unwrap().host(), "relay.example:8443");
}

#[test]
fn alamat_relay_yang_ditolak() {
    for bad in [
        "",
        "relay.example",
        "ftp://relay.example",
        "https://",
        "https://a/b",
        "https://a?b",
        "https://a#b",
        "https://user@a",
        "https://a b",
        "https://a\n",
        "https://é.example",
        "http://relay.example", // tanpa TLS hanya boleh ke komputer sendiri
        "http://127.0.0.1.evil.example",
    ] {
        assert_eq!(RelayUrl::parse(bad), Err(Error::BadValue), "{bad:?}");
    }
    assert_eq!(RelayUrl::parse(&format!("https://{}", "a".repeat(300))), Err(Error::BadValue));
}

#[test]
fn waktu_yang_mundur_tidak_meluap() {
    assert_eq!(Time(100).since(Time(40)), Some(60));
    assert_eq!(Time(40).since(Time(100)), None);
}

proptest! {
    #[test]
    fn decode_encode_kembali_sama(a: [u8; 16], n: u64) {
        prop_assert_eq!(DeviceId::from_bytes(&DeviceId(a).to_bytes()), Ok(DeviceId(a)));
        prop_assert_eq!(RoomId::from_bytes(&RoomId(a).to_bytes()), Ok(RoomId(a)));
        prop_assert_eq!(BlobId::from_bytes(&BlobId(a).to_bytes()), Ok(BlobId(a)));
        prop_assert_eq!(Seq::from_bytes(&Seq(n).to_bytes()), Ok(Seq(n)));
        prop_assert_eq!(ListVersion::from_bytes(&ListVersion(n).to_bytes()), Ok(ListVersion(n)));
        prop_assert_eq!(Time::from_bytes(&Time(n).to_bytes()), Ok(Time(n)));
    }

    #[test]
    fn reader_tidak_pernah_panic(data: Vec<u8>, sizes in prop::collection::vec(0usize..64, 0..20)) {
        let mut r = Reader::new(&data);
        for n in sizes {
            let _ = r.take(n);
            let _ = r.u16();
            let _ = r.block(n);
        }
    }
}
