#!/bin/sh
# Jalankan semua target fuzz bersamaan.
#
#   sh alat/fuzz.sh 60        satu menit per target
#   sh alat/fuzz.sh 28800     semalaman (8 jam), seperti yang diminta laporan
#
# Butuh `rustup toolchain install nightly` dan `cargo install cargo-fuzz`.
set -eu
SECS="${1:?pakai: sh alat/fuzz.sh DETIK}"
cd "$(dirname "$0")/.."
cargo run -q -p clip-core --example benih -- fuzz/corpus
cargo +nightly fuzz build

mkdir -p fuzz/log
for target in baca buka terinfeksi state pairing; do
  nice -n 10 cargo +nightly fuzz run "$target" -- -max_total_time="$SECS" -max_len=4096 -rss_limit_mb=1024 -print_final_stats=1 \
    > "fuzz/log/$target.txt" 2>&1 &
  eval "pid_$target=$!"
done
bad=0
for target in baca buka terinfeksi state pairing; do
  eval "wait \$pid_$target" && result="tanpa crash" || { result="CRASH, lihat fuzz/log/$target.txt"; bad=1; }
  runs=$(sed -n 's/^stat::number_of_executed_units: *//p' "fuzz/log/$target.txt")
  printf '%-12s %14s input, %s\n' "$target" "${runs:-?}" "$result"
done
exit "$bad"
