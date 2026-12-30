# E2EE

Kirim teks dan file antara MacBook, iPhone, dan MatePad lewat relay yang dianggap jahat. Relay hanya mengantre ciphertext; kuncinya tidak pernah keluar dari perangkat.

Rancangannya ada di [laporan](docs/laporan/laporan-rancangan.md). README ini menjelaskan cara memakainya, apa yang dijamin, dan apa yang tidak.

**Jangan pakai untuk rahasia bernilai tinggi.** `snow` dan `hpke` belum pernah diaudit formal, dan rangkaian protokol ini belum ditinjau orang lain.

## Coba di satu Mac

Butuh [Rust](https://rustup.rs). Jalankan semua perintah di bawah dari folder proyek ini. Kalau `cargo` atau `clip` belum dikenali, jalankan ini dulu. Tiap tab terminal baru membutuhkannya lagi:

```bash
. "$HOME/.cargo/env"
```

Atau simpan sekali di profil shell, dan semua tab berikutnya langsung mengenalnya:

```bash
echo '. "$HOME/.cargo/env"' >> ~/.zshenv
```

Pasang perintah `clip`:

```bash
cargo install --locked --path crates/clip-cli
```

Jalankan relay di terminal pertama:

```bash
CLIP_INSTALL_TOKEN=token-lokal-untuk-coba cargo run --release -p clip-relay
```

Di terminal kedua, jadikan Mac ini perangkat induk, lalu tampilkan QR. Profil `coba` memisahkan percobaan ini dari grup sungguhanmu nanti.

```bash
clip --profile coba init --relay http://127.0.0.1:8787 --token token-lokal-untuk-coba
```

```bash
clip --profile coba pair
```

Salin teks panjang di bawah QR. Dalam dua menit, bergabunglah sebagai "perangkat" lain dari terminal ketiga:

```bash
pbpaste | clip --profile tablet join
```

Kode 6 digit tampil di terminal ketiga; ketik di terminal kedua. Setelah itu, nyalakan penerima di terminal kedua:

```bash
clip --profile coba watch
```

Kirim dari terminal ketiga, dan teksnya masuk ke clipboard:

```bash
clip --profile tablet send "halo"
```

| Perintah | Fungsi |
| --- | --- |
| `clip init` | Buat grup baru dengan Mac ini sebagai induknya |
| `clip pair` | Tampilkan QR dan tambahkan satu perangkat |
| `clip join` | Gabung dari terminal, untuk mencoba tanpa ponsel |
| `clip send "teks"` | Kirim teks; tanpa teks, isinya dari clipboard; `-` dari masukan standar |
| `clip file laporan.pdf` | Kirim file, paling besar 100 MB |
| `clip watch` | Terima: teks ke clipboard, file ke `~/Downloads` |
| `clip autostart on` | Terima otomatis tanpa terminal, juga setelah Mac dinyalakan ulang |
| `clip devices` | Tampilkan daftar perangkat |
| `clip revoke iphone` | Cabut satu perangkat |

Pilihan `--profile nama` membuat satu Mac bisa berperan sebagai beberapa perangkat. Satu profil terikat ke satu relay. Data tiap profil ada di `~/Library/Application Support/clip/`.

Untuk iPhone dan MatePad, ikuti [Tahap 0](#tahap-0-uji-browser) dulu, lalu [docs/pemasangan.md](docs/pemasangan.md).

## Berjalan sendiri di Mac

Supaya `clip watch` tidak perlu dinyalakan di terminal:

```bash
clip autostart on
```

Sejak itu, ketukan di iPhone atau MatePad langsung masuk ke clipboard Mac, juga setelah Mac dinyalakan ulang. Pesannya muncul sebagai notifikasi, tanpa isi teks atau nama file. Saat file pertama datang, macOS bertanya apakah `clip` boleh membuka folder Downloads. Teks tetap jalan, apa pun jawabanmu.

Dengan `--kirim`, setiap teks yang kamu salin di Mac juga terkirim ke semua perangkat di grup:

```bash
clip autostart on --kirim
```

**Pertimbangkan ini sebelum memakai `--kirim`.** Salinan rahasia hanya dilewati kalau aplikasinya memberi [tanda yang disepakati](https://nspasteboard.org/), seperti password manager yang mengikutinya. Password yang kamu salin dari catatan atau halaman web tidak bertanda, jadi ikut terkirim. File di Finder, salinan dari iPhone lewat Universal Clipboard, dan teks di atas 64 KiB juga dilewati.

`clip autostart` menampilkan keadaannya, dan `clip autostart off` mematikannya. Setelah memperbarui `clip`, jalankan lagi perintah `on` yang kamu pakai, supaya versi barunya yang berjalan.

## Threat model

Lawan utamanya relay: ia boleh membaca, menyimpan, mengulang, menukar, dan membuang semua yang lewat. Isi tetap rahasia dan perubahan selalu ketahuan. Sampainya item **tidak** dijamin, karena relay selalu bisa membuangnya.

| Lawan | Yang dijamin | Yang tetap lolos |
| --- | --- | --- |
| Relay jahat atau diretas | Isi dan nama file rahasia. Item palsu, lama, atau diubah ditolak. | Siapa mengirim ke siapa, kapan, alamat IP, ukuran teks per kelipatan 256 byte, dan ukuran file yang persis. Relay juga bisa membuang item. |
| Penyadap jaringan | Sama seperti relay, ditambah lapisan TLS. | Fakta bahwa kamu memakai relay itu. |
| Pencuri perangkat | Item baru tidak bisa dibaca, begitu pengirimnya tahu perangkat itu dicabut. | Item lama yang masih tersimpan di perangkat itu, atau yang ciphertext-nya disimpan relay. |
| Malware di satu perangkat | Tidak bisa menyamar sebagai perangkat lain, selama yang terinfeksi bukan Mac. | Semua item yang dikirim ke perangkat itu. Dengan `clip autostart on --kirim`, itu berarti semua teks yang kamu salin di Mac. Perangkat itu juga bisa menghentikan kiriman dari ponsel lain sampai kamu mencabutnya. Malware di Mac bahkan bisa menambah perangkatnya sendiri. |
| Host PWA yang diretas | Tidak ada jaminan untuk iPhone dan MatePad. | Semua isi di kedua perangkat itu, karena kodenya bisa diganti. |
| Orang yang memotret QR | Ia tidak bisa menyamar sebagai Mac. Masuk sebagai perangkat baru berarti menebak kode 6 digit, dengan peluang satu per sejuta untuk tiap QR. | Ia bisa menggagalkan pairing, jadi kamu harus membuat QR baru. |

### Empat batas yang harus kamu tahu

1. **Tidak ada forward secrecy.** Private key yang bocor membuka item lama untuk perangkat itu, kalau relay sempat menyimpannya. TTL 24 jam tidak menolong, karena yang menjanjikannya adalah relay.
2. **Relay bisa menunda kabar pencabutan.** iPhone yang belum tahu ada daftar baru masih membungkus kunci untuk perangkat yang hilang, dan masih menerima kiriman darinya. Satu item sah dengan versi daftar lebih baru sudah cukup untuk menghentikannya mengirim.
3. **Mac adalah titik tunggal.** Kalau Mac hilang, grup lama harus ditinggalkan dan semua perangkat dipasangkan ulang.
4. **Penyimpanan PWA bergantung pada enkripsi disk ponsel.** Kunci AES-GCM non-extractable tidak menahan XSS atau host PWA yang diretas. Standar WebCrypto juga [mengizinkan browser menyimpannya tanpa enkripsi](https://lists.w3.org/Archives/Public/public-webcrypto-comments/2015Feb/0037.html).

Satu kebiasaan yang ikut menjaganya: kalau private key atau nomor urut hilang, **atau dipulihkan dari backup lama**, pasangkan ulang perangkat itu dari awal. Nomor urut yang mundur membuat item baru ditolak sebagai kiriman ulang.

### Temuan selama Tahap 6

Enam hal ini tidak tertulis di laporan dan baru terlihat saat relay jahatnya dibuat. Lima yang pertama sudah ditangani dan punya test; yang terakhir adalah batas bawaan.

- **Amplop yang menunggu di kotak keluar sudah terbungkus untuk daftar lama.** Kalau perangkat dicabut selagi amplop itu menunggu, mengirimnya memberi perangkat itu item baru, dan invarian 4 dilanggar. Amplop seperti itu sekarang dibatalkan dan pengguna diberi tahu.
- **Satu amplop yang tertahan bisa digandakan relay** sampai kotak tunggu penuh. Amplop yang sedang ditahan sekarang dihitung sudah pernah datang.
- **Public key X25519 berorde kecil** membuat HPKE gagal untuk semua pengirim, jadi satu perangkat nakal bisa membungkam seluruh grup. Mac menolaknya saat pairing.
- **Relay yang mengirim sampah terus-menerus** bisa membuat disk klien menulis tanpa henti. State yang tidak berubah sekarang tidak ditulis ulang.
- **Orang asing yang meminta tantangan login berulang-ulang** bisa menghalangi perangkat sah untuk login. Tantangan tertua sekarang mengalah.
- **Relay bisa menjawab 401 kapan saja**, sehingga perangkat mengira dirinya dicabut. Ini tetap mungkin, tetapi tidak lebih dari memutus sambungan. Pencabutan yang sungguhan dibuktikan tanda tangan Mac.

## Memeriksa sendiri

Semua test, termasuk satu test untuk tiap baris [tabel serangan](docs/serangan.md):

```bash
cargo test --workspace
```

Matikan 58 pertahanan satu per satu di salinan kode, dan pastikan selalu ada test yang gagal (sekitar 10 menit; [hasil terakhir](docs/pertahanan.md)):

```bash
python3 alat/matikan-pertahanan.py
```

Fuzzing semalaman, yang diminta laporan sebagai syarat Tahap 6:

```bash
sh alat/fuzz.sh 28800
```

Aturan antarcrate dan celah yang sudah dikenal di dependensi:

```bash
sh alat/periksa-aturan.sh && cargo audit
```

## Tahap 0: uji browser

Halaman [tahap0/](tahap0/) memeriksa apakah iPhone dan MatePad sanggup menjalankan PWA ini. Kerjakan ini sebelum memasang yang lain, karena hasilnya menentukan bentuk aplikasi di MatePad.

1. Halamannya terpasang di <https://zuyan012.github.io/E2EE/tahap0/>.
2. Buka alamat itu di Safari iPhone dan di browser MatePad. Tekan keenam tombol, lalu "Salin hasil".
3. Pasang halaman itu ke Home Screen, dan ulangi dari ikonnya.
4. Kunci layar lima menit, buka lagi, lalu tekan tombol 6 dan 4. Nyalakan ulang perangkatnya, lalu tekan tombol 4 sekali lagi.
5. Tempel hasilnya ke [tahap0/hasil.md](tahap0/hasil.md), dan tulis keputusannya di sana.

## Peta kode

| Folder | Isi |
| --- | --- |
| `crates/clip-core` | Semua aturan protokol, tanpa jaringan, disk, atau jam. Mulai membaca dari `src/lib.rs`, yang memuat urutan bacanya. |
| `crates/clip-relay` | Server dan antrean |
| `crates/clip-cli` | Perintah `clip`, satu-satunya tempat `arboard` |
| `crates/clip-web` | Jembatan WASM dan halaman PWA |
| `crates/clip-evil` | Relay jahat untuk pengujian. Jangan pernah dipasang di internet. |
| `crates/hpke-latihan` | HPKE tulisan tangan untuk belajar, tidak dipakai crate lain |
| `fuzz`, `alat` | Target fuzz dan skrip |

## Yang tersisa untukmu

Kode ini ditulis Claude, bukan kamu, padahal laporan menghitung proyek ini gagal kalau ada kode kripto yang tidak bisa kamu jelaskan. Jadi pekerjaan utamanya sekarang membaca dan menjelaskan:

- [docs/capaian.md](docs/capaian.md): semua capaian di laporan, mana yang sudah terbukti dan mana yang belum
- [docs/bukti.md](docs/bukti.md): enam invarian yang buktinya harus kamu tulis
- [docs/catatan-belajar.md](docs/catatan-belajar.md): catatan pendek untuk tiap tahap
- [docs/keputusan.md](docs/keputusan.md): keputusan yang saya ambil saat laporan tidak menyebutkannya
