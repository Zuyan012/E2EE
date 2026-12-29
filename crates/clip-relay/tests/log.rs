//! Capaian Tahap 5: log relay tidak memuat isi, nama file, kunci, atau token.
//!
//! Diuji di tingkat `trace` untuk semua pustaka, bukan hanya di tingkat bawaan.

mod common;

use std::io::Write;
use std::sync::{Arc, Mutex};

use clip_core::codec::Encode;
use clip_core::ids::BlobId;
use common::*;
use data_encoding::{BASE64, BASE64URL_NOPAD, HEXLOWER};

#[derive(Clone, Default)]
struct Captured(Arc<Mutex<Vec<u8>>>);

impl Write for Captured {
    fn write(&mut self, buf: &[u8]) -> std::io::Result<usize> {
        self.0.lock().unwrap().extend_from_slice(buf);
        Ok(buf.len())
    }
    fn flush(&mut self) -> std::io::Result<()> {
        Ok(())
    }
}

#[test]
fn log_relay_tidak_memuat_rahasia() {
    let captured = Captured::default();
    let writer = captured.clone();
    // `ureq` adalah klien milik test ini, bukan bagian dari relay, tetapi berjalan di proses yang sama.
    tracing_subscriber::fmt()
        .with_env_filter("trace,ureq=off,ureq_proto=off")
        .with_ansi(false)
        .with_writer(move || writer.clone())
        .init();

    let s = start(Kind::Sqlite);
    let g = group(&s);
    let raw = g.text(&g.mac, 1, "isi-yang-sangat-rahasia");
    let blob = BlobId([0x5a; 16]);
    s.call("POST", "/v1/items", Some(&g.mac_token), &raw);
    s.oldest(&g.iphone_token).unwrap();
    s.put_list(&g.mac_token, &g.list, &g.mac);
    s.put_blob(&g.mac_token, blob, b"ciphertext-file");
    s.get(&format!("/v1/blob/{blob}"), &g.iphone_token);
    let room = "ab".repeat(16);
    s.call("PUT", &format!("/v1/pair/{room}"), Some(&g.mac_token), &[]);
    s.call("POST", &format!("/v1/pair/{room}?n=0"), None, b"pesan-pairing");
    // Yang gagal juga dicatat, dan biasanya di situlah rahasia ikut tertulis.
    s.get("/v1/list?after=0", "token-tebakan-orang");
    s.call("POST", "/v1/items", Some(&g.mac_token), b"amplop-rusak");
    s.put_acl(&g.list, &g.mac, Some("token-pemasangan-salah"));

    let log = String::from_utf8_lossy(&captured.0.lock().unwrap()).into_owned();
    assert!(
        log.contains("POST /v1/items 202") && log.contains("GET /v1/blob/{id} 200"),
        "log-nya memang terisi:\n{log}"
    );

    let mut secrets: Vec<(&str, String)> = vec![
        ("token login", g.mac_token.clone()),
        ("token login", g.iphone_token.clone()),
        ("token pemasangan", TOKEN.into()),
        ("tebakan token", "token-tebakan-orang".into()),
        ("tebakan token", "token-pemasangan-salah".into()),
        ("nama perangkat", "macbook".into()),
        ("isi teks", "isi-yang-sangat-rahasia".into()),
        ("isi blob", "ciphertext-file".into()),
        ("isi pairing", "pesan-pairing".into()),
        ("isi rusak", "amplop-rusak".into()),
        ("nomor ruang", room),
        ("nomor blob", blob.to_string()),
    ];
    // Amplop dan kunci, dalam bentuk apa pun yang mungkin dipakai pencatat.
    let keys = g.mac.keys.public().to_bytes();
    for (what, bytes) in [("amplop", &raw[46..78]), ("public key", &keys[..32])] {
        secrets.extend(
            [HEXLOWER.encode(bytes), BASE64.encode(bytes), BASE64URL_NOPAD.encode(bytes), format!("{bytes:?}")]
                .map(|s| (what, s)),
        );
    }
    for (what, secret) in secrets {
        let line = log.lines().find(|l| l.contains(&secret));
        assert!(line.is_none(), "{what} muncul di log: {}", line.unwrap_or_default());
    }
}
