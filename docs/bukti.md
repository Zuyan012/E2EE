# Bukti invarian

Laporan meminta kamu menulis bukti satu paragraf untuk tiap invarian. Bagian buktinya sengaja kosong. Kalau buktinya macet, biasanya kodenya juga salah, jadi laporkan sebagai bug.

Kolom "Bagian kode" menunjukkan baris yang harus kamu pakai di argumennya. Test hanya memberi contoh; bukti harus berlaku untuk semua masukan.

## 1. Kesegaran

> Pasangan pengirim dan nomor urut yang sama tidak pernah diterima dua kali.

- Petunjuk laporan: nomor terakhir hanya naik, dan disimpan sebelum isi dipakai.
- Bagian kode: `open` di `item.rs` (langkah 5), `accept` dan `Change::commit` di `state.rs`, `Profile::update` di `clip-cli`.
- Yang mudah terlewat: isi kotak tunggu yang diproses ulang, dan dua proses yang membaca state bersamaan.

Bukti:

## 2. Keaslian

> Setiap item yang diterima ditandatangani oleh perangkat yang saat itu ada di daftarmu.

- Bagian kode: `open` di `item.rs` (langkah 3 dan 4), `verify` di `keys.rs`, `checked` di `list.rs`.
- Yang mudah terlewat: kenapa domain dibutuhkan, dan kenapa kunci di daftar harus unik.

Bukti:

## 3. Nonce unik

> Tidak ada dua pesan yang dienkripsi dengan kunci dan nonce yang sama.

- Petunjuk laporan: birthday bound untuk kunci acak 256 bit, lalu penghitung chunk di dalam satu file.
- Bagian kode: `seal` di `envelope.rs`, `wrap` di `wrap.rs`, `Encryptor` di `file.rs`.
- Yang mudah terlewat: unggahan yang diulang, dan chunk terakhir dibandingkan chunk biasa dengan nomor yang sama.

Bukti:

## 4. Pencabutan

> Setelah pengirim menerima daftar tanpa perangkat X, tidak ada item baru darinya yang bisa dibuka X.

- Bagian kode: `recipients` di `list.rs`, `replace_list` dan `send` di `state.rs`.
- Yang mudah terlewat: amplop di kotak keluar yang dibuat **sebelum** daftar itu datang.

Bukti:

## 5. Keutuhan file

> Kalau file muncul dengan nama aslinya, isinya sama persis dengan yang dikirim.

- Bagian kode: `Decryptor::last` di `file.rs`, `download` dan `reveal` di `clip-cli/src/client.rs`.
- Yang mudah terlewat: siapa saja yang tahu kunci file, dan apa yang terjadi kalau program mati sebelum nama diganti.

Bukti:

## 6. Pairing

> Orang yang hanya punya foto QR masuk ke grup dengan peluang paling besar satu per sejuta untuk tiap QR, dan tidak bisa menyamar sebagai Mac.

- Petunjuk laporan: kodenya acak, dan hanya dikirim lewat kanal yang ujungnya memegang private key pairing.
- Bagian kode: `pairing.rs`, terutama `on_proof`, `Code::random`, dan `check_code`.
- Yang mudah terlewat: kenapa satu percobaan per QR itu penting untuk peluangnya, dan kenapa `Code::random` membuang sebagian angka.

Bukti:
