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
| Cadangan disk harian di Fly.io dimatikan. | Cadangan itu disimpan lima hari, lebih lama dari TTL 24 jam. Kalau disknya hilang, yang ikut hilang hanya antrean; daftar perangkat ada di Mac, dan `clip init` yang sama mendaftarkannya lagi. |
| Host untuk login dibaca dari konfigurasi, bukan dari header `Host`. | Header itu bisa ditulis siapa saja, jadi relay jahat bisa meneruskan tanda tangan yang dibuat untuknya. |

## Klien

| Keputusan | Alasan |
| --- | --- |
| Kunci Mac di berkas berizin 0600. `clip` menolak jalan kalau izinnya longgar. | Saran laporan untuk versi pertama. Keychain bisa menyusul. |
| Kunci berkas (`flock`) di sekitar setiap perubahan state. | `clip watch` dan `clip send` adalah dua proses yang menulis nomor urut yang sama. |
| Mac bisa menerima dan mengirim otomatis lewat `clip autostart`. Bawaannya hanya menerima. | Dipilih pengguna pada 30 Desember 2026. Laporan menundanya sampai Tahap 7 selesai, dengan syarat salinan yang ditandai rahasia dilewati. Rancangannya di [sini](superpowers/specs/2026-12-30-clip-otomatis-design.md). |
| Salinan baru diurus satu putaran sesudah terlihat, bukan saat itu juga. | Aplikasi menulis isi dan tanda rahasianya dalam beberapa langkah. Tanpa jeda, password bisa terkirim sebelum tandanya muncul. |
| Semua sentuhan ke clipboard macOS bergiliran lewat satu kunci. | `NSPasteboard` tidak aman dipakai dua thread sekaligus: prosesnya bisa mati atau macet, walaupun papannya berbeda. |
| Clipboard yang terbaca kosong dilihat lagi, dan tulisan yang gagal dicoba sampai tiga kali. | Saat komputer sibuk, macOS kadang menjawab kosong atau gagal padahal isinya masuk sesaat kemudian. |
| File diunduh di thread sendiri, dan folder unduhan baru dibuka kalau ada file. | Tanpa terminal, macOS menahan program yang membuka Downloads sampai izinnya dijawab. Teks tidak boleh ikut tertahan. |
| Login yang ditolak tidak mematikan mode latar belakang; dicoba lagi paling lama tiap lima menit. | Relay bisa menjawab 401 kapan saja, jadi satu jawaban tidak boleh mematikan penerimaan untuk seterusnya. |
| PWA dipasang di GitHub Pages, bukan di host yang mendukung header sendiri. | Tidak butuh akun baru. Yang hilang hanya larangan membingkai halaman ini dari situs lain, dan di dalam bingkai seperti itu browser memberi penyimpanan yang terpisah, jadi kuncinya tidak ada di sana. |
| Satu profil terikat ke satu relay. `clip init` dengan alamat relay lain ditolak. | Kalau grup lama dilanjutkan diam-diam, token untuk relay baru terkirim ke relay lama. |
| Nama perangkat yang sudah dipakai mendapat nomor, misalnya `iphone 2`. | `clip revoke` butuh nama yang tidak ambigu. |
| PWA menyimpan 20 teks terbaru, tetap terenkripsi. | iOS sering mematikan PWA di latar belakang. Tanpa ini, teks yang belum disalin hilang. |
| Tidak ada service worker. | PWA tidak berguna tanpa jaringan, dan cache kode yang basi sulit dijelaskan. |
| CSP mengizinkan `'self'` di `connect-src`, selain relay. | Berkas WASM diambil dari host PWA sendiri, yang memang sudah harus dipercaya. |
| `hpke` dan `snow` dipakai tanpa fitur bawaan yang tidak dibutuhkan. | Lebih sedikit kode orang lain yang harus dipercaya. Versinya persis seperti di laporan. |
