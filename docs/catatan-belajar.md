# Catatan belajar

Laporan menganggap satu tahap selesai kalau capaiannya tercentang, test-nya lulus di CI, dan kamu menulis catatan pendek tentang apa yang dipelajari. Tulis dengan kata-katamu sendiri; satu paragraf cukup.

Pertanyaan di bawah hanya pancingan. Kalau bisa kamu jawab tanpa membuka kodenya, tahap itu sudah kamu kuasai.

## Tahap 1. Workspace dan codec

- Kenapa `Reader::take` tidak menyalin datanya, dan apa arti `'a` di sana?
- Kenapa `Seq` dan `ListVersion` tidak cukup menjadi `u64` biasa?

## Tahap 2. Item terenkripsi

- Kenapa tanda tangan tetap wajib padahal HPKE sudah mengenkripsi?
- Hapus isi `crates/hpke-latihan/src/lib.rs` dan tulis sendiri. Test-nya tetap menilai.

## Tahap 3. Pairing dan daftar perangkat

- Lawan mana yang ditahan rahasia QR, public key pairing, dan kode 6 digit?
- Kenapa enam karakter pertama dari hash handshake tidak bisa menggantikan kode itu?

## Tahap 4. File

- Apa yang terjadi kalau file berukuran tepat 65.536 byte tidak punya penanda chunk terakhir?

## Tahap 5. Relay dan CLI

- Kenapa nomor urut disimpan sebelum isinya dipakai, dan apa harganya?

## Tahap 6. Relay jahat

- Pilih satu pertahanan di `docs/pertahanan.md`. Jelaskan serangan yang lolos kalau ia dimatikan.

## Tahap 7. PWA

- Kenapa PWA dan relay harus di dua host yang berbeda?
