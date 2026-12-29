#!/usr/bin/env python3
"""Gambar ikon PWA tanpa pustaka tambahan: papan klip di atas latar biru."""

import pathlib
import struct
import zlib

OUT = pathlib.Path(__file__).resolve().parent.parent / "crates/clip-web/www"
BLUE, PAPER, INK, METAL = (29, 95, 191), (255, 255, 255), (29, 95, 191), (210, 224, 245)


def rounded(x, y, left, top, right, bottom, r):
    """Jarak bertanda ke persegi bersudut bulat: negatif berarti di dalam."""
    dx = max(left + r - x, x - (right - r), 0)
    dy = max(top + r - y, y - (bottom - r), 0)
    inside = min(max(left + r - x, x - (right - r)), 0) if dx == dy == 0 else 0
    return (dx * dx + dy * dy) ** 0.5 - r + inside


def color(x, y):
    """Warna di koordinat 0..1. Lapisan yang belakangan menutupi yang duluan."""
    layers = [
        (rounded(x, y, 0.26, 0.24, 0.74, 0.82, 0.05), PAPER),
        (rounded(x, y, 0.38, 0.17, 0.62, 0.30, 0.04), METAL),
        (rounded(x, y, 0.35, 0.42, 0.65, 0.47, 0.02), INK),
        (rounded(x, y, 0.35, 0.54, 0.65, 0.59, 0.02), INK),
        (rounded(x, y, 0.35, 0.66, 0.54, 0.71, 0.02), INK),
    ]
    out = BLUE
    for distance, paint in layers:
        if distance < 0:
            out = paint
    return out


def png(size):
    rows = []
    for py in range(size):
        row = bytearray([0])
        for px in range(size):
            # Empat contoh per piksel supaya tepinya halus.
            samples = [color((px + a) / size, (py + b) / size) for a in (0.25, 0.75) for b in (0.25, 0.75)]
            row += bytes(sum(s[c] for s in samples) // 4 for c in range(3))
        rows.append(bytes(row))

    def chunk(kind, data):
        body = kind + data
        return struct.pack(">I", len(data)) + body + struct.pack(">I", zlib.crc32(body))

    head = struct.pack(">IIBBBBB", size, size, 8, 2, 0, 0, 0)
    return b"\x89PNG\r\n\x1a\n" + chunk(b"IHDR", head) + chunk(b"IDAT", zlib.compress(b"".join(rows), 9)) + chunk(b"IEND", b"")


for size in (180, 192, 512):
    (OUT / f"icon-{size}.png").write_bytes(png(size))
    print(f"icon-{size}.png")
