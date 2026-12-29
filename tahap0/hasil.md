# Hasil Tahap 0

Pada 29 Desember 2026, keenam tombol berhasil di kedua perangkat dalam mode tab biasa. Mode Home Screen, layar yang dikunci lima menit, dan nyala ulang belum diuji. Langkahnya ada di README bagian "Tahap 0".

Tempel hasil dari tombol "Salin hasil" di bawah judul yang sesuai.

## iPhone, tab biasa

### Tab biasa, 29/12/2026, 16.17.04

Browser: `Mozilla/5.0 (iPhone; CPU iPhone OS 27_2_1 like Mac OS X) AppleWebKit/605.1.15 (KHTML, like Gecko) CriOS/159.0.8154.57 Mobile/15E148 Safari/604.1`

| Uji | Hasil | Keterangan |
| --- | --- | --- |
| 1. Baca clipboard | berhasil | terbaca 33 karakter |
| 2. Tulis clipboard | berhasil | tertulis; coba tempel di aplikasi lain |
| 3. Jalankan WASM | berhasil | 2 + 40 = 42 |
| 4. Kunci di IndexedDB | berhasil | terbaca; dibuat 29/12/2026, 16.08.06 |
| 5. Buka kamera | berhasil | gambar 480 x 640 |
| 6. Panggil fetch | berhasil | terjawab dalam 31 ms |
| Web Locks (hanya satu tab aktif) | ada | |
| storage.persist (kunci tidak dihapus browser) | ada | |
| Baca jawaban sedikit demi sedikit | ada | |
| Bagikan file ke aplikasi lain | ada | |
| BigInt | ada | |
| HTTPS | ada | |

## iPhone, Home Screen

## MatePad, tab biasa
### Tab biasa, 29/12/2026, 16.16.54

Browser: `Mozilla/5.0 (Linux; Android 10; K) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/159.0.0.0 Safari/537.36`

| Uji | Hasil | Keterangan |
| --- | --- | --- |
| 1. Baca clipboard | berhasil | terbaca 33 karakter |
| 2. Tulis clipboard | berhasil | tertulis; coba tempel di aplikasi lain |
| 3. Jalankan WASM | berhasil | 2 + 40 = 42 |
| 4. Kunci di IndexedDB | berhasil | terbaca; dibuat 29/12/2026, 16.02.30 |
| 5. Buka kamera | berhasil | gambar 640 x 480 |
| 6. Panggil fetch | berhasil | terjawab dalam 42 ms |
| Web Locks (hanya satu tab aktif) | ada | |
| storage.persist (kunci tidak dihapus browser) | ada | |
| Baca jawaban sedikit demi sedikit | ada | |
| Bagikan file ke aplikasi lain | ada | |
| BigInt | ada | |
| HTTPS | ada | |

## MatePad, Home Screen

## Setelah layar dikunci lima menit

| Perangkat | Tombol 6 (`fetch`) | Tombol 4 (IndexedDB) |
| --- | --- | --- |
| iPhone | | |
| MatePad | | |

## Setelah dinyalakan ulang

| Perangkat | Tanggal pembuatan kunci masih sama? |
| --- | --- |
| iPhone | |
| MatePad | |

## Keputusan

**MatePad memakai PWA.** WASM, IndexedDB, dan kamera adalah tiga hal yang menurut laporan belum terbukti di browser MatePad, dan ketiganya berhasil di Chromium 159.

Catatan untuk iPhone: ujinya dijalankan di Chrome (`CriOS`), bukan Safari. Aplikasi yang sesungguhnya dibuka dari ikon Home Screen, dan mode itu yang masih harus diuji.
