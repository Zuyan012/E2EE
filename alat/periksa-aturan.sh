#!/bin/sh
# Periksa aturan di tabel "Pembagian crate" pada laporan. Aturan yang hanya ditulis di dokumen
# cepat dilanggar tanpa sengaja.
set -u
cd "$(dirname "$0")/.."
bad=0

gagal() { echo "GAGAL: $1" >&2; bad=1; }

# Dependensi biasa (bukan untuk test) dari satu crate, langsung maupun tidak. Kalau cargo gagal,
# pemeriksaannya ikut gagal; jangan pernah lulus karena tidak sempat memeriksa.
dependensi() {
  tree=$(cargo tree --locked -p "$1" -e normal --prefix none) || { echo "cargo tree gagal untuk $1" >&2; exit 2; }
  [ -n "$tree" ] || { echo "daftar dependensi $1 kosong" >&2; exit 2; }
}
punya() { printf '%s\n' "$tree" | cut -d' ' -f1 | grep -qx "$1"; }

dependensi clip-core
punya hpke || { echo "clip-core seharusnya memakai hpke; pemeriksa ini salah baca" >&2; exit 2; }
for crate in axum arboard tokio ureq rusqlite; do
  punya "$crate" && gagal "clip-core memakai $crate"
done

for crate in clip-relay clip-web clip-evil; do
  dependensi "$crate"
  punya arboard && gagal "$crate memakai arboard"
done

for toml in crates/*/Cargo.toml; do
  case "$toml" in
    crates/hpke-latihan/*) ;;
    *) grep -q 'hpke-latihan' "$toml" && gagal "$toml memakai hpke-latihan" ;;
  esac
  case "$toml" in
    crates/clip-web/*) grep -q 'wasm_js' "$toml" || gagal "clip-web tidak menyalakan wasm_js" ;;
    *) grep -q 'wasm_js' "$toml" && gagal "$toml menyalakan wasm_js" ;;
  esac
done

grep -rl 'arboard::' crates/*/src | grep -v 'crates/clip-cli/src/clipboard.rs' && gagal "arboard disebut di luar clipboard.rs"

# Relay hanya boleh membaca header dan memeriksa login: tidak ada dekripsi maupun kunci privat.
grep -nE 'clip_core::(item|pairing|state|file|pad)|\.decrypt\(|Identity' crates/clip-relay/src/*.rs \
  && gagal "relay memakai lebih dari header dan login"

# Halaman PWA tidak boleh memuat apa pun dari pihak ketiga.
grep -nE '(src|href)="(https?:)?//' crates/clip-web/www/index.html && gagal "halaman PWA memuat sumber luar"

[ "$bad" = 0 ] && echo "semua aturan crate dipatuhi"
exit "$bad"
