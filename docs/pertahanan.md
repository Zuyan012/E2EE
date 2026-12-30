| Pertahanan yang dimatikan | Ketahuan oleh | Test yang gagal |
| --- | --- | --- |
| Tanda tangan item | relay jahat | `ulah_02_mengubah_satu_bit_di_posisi_mana_pun`, `ulah_08_perangkat_sah_menyamar_sebagai_perangkat_lain`, `ulah_10_amplop_palsu_bernomor_raksasa`, `ulah_11_tantangan_login_berisi_item_palsu` |
| Pengirim harus ada di daftar lokal | relay jahat | `ulah_02_mengubah_satu_bit_di_posisi_mana_pun`, `ulah_07_mengirim_amplop_dari_perangkat_asing`, `ulah_20_perangkat_yang_dicabut_membaca_atau_mengirim`, `ulah_21_menyembunyikan_daftar_baru_sambil_meneruskan_item_yang_memakainya`, `ulah_23_perangkat_sah_mengaku_memakai_versi_daftar_yang_tidak_ada`, `ulah_24_menahan_item_sampai_pengirimnya_dicabut` |
| Nomor urut | relay jahat | `ulah_04_mengirim_ulang_amplop_lama`, `ulah_05_menukar_urutan_dua_amplop` |
| State berubah hanya setelah tanda tangan lolos | relay jahat | `ulah_02_mengubah_satu_bit_di_posisi_mana_pun`, `ulah_05_menukar_urutan_dua_amplop`, `ulah_06_membuang_amplop`, `ulah_08_perangkat_sah_menyamar_sebagai_perangkat_lain`, `ulah_10_amplop_palsu_bernomor_raksasa`, `ulah_21_menyembunyikan_daftar_baru_sambil_meneruskan_item_yang_memakainya` |
| Lompatan nomor urut | relay jahat | `ulah_05_menukar_urutan_dua_amplop`, `ulah_06_membuang_amplop` |
| Item pertama adalah titik awal | test unit | `item_pertama_dari_pengirim_baru_adalah_titik_awal` |
| Pengirim masuk AAD (kunci dan isi) | relay jahat | `ulah_09_perangkat_sah_mengaku_menulis_item_milik_perangkat_lain` |
| AAD di bungkusan kunci saja | relay jahat | `ulah_09_perangkat_sah_mengaku_menulis_item_milik_perangkat_lain` |
| AAD di isi saja | test unit | `slot_penerima_terikat_ke_isi` |
| Padding 256 byte | relay jahat | `ulah_01_mengintip_isi_amplop` |
| Byte sisa ditolak | test unit | `dipotong_atau_ditambah_ditolak`, `semua_tipe_bolak_balik` |
| verify_strict | test unit | `public_key_berorde_kecil_tidak_bisa_menandatangani_apa_pun` |
| Domain di tanda tangan | relay jahat | `ulah_11_tantangan_login_berisi_item_palsu` |
| Panjang host di pesan login | relay jahat | `ulah_11_tantangan_login_berisi_item_palsu` |
| Batas ukuran jawaban relay | relay jahat | `ulah_31_membanjiri_klien_dengan_amplop_besar` |
| Rahasia QR (psk) | relay jahat | `ulah_12_ikut_pairing_tanpa_melihat_qr`, `ulah_17_mendaftarkan_public_key_milik_perangkat_lain` |
| Nomor ruang di prologue | relay jahat | `ulah_13_memindahkan_pairing_ke_ruang_lain`, `ulah_17_mendaftarkan_public_key_milik_perangkat_lain` |
| Public key pairing di QR | relay jahat | `ulah_14_menyamar_sebagai_mac_memakai_foto_qr` |
| Kode 6 digit | relay jahat | `ulah_15_masuk_duluan_memakai_foto_qr`, `ulah_16_memakai_qr_dua_kali_atau_terlambat_atau_dengan_kode_salah` |
| QR berlaku dua menit | relay jahat | `ulah_16_memakai_qr_dua_kali_atau_terlambat_atau_dengan_kode_salah` |
| Tanda tangan perkenalan | relay jahat | `ulah_17_mendaftarkan_public_key_milik_perangkat_lain` |
| Public key X25519 harus bisa dipakai | test unit | `public_key_yang_tidak_bisa_dipakai_ditolak` |
| Versi daftar harus naik | relay jahat | `ulah_18_memutar_ulang_daftar_perangkat_lama` |
| Daftar harus dari Mac | relay jahat | `ulah_19_mengirim_daftar_dari_selain_mac` |
| Tanda tangan daftar | relay jahat | `ulah_19_mengirim_daftar_dari_selain_mac`, `ulah_25_memberi_daftar_perangkat_yang_rusak` |
| Identitas Mac disematkan | test unit | `daftar_yang_tidak_konsisten_ditolak` |
| Kunci di daftar harus unik | test unit | `daftar_dengan_isi_dobel_tidak_bisa_dibuat_atau_dibaca` |
| Daftar tertinggal masuk kotak tunggu | relay jahat | `ulah_20_perangkat_yang_dicabut_membaca_atau_mengirim`, `ulah_21_menyembunyikan_daftar_baru_sambil_meneruskan_item_yang_memakainya`, `ulah_22_menahan_kabar_pencabutan_dari_satu_perangkat`, `ulah_23_perangkat_sah_mengaku_memakai_versi_daftar_yang_tidak_ada`, `ulah_24_menahan_item_sampai_pengirimnya_dicabut` |
| Kotak tunggu paling banyak 10 | test unit | `kotak_tunggu_paling_banyak_10_amplop` |
| Amplop tertahan tidak bisa digandakan | test unit | `amplop_tertahan_tidak_bisa_digandakan_untuk_memenuhi_kotak` |
| Berhenti mengirim selama ada yang tertahan | relay jahat | `ulah_20_perangkat_yang_dicabut_membaca_atau_mengirim`, `ulah_22_menahan_kabar_pencabutan_dari_satu_perangkat`, `ulah_23_perangkat_sah_mengaku_memakai_versi_daftar_yang_tidak_ada` |
| Mac menolak klaim di atas miliknya | relay jahat | `ulah_23_perangkat_sah_mengaku_memakai_versi_daftar_yang_tidak_ada` |
| Klaim gugur bersama pengakunya | relay jahat | `ulah_23_perangkat_sah_mengaku_memakai_versi_daftar_yang_tidak_ada` |
| Kotak keluar dibatalkan saat pencabutan | test unit | `hanya_mac_yang_bisa_mengubah_daftar`, `kotak_keluar_untuk_perangkat_yang_dicabut_dibatalkan` |
| Jeda 60 detik setelah daftar ditolak | relay jahat | `ulah_25_memberi_daftar_perangkat_yang_rusak` |
| Setiap amplop di-ack | relay jahat | `ulah_02_mengubah_satu_bit_di_posisi_mana_pun`, `ulah_03_memotong_atau_menambah_byte`, `ulah_04_mengirim_ulang_amplop_lama`, `ulah_05_menukar_urutan_dua_amplop`, `ulah_07_mengirim_amplop_dari_perangkat_asing`, `ulah_08_perangkat_sah_menyamar_sebagai_perangkat_lain`, dan 10 lagi |
| Nomor chunk di STREAM | relay jahat | `ulah_27_memotong_menukar_menghilangkan_atau_menambah_chunk` |
| Hash di manifest | relay jahat | `ulah_28_menukar_isi_file_memakai_kunci_file_yang_bocor` |
| Ukuran akhir file | test unit | `pemegang_kunci_file_tidak_bisa_menukar_isinya`, `ukuran_palsu_di_manifest_ditolak` |
| safe_name | relay jahat | `ulah_29_nama_file_yang_mencoba_keluar_folder` |
| File lama tidak tertimpa | test unit | `nama_yang_sudah_ada_tidak_tertimpa` |
| Unggahan putus dihapus | relay jahat | `ulah_32_memutus_unggahan_file_di_tengah_jalan` |
| ID blob tidak bisa ditimpa | relay jahat | `ulah_33_mengunggah_ke_id_blob_yang_sudah_dipakai` |
| State yang tidak berubah tidak ditulis | test unit | `item_yang_ditolak_tidak_menulis_ke_disk` |
| Tantangan login tertua mengalah | test unit | `memori::banjir_tantangan_tidak_menghalangi_login`, `sqlite::banjir_tantangan_tidak_menghalangi_login` |
| Kuota dipesan di awal | relay jahat | `ulah_34_mengunggah_terus_sampai_kuota_penuh` |
| Otomatis: salinan rahasia dilewati | test unit | `salinan_bertanda_rahasia_tidak_boleh_dikirim` |
| Otomatis: tanda rahasia yang menyusul | test unit | `tanda_rahasia_yang_menyusul_tetap_dihormati`, `isi_yang_berganti_selagi_dibaca_tidak_dipercaya` |
| Otomatis: yang diterima tidak dipantulkan | test unit | `yang_baru_diterima_tidak_dikirim_balik`, `tulisan_yang_gagal_dicoba_lagi_dan_tidak_dipantulkan`, `yang_disalin_di_mac_sampai_ke_ponsel` |
| Otomatis: isi lama tidak terkirim | test unit | `isi_yang_sudah_ada_sebelum_menyala_tidak_dikirim` |
| Otomatis: isi yang berganti selagi dibaca | test unit | `isi_yang_berganti_selagi_dibaca_tidak_dipercaya` |
| Otomatis: clipboard kosong ditunggu isinya | test unit | `clipboard_yang_masih_kosong_ditunggu_isinya` |
| Otomatis: notifikasi tanpa nama file | test unit | `latar_belakang_memberi_tahu_tanpa_membocorkan_isi` |
| Otomatis: notifikasi dibatasi | test unit | `banjir_pesan_tidak_menjadi_banjir_proses` |
| Otomatis: login ditolak tidak mematikan | test unit | `login_yang_ditolak_tidak_mematikan_latar_belakang` |
| Otomatis: folder unduhan tidak disentuh dini | test unit | `folder_unduhan_tidak_disentuh_sebelum_ada_file` |
| Otomatis: nama folder aman di plist | test unit | `on_lagi_mengganti_pilihan_yang_lama`, `on_memasang_layanan_yang_menerima_saja` |
| Otomatis: layanan gagal tidak ditinggalkan | test unit | `penolakan_launchd_disampaikan_dan_tidak_meninggalkan_sisa` |
