# Keputusan yang tidak tertulis di laporan

Laporan menyerahkan hal-hal ini ke pembuat kode. Kalau ada yang tidak kamu setujui, di sinilah tempat mencarinya.

## Protokol

| Keputusan | Alasan |
| --- | --- |
| Padding memakai `0x80` lalu nol (ISO/IEC 7816-4). Teks 256 byte menjadi 512. | Penandanya selalu ada, jadi isi yang berakhir nol bisa dikembalikan persis, dan hanya ada satu bentuk padding yang sah. |
| Di dalam daftar, Mac disimpan terpisah dari perangkat lain. | Daftar tanpa Mac tidak bisa ditulis sama sekali, jadi tidak perlu diperiksa. |
| Nomor, nama, dan kedua kunci harus unik di dalam daftar. | Dua perangkat dengan kunci tanda tangan yang sama bisa saling menyamar. |
| Nomor urut terakhir per pengirim tidak pernah dihapus, juga setelah perangkatnya dicabut. | Membuat invarian 1 mudah dibuktikan: angkanya hanya naik. |
| Item yang ditolak sebagai kiriman ulang hanya dicatat di log. | Kiriman ulang itu wajar kalau ack-nya hilang di jalan. Menampilkannya menjadi peringatan palsu. |
| Isi kotak keluar yang penerimanya dicabut dibatalkan. | Lihat "Temuan selama Tahap 6" di README. |
| Paling banyak 50 item menunggu dikirim, dan 20 file menunggu diunduh. | State ditulis utuh setiap kali berubah, jadi ukurannya harus terbatas. |
| "MB" dibaca sebagai 1.048.576 byte. | Batasnya jadi sedikit lebih longgar, dan file 100 MB menurut hitungan mana pun tetap muat. |

## Relay

| Keputusan | Alasan |
| --- | --- |
| Pendaftaran Mac lewat `PUT /v1/acl` dengan header `x-clip-install`. | Tidak perlu jalur baru di luar tabel. |
| Ruang pairing harus dibuka Mac dengan `PUT /v1/pair/{ruang}`. | Tanpa itu, siapa pun bisa menitipkan data di relay. |
| Antrean yang penuh hanya merugikan pemiliknya. Pengirim baru ditolak kalau **semua** antrean penuh. | Kalau satu antrean penuh menolak semuanya, satu ponsel yang mati berhari-hari menghentikan Mac dan perangkat lain. |
| `GET /v1/inbox` menerima `seen`, versi daftar terakhir yang diketahui klien. | Kabar pencabutan sampai seketika, tidak menunggu 25 detik. |
| Unggahan yang diam 30 detik dianggap putus. | Kalau tidak, kuotanya terkunci selamanya. |
| Host untuk login dibaca dari konfigurasi, bukan dari header `Host`. | Header itu bisa ditulis siapa saja, jadi relay jahat bisa meneruskan tanda tangan yang dibuat untuknya. |

## Klien

| Keputusan | Alasan |
| --- | --- |
| Kunci Mac di berkas berizin 0600. `clip` menolak jalan kalau izinnya longgar. | Saran laporan untuk versi pertama. Keychain bisa menyusul. |
| Kunci berkas (`flock`) di sekitar setiap perubahan state. | `clip watch` dan `clip send` adalah dua proses yang menulis nomor urut yang sama. |
| Satu profil terikat ke satu relay. `clip init` dengan alamat relay lain ditolak. | Kalau grup lama dilanjutkan diam-diam, token untuk relay baru terkirim ke relay lama. |
| Nama perangkat yang sudah dipakai mendapat nomor, misalnya `iphone 2`. | `clip revoke` butuh nama yang tidak ambigu. |
| PWA menyimpan 20 teks terbaru, tetap terenkripsi. | iOS sering mematikan PWA di latar belakang. Tanpa ini, teks yang belum disalin hilang. |
| Tidak ada service worker. | PWA tidak berguna tanpa jaringan, dan cache kode yang basi sulit dijelaskan. |
| CSP mengizinkan `'self'` di `connect-src`, selain relay. | Berkas WASM diambil dari host PWA sendiri, yang memang sudah harus dipercaya. |
| `hpke` dan `snow` dipakai tanpa fitur bawaan yang tidak dibutuhkan. | Lebih sedikit kode orang lain yang harus dipercaya. Versinya persis seperti di laporan. |
