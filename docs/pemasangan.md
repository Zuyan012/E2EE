# Memasang di internet

Kerjakan [Tahap 0](../README.md#tahap-0-uji-browser) lebih dulu. Kalau browser MatePad gagal di sana, langkah PWA di bawah tidak berlaku untuk MatePad.

Relay dan PWA **harus** di dua host yang berbeda. Kalau keduanya satu host, relay yang diretas bisa mengganti kode kripto di browser.

Dua alamat ini saling membutuhkan, jadi pilih dulu sebelum mulai:

- alamat relay, misalnya `https://NAMA-RELAY.fly.dev`
- alamat PWA, misalnya `https://NAMA-PWA.pages.dev`

> Belum ada langkah di halaman ini yang pernah dijalankan. `Dockerfile` dan `fly.toml` ditulis dari dokumentasi Fly.io per Desember 2026, dan di Mac tempat kode ini dibuat tidak ada Docker maupun akun Fly.io. Relay-nya sendiri sudah diuji sebagai program biasa.

## 1. Relay di Fly.io

Menurut laporan, paket gratis Fly.io memberi pemakaian $5 per bulan dan **kelebihannya ditagih**, jadi pantau pemakaiannya.

Ganti `GANTI-NAMA` dan `GANTI-PWA` di `fly.toml`. `CLIP_HOST` harus sama persis dengan host di alamat relay, karena ikut ditandatangani saat login; kalau berbeda, semua login ditolak.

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

Bangun untuk alamat relay tadi:

```bash
sh alat/bangun-web.sh https://NAMA-RELAY.fly.dev
```

Unggah **isi** folder `dist/` ke host statis yang mendukung berkas `_headers`, misalnya Cloudflare Pages (Workers & Pages, Create application, Get started, Drag and drop your files). GitHub Pages juga bisa, tetapi tidak membaca `_headers`, sehingga halamannya masih bisa dibingkai situs lain.

Setelah terpasang, buka alamatnya dan periksa header-nya. `Content-Security-Policy` harus muncul dan memuat alamat relay-mu:

```bash
curl -sI https://NAMA-PWA.pages.dev | grep -i content-security-policy
```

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
| Relay menyebut versi daftar di atas milik Mac | Profil Mac dipulihkan dari backup lama. Pasangkan ulang semuanya dari awal. |

## Kalau perangkat hilang

- **Ponsel:** `clip revoke NAMA` di Mac. Item lama yang masih ada di ponsel itu tetap bisa dibaca pencurinya.
- **Mac:** grup itu harus ditinggalkan. Hapus basis data relay supaya perangkat lama tidak bisa login lagi, jalankan `clip init` di Mac baru, lalu pasangkan ulang semua perangkat.
