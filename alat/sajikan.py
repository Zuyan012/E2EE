#!/usr/bin/env python3
"""Sajikan folder statis di komputer sendiri, dengan header dari berkas `_headers`.

    python3 alat/sajikan.py [folder] [port]      bawaan: dist 8000

Hanya untuk mencoba. Dengan ini CSP yang diuji sama dengan yang dikirim hosting.
"""

import http.server
import pathlib
import sys

FOLDER = pathlib.Path(sys.argv[1] if len(sys.argv) > 1 else "dist").resolve()
PORT = int(sys.argv[2]) if len(sys.argv) > 2 else 8000


def extra_headers():
    path = FOLDER / "_headers"
    lines = path.read_text().splitlines()[1:] if path.exists() else []
    return [tuple(part.strip() for part in line.split(":", 1)) for line in lines if ":" in line]


class Handler(http.server.SimpleHTTPRequestHandler):
    extensions_map = {
        **http.server.SimpleHTTPRequestHandler.extensions_map,
        ".js": "text/javascript",
        ".wasm": "application/wasm",
        ".webmanifest": "application/manifest+json",
    }

    def __init__(self, *args, **kwargs):
        super().__init__(*args, directory=str(FOLDER), **kwargs)

    def end_headers(self):
        for name, value in extra_headers():
            self.send_header(name, value)
        super().end_headers()


print(f"http://127.0.0.1:{PORT} menyajikan {FOLDER}")
http.server.ThreadingHTTPServer(("127.0.0.1", PORT), Handler).serve_forever()
