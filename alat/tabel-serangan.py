#!/usr/bin/env python3
"""Isi kolom "Test-mu" di tabel serangan pada laporan dengan nama test yang benar-benar ada.

Gagal kalau ada baris tanpa test, atau test tanpa baris.
"""

import pathlib
import re
import sys

ROOT = pathlib.Path(__file__).resolve().parent.parent
REPORT = (ROOT / "docs/laporan/laporan-rancangan.md").read_text()
FILES = ["crates/clip-evil/tests/serangan.rs", "crates/clip-evil/tests/banjir.rs"]

section = REPORT[REPORT.index("## Uji serangan"):REPORT.index("## Risiko, keputusan terbuka, dan sumber")]
rows = [line for line in section.splitlines() if line.startswith("| ") and line.rstrip().endswith("| Belum ada |")]

tests = {}
for name in FILES:
    for number, line in enumerate((ROOT / name).read_text().splitlines(), 1):
        found = re.match(r"fn (ulah_(\d\d)_\w+)\(", line)
        if found:
            tests[int(found[2])] = (found[1], name, number)

if sorted(tests) != list(range(1, len(rows) + 1)):
    sys.exit(f"{len(rows)} baris di laporan, tetapi nomor test-nya {sorted(tests)}")

out = [
    "# Uji serangan",
    "",
    "Tabel ini disalin dari laporan oleh `alat/tabel-serangan.py`, dengan kolom terakhir diisi nama test-nya.",
    "Jalankan semuanya dengan `cargo test -p clip-evil`. Bukti bahwa test-nya bisa gagal ada di",
    "[pertahanan.md](pertahanan.md).",
    "",
    "| No | Ulah | Yang menahannya | Hasil yang benar | Test |",
    "| --- | --- | --- | --- | --- |",
]
for n, row in enumerate(rows, 1):
    cells = [c.strip() for c in row.strip().strip("|").split("|")][:3]
    name, path, line = tests[n]
    out.append(f"| {n} | {' | '.join(cells)} | [`{name}`](../{path}#L{line}) |")
(ROOT / "docs/serangan.md").write_text("\n".join(out) + "\n")
print(f"{len(rows)} baris, semuanya punya test")
