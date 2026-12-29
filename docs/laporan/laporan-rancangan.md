# Laporan rancangan clipboard dan file sync E2EE

Dec 29, 2026 · @ZetaNode

## Ringkasan

Versi pertama mengirim teks dan file terenkripsi antara MacBook, iPhone, dan MatePad lewat relay yang dianggap jahat. Pengerjaannya dibagi delapan tahap, dan tiap tahap punya capaian yang bisa kamu centang.

Tujuh keputusan membentuk rancangan ini:

| Keputusan | Alasan |
| --- | --- |
| Tidak ada kunci bersama. Tiap item punya kunci acak yang dibungkus untuk tiap perangkat penerima. | Perangkat yang hilang cukup dicoret dari daftar penerima. |
| Mac menjadi perangkat induk: hanya Mac yang boleh menambah atau mencabut perangkat. | Satu pengubah daftar berarti tidak ada konflik versi. |
| Pairing lewat QR berisi rahasia sekali pakai, lalu kode 6 digit yang kamu ketik di Mac. | Rahasia QR menahan relay, dan kodenya menahan orang yang memotret QR. |
| Kirim manual: perintah di Mac, satu ketukan di iPhone dan MatePad. | Browser di ponsel tidak boleh membaca clipboard di latar belakang. Infinite loop dan password yang ikut terkirim juga hilang. |
| Semua item lewat antrean relay, termasuk saat kedua perangkat sedang online. | Hanya ada satu jalur kode yang harus benar. |
| File dikirim sebagai blob terenkripsi ditambah satu item kecil (manifest). | File memakai ulang tanda tangan dan nomor urut milik item biasa. |
| PWA disajikan dari host yang berbeda dengan relay. | Relay yang diretas tidak bisa mengganti kode kripto di browser. |

Versi pertama selesai kalau empat hal ini benar:

- teks dari MatePad masuk ke clipboard Mac setelah satu ketukan;
- file 100 MB sampai dengan isi yang identik;
- semua ulah relay di bagian Uji serangan ditolak atau terdeteksi;
- kamu bisa menjelaskan setiap baris crate kripto tanpa bantuan.

## Tujuan dan batas

Proyek ini dibuat untuk belajar dan bersenang-senang, jadi ukuran suksesnya pemahaman dulu, baru alat yang terpakai sehari-hari.

| Dikerjakan di versi pertama | Sengaja tidak dikerjakan |
| --- | --- |
| Teks sampai 64 KiB | Pemantauan clipboard otomatis |
| File sampai 100 MB lewat CLI dan 25 MB lewat PWA | Gambar langsung dari clipboard (kirim sebagai file) |
| Tiga perangkat dengan satu pemilik | Berbagi ke orang lain |
| Pairing, pencabutan perangkat, antrean 24 jam | Koneksi langsung antarperangkat (P2P) |
| Peringatan kalau ada item yang tidak sampai | Forward secrecy |

Tiga hal membuat proyek ini gagal walaupun programnya jalan:

- primitif kripto buatan sendiri dipakai di program utama (latihan menulisnya ada di crate terpisah);
- ada kode kripto yang tidak bisa kamu jelaskan, dari mana pun asalnya;
- uji serangan ditunda sampai akhir.

Rancangan ini berdiri di atas tiga asumsi:

- satu ketukan untuk kirim dan satu ketukan untuk salin di iPhone dan MatePad sudah cukup;
- kamu yang menulis kodenya;
- browser MatePad mendukung WASM, IndexedDB, dan kamera. Ini belum terbukti dan diuji di Tahap 0.

## Threat model

Lawan utamanya adalah relay: ia boleh membaca, menyimpan, mengulang, menukar, dan membuang semua yang lewat. Rancangan ini menjamin isi tetap rahasia dan perubahan selalu ketahuan. Sampainya item tidak dijamin, karena relay selalu bisa membuangnya.

| Lawan | Yang dijamin | Yang tetap lolos |
| --- | --- | --- |
| Relay jahat atau diretas | Isi dan nama file rahasia. Item palsu, lama, atau diubah ditolak. | Siapa mengirim ke siapa, kapan, alamat IP, ukuran teks per kelipatan 256 byte, dan ukuran file yang persis. Relay juga bisa membuang item. |
| Penyadap jaringan | Sama seperti relay, ditambah lapisan TLS. | Fakta bahwa kamu memakai relay itu. |
| Pencuri perangkat | Item baru tidak bisa dibaca, begitu pengirimnya tahu perangkat itu dicabut. | Item lama yang masih tersimpan di perangkat itu, atau yang ciphertext-nya disimpan relay. |
| Malware di satu perangkat | Tidak bisa menyamar sebagai perangkat lain, selama yang terinfeksi bukan Mac. | Semua item yang dikirim ke perangkat itu, berarti hampir seluruh clipboard-mu. Perangkat itu juga bisa menghentikan kiriman dari ponsel lain sampai kamu mencabutnya. Malware di Mac bahkan bisa menambah perangkatnya sendiri. |
| Host PWA yang diretas | Tidak ada jaminan untuk iPhone dan MatePad. | Semua isi di kedua perangkat itu, karena kodenya bisa diganti. |
| Orang yang memotret QR | Ia tidak bisa menyamar sebagai Mac. Masuk sebagai perangkat baru berarti menebak kode 6 digit, dengan peluang satu per sejuta untuk tiap QR. | Ia bisa menggagalkan pairing, jadi kamu harus membuat QR baru. |

Empat batas ini wajib tertulis di README:

