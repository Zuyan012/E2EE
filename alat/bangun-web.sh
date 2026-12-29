#!/bin/sh
# Bangun PWA menjadi folder statis yang siap diunggah.
#
#   sh alat/bangun-web.sh https://relay.example          hasilnya di dist/
#   sh alat/bangun-web.sh http://127.0.0.1:8787 folder   untuk mencoba di komputer sendiri
set -eu

RELAY="${1:-}"
OUT="${2:-dist}"
case "$RELAY" in
  https://*/* | http://*/* | *[!a-z0-9.:/-]*) echo "alamat relay tidak boleh punya jalur atau karakter lain: $RELAY" >&2; exit 1 ;;
  https://?* | http://127.0.0.1:* | http://localhost:*) ;;
  *) echo "pakai: sh alat/bangun-web.sh https://alamat-relay [folder]" >&2; exit 1 ;;
esac

cd "$(dirname "$0")/.."
WANT=$(sed -n 's/^wasm-bindgen = "=\(.*\)"$/\1/p' crates/clip-web/Cargo.toml)
HAVE=$(wasm-bindgen --version 2>/dev/null | cut -d' ' -f2 || true)
if [ "$HAVE" != "$WANT" ]; then
  echo "butuh wasm-bindgen-cli $WANT (yang ada: ${HAVE:-tidak ada}). Pasang dengan:" >&2
  echo "  cargo install wasm-bindgen-cli --version $WANT --locked" >&2
  exit 1
fi

# Pesan panic menyimpan jalur kode sumber dependensi, jadi folder rumah disamarkan.
CARGO_ENCODED_RUSTFLAGS="--remap-path-prefix=$HOME=/rumah" \
  cargo build --locked -p clip-web --target wasm32-unknown-unknown --profile wasm
rm -rf "$OUT/wasm"
mkdir -p "$OUT"
wasm-bindgen --target web --no-typescript --remove-name-section --remove-producers-section --out-dir "$OUT/wasm" target/wasm32-unknown-unknown/wasm/clip_web.wasm

WWW=crates/clip-web/www
cp "$WWW"/*.js "$WWW"/*.css "$WWW"/*.png "$WWW"/*.webmanifest "$OUT/"
sed "s|__RELAY__|$RELAY|g" "$WWW/index.html" > "$OUT/index.html"
sed "s|__RELAY__|$RELAY|g" "$WWW/config.js" > "$OUT/config.js"

# Cloudflare Pages dan Netlify membaca berkas ini. Di GitHub Pages yang berlaku hanya CSP di
# index.html, yang tidak bisa melarang halaman ini dibingkai situs lain.
CSP=$(sed -n 's/.*http-equiv="Content-Security-Policy" content="\([^"]*\)".*/\1/p' "$OUT/index.html")
cat > "$OUT/_headers" <<HEADERS
/*
  Content-Security-Policy: $CSP; frame-ancestors 'none'
  X-Content-Type-Options: nosniff
  Referrer-Policy: no-referrer
  Permissions-Policy: camera=(self), clipboard-read=(self), clipboard-write=(self), microphone=(), geolocation=()
  Cache-Control: no-cache
HEADERS

# Folder ini akan dibaca siapa saja, dan jalur folder rumah biasanya memuat nama pemiliknya.
if grep -rqF "$HOME" "$OUT"; then
  echo "hasilnya memuat $HOME; jangan diunggah:" >&2
  grep -rlF "$HOME" "$OUT" >&2
  exit 1
fi

echo "selesai: $OUT/ untuk relay $RELAY"
wc -c "$OUT"/wasm/*.wasm "$OUT"/*.js | tail -20
