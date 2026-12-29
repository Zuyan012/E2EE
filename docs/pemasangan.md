# Memasang di internet

Kerjakan [Tahap 0](../README.md#tahap-0-uji-browser) lebih dulu. Kalau browser MatePad gagal di sana, langkah PWA di bawah tidak berlaku untuk MatePad.

Relay dan PWA **harus** di dua host yang berbeda. Kalau keduanya satu host, relay yang diretas bisa mengganti kode kripto di browser.

Dua alamat ini saling membutuhkan, jadi pilih dulu sebelum mulai:

- alamat relay, misalnya `https://NAMA-RELAY.fly.dev`
- alamat PWA, misalnya `https://NAMA.github.io/REPO/`

> Halaman ini dijalankan pertama kali pada 29 Desember 2026. Relay-nya di `clip-relay-9ccc77.fly.dev`, dan PWA-nya di <https://zuyan012.github.io/E2EE/>.

## 1. Relay di Fly.io

[Jatah gratisnya](https://docs.fly.io/about/free-trial) $5 per bulan, dan hanya untuk akun yang punya kartu. Kalau lewat, pemakaian **sebulan penuh** ditagih, bukan hanya kelebihannya. Relay ini memakai paling banyak sekitar $2,34 per bulan kalau menyala terus.

Di `fly.toml`, ganti tiga hal:

- `app`, nama aplikasimu
- `CLIP_HOST`, harus sama persis dengan host di alamat relay, karena ikut ditandatangani saat login. Kalau berbeda, semua login ditolak.
- `CLIP_ORIGIN`, alamat PWA **tanpa jalur**, misalnya `https://NAMA.github.io`

Buat aplikasinya:

```bash
fly apps create NAMA-RELAY
```

Buat token pemasangan, dan simpan di pengelola password. Token ini hanya dibutuhkan saat `clip init`:

```bash
openssl rand -hex 32
```

```bash
fly secrets set CLIP_INSTALL_TOKEN=TOKEN-TADI
```

Pasang, **selalu dengan `--ha=false`**. Tanpa itu Fly.io membuat mesin cadangan dengan disk sendiri, dan karena volumenya tidak direplikasi, antreanmu terbelah dua:

```bash
fly deploy --ha=false
```

Pastikan mesinnya hanya satu:

```bash
fly status
```

Periksa relay menjawab. Hasilnya harus `200`:

```bash
curl -s -o /dev/null -w '%{http_code}\n' https://NAMA-RELAY.fly.dev/v1/login
```

## 2. PWA di host statis

Pasang alat yang mencocokkan WASM dengan JavaScript-nya:

```bash
cargo install wasm-bindgen-cli --version 0.2.131 --locked
```

Bangun dan unggah ke cabang `gh-pages`. Alamat relay-nya dibaca dari `fly.toml`:

```bash
sh alat/pasang-web.sh
```

Pada pemasangan pertama, buat dulu cabang `gh-pages`-nya, dan pilih cabang itu di Settings, Pages.

GitHub Pages tidak bisa mengirim header sendiri. CSP tetap berlaku karena tertulis di `index.html`, tetapi larangan membingkai halaman ini dari situs lain tidak. Kalau kamu membutuhkannya, pakai host yang membaca berkas `_headers`, misalnya Cloudflare Pages: jalankan `sh alat/bangun-web.sh https://NAMA-RELAY.fly.dev`, lalu unggah isi folder `dist/`.

Kalau alamat relay berubah, buat grup baru dengan `clip init` di profil lain (`--profile`), bangun dan unggah ulang PWA, lalu pasangkan ulang semua perangkat.

## 3. Mac

```bash
clip init --relay https://NAMA-RELAY.fly.dev --token TOKEN-TADI
```

Token di baris perintah ikut tersimpan di riwayat shell. Kalau tidak mau, isi variabel lingkungan `CLIP_INSTALL_TOKEN` dan hilangkan `--token`.

## 4. iPhone dan MatePad

1. Buka alamat PWA, pasang ke Home Screen, lalu **buka dari ikonnya**. Penyimpanan ikon itu terpisah dari Safari.
2. Jalankan `clip pair` di Mac dan pindai QR-nya.
3. Ketik 6 digit yang tampil di ponsel ke Mac.
4. Di Mac, jalankan `clip watch`.

Lalu isi sisa kotak Tahap 7 di [capaian.md](capaian.md).

## Kalau ada yang salah

| Gejala | Sebabnya |
| --- | --- |
| Semua login ditolak | `CLIP_HOST` tidak sama dengan host di alamat relay |
| PWA bilang relay tidak terjangkau, padahal Mac tersambung | `CLIP_ORIGIN` tidak sama persis dengan alamat PWA (tanpa garis miring di ujung) |
| "QR ini untuk relay lain" | PWA dibangun untuk alamat relay yang berbeda |
| "n item tidak sampai" | Relay membuang item, atau itemnya lewat 24 jam |
| Semua perangkat dianggap dicabut setelah disk relay hilang | Relay lupa siapa yang boleh login. Buat token baru dengan `fly secrets set`, lalu jalankan `clip init` dengan alamat yang sama. Tidak perlu memasangkan ulang. |
| Relay menyebut versi daftar di atas milik Mac | Profil Mac dipulihkan dari backup lama. Pasangkan ulang semuanya dari awal. |

## Kalau perangkat hilang

- **Ponsel:** `clip revoke NAMA` di Mac. Item lama yang masih ada di ponsel itu tetap bisa dibaca pencurinya.
- **Mac:** grup itu harus ditinggalkan. Hapus basis data relay supaya perangkat lama tidak bisa login lagi, jalankan `clip init` di Mac baru, lalu pasangkan ulang semua perangkat.