- **Tidak ada forward secrecy.** Private key yang bocor membuka item lama untuk perangkat itu, kalau relay sempat menyimpannya. TTL 24 jam tidak menolong, karena yang menjanjikannya adalah relay.
- **Relay bisa menunda kabar pencabutan.** iPhone yang belum tahu ada daftar baru masih membungkus kunci untuk perangkat yang hilang. Satu item sah dengan versi daftar lebih baru sudah cukup untuk menghentikannya mengirim.
- **Mac adalah titik tunggal.** Kalau Mac hilang, grup lama harus ditinggalkan dan semua perangkat dipasangkan ulang.
- **Penyimpanan PWA bergantung pada enkripsi disk ponsel.** Kunci AES-GCM non-extractable tidak menahan XSS atau host PWA yang diretas. Standar WebCrypto juga [mengizinkan browser menyimpannya tanpa enkripsi](https://lists.w3.org/Archives/Public/public-webcrypto-comments/2015Feb/0037.html).

## Arsitektur

Tiga perangkat memegang kuncinya masing-masing, dan relay hanya menyimpan ciphertext sampai diambil.

![Diagram: Relay hanya mengantre ciphertext; kunci tidak keluar dari perangkat (arsitektur · tiga perangkat, satu relay, satu host statis)](images/chart-65686b2d25455333.png)

+ MacBook · CLI, perangkat induk kunci privat sendiri atur daftar perangkat
+ Relay · dianggap jahat · antrean per perangkat · item 24 jam, blob 25 jam · tidak punya kunci 🟡
+ Browser (PWA)
  + iPhone · kripto Rust via WASM · kunci privat sendiri
  + MatePad · kripto Rust via WASM · kunci privat sendiri
+ Host statis PWA · terpisah dari relay
+ MacBook ⇢ Browser (PWA): QR saat pairing: rahasia sekali pakai, tidak lewat relay (highlighted)
+ MacBook ↔ Relay: HTTPS
+ Relay ↔ Browser (PWA): HTTPS
+ Host statis PWA → Browser (PWA): kode aplikasi

Host PWA harus dipercaya, karena ia mengirim kode kripto ke iPhone dan MatePad. Itu sebabnya host ini dipisah dari relay.

### Pembagian crate

| Crate | Isi | Aturan |
| --- | --- | --- |
| `clip-core` | Codec, item, daftar perangkat, pairing, file | Tanpa I/O: jam dan penyimpanan masuk sebagai argumen. Tidak boleh memakai `axum`, `arboard`, atau `tokio` berfitur penuh, karena ketiganya gagal dikompilasi ke WASM. |
| `clip-relay` | Server `axum` dan antrean | Memakai `clip-core` hanya untuk membaca header dan memeriksa login. |
| `clip-cli` | Perintah di Mac | Satu-satunya tempat `arboard`. |
| `clip-web` | Jembatan `wasm-bindgen` dan halaman PWA | JavaScript hanya menyentuh kunci saat menyimpan dan memuatnya dari IndexedDB. |
| `clip-evil` | Relay jahat untuk pengujian | Tidak pernah dipasang di internet. |
| `hpke-latihan` | HPKE tulisan tangan untuk belajar | Tidak boleh dipakai crate lain. |

### Jalur relay

Relay memakai HTTP biasa dengan long polling, bukan WebSocket. Di iOS 26, WebSocket baru bisa macet setelah PWA kembali dari latar belakang, sedangkan `fetch` tetap jalan ([laporan WebKit](https://bugs.webkit.org/show_bug.cgi?id=308073)). Satu cara juga berarti satu jalur kode untuk ketiga perangkat.

| Jalur | Fungsi | Batas |
| --- | --- | --- |
| `/v1/login` | Menukar tanda tangan atas tantangan dengan token | Token berlaku 15 menit |
| `POST /v1/items` | Menerima satu amplop dan menaruhnya di antrean tiap penerima. Untuk file, permintaan ini juga menyebut ID blob-nya. | 128 KiB per amplop, 200 amplop per antrean |
| `GET /v1/inbox` | Memberi amplop tertua, menunggu sampai 25 detik kalau kosong. Setiap jawaban menyebut versi daftar terbaru. | Hanya antrean milik peminta |
| `POST /v1/ack` | Menghapus amplop yang hasilnya sudah disimpan penerima: diterima, ditolak, atau ditahan | Hanya antrean milik peminta |
| `GET /v1/list?after=v` | Memberi daftar perangkat kalau versinya di atas `v` | Satu salinan per grup, tanpa ack dan tanpa TTL |
| `PUT /v1/list` | Mengganti daftar perangkat | Hanya Mac, dan versinya harus naik |
| `/v1/blob/{id}` | Mengunggah dan mengunduh file terenkripsi | 101 MB per file, 500 MB per grup, ID yang sudah ada tidak bisa ditimpa |
| `/v1/pair/{ruang}` | Menitipkan pesan pairing antara dua perangkat | 4 pesan, 2 menit |
| `PUT /v1/acl` | Memperbarui daftar public key yang boleh login | Hanya dengan tanda tangan Mac |

Daftar perangkat dan antrean sengaja dipisah. Daftar yang rusak tidak bisa menghalangi item, dan item tidak bisa menghalangi daftar.

Empat aturan menjaga disk relay dari file yang tidak jadi dikirim:

- **Unggahan ditulis ke file sementara** dan baru dicatat setelah utuh. Unggahan yang putus langsung dihapus.
- **Blob harus diklaim oleh satu item dalam 15 menit**, kalau tidak, dihapus. Item yang menyebut blob yang sudah tidak ada ditolak, dan pengirim mengunggah ulang.
- **Blob hidup 25 jam**, satu jam lebih lama dari itemnya. Manifest yang diambil di menit terakhir jadi masih punya file.
- **Kuota dipesan di awal unggahan** dari `Content-Length`. Kalau penuh, unggahan baru ditolak. Blob lama tidak digusur, karena mungkin masih ditunggu penerimanya.

## Protokol

Protokol ini hanya merangkai standar yang sudah ada: Noise untuk pairing, HPKE untuk membungkus kunci, XChaCha20-Poly1305 untuk isi, dan Ed25519 untuk tanda tangan.

### Kunci

| Kunci | Umur | Dipakai untuk | Disimpan di |
| --- | --- | --- | --- |
| Ed25519 | Selama perangkat terdaftar | Tanda tangan item dan login | Perangkat itu saja |
| X25519 | Selama perangkat terdaftar | Membuka kunci item lewat HPKE | Perangkat itu saja |
| Kunci item, 256 bit | Satu item | Mengenkripsi isi | Tidak disimpan |
| Kunci file, 256 bit | Satu file | Mengenkripsi chunk | Di dalam manifest |
| Rahasia QR, 256 bit | Satu percobaan pairing, paling lama 2 menit | Handshake Noise | Memori Mac dan layar QR |
| X25519 pairing | Satu percobaan pairing, paling lama 2 menit | Membuktikan ke perangkat baru bahwa lawan bicaranya Mac | Memori Mac; public key-nya di QR |

Setiap tanda tangan diawali domain sendiri yang ditutup satu byte nol: `clip/item/v1`, `clip/auth/v1`, `clip/pair/v1`, dan `clip/acl/v1`. HPKE memakai label dengan bentuk yang sama, `clip/wrap/v1`.

### Pairing

![Diagram: Relay meneruskan pairing tanpa pernah melihat rahasianya (pairing · 6 langkah)](images/chart-5b83ed498d6bcf20.png)

*The text below describes the image above and may be incomplete or inexact.*

+ MacBook
+ Relay 🟡
+ Perangkat baru
+ MacBook ⇢ Perangkat baru: 1. QR di layar: ruang, rahasia, public key · lewat kamera, bukan relay (highlighted)
+ Perangkat baru → MacBook: 2. Noise pesan pertama
+ MacBook → Perangkat baru: 3. Noise pesan kedua, bukti dari Mac
+ terenkripsi dari ujung ke ujung
  + Perangkat baru → MacBook: 4. nama, public key, kode 6 digit
  + kode tampil ⇢ kamu ketik di Mac: 5. lewat matamu, bukan relay (highlighted)
  + MacBook → Perangkat baru: 6. nomor dan daftar perangkat
  + kode tampil
  + kamu ketik di Mac

1. Mac membuat nomor ruang 16 byte, rahasia 32 byte, dan sepasang kunci X25519 khusus untuk pairing ini. Alamat relay, nomor ruang, rahasia, dan public key-nya ditampilkan sebagai QR.
2. Perangkat baru memindai QR, lalu memulai handshake `Noise_NKpsk0_25519_ChaChaPoly_SHA256`. Nomor ruang ikut masuk sebagai prologue.
3. Mac membalas dengan pesan Noise kedua. Balasan yang sah hanya bisa dibuat oleh pemegang private key di balik QR, jadi lawan bicaranya pasti Mac.
4. Perangkat baru memilih kode acak 6 digit dan menampilkannya. Kode itu dikirim bersama nama, dua public key, dan tanda tangan atas hash handshake ditambah public key X25519.
5. Kamu mengetik kode itu di Mac. Mac hanya melanjutkan kalau sama dengan kode yang ia terima.
6. Mac memberi nomor perangkat acak dan menaikkan versi daftar. Daftar baru itu diunggah ke relay lebih dulu, baru dikirim ke perangkat baru lewat kanal yang sama.

Rahasia, public key, dan kode menahan lawan yang berbeda:

- **Rahasia di QR** menahan relay, karena relay tidak pernah melihat layar Mac.
- **Public key di QR** mencegah orang lain menyamar sebagai Mac, termasuk orang yang memotret QR. Tanpa itu, perangkat barumu bisa dijebak masuk ke grup milik orang lain.
- **Kode 6 digit** mencegah pemotret QR masuk duluan sebagai perangkat barumu. Pola NK memang [tidak membuktikan siapa yang memulai](https://noiseprotocol.org/noise.html).

Enam karakter hex pertama dari hash handshake atau public key bukan pengganti yang aman untuk kode itu. Tanpa public key di QR, orang yang berdiri di tengah bisa mencari potongan yang sama. Di dua core server, potongan hash handshake ketemu dalam 9 sampai 31 detik, dan potongan public key Ed25519 dalam 1 sampai 3 detik. Kode acak tidak bisa dicari, karena tidak diturunkan dari apa pun yang ia pilih.

Mac menghapus rahasia dan private key pairing setelah satu percobaan, dan satu kode yang salah membatalkan semuanya. Kuncinya dibuat khusus supaya kunci HPKE milik Mac tidak dipakai juga di dalam Noise.

### Susunan amplop

Setiap item adalah satu amplop biner dengan lebar tetap, kecuali bagian penerima dan isi.

| Bagian | Byte | Keterangan |
| --- | --- | --- |
| Versi | 4 | `CLP1` |
| Jenis | 1 | 1 teks, 2 file, 3 daftar perangkat |
| Pengirim | 16 | Nomor perangkat |
| Nomor urut | 8 | Naik satu per item, per pengirim. Selalu 0 untuk jenis 3. |
| Versi daftar | 8 | Versi daftar yang dipakai pengirim |
| Waktu | 8 | Hanya untuk tampilan, tidak dipakai untuk keputusan |
| Jumlah penerima | 1 | n |
| Penerima | 96 × n | Nomor perangkat 16, kunci HPKE 32, kunci item terbungkus 48 |
| Nonce | 24 | Acak |
| Panjang isi | 4 | Dalam byte |
| Isi | kelipatan 256, tambah 16 | Terenkripsi, sudah diberi padding |
| Tanda tangan | 64 | Ed25519 atas domain dan semua byte sebelumnya |

Teks 6 huruf untuk dua penerima menjadi 602 byte, sama persis dengan teks 200 huruf. Relay jadi tidak bisa membedakan kode OTP dari kalimat pendek.

### Mengirim teks

1. Pastikan daftarmu terbaru. Selama ada item sah yang menyebut versi lebih baru, jangan mengirim; aturannya ada di bagian Menerima teks.
2. Ambil nomor urut berikutnya dan buat kunci item acak.
3. Bungkus kunci itu dengan HPKE untuk tiap perangkat di daftar, kecuali diri sendiri. AAD-nya 46 byte pertama amplop ditambah nomor penerima.
4. Beri padding ke kelipatan 256 byte, lalu enkripsi. AAD-nya semua byte sebelum nonce.
5. Tanda tangani domain `clip/item/v1` ditambah seluruh amplop.
6. Simpan nomor urut dan amplop jadi ke kotak keluar di disk, dalam satu tulisan.
7. Kirim ke relay, lalu hapus dari kotak keluar setelah relay menjawab sukses. Kalau gagal, kirim ulang amplop yang sama persis.

Tanda tangan di langkah 5 wajib, karena HPKE mode Base tidak membuktikan siapa pengirimnya ([RFC 9180 bagian 9.8](https://www.rfc-editor.org/rfc/rfc9180.html)).

### Menerima teks

Urutan ini tidak boleh ditukar:

1. Kalau relay menyebut versi daftar yang lebih baru dari milikmu, ambil `/v1/list` dulu. Tanpa itu, item dari perangkat yang baru ditambahkan akan ditolak.
2. Tolak amplop di atas 128 KiB, versi yang tidak dikenal, dan byte sisa.
3. Cari pengirim di daftar milikmu sendiri. Tidak ada berarti tolak.
4. Periksa tanda tangan dengan `verify_strict`.
5. Tolak kalau nomor urutnya tidak lebih besar dari yang terakhir diterima.
6. Bandingkan versi daftar. Lebih baru dari milikmu: pindahkan amplop ke kotak tunggu. Lebih lama: terima dengan peringatan.
7. Buka kunci item, lalu isi, lalu periksa padding.
8. Simpan nomor urut ke disk, kirim ack, baru pakai isinya.

Tujuh aturan tambahan mencegah antrean macet dan peringatan palsu:

- **Setiap amplop di-ack setelah hasilnya tersimpan di disk**, entah diterima, ditolak, atau ditahan. Dengan begitu tidak ada amplop yang bisa menyumbat amplop di belakangnya.
- **Kotak tunggu ada di perangkatmu dan berisi paling banyak 10 amplop.** Selebihnya ditolak. Begitu daftar baru masuk, proses ulang isinya dari langkah 3, karena pengirimnya mungkin sudah dicabut.
- **Satu amplop tertahan sudah cukup untuk berhenti mengirim**, karena daftar yang belum kamu punya mungkin berisi pencabutan. Versi yang disebut relay sendiri tidak dihitung, karena tidak ditandatangani.
- **Klaim versi dicatat per pengirim.** Kalau satu menit kemudian daftarnya belum datang, tampilkan nama pengirim dan versi yang ia sebut: relay menahan daftar itu, atau pengirimnya berbohong. Klaim perangkat yang dicabut ikut gugur. Mac langsung menolak versi di atas miliknya, karena hanya Mac yang membuat daftar.
- **Daftar perangkat (jenis 3) tidak lewat antrean ini.** Nomor urutnya 0, dan kesegarannya datang dari versi daftar yang harus naik. Kalau daftarnya ditolak, tunggu 60 detik sebelum mengambilnya lagi.
- **Lompatan nomor urut berarti ada item yang dibuang relay atau kedaluwarsa.** Tampilkan “n item tidak sampai”. Relay yang membuang semuanya baru ketahuan saat ada item berikutnya yang lolos.
- **Item pertama dari pengirim yang baru dikenal adalah titik awal.** Jangan dihitung sebagai lompatan.

### Mengirim file

1. Enkripsi file per 64 KiB dengan kunci file acak, sambil menghitung SHA-256 dari ciphertext-nya.
2. Unggah ciphertext itu ke relay dengan ID acak yang baru.
3. Kirim manifest sebagai item jenis 2: ID blob, kunci file, nonce, ukuran, hash, dan nama. Permintaannya juga menyebut ID blob kepada relay. Kalau relay menjawab bahwa blob itu sudah tidak ada, ulangi dari langkah 1.
4. Penerima menyimpan amplop manifest yang masih terenkripsi bersama nomor urut. Unduhan yang putus jadi bisa diulang tanpa menaruh kunci file di disk. Amplop manifest yang diambil dari disk dibuka tanpa cek nomor urut, karena nomornya sudah tercatat.
5. Penerima memeriksa tiap chunk, ukuran akhir, dan hash. Baru setelah itu file mendapat nama aslinya.

Hash di manifest punya tugas sendiri: perangkat lain yang tahu kunci file tidak bisa menukar isinya.

### Mencabut perangkat

1. `clip revoke <nama>` membuat daftar baru tanpa perangkat itu, dengan versi naik satu.
2. Mac membungkus daftar itu dalam satu amplop jenis 3 untuk semua perangkat yang tersisa, lalu mengunggahnya ke `/v1/list`.
3. Relay menyimpan satu salinan untuk seluruh grup, dan tiap perangkat mengunduhnya hanya kalau versinya di atas miliknya. Kalau salinan itu hilang, Mac mengunggahnya lagi begitu relay menyebut versi yang lebih rendah.
4. Mac memperbarui daftar login di relay.
5. Baru setelah itu Mac boleh mengirim item dengan versi daftar yang baru.

Jaminannya datang dari daftar baru itu: setiap pengirim yang memilikinya berhenti membungkus kunci untuk perangkat yang dicabut. Blokir login di langkah 4 hanya mengurangi spam, karena relay boleh berbohong.

## Peta tahap

Tahap 1 sampai 6 berjalan di satu Mac tanpa hosting apa pun. Browser baru disentuh setelah semua serangan di Tahap 6 ditolak.

![Diagram: Kripto selesai diuji di satu Mac sebelum menyentuh browser (peta tahap · 8 tahap, 1 gerbang utama)](images/chart-9bb461630aeb09cd.png)

+ 1\. Workspace dan codec · data acak tidak pernah membuat program panic
+ 2\. Item terenkripsi · satu bit berubah, item ditolak
+ 3\. Pairing dan daftar perangkat · relay tidak bisa menyelipkan perangkat
+ 4\. File · file terpotong tidak pernah muncul
+ 5\. Relay dan CLI di satu Mac · dua profil saling kirim teks dan file
+ 6\. Relay jahat (highlighted) · gerbang utama: semua serangan ditolak atau ketahuan
+ 7\. PWA dan pemasangan di internet · satu ketukan dari MatePad sampai ke Mac
+ 0\. Uji browser · menentukan bentuk Tahap 7
+ 1\. Workspace dan codec → 2. Item terenkripsi
+ 2\. Item terenkripsi → 3. Pairing dan daftar perangkat
+ 3\. Pairing dan daftar perangkat → 5. Relay dan CLI di satu Mac
+ 5\. Relay dan CLI di satu Mac → 6. Relay jahat
+ 6\. Relay jahat → 7. PWA dan pemasangan di internet
+ 2\. Item terenkripsi → 4. File
+ 4\. File → 5. Relay dan CLI di satu Mac
+ 0\. Uji browser → 7. PWA dan pemasangan di internet: lolos

Tahap 0 berdiri sendiri dan sebaiknya dikerjakan paling awal, karena hasilnya bisa mengubah Tahap 7. Tahap 3 dan 4 boleh ditukar, sebab keduanya hanya bergantung pada Tahap 2.

Satu tahap dianggap selesai kalau tiga hal ini terpenuhi: semua capaian tercentang, test-nya lulus otomatis di CI, dan kamu menulis catatan pendek tentang apa yang dipelajari.

## Tahap 0 sampai 3: fondasi dan kripto

Empat tahap ini menghasilkan `clip-core` yang bisa mengunci, membuka, dan memasangkan perangkat, semuanya tanpa jaringan.

### Tahap 0. Uji browser

Tujuannya memastikan iPhone dan MatePad sanggup menjalankan PWA ini, sebelum ada kode Rust yang ditulis untuk browser.

**Langkah**

1. Buat satu halaman HTML statis tanpa framework, lalu pasang di GitHub Pages supaya mendapat HTTPS.
2. Beri enam tombol: baca clipboard, tulis clipboard, jalankan WASM kecil, simpan dan baca kunci AES-GCM di IndexedDB, buka kamera, dan panggil `fetch`.
3. Jalankan semua tombol di Safari iPhone dan di browser MatePad, lalu catat hasilnya.
4. Pasang halaman itu ke Home Screen dan ulangi dari ikonnya.
5. Kunci layar selama lima menit, buka lagi, lalu tekan tombol `fetch` dan baca IndexedDB sekali lagi.

**Capaian**

- [ ] Tabel hasil: enam tombol, dua perangkat, dua mode (tab biasa dan Home Screen)
- [ ] Data IndexedDB masih ada setelah perangkat dinyalakan ulang
- [ ] Keputusan tertulis: MatePad memakai PWA, atau diganti aplikasi Android

**Perhatikan di kode**

- Panggil `readText()` dan `writeText()` langsung di dalam handler ketukan. Di luar ketukan, [Safari menolaknya](https://webkit.org/?p=10855).
- Penyimpanan ikon Home Screen [terpisah dari Safari](https://bugs.webkit.org/show_bug.cgi?id=181849). Pairing harus dilakukan dari dalam aplikasi yang sudah dipasang.
- Jangan menyimpan CryptoKey X25519 non-extractable di IndexedDB. Di Safari 26 kunci itu [terbaca `null`](https://bugs.webkit.org/show_bug.cgi?id=312279); kunci AES-GCM tidak terkena.

### Tahap 1. Workspace dan codec

Tujuannya fondasi Rust yang diuji di Mac dan sekaligus bisa dikompilasi ke WASM.

**Langkah**

1. Buat Cargo workspace dengan enam crate dari bagian Arsitektur.
2. Pasang target WASM dengan `rustup target add wasm32-unknown-unknown`.
3. Pasang CI: `cargo fmt --check`, `cargo clippy`, `cargo test`, `cargo audit`, dan `cargo check -p clip-web --target wasm32-unknown-unknown`.
4. Buat tipe terpisah untuk `DeviceId`, `Seq`, dan `ListVersion`, supaya compiler menolak kalau tertukar.
5. Tulis `Reader` yang mengambil byte dengan pemeriksaan panjang, dan `Writer` pasangannya.
6. Tulis property test dengan `proptest` untuk setiap tipe yang bisa di-encode.

**Capaian**

- [ ] CI hijau untuk Mac dan untuk target WASM
- [ ] `decode(encode(x))` mengembalikan `x` untuk semua tipe
- [ ] Satu juta input acak tidak pernah menyebabkan panic
- [ ] Byte sisa di akhir pesan selalu ditolak
- [ ] Kamu bisa menjelaskan ownership, borrowing, `Result`, dan trait dari kodemu sendiri

**Perhatikan di kode**

- Jangan mengindeks slice data jaringan, misalnya `buf[4..20]`. Data yang terlalu pendek langsung membuat panic.
- Jangan memakai angka panjang dari jaringan untuk memesan memori sebelum angka itu dibatasi.
- Nyalakan fitur `wasm_js` milik `getrandom` hanya di `clip-web`. Tanpa fitur itu, build WASM gagal.

### Tahap 2. Item terenkripsi

Tujuannya dua fungsi, `seal` dan `open`, yang mengikuti bagian Protokol persis urutannya.

**Langkah**

1. Latihan dulu: tulis HPKE mode Base sendiri di `hpke-latihan`, lalu cocokkan dengan test vector [RFC 9180 Lampiran A.2.1](https://www.rfc-editor.org/rfc/rfc9180.html).
2. Buat `Identity` yang berisi pasangan kunci Ed25519 dan X25519.
3. Tulis `pad` dan `unpad` ke kelipatan 256 byte.
4. Tulis `seal` sesuai tabel Susunan amplop, memakai crate `hpke`, bukan hasil latihan.
5. Tulis `open` dengan urutan pemeriksaan di bagian Menerima teks.

**Capaian**

- [ ] Latihan HPKE cocok dengan semua nilai di A.2.1
- [ ] Satu bit diubah di posisi mana pun: amplop ditolak
- [ ] Amplop yang sama dibuka dua kali: yang kedua ditolak
- [ ] Amplop palsu dengan nomor urut raksasa tidak memblokir pengirim asli
- [ ] Teks 6 huruf dan 200 huruf menghasilkan amplop berukuran sama
- [ ] Kamu menulis bukti pendek untuk invarian 1 sampai 3 di bagian kode

**Perhatikan di kode**

- Tanda tangani byte yang benar-benar dikirim, dan verifikasi byte yang benar-benar diterima. Jangan parse lalu encode ulang sebelum verifikasi.
- `open` tidak boleh mengubah state apa pun sebelum semua pemeriksaan lolos.
- Kunci item dibungkus `Zeroizing`. Ini usaha terbaik saja, karena salinan di stack bisa tertinggal.

### Tahap 3. Pairing dan daftar perangkat

Tujuannya dua objek di memori bisa berpasangan tanpa jaringan, dan hanya Mac yang bisa mengubah daftar.

**Langkah**

1. Tentukan isi QR: alamat relay, ruang 16 byte, rahasia 32 byte, dan public key pairing 32 byte, dalam base64url.
2. Jalankan handshake Noise `NKpsk0` antara dua objek di memori memakai `snow`.
3. Buat tiap langkah pairing sebagai tipe sendiri yang menghabiskan `self`. Dengan begitu satu QR hanya bisa dicoba sekali, dan compiler yang menjaganya.
4. Kirim perkenalan perangkat baru beserta kode acaknya, lalu verifikasi tanda tangannya di sisi Mac.
5. Minta kode itu diketik di Mac, dan batalkan pairing kalau salah.
6. Tulis `DeviceList` dan aturan terimanya: harus dari Mac, dan versinya harus naik. Identitas Mac disematkan saat pairing, dan daftar baru tidak bisa menggantinya.
7. Tulis pencabutan sebagai daftar baru tanpa perangkat itu.

**Capaian**

- [ ] Rahasia yang benar menghasilkan hash handshake yang sama di kedua sisi
- [ ] Rahasia salah, ruang berbeda, atau public key lain: handshake gagal
- [ ] Mac palsu yang hanya punya foto QR ditolak, dan perangkat baru tidak pernah menampilkan kode untuknya
- [ ] Penyusup yang masuk duluan memakai foto QR ditolak, karena kodenya tidak sama dengan yang kamu ketik
- [ ] QR yang sudah dicoba sekali, lewat 2 menit, atau diikuti kode yang salah tidak bisa dipakai lagi
- [ ] Daftar versi lama dan daftar dari selain Mac ditolak
- [ ] Perangkat yang dicabut tidak bisa membuka item baru, dan kirimannya ditolak
- [ ] Kamu menulis bukti pendek untuk invarian 4 dan 6 di bagian kode

**Perhatikan di kode**

- Ambil hash handshake sebelum memanggil `into_transport_mode()`, karena setelah itu objek handshake habis dipakai.
- Tampilkan kode di perangkat baru hanya setelah pesan Noise kedua lolos. Sebelum itu, lawan bicaranya belum terbukti Mac.
- Mac meminta kodenya dan tidak pernah menampilkannya. Kalau kode tampil di kedua layar, orang mudah menekan setuju tanpa membandingkan.
- Nama perangkat adalah input musuh. Buang karakter kontrol sebelum mencetaknya, kalau tidak, kode escape bisa memalsukan tampilan terminal.
- Simpan daftar perangkat, nomor urut, dan kotak tunggu dalam satu tulisan, supaya tidak ada yang tertinggal. Kalau private key atau nomor urut hilang, atau dipulihkan dari backup lama, pasangkan ulang dari awal.

## Tahap 4 sampai 7: file, jaringan, dan browser

Empat tahap ini mengubah `clip-core` menjadi alat yang terpakai, dengan relay jahat sebagai penguji sebelum apa pun dipasang di internet.

### Tahap 4. File

Tujuannya mengenkripsi file sebesar apa pun dengan memori tetap, dan tidak pernah meninggalkan file setengah jadi.

**Langkah**

1. Tulis `encrypt_file` dan `decrypt_file` di atas `Read` dan `Write`, per 64 KiB, memakai `aead-stream`.
2. Selalu baca satu chunk lebih dulu, supaya kode tahu chunk mana yang terakhir.
3. Hitung SHA-256 dari ciphertext sambil jalan, lalu isi manifest.
4. Saat menerima, tulis ke file sementara di folder tujuan. Ganti namanya hanya setelah semua pemeriksaan lolos.
5. Tulis `safe_name` untuk membersihkan nama file dari jaringan.

**Capaian**

- [ ] Ukuran 0, 1, 65.535, 65.536, 65.537, dan 131.072 byte kembali identik, begitu juga 100 MB
- [ ] Chunk dipotong, ditukar, dihilangkan, atau ditambah: ditolak, dan folder tujuan tetap kosong
- [ ] Perangkat lain yang tahu kunci file tetap tidak bisa menukar isinya
- [ ] Nama `../../.zshrc` menjadi `zshrc` di dalam folder unduhan
- [ ] Pemakaian memori tidak naik seiring ukuran file
- [ ] Kamu menulis bukti pendek untuk invarian 5 di bagian kode

**Perhatikan di kode**

- File berukuran tepat kelipatan 64 KiB adalah bug klasik. Chunk terakhirnya penuh, sehingga mudah lupa ditandai sebagai yang terakhir.
- Unggahan yang gagal diulang dari awal dengan kunci baru. Melanjutkan dengan kunci lama berbahaya kalau filenya sempat berubah.
- Pakai `persist_noclobber` dari crate `tempfile`, supaya file lama tidak tertimpa.

### Tahap 5. Relay dan CLI di satu Mac

Tujuannya dua profil di satu Mac saling mengirim teks dan file lewat relay lokal.

**Langkah**

1. Tulis relay `axum` dengan antrean di memori, di belakang trait `Store` supaya nanti bisa diganti SQLite.
2. Tulis login: tantangan 32 byte sekali pakai, tanda tangan perangkat, lalu token 15 menit.
3. Daftarkan Mac pertama dengan token pemasangan dari variabel lingkungan relay, supaya orang asing tidak bisa menumpang.
4. Tulis antrean dengan urutan simpan, serahkan, tunggu ack, baru hapus.
5. Tulis slot daftar perangkat di luar antrean: satu salinan per grup, dan hanya menerima versi yang naik.
6. Tulis jalur blob: pesan kuota, alirkan ke file sementara, catat setelah utuh, dan tolak ID yang sudah ada.
7. Tulis kotak tunggu di sisi klien sesuai bagian Menerima teks.
8. Tulis perintah `init`, `pair`, `join`, `send`, `file`, `watch`, `devices`, dan `revoke`.
9. Tambahkan opsi `--profile`, supaya satu Mac bisa berperan sebagai beberapa perangkat.

**Capaian**

- [ ] `clip --profile b send "halo"` masuk ke clipboard lewat `clip --profile a watch`
- [ ] Profil yang offline menerima semua item secara urut setelah tersambung
- [ ] Satu amplop rusak di antrean tidak menghalangi amplop berikutnya
- [ ] Daftar perangkat yang terlambat datang hanya menahan item yang membutuhkannya, dan item itu terbuka berurutan setelah daftarnya ada
- [ ] Item pertama dari perangkat yang baru ditambahkan langsung diterima perangkat lain
- [ ] `kill -9` di tengah pengiriman tidak pernah menghasilkan item ganda atau nomor urut mundur
- [ ] File 100 MB lewat relay sampai dengan isi identik
- [ ] Unggahan yang diputus di tengah tidak menyisakan apa pun di disk relay
- [ ] Kuota penuh: unggahan baru ditolak, file lama tetap bisa diunduh
- [ ] `clip revoke` berlaku mulai item berikutnya
- [ ] Log relay tidak memuat isi, nama file, kunci, atau token

**Perhatikan di kode**

- `axum` membatasi body `Bytes` ke 2 MB. Alirkan blob lewat `into_data_stream()` dan hitung sendiri batasnya.
- Jangan memegang `std::sync::Mutex` melewati `.await`, karena satu klien lambat bisa membekukan yang lain.
- Tulis state ke file sementara berizin 0600, lalu rename. Penulisan langsung bisa meninggalkan file rusak saat listrik mati.
- Pesan kuota sebelum byte pertama diterima. Kalau baru dicek di akhir, dua unggahan serentak bisa lolos bersama.

### Tahap 6. Relay jahat

Tujuannya membuktikan bahwa jaminan di threat model benar, dengan relay yang sengaja curang. Ini gerbang utama proyek.

**Langkah**

1. Buat `clip-evil`: relay yang sama, dengan satu sakelar untuk tiap ulah di bagian Uji serangan.
2. Tulis satu test integrasi untuk setiap baris tabel itu.
3. Matikan pertahanan satu per satu dan pastikan ada test yang gagal. Test yang tetap hijau berarti tidak menguji apa pun.
4. Jalankan `cargo fuzz` pada `open` dan semua fungsi `decode`.
5. Minta satu orang lain membaca bagian Protokol dan mencoba mematahkannya.

**Capaian**

- [ ] Semua baris tabel punya test otomatis yang lulus
- [ ] Setiap pertahanan yang dimatikan membuat minimal satu test gagal
- [ ] Fuzzing semalaman tanpa crash
- [ ] Threat model diperbarui dengan temuan dari tahap ini

**Perhatikan di kode**

- Relay jahat hanya boleh tahu apa yang diketahui relay asli. Test yang memberinya kunci tidak membuktikan apa-apa. Di baris tentang foto QR, beri penyerangnya isi QR dan tidak lebih.
- Periksa juga jenis error-nya. Amplop yang ditolak karena alasan yang salah biasanya menyembunyikan bug lain.

### Tahap 7. PWA dan pemasangan di internet

Tujuannya iPhone dan MatePad ikut serta lewat browser, dengan relay dan PWA di dua host yang berbeda.

**Langkah**

1. Ekspor fungsi kecil lewat `wasm-bindgen`: gabung, kirim teks, buka item, dan olah chunk file. Kunci tetap di memori WASM, kecuali saat disimpan dan dimuat.
2. Buat tiga layar: pindai QR, daftar item dengan tombol “Salin”, dan kirim (clipboard atau file).
3. Baca QR dengan crate `rqrr` di WASM. Sediakan jalur cadangan berupa menempel isi QR sebagai teks.
4. Simpan private key di catatan IndexedDB sendiri. Enkripsi sekali dengan kunci AES-GCM non-extractable, lalu jangan pernah ditulis ulang.
5. Simpan daftar, nomor urut, kotak tunggu, dan kotak keluar di catatan kedua, selalu dalam satu transaksi. Catatan ini tidak dienkripsi lagi, jadi amplop di dalamnya harus tetap tertutup: isi dan kunci file yang sudah dibuka tidak ikut disimpan.
6. Ganti antrean relay ke SQLite, pasang TTL untuk item dan blob, lalu pasang relay di hosting ber-HTTPS.
7. Pasang PWA di host statis lain, dengan CSP yang hanya mengizinkan koneksi ke relay.
8. Beri relay header CORS yang hanya mengizinkan alamat PWA-mu, karena keduanya berbeda origin.

**Capaian**

- [ ] Satu ketukan di MatePad: teks masuk ke clipboard Mac
- [ ] Satu ketukan “Salin” di iPhone: teks dari Mac bisa ditempel di aplikasi lain
- [ ] PWA yang ditutup semalaman menerima seluruh antrean saat dibuka
- [ ] File 25 MB berhasil dikirim dua arah, dan memori WASM tidak ikut membesar seiring ukuran file
- [ ] Relay dinyalakan ulang: antrean dan daftar perangkatnya masih ada
- [ ] Blob yang tidak diklaim hilang setelah 15 menit
- [ ] Koneksi ke host selain relay diblokir CSP
- [ ] README memuat threat model dan empat batasnya

**Perhatikan di kode**

- Dekripsi item sebelum tombol “Salin” muncul, supaya `writeText()` langsung jalan saat diketuk.
- Ambil antrean setiap kali halaman kembali terlihat, karena iOS memutus koneksi saat PWA di latar belakang.
- Dua tab berarti dua penulis nomor urut. Pakai [`navigator.locks`](https://developer.mozilla.org/en-US/docs/Web/API/Web_Locks_API) supaya hanya satu tab yang aktif.
- CSP yang ketat ikut memblokir WASM. Tambahkan [`'wasm-unsafe-eval'`](https://developer.mozilla.org/docs/Web/HTTP/Headers/Content-Security-Policy/script-src) di `script-src`.
- `u64` dari Rust menjadi [`BigInt`](https://wasm-bindgen.github.io/wasm-bindgen/reference/types/numbers.html) di JavaScript, dan `JSON.stringify` gagal pada `BigInt`.
- Jangan memuat script, font, atau analitik dari pihak ketiga. Satu script asing cukup untuk mencuri isi clipboard.
- Jangan memuat seluruh file dengan `file.arrayBuffer()`. Baca per 64 KiB dengan `file.slice()`; `file.size` memberi tahu chunk mana yang terakhir. Memori WASM yang sudah membesar tidak bisa mengecil lagi.
- Kumpulkan ciphertext sebagai potongan `Blob`, lalu unggah sekali jalan. Unggahan bertahap dengan `ReadableStream` baru ada [sejak Safari 27.3](https://webkit.org/blog/18661/webkit-features-for-safari-27-3/), dan browser MatePad belum diketahui.
- Selesaikan operasi WebCrypto dulu, baru buka transaksi IndexedDB. Transaksi itu [menutup sendiri](https://developer.mozilla.org/docs/Web/API/IDBTransaction/commit) begitu tidak ada permintaan yang tertunda.

## Yang harus diperhatikan di kode

Kesalahan paling merusak di proyek ini ada pada urutan langkah dan pada data dari jaringan. Delapan aturan ini diurutkan dari yang paling mahal kalau dilanggar.

### 1. Verifikasi dulu, baru percaya

State tidak boleh berubah sebelum tanda tangan lolos. Kode yang mencatat nomor urut lebih dulu bisa dikunci selamanya oleh satu amplop palsu bernomor raksasa.

```rust
let dev = list.get(&sender).ok_or(Error::UnknownSender)?;        // 1. ada di daftarku
verify(&dev.sign_pk, DOMAIN_ITEM, body, sig)?;                   // 2. tanda tangan sah
if seq <= store.last_seq(&sender) { return Err(Error::Replay); } // 3. masih segar
if list_version > list.version { return Err(Error::NeedList); }  // 4. daftarku tertinggal: kotak tunggu
let plain = decrypt_for_me(me, body)?;                           // 5. baru buka isinya
store.save_last_seq(&sender, seq)?;                              // 6. simpan ke disk
deliver(plain);                                                  // 7. baru dipakai
```

### 2. Beri domain pada setiap tanda tangan

Relay memilih sendiri tantangan login. Kalau perangkat menandatangani byte apa pun yang dikirim relay, relay bisa menyusun item palsu atas nama Mac dan meminta Mac menandatanganinya. Di prototipe, tanda tangan curian itu sah tanpa domain dan ditolak setelah domain ditambahkan.

```rust
// Salah: relay bisa menitipkan isi item sebagai tantangan
let sig = key.sign(challenge);

// Benar: domain, nama host, lalu tantangan dengan panjang tetap
let msg = [DOMAIN_AUTH, &[host.len() as u8], host.as_bytes(), challenge].concat();
let sig = key.sign(&msg);
```

Panjang host ikut ditulis karena penyambungan polos itu ambigu: `ab` + `c` dan `a` + `bc` menghasilkan byte yang sama.

### 3. Satu pasangan kunci dan nonce hanya untuk satu pesan

Dua pesan dengan kunci dan nonce yang sama membocorkan XOR dari kedua isinya. Karena itu setiap item dan setiap unggahan file memakai kunci acak baru, termasuk saat mengulang unggahan yang gagal.

Penyimpanan di browser punya jebakan yang sama kalau satu kunci AES-GCM dipakai untuk catatan yang terus ditulis ulang. Di percobaan, dua versi catatan JSON dengan nonce yang sama membocorkan seluruh private key begitu nomor urutnya naik dari 99 ke 100. Catatan palsu dengan nomor urut mundur juga diterima. Karena itu private key dienkripsi sekali saja, dan catatan lain yang kelak kamu enkripsi ulang wajib memakai nonce 96 bit acak yang baru setiap kali.

### 4. Simpan nomor urut sebelum dipakai

Pengirim menyimpan nomor baru ke disk sebelum mengirim, dan penerima menyimpan nomor terakhir sebelum memakai isi. Kalau dibalik, program yang mati di saat yang salah membuat item ditolak atau diterima dua kali. Harganya, satu teks bisa hilang kalau program mati tepat di tengahnya.

### 5. Anggap semua data jaringan sebagai serangan

```rust
// Salah: panic kalau datanya pendek
let seq = u64::from_be_bytes(buf[21..29].try_into().unwrap());

// Benar: data pendek menjadi error biasa
fn take<'a>(buf: &mut &'a [u8], n: usize) -> Result<&'a [u8], Error> {
    let (head, rest) = buf.split_at_checked(n).ok_or(Error::Short)?;
    *buf = rest;
    Ok(head)
}
```

Aturan ini juga berlaku untuk nama file, nama perangkat, dan ukuran di manifest. Perangkat yang terinfeksi pun bisa mengirim data jahat dengan tanda tangan yang sah.

### 6. File baru muncul setelah semuanya benar

```rust
let mut tmp = tempfile::NamedTempFile::new_in(&downloads)?;
decrypt_file(&manifest, blob, &mut tmp)?; // gagal di sini: tmp terhapus sendiri
tmp.as_file().sync_all()?;
tmp.persist_noclobber(downloads.join(safe_name(&manifest.name)))?;
```

### 7. Rahasia tidak boleh tercetak

```rust
struct ItemKey([u8; 32]);

impl std::fmt::Debug for ItemKey {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("ItemKey(..)")
    }
}
```

Pengguna cukup melihat “item ditolak”. Alasan rincinya masuk log lokal, tanpa isi item.

### 8. Kunci versi dependensi

Kombinasi ini lolos kompilasi untuk native dan WASM pada 28 Desember 2026:

```toml
[dependencies]
aead-stream = { version = "0.6.0", features = ["alloc"] }
chacha20poly1305 = "0.11.0"
ed25519-dalek = "3.0.0"
hpke = "0.15.3"
sha2 = "0.11.3"
snow = "0.10.3"
zeroize = "1.9.2"

# hanya di clip-web
getrandom = { version = "0.4.4", features = ["wasm_js"] }
```

Commit `Cargo.lock` dan jalankan `cargo audit` di CI. Dari daftar ini, `chacha20poly1305` pernah diaudit NCC Group, sedangkan `snow` dan `hpke` menyatakan sendiri belum pernah diaudit formal.

### Invarian yang harus bisa kamu buktikan

Tulis bukti satu paragraf untuk tiap invarian. Kalau buktinya macet, biasanya kodenya juga salah.

1. **Kesegaran.** Pasangan pengirim dan nomor urut yang sama tidak pernah diterima dua kali. Petunjuk: nomor terakhir hanya naik, dan disimpan sebelum isi dipakai.
2. **Keaslian.** Setiap item yang diterima ditandatangani oleh perangkat yang saat itu ada di daftarmu.
3. **Nonce unik.** Tidak ada dua pesan yang dienkripsi dengan kunci dan nonce yang sama. Petunjuk: birthday bound untuk kunci acak 256 bit, lalu penghitung chunk di dalam satu file.
4. **Pencabutan.** Setelah pengirim menerima daftar tanpa perangkat X, tidak ada item baru darinya yang bisa dibuka X.
5. **Keutuhan file.** Kalau file muncul dengan nama aslinya, isinya sama persis dengan yang dikirim.
6. **Pairing.** Orang yang hanya punya foto QR masuk ke grup dengan peluang paling besar satu per sejuta untuk tiap QR, dan tidak bisa menyamar sebagai Mac. Petunjuk: kodenya acak, dan hanya dikirim lewat kanal yang ujungnya memegang private key pairing.

## Uji serangan

Tiga puluh ulah di tabel pertama sudah dijalankan pada prototipe Rust buangan, dan hasilnya sesuai kolom ketiga. Kodemu harus membuktikannya sendiri di Tahap 6; ganti kolom terakhir setiap kali test-nya jalan.

| Ulah | Yang menahannya | Hasil yang benar | Test-mu |
| --- | --- | --- | --- |
| Mengintip isi amplop | Enkripsi dan padding | Teks asli tidak muncul. Teks 6 dan 200 huruf berukuran sama. | Belum ada |
| Mengubah satu bit di posisi mana pun | Tanda tangan | Ditolak | Belum ada |
| Memotong atau menambah byte | Tanda tangan dan cek byte sisa | Ditolak | Belum ada |
| Mengirim ulang amplop lama | Nomor urut | Ditolak sebagai replay | Belum ada |
| Menukar urutan dua amplop | Nomor urut | Yang lebih lama ditolak | Belum ada |
| Membuang amplop | Lompatan nomor urut | Penerima tahu berapa yang hilang | Belum ada |
| Mengirim amplop dari perangkat asing | Daftar perangkat lokal | Ditolak | Belum ada |
| Perangkat sah menyamar sebagai perangkat lain | Tanda tangan per perangkat | Ditolak | Belum ada |
| Perangkat sah mengaku menulis item milik perangkat lain | Pengirim ikut masuk AAD | Ditolak | Belum ada |
| Amplop palsu bernomor raksasa | State berubah setelah tanda tangan lolos | Pengirim asli tetap diterima | Belum ada |
| Tantangan login berisi item palsu | Domain dan panjang tetap | Tanda tangannya tidak berlaku untuk item | Belum ada |
| Ikut pairing tanpa melihat QR | Rahasia 256 bit di handshake | Handshake gagal | Belum ada |
| Memindahkan pairing ke ruang lain | Nomor ruang di prologue | Handshake gagal | Belum ada |
| Menyamar sebagai Mac memakai foto QR | Public key pairing di QR | Handshake gagal, dan perangkat baru tidak menampilkan kode | Belum ada |
| Masuk duluan memakai foto QR | Kode 6 digit acak | Ditolak, kecuali tebakan yang peluangnya satu per sejuta | Belum ada |
| Memakai QR dua kali, setelah 2 menit, atau dengan kode salah | Satu percobaan per QR | Mac menolak dan meminta QR baru | Belum ada |
| Mendaftarkan public key milik perangkat lain | Tanda tangan atas hash handshake | Ditolak | Belum ada |
| Memutar ulang daftar perangkat lama | Versi daftar | Ditolak | Belum ada |
| Mengirim daftar dari selain Mac | Pengirim daftar harus Mac | Ditolak | Belum ada |
| Perangkat yang dicabut membaca atau mengirim | Daftar penerima dan daftar perangkat | Keduanya gagal | Belum ada |
| Menyembunyikan daftar baru sambil meneruskan item yang memakainya | Kotak tunggu, dan ack untuk semua hasil | Item lain tetap sampai. Yang tertahan terbuka berurutan setelah daftarnya datang. | Belum ada |
| Menahan kabar pencabutan dari satu perangkat | Versi daftar di setiap amplop | Perangkat itu berhenti mengirim begitu menerima satu item dengan versi baru | Belum ada |
| Perangkat sah mengaku memakai versi daftar yang tidak ada | Klaim dicatat per pengirim | Mac menolaknya. Perangkat lain berhenti mengirim hanya sampai pengaku itu dicabut. | Belum ada |
| Menahan item sampai pengirimnya dicabut | Kotak tunggu diproses ulang dari awal | Ditolak | Belum ada |
| Memberi daftar perangkat yang rusak | Jalur daftar terpisah dari antrean | Daftar ditolak, item tetap sampai | Belum ada |
| Menaruh amplop rusak di depan antrean | Amplop yang ditolak tetap di-ack | Amplop berikutnya tetap sampai | Belum ada |
| Memotong, menukar, menghilangkan, atau menambah chunk | Pola STREAM | Ditolak, file tidak muncul | Belum ada |
| Menukar isi file memakai kunci file yang bocor | Hash di manifest | Ditolak | Belum ada |
| Nama file `../../.zshrc` | `safe_name` | Tersimpan sebagai `zshrc` di folder unduhan | Belum ada |
| 60.000 input acak ke semua fungsi baca | `Reader` yang memeriksa panjang | Tidak ada panic, semuanya ditolak | Belum ada |

Empat ulah ini belum diuji, karena butuh relay sungguhan:

| Ulah | Yang menahannya | Hasil yang benar | Test-mu |
| --- | --- | --- | --- |
| Membanjiri klien dengan amplop besar | Batas 128 KiB dan pembacaan satu per satu | Memori klien tetap datar | Belum ada |
| Memutus unggahan file di tengah jalan | File sementara, dicatat setelah utuh | Tidak ada sisa di disk relay | Belum ada |
| Mengunggah ke ID blob yang sudah dipakai | Relay menolak ID yang sudah ada | File lama tidak berubah | Belum ada |
| Mengunggah terus sampai kuota penuh | Kuota dipesan sebelum byte pertama | Unggahan baru ditolak, file lama tetap bisa diunduh | Belum ada |

## Risiko, keputusan terbuka, dan sumber

Risiko terbesarnya MatePad. Kalau browsernya gagal di Tahap 0, Tahap 7 berubah dari PWA menjadi aplikasi Android.

| Risiko | Akibat | Yang dilakukan |
| --- | --- | --- |
| Browser MatePad gagal di Tahap 0 | PWA tidak terpakai di perangkat yang paling membutuhkannya | Buat aplikasi Android di atas `clip-core` yang sama, selama versi HarmonyOS-nya masih menerima APK |
| Rangkaian protokolnya salah walaupun tiap bagiannya standar | Jaminan di threat model tidak berlaku | Selesaikan Tahap 6, lalu minta orang lain meninjau |
| `snow` atau `hpke` punya bug, karena belum diaudit formal | Celah di luar kendalimu | Kunci versi, jalankan `cargo audit`, dan jangan pakai alat ini untuk rahasia bernilai tinggi |
| Safari menghapus data PWA | iPhone kehilangan kuncinya | Panggil `navigator.storage.persist()`, dan sediakan jalur pairing ulang sejak awal |
| Mac hilang | Semua perangkat harus dipasangkan ulang | Diterima untuk versi pertama |

### Keputusan yang masih terbuka

| Keputusan | Saran | Batas waktu |
| --- | --- | --- |
| Bentuk aplikasi di MatePad | Ikuti hasil uji browser | Tahap 0 |
| Penyimpanan kunci di Mac | File berizin 0600 dulu, Keychain belakangan | Tahap 5 |
| Hosting relay | Fly.io. [Paket Free](https://fly.io/changelog/introducing-the-free-plan/) sejak November 2026 memberi pemakaian $5 per bulan, dan kelebihannya ditagih. Paket gratis Render [menghapus SQLite](https://render.com/docs/free) setiap kali layanan tidur. | Tahap 7 |
| Pemantauan clipboard otomatis di Mac | Tunda. Kalau nanti ditambahkan, lewati data bertanda [`org.nspasteboard.ConcealedType`](https://nspasteboard.org/) dari password manager. | Setelah Tahap 7 |

### Tingkat keyakinan

- **\[High confidence\]** Tiap bagian protokol bekerja dan menahan 30 ulah di tabel pertama. Dasarnya uji langsung di prototipe, 28 dan 29 Desember 2026.
- **\[High confidence\]** Kode kripto dan pembaca QR bisa dikompilasi ke WASM. Dasarnya kompilasi langsung; menjalankannya di ponsel belum dicoba.
- **\[High confidence\]** Kripto bukan penghambat kecepatan. Di satu core server 2,1 GHz, mengunci satu item butuh 0,2 ms dan file 100 MiB butuh 0,23 detik.
- **\[Medium confidence\]** Gabungan protokolnya aman. Satu tinjauan menemukan lima celah yang sudah ditambal, tetapi rancangan pairing yang baru belum ditinjau orang lain.
- **\[Medium confidence\]** PWA berjalan baik di iPhone. Dasarnya dokumentasi dan laporan bug, belum percobaan di perangkat.
- **\[Low confidence\]** PWA berjalan baik di MatePad. Versi HarmonyOS dan browsernya belum diketahui.
- **\[Low confidence\]** File 25 MB aman untuk memori PWA di iPhone. Belum diukur; Tahap 7 yang membuktikannya.

### Sumber dan bacaan per tahap

- **Tahap 0 dan 7:** [aturan clipboard Safari](https://webkit.org/?p=10855), [aturan clipboard Android 10](https://developer.android.com/about/versions/10/privacy/changes), [WebSocket macet setelah latar belakang](https://bugs.webkit.org/show_bug.cgi?id=308073), [CryptoKey X25519 terbaca null](https://bugs.webkit.org/show_bug.cgi?id=312279), dan [penyimpanan Home Screen terpisah](https://bugs.webkit.org/show_bug.cgi?id=181849)
- **Tahap 2:** [RFC 9180 tentang HPKE](https://www.rfc-editor.org/rfc/rfc9180.html), dengan test vector di Lampiran A.2.1
- **Tahap 3:** [Noise Protocol Framework](https://noiseprotocol.org/noise.html), bagian 6 tentang prologue, bagian 7 tentang pola NK, dan bagian 9 tentang rahasia bersama
- **Tahap 4:** [spesifikasi age](https://github.com/C2SP/C2SP/blob/main/age.md), yang memakai chunk 64 KiB dan penanda chunk terakhir yang sama
- **Tahap 7:** [unggahan bertahap di Safari 27.3](https://webkit.org/blog/18661/webkit-features-for-safari-27-3/), [transaksi IndexedDB](https://developer.mozilla.org/docs/Web/API/IDBTransaction/commit), dan [penyimpanan kunci WebCrypto](https://lists.w3.org/Archives/Public/public-webcrypto-comments/2015Feb/0037.html) (2015)
- **Threat model PWA:** [Trustworthy JavaScript for the Open Web](https://hacks.mozilla.org/2026/05/trustworthy-javascript-for-the-open-web/), Mozilla, Mei 2026
