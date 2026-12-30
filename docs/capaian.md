# Capaian

Semua kotak dari laporan. Kotak hanya dicentang kalau sudah terbukti di komputer ini pada 29 Desember 2026, dan buktinya disebut. Yang butuh perangkat, akun, waktu semalaman, atau pemahamanmu dibiarkan kosong.

Nama test bisa dijalankan dengan `cargo test NAMA`.

## Tahap 0. Uji browser

Halamannya ada di `tahap0/`, dan hasil dari kedua perangkat ada di [hasil.md](../tahap0/hasil.md).

- [ ] Tabel hasil: enam tombol, dua perangkat, dua mode. *Mode tab biasa lengkap: 12 dari 12 berhasil. Mode Home Screen belum diuji.*
- [ ] Data IndexedDB masih ada setelah perangkat dinyalakan ulang. *Belum diuji.*
- [x] Keputusan tertulis: MatePad memakai PWA, atau diganti aplikasi Android: PWA, dengan alasan di [hasil.md](../tahap0/hasil.md)

## Tahap 1. Workspace dan codec

- [x] CI hijau untuk Mac dan untuk target WASM: [hasil pertama yang hijau](https://github.com/Zuyan012/E2EE/actions/runs/52489125945), 267 test. Sejak 30 Desember 2026 di mesin Mac Intel: [293 test](https://github.com/Zuyan012/E2EE/actions/runs/52705145119).
- [x] `decode(encode(x))` mengembalikan `x` untuk semua tipe: `semua_tipe_bolak_balik`
- [x] Satu juta input acak tidak pernah menyebabkan panic: `satu_juta_input_acak`
- [x] Byte sisa di akhir pesan selalu ditolak: `semua_tipe_bolak_balik`, `byte_sisa_ditolak`
- [ ] Kamu bisa menjelaskan ownership, borrowing, `Result`, dan trait dari kodemu sendiri. *Hanya kamu yang bisa mencentangnya.*

## Tahap 2. Item terenkripsi

- [x] Latihan HPKE cocok dengan semua nilai di A.2.1: `cargo test -p hpke-latihan`. *Yang menulis latihannya Claude, bukan kamu. Sebagai latihan, ini belum kamu kerjakan.*
- [x] Satu bit diubah di posisi mana pun: `satu_bit_berubah_di_posisi_mana_pun_ditolak`
- [x] Amplop yang sama dibuka dua kali: `amplop_yang_sama_hanya_diterima_sekali`
- [x] Nomor urut raksasa tidak memblokir pengirim asli: `amplop_palsu_bernomor_raksasa_tidak_memblokir_pengirim_asli`
- [x] Teks 6 huruf dan 200 huruf berukuran sama: `ukuran_amplop_sama_untuk_6_dan_200_huruf`
- [ ] Bukti pendek untuk invarian 1 sampai 3. *Tempatnya di [bukti.md](bukti.md).*

## Tahap 3. Pairing dan daftar perangkat

- [x] Hash handshake sama di kedua sisi: `hash_handshake_sama_di_kedua_sisi`
- [x] Rahasia salah, ruang berbeda, atau public key lain: `rahasia_ruang_atau_public_key_berbeda_menggagalkan_handshake`
- [x] Mac palsu ditolak dan kode tidak pernah tampil: `mac_palsu_dari_foto_qr_tidak_pernah_melihat_kode`
- [x] Penyusup yang masuk duluan ditolak: `penyusup_yang_masuk_duluan_kalah_di_kode`
- [x] QR hanya sekali, dua menit, dan satu kode: `ulah_16_memakai_qr_dua_kali_atau_terlambat_atau_dengan_kode_salah`
- [x] Daftar versi lama dan daftar dari selain Mac ditolak: `daftar_lama_atau_sama_ditolak`, `daftar_dari_selain_mac_ditolak`
- [x] Perangkat yang dicabut tidak bisa membuka maupun mengirim: `yang_dicabut_tidak_bisa_membaca_atau_mengirim`
- [ ] Bukti pendek untuk invarian 4 dan 6. *Tempatnya di [bukti.md](bukti.md).*

## Tahap 4. File

- [x] Ukuran di sekitar batas chunk kembali identik: `ukuran_di_sekitar_batas_chunk_kembali_identik`; 100 MB: `file_100_mb_identik_dengan_memori_tetap`
- [x] Chunk dipotong, ditukar, dihilangkan, atau ditambah: `ulah_27_memotong_menukar_menghilangkan_atau_menambah_chunk`
- [x] Pemegang kunci file tidak bisa menukar isinya: `ulah_28_menukar_isi_file_memakai_kunci_file_yang_bocor`
- [x] `../../.zshrc` menjadi `zshrc`: `ulah_29_nama_file_yang_mencoba_keluar_folder`
- [x] Memori tidak naik seiring ukuran file: `file_100_mb_identik_dengan_memori_tetap` (puncaknya 327.696 byte untuk 1 MB maupun 100 MB)
- [ ] Bukti pendek untuk invarian 5. *Tempatnya di [bukti.md](bukti.md).*

## Tahap 5. Relay dan CLI di satu Mac

- [x] `clip --profile b send "halo"` masuk ke clipboard lewat `watch`: `send_di_b_masuk_ke_clipboard_lewat_watch_di_a`. *Test-nya memakai clipboard tiruan; clipboard Mac sungguhan dicoba sekali dengan tangan, dua arah.*
- [x] Profil offline menerima semua secara urut: `profil_offline_menerima_semua_secara_urut`
- [x] Satu amplop rusak tidak menghalangi berikutnya: `amplop_rusak_tidak_menghalangi_yang_di_belakangnya`
- [x] Daftar yang terlambat hanya menahan item yang membutuhkannya: `ulah_21_menyembunyikan_daftar_baru_sambil_meneruskan_item_yang_memakainya`
- [x] Item pertama dari perangkat baru langsung diterima: `item_pertama_dari_perangkat_baru_langsung_diterima`
- [x] `kill -9` tidak menghasilkan item ganda atau nomor mundur: `kill_9_di_tengah_pengiriman`, `kill_9_di_tengah_penerimaan`
- [x] File 100 MB lewat relay identik: `file_100_mb_lewat_relay_identik`
- [x] Unggahan putus tidak menyisakan apa pun: `unggahan_putus_tidak_menyisakan_apa_pun`
- [x] Kuota penuh: `kuota_penuh_menolak_yang_baru_dan_menjaga_yang_lama`
- [x] `clip revoke` berlaku mulai item berikutnya: `pencabutan_berlaku_mulai_item_berikutnya`
- [x] Log relay tidak memuat rahasia: `log_relay_tidak_memuat_rahasia`, di tingkat log paling rinci

## Tahap 6. Relay jahat

- [x] Semua baris tabel punya test otomatis yang lulus: 34 test di [serangan.md](serangan.md)
- [x] Setiap pertahanan yang dimatikan membuat minimal satu test gagal: 58 dari 58, di [pertahanan.md](pertahanan.md)
- [x] Fuzzing semalaman tanpa crash: 8 jam per target pada 30 Desember 2026, 777 juta input. *`baca` 494 juta, `buka` 263 juta, `terinfeksi` 13 juta, `pairing` 6 juta, dan `state` 357 ribu. Satu input `state` adalah rangkaian sampai 40 kejadian lengkap dengan enkripsinya, jadi jumlahnya paling sedikit.*
- [x] Threat model diperbarui dengan temuan dari tahap ini: README, bagian "Temuan selama Tahap 6"

Satu langkah di laporan tidak punya kotak, tetapi tetap penting: minta satu orang lain membaca bagian Protokol dan mencoba mematahkannya.

## Tahap 7. PWA dan pemasangan di internet

Sejak 29 Desember 2026, relay terpasang di Fly.io dan PWA di <https://zuyan012.github.io/E2EE/>. Lewat internet, `clip` sudah dicoba dengan teks dan file 25 MB dua arah, sambungan yang diam 65 detik, mesin yang dinyalakan ulang, dan pencabutan. PWA-nya dicoba dari Chromium desktop: pairing, teks dua arah, CSP, dan pencabutan; sisanya sudah dicoba di komputer sendiri. iPhone dan MatePad sudah bergabung lewat kamera, dan keduanya mengirim ke clipboard Mac dengan satu ketukan.

- [x] Satu ketukan di MatePad: teks masuk ke clipboard Mac. Dicoba di MatePad pada 29 Desember 2026.
- [x] Satu ketukan "Salin" di iPhone: teks dari Mac bisa ditempel di aplikasi lain. Dicoba di iPhone pada 29 Desember 2026.
- [x] PWA yang ditutup semalaman menerima seluruh antrean saat dibuka: sepuluh teks yang dikirim pukul 23.41 pada 29 Desember 2026 sampai lengkap di iPhone dan MatePad keesokan paginya.
- [ ] File 25 MB dua arah, memori WASM tidak membesar. *Di Chromium hash-nya identik dan memori WASM naik dari 1,4 MB ke 1,6 MB. Dari Mac ke iPhone dan MatePad, file 25 MB sampai tanpa aplikasinya memuat ulang. Dari ponsel ke Mac belum dicoba.*
- [x] Relay dinyalakan ulang, antrean dan daftarnya masih ada: `sqlite_bertahan_setelah_dinyalakan_ulang`, dan dicoba juga di Fly.io
- [x] Blob yang tidak diklaim hilang setelah 15 menit: `blob_tak_diklaim_hilang_setelah_15_menit`
- [x] Koneksi ke host selain relay diblokir CSP: dicoba di Chromium untuk `fetch`, gambar, dan skrip sisipan. *Host PWA sendiri tetap boleh, karena WASM diambil dari sana.*
- [x] README memuat threat model dan empat batasnya

## Sesudah Tahap 7

Tidak diminta versi pertama. Rancangannya di [clip berjalan sendiri di Mac](superpowers/specs/2026-12-30-clip-otomatis-design.md).

- [x] Menerima tanpa terminal: `on_memasang_layanan_yang_menerima_saja`, `latar_belakang_memberi_tahu_tanpa_membocorkan_isi`, dan dicoba sekali dengan launchd sungguhan
- [x] Mengirim yang disalin, kecuali yang rahasia dan yang baru diterima: `yang_disalin_di_mac_sampai_ke_ponsel`, `salinan_bertanda_rahasia_tidak_boleh_dikirim`, `tanda_rahasia_yang_menyusul_tetap_dihormati`
- [ ] Dipakai sehari-hari di Mac-mu: notifikasinya tampil, dan file masuk ke Downloads setelah diizinkan. *Belum dicoba.*
