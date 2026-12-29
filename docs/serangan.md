# Uji serangan

Tabel ini disalin dari laporan oleh `alat/tabel-serangan.py`, dengan kolom terakhir diisi nama test-nya.
Jalankan semuanya dengan `cargo test -p clip-evil`. Bukti bahwa test-nya bisa gagal ada di
[pertahanan.md](pertahanan.md).

| No | Ulah | Yang menahannya | Hasil yang benar | Test |
| --- | --- | --- | --- | --- |
| 1 | Mengintip isi amplop | Enkripsi dan padding | Teks asli tidak muncul. Teks 6 dan 200 huruf berukuran sama. | [`ulah_01_mengintip_isi_amplop`](../crates/clip-evil/tests/serangan.rs#L46) |
| 2 | Mengubah satu bit di posisi mana pun | Tanda tangan | Ditolak | [`ulah_02_mengubah_satu_bit_di_posisi_mana_pun`](../crates/clip-evil/tests/serangan.rs#L70) |
| 3 | Memotong atau menambah byte | Tanda tangan dan cek byte sisa | Ditolak | [`ulah_03_memotong_atau_menambah_byte`](../crates/clip-evil/tests/serangan.rs#L92) |
| 4 | Mengirim ulang amplop lama | Nomor urut | Ditolak sebagai replay | [`ulah_04_mengirim_ulang_amplop_lama`](../crates/clip-evil/tests/serangan.rs#L106) |
| 5 | Menukar urutan dua amplop | Nomor urut | Yang lebih lama ditolak | [`ulah_05_menukar_urutan_dua_amplop`](../crates/clip-evil/tests/serangan.rs#L122) |
| 6 | Membuang amplop | Lompatan nomor urut | Penerima tahu berapa yang hilang | [`ulah_06_membuang_amplop`](../crates/clip-evil/tests/serangan.rs#L136) |
| 7 | Mengirim amplop dari perangkat asing | Daftar perangkat lokal | Ditolak | [`ulah_07_mengirim_amplop_dari_perangkat_asing`](../crates/clip-evil/tests/serangan.rs#L148) |
| 8 | Perangkat sah menyamar sebagai perangkat lain | Tanda tangan per perangkat | Ditolak | [`ulah_08_perangkat_sah_menyamar_sebagai_perangkat_lain`](../crates/clip-evil/tests/serangan.rs#L161) |
| 9 | Perangkat sah mengaku menulis item milik perangkat lain | Pengirim ikut masuk AAD | Ditolak | [`ulah_09_perangkat_sah_mengaku_menulis_item_milik_perangkat_lain`](../crates/clip-evil/tests/serangan.rs#L173) |
| 10 | Amplop palsu bernomor raksasa | State berubah setelah tanda tangan lolos | Pengirim asli tetap diterima | [`ulah_10_amplop_palsu_bernomor_raksasa`](../crates/clip-evil/tests/serangan.rs#L187) |
| 11 | Tantangan login berisi item palsu | Domain dan panjang tetap | Tanda tangannya tidak berlaku untuk item | [`ulah_11_tantangan_login_berisi_item_palsu`](../crates/clip-evil/tests/serangan.rs#L200) |
| 12 | Ikut pairing tanpa melihat QR | Rahasia 256 bit di handshake | Handshake gagal | [`ulah_12_ikut_pairing_tanpa_melihat_qr`](../crates/clip-evil/tests/serangan.rs#L285) |
| 13 | Memindahkan pairing ke ruang lain | Nomor ruang di prologue | Handshake gagal | [`ulah_13_memindahkan_pairing_ke_ruang_lain`](../crates/clip-evil/tests/serangan.rs#L315) |
| 14 | Menyamar sebagai Mac memakai foto QR | Public key pairing di QR | Handshake gagal, dan perangkat baru tidak menampilkan kode | [`ulah_14_menyamar_sebagai_mac_memakai_foto_qr`](../crates/clip-evil/tests/serangan.rs#L335) |
| 15 | Masuk duluan memakai foto QR | Kode 6 digit acak | Ditolak, kecuali tebakan yang peluangnya satu per sejuta | [`ulah_15_masuk_duluan_memakai_foto_qr`](../crates/clip-evil/tests/serangan.rs#L368) |
| 16 | Memakai QR dua kali, setelah 2 menit, atau dengan kode salah | Satu percobaan per QR | Mac menolak dan meminta QR baru | [`ulah_16_memakai_qr_dua_kali_atau_terlambat_atau_dengan_kode_salah`](../crates/clip-evil/tests/serangan.rs#L384) |
| 17 | Mendaftarkan public key milik perangkat lain | Tanda tangan atas hash handshake | Ditolak | [`ulah_17_mendaftarkan_public_key_milik_perangkat_lain`](../crates/clip-evil/tests/serangan.rs#L425) |
| 18 | Memutar ulang daftar perangkat lama | Versi daftar | Ditolak | [`ulah_18_memutar_ulang_daftar_perangkat_lama`](../crates/clip-evil/tests/serangan.rs#L461) |
| 19 | Mengirim daftar dari selain Mac | Pengirim daftar harus Mac | Ditolak | [`ulah_19_mengirim_daftar_dari_selain_mac`](../crates/clip-evil/tests/serangan.rs#L476) |
| 20 | Perangkat yang dicabut membaca atau mengirim | Daftar penerima dan daftar perangkat | Keduanya gagal | [`ulah_20_perangkat_yang_dicabut_membaca_atau_mengirim`](../crates/clip-evil/tests/serangan.rs#L505) |
| 21 | Menyembunyikan daftar baru sambil meneruskan item yang memakainya | Kotak tunggu, dan ack untuk semua hasil | Item lain tetap sampai. Yang tertahan terbuka berurutan setelah daftarnya datang. | [`ulah_21_menyembunyikan_daftar_baru_sambil_meneruskan_item_yang_memakainya`](../crates/clip-evil/tests/serangan.rs#L539) |
| 22 | Menahan kabar pencabutan dari satu perangkat | Versi daftar di setiap amplop | Perangkat itu berhenti mengirim begitu menerima satu item dengan versi baru | [`ulah_22_menahan_kabar_pencabutan_dari_satu_perangkat`](../crates/clip-evil/tests/serangan.rs#L562) |
| 23 | Perangkat sah mengaku memakai versi daftar yang tidak ada | Klaim dicatat per pengirim | Mac menolaknya. Perangkat lain berhenti mengirim hanya sampai pengaku itu dicabut. | [`ulah_23_perangkat_sah_mengaku_memakai_versi_daftar_yang_tidak_ada`](../crates/clip-evil/tests/serangan.rs#L579) |
| 24 | Menahan item sampai pengirimnya dicabut | Kotak tunggu diproses ulang dari awal | Ditolak | [`ulah_24_menahan_item_sampai_pengirimnya_dicabut`](../crates/clip-evil/tests/serangan.rs#L608) |
| 25 | Memberi daftar perangkat yang rusak | Jalur daftar terpisah dari antrean | Daftar ditolak, item tetap sampai | [`ulah_25_memberi_daftar_perangkat_yang_rusak`](../crates/clip-evil/tests/serangan.rs#L631) |
| 26 | Menaruh amplop rusak di depan antrean | Amplop yang ditolak tetap di-ack | Amplop berikutnya tetap sampai | [`ulah_26_menaruh_amplop_rusak_di_depan_antrean`](../crates/clip-evil/tests/serangan.rs#L652) |
| 27 | Memotong, menukar, menghilangkan, atau menambah chunk | Pola STREAM | Ditolak, file tidak muncul | [`ulah_27_memotong_menukar_menghilangkan_atau_menambah_chunk`](../crates/clip-evil/tests/serangan.rs#L671) |
| 28 | Menukar isi file memakai kunci file yang bocor | Hash di manifest | Ditolak | [`ulah_28_menukar_isi_file_memakai_kunci_file_yang_bocor`](../crates/clip-evil/tests/serangan.rs#L699) |
| 29 | Nama file `../../.zshrc` | `safe_name` | Tersimpan sebagai `zshrc` di folder unduhan | [`ulah_29_nama_file_yang_mencoba_keluar_folder`](../crates/clip-evil/tests/serangan.rs#L722) |
| 30 | 60.000 input acak ke semua fungsi baca | `Reader` yang memeriksa panjang | Tidak ada panic, semuanya ditolak | [`ulah_30_input_acak_ke_semua_fungsi_baca`](../crates/clip-evil/tests/serangan.rs#L748) |
| 31 | Membanjiri klien dengan amplop besar | Batas 128 KiB dan pembacaan satu per satu | Memori klien tetap datar | [`ulah_31_membanjiri_klien_dengan_amplop_besar`](../crates/clip-evil/tests/banjir.rs#L56) |
| 32 | Memutus unggahan file di tengah jalan | File sementara, dicatat setelah utuh | Tidak ada sisa di disk relay | [`ulah_32_memutus_unggahan_file_di_tengah_jalan`](../crates/clip-evil/tests/serangan.rs#L788) |
| 33 | Mengunggah ke ID blob yang sudah dipakai | Relay menolak ID yang sudah ada | File lama tidak berubah | [`ulah_33_mengunggah_ke_id_blob_yang_sudah_dipakai`](../crates/clip-evil/tests/serangan.rs#L800) |
| 34 | Mengunggah terus sampai kuota penuh | Kuota dipesan sebelum byte pertama | Unggahan baru ditolak, file lama tetap bisa diunduh | [`ulah_34_mengunggah_terus_sampai_kuota_penuh`](../crates/clip-evil/tests/serangan.rs#L816) |
