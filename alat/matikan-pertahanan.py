#!/usr/bin/env python3
"""Matikan pertahanan satu per satu, lalu pastikan ada test yang gagal.

Test yang tetap hijau setelah pertahanannya dicabut berarti tidak menguji apa pun. Skrip ini
bekerja di salinan kode (di folder sementara), jadi kode aslinya tidak pernah disentuh.

    python3 alat/matikan-pertahanan.py                 semua pertahanan
    python3 alat/matikan-pertahanan.py --hanya kode    yang namanya memuat "kode"
    python3 alat/matikan-pertahanan.py --tulis docs/pertahanan.md

Kode keluarnya bukan nol kalau ada pertahanan yang bisa dimatikan tanpa ketahuan.
"""

import argparse
import concurrent.futures
import pathlib
import queue
import re
import shutil
import subprocess
import sys
import tempfile
import time

ROOT = pathlib.Path(__file__).resolve().parent.parent
CORE = "crates/clip-core/src/"
CLI = "crates/clip-cli/src/"
RELAY = "crates/clip-relay/src/"

# (nama, [(berkas, teks asli, penggantinya), ...]). Teks aslinya harus muncul tepat sekali.
MUTATIONS = [
    ("Tanda tangan item", [(CORE + "item.rs", "    env.verify(&sender.sign_pk)?; // 4. tanda tangan sah\n", "")]),
    ("Pengirim harus ada di daftar lokal", [(CORE + "item.rs",
        "    let sender = list.get(&header.sender).ok_or(Error::UnknownSender)?; // 3. ada di daftarku\n    env.verify(&sender.sign_pk)?; // 4. tanda tangan sah\n",
        "    if let Some(sender) = list.get(&header.sender) {\n        env.verify(&sender.sign_pk)?;\n    }\n")]),
    ("Nomor urut", [(CORE + "item.rs", "if header.seq <= last_seq.unwrap_or(Seq(0)) {", "if last_seq == Some(Seq(u64::MAX)) {")]),
    ("State berubah hanya setelah tanda tangan lolos", [(CORE + "state.rs",
        "        let mut next = self.clone();\n        let value = next.take_in(me, now, raw, last);\n",
        "        let mut next = self.clone();\n        if let Ok(env) = Envelope::parse(raw) {\n            let seen = next.last_seen.entry(env.header().sender).or_default();\n            *seen = env.header().seq.max(*seen);\n        }\n        let value = next.take_in(me, now, raw, last);\n")]),
    ("Lompatan nomor urut", [(CORE + "state.rs", "Some(last) => item.seq.0.saturating_sub(last.0).saturating_sub(1),", "Some(_) => 0,")]),
    ("Item pertama adalah titik awal", [(CORE + "state.rs", "            None => 0,\n        };\n        let older_list", "            None => item.seq.0.saturating_sub(1),\n        };\n        let older_list")]),
    ("Pengirim masuk AAD (kunci dan isi)", [
        (CORE + "envelope.rs", "    [head, &recipient.0].concat()\n", "    let _ = (head, recipient);\n    Vec::new()\n"),
        (CORE + "envelope.rs", "Payload { msg: &pad(body), aad: &aad }", "Payload { msg: &pad(body), aad: &[] }"),
        (CORE + "envelope.rs", "Payload { msg: self.body, aad: self.aad }", "Payload { msg: self.body, aad: &[] }")]),
    ("AAD di bungkusan kunci saja", [(CORE + "envelope.rs", "    [head, &recipient.0].concat()\n", "    let _ = (head, recipient);\n    Vec::new()\n")]),
    ("AAD di isi saja", [
        (CORE + "envelope.rs", "Payload { msg: &pad(body), aad: &aad }", "Payload { msg: &pad(body), aad: &[] }"),
        (CORE + "envelope.rs", "Payload { msg: self.body, aad: self.aad }", "Payload { msg: self.body, aad: &[] }")]),
    ("Padding 256 byte", [(CORE + "pad.rs", "pub const BLOCK: usize = 256;", "pub const BLOCK: usize = 16;")]),
    ("Byte sisa ditolak", [(CORE + "envelope.rs", "        let body = r.block(MAX_ENVELOPE)?;\n        r.finish()?;\n", "        let body = r.block(MAX_ENVELOPE)?;\n")]),
    ("verify_strict", [
        (CORE + "keys.rs", "key.verify_strict(&domain.message(msg), &Signature::from_bytes(sig))", "ed25519_dalek::Verifier::verify(&key, &domain.message(msg), &Signature::from_bytes(sig))")]),
    ("Domain di tanda tangan", [(CORE + "keys.rs", "        [self.0, msg].concat()\n", "        msg.to_vec()\n")]),
    ("Panjang host di pesan login", [(CORE + "auth.rs", "    Ok([&[len], host.as_bytes(), challenge].concat())\n", "    let _ = len;\n    Ok([host.as_bytes(), challenge.as_slice()].concat())\n")]),
    ("Batas ukuran jawaban relay", [(CLI + "http.rs", "Some((number(&reply, \"x-clip-id\")?, limited(reply, MAX_ENVELOPE + 1)?))", "Some((number(&reply, \"x-clip-id\")?, limited(reply, usize::MAX)?))")]),
    ("Rahasia QR (psk)", [(CORE + "pairing.rs", "Builder::new(PATTERN.parse()?).prologue(&room.0)?.psk(0, secret)", "Builder::new(PATTERN.parse()?).prologue(&room.0)?.psk(0, { let _ = secret; &[0x55; 32] })")]),
    ("Nomor ruang di prologue", [(CORE + "pairing.rs", "Builder::new(PATTERN.parse()?).prologue(&room.0)?.psk(0, secret)", "Builder::new(PATTERN.parse()?).prologue({ let _ = room; &[] })?.psk(0, secret)")]),
    ("Public key pairing di QR", [(CORE + "pairing.rs", 'pub const PATTERN: &str = "Noise_NKpsk0_25519_ChaChaPoly_SHA256";', 'pub const PATTERN: &str = "Noise_NNpsk0_25519_ChaChaPoly_SHA256";')]),
    ("Kode 6 digit", [(CORE + "pairing.rs", "        if !self.code.matches(typed) {", "        if !self.code.matches(typed) && typed.is_empty() {")]),
    ("QR berlaku dua menit", [(CORE + "pairing.rs", "Some(age) if age <= WINDOW => Ok(()),", "Some(_) => Ok(()),")]),
    ("Tanda tangan perkenalan", [(CORE + "pairing.rs", "        verify(Domain::PAIR, &keys.sign_pk, &intro_message(&self.hash, &keys), sig)?;\n", "        let _: &[u8; 64] = sig;\n        let _ = verify;\n")]),
    ("Public key X25519 harus bisa dipakai", [(CORE + "pairing.rs", "if !wrap::is_usable(&keys.kem_pk) {", "if !wrap::is_usable(&keys.kem_pk) && keys.kem_pk.0 == [0xff; 32] {")]),
    ("Versi daftar harus naik", [(CORE + "list.rs", "if header.list_version <= current.version {", "if header.list_version == ListVersion(0) && current.version == ListVersion(0) {")]),
    ("Daftar harus dari Mac", [(CORE + "list.rs", "if header.sender != current.mac.id {", "if header.sender != current.mac.id && current.others.is_empty() {")]),
    ("Tanda tangan daftar", [(CORE + "list.rs", "    env.verify(&current.mac.sign_pk)?;\n", "")]),
    ("Identitas Mac disematkan", [(CORE + "list.rs", "|| list.mac != current.mac || !my_entry_is_right", "|| !my_entry_is_right")]),
    ("Kunci di daftar harus unik", [(CORE + "list.rs", "if seen.iter().any(clash) {", "if seen.iter().any(clash) && seen.is_empty() {")]),
    ("Daftar tertinggal masuk kotak tunggu", [(CORE + "item.rs", "if header.list_version > list.version() {", "if header.list_version > list.version() && me.public().kem_pk.0 == [0; 32] {")]),
    ("Kotak tunggu paling banyak 10", [(CORE + "state.rs", "if self.hold.len() >= MAX_HOLD {", "if self.hold.len() >= 1_000_000 {")]),
    ("Amplop tertahan tidak bisa digandakan", [(CORE + "state.rs", "self.last_seen.get(&sender).copied().max(self.newest_held(&sender))", "{\n                let _ = self.newest_held(&sender);\n                self.last_seen.get(&sender).copied()\n            }")]),
    ("Berhenti mengirim selama ada yang tertahan", [(CORE + "state.rs", "        if !self.claims.is_empty() {\n            return Err(Error::Blocked);\n        }\n", "")]),
    ("Mac menolak klaim di atas miliknya", [(CORE + "state.rs", "        if self.is_mac() {\n            return Received::Rejected(Error::ClaimAboveMac);\n        }\n", "")]),
    ("Klaim gugur bersama pengakunya", [(CORE + "state.rs", "self.claims.retain(|id, c| c.version > list.version() && list.get(id).is_some());", "self.claims.retain(|_, c| c.version > list.version());")]),
    ("Kotak keluar dibatalkan saat pencabutan", [(CORE + "state.rs", "self.outbox.retain(|out| out.only_for_members_of(&list));", "self.outbox.retain(|out| out.only_for_members_of(&list) || !out.raw.is_empty());")]),
    ("Jeda 60 detik setelah daftar ditolak", [(CORE + "state.rs", "        self.rejected_at = Some(now);\n", "        let _ = now;\n")]),
    ("Setiap amplop di-ack", [(CLI + "client.rs", "            let acked = self.session.ack(id);\n", "            let acked = if matches!(got, Received::Accepted { .. }) { self.session.ack(id) } else { Ok(()) };\n")]),
    ("Nomor chunk di STREAM", [
        (CORE + "file.rs", "let sealed = self.stream.encrypt_next(chunk).map_err(|_| Error::BadChunk)?;", "let sealed = same_nonce(&self.done.key).encrypt(&[7; 24].into(), chunk).map_err(|_| Error::BadChunk)?;"),
        (CORE + "file.rs", "let chunk = self.stream.decrypt_next(sealed).map_err(|_| Error::BadChunk)?;", "let chunk = same_nonce(&self.key).decrypt(&[7; 24].into(), sealed).map_err(|_| Error::BadChunk)?;"),
        (CORE + "file.rs", "    want_size: u64,\n    want_hash: [u8; 32],\n}\n", "    want_size: u64,\n    want_hash: [u8; 32],\n    key: FileKey,\n}\n\nuse chacha20poly1305::aead::{Aead, KeyInit};\nfn same_nonce(key: &FileKey) -> XChaCha20Poly1305 {\n    XChaCha20Poly1305::new(key.as_bytes().into())\n}\n"),
        (CORE + "file.rs", "            want_hash: manifest.sha256,\n", "            want_hash: manifest.sha256,\n            key: manifest.key.clone(),\n"),
        (CORE + "file.rs", "let Decryptor { stream, mut hash, size, want_size, want_hash } = self;", "let Decryptor { stream, mut hash, size, want_size, want_hash, .. } = self;")]),
    ("Hash di manifest", [(CORE + "file.rs", "if <[u8; 32]>::from(hash.finalize()) != want_hash {", "if <[u8; 32]>::from(hash.finalize()) != want_hash && want_size == u64::MAX {")]),
    ("Ukuran akhir file", [(CORE + "file.rs", "if size.saturating_add(chunk.len() as u64) != want_size {", "if size.saturating_add(chunk.len() as u64) != want_size && want_size == 7 {")]),
    ("safe_name", [(CLI + "client.rs", "Ok(Ok(self.reveal(tmp, &safe_name(&manifest.name))?))", "Ok(Ok(self.reveal(tmp, &manifest.name)?))")]),
    ("File lama tidak tertimpa", [(CLI + "client.rs", "match tmp.persist_noclobber(&path) {", "match tmp.persist(&path) {")]),
    ("Unggahan putus dihapus", [(RELAY + "blobs.rs", 'tempfile::Builder::new().prefix("unggah-").tempfile_in(&self.partial)', 'tempfile::Builder::new().prefix("unggah-").disable_cleanup(true).tempfile_in(&self.partial)')]),
    ("ID blob tidak bisa ditimpa", [
        (RELAY + "api.rs", "if store.blob(&id, now)?.is_some() {", "if store.blob(&id, now)?.is_some() && now.0 == 0 {"),
        (RELAY + "blobs.rs", "file.persist_noclobber(self.path(id))?;", "file.persist(self.path(id))?;"),
        (RELAY + "sqlite.rs", "INSERT INTO blob (id, grup", "INSERT OR REPLACE INTO blob (id, grup")]),
    ("State yang tidak berubah tidak ditulis", [(CLI + "profile.rs", "        if bytes == self.current {\n            return Ok(());\n        }\n", "")]),
    ("Tantangan login tertua mengalah", [(RELAY + "sessions.rs", "            self.challenges.remove(&oldest);\n", "            let _ = oldest;\n            return None;\n")]),
    ("Kuota dipesan di awal", [(RELAY + "api.rs", ".saturating_add(uploads.reserved(&me.group));", ".saturating_add(0 * uploads.reserved(&me.group));")]),
    ("Otomatis: salinan rahasia dilewati", [(CLI + "clipboard.rs", "types.iter().any(|t| PRIVATE.contains(&t.to_string().as_str()))", "types.iter().any(|t| PRIVATE.contains(&t.to_string().as_str()) && types.is_empty())")]),
    ("Otomatis: tanda rahasia yang menyusul", [(CLI + "auto.rs", "if state.fresh != Some(change) {", "if state.fresh.is_some() && state.fresh.is_none() {")]),
    ("Otomatis: yang diterima tidak dipantulkan", [(CLI + "auto.rs", "        state.done = clipboard.change();\n        written", "        state.fresh = None;\n        written")]),
    ("Otomatis: isi lama tidak terkirim", [(CLI + "auto.rs", "State { done: clipboard.change(), fresh: None }", "State { done: clipboard.change() - 1, fresh: None }")]),
    ("Otomatis: isi yang berganti selagi dibaca", [(CLI + "auto.rs", "if clipboard.change() != change {", "if clipboard.change() < 0 {")]),
    ("Otomatis: clipboard kosong ditunggu isinya", [(CLI + "auto.rs", "Kind::Empty => return None,", "Kind::Empty => None,")]),
    ("Otomatis: notifikasi tanpa nama file", [(CLI + "main.rs", "matches!(self, Screen::Background(_))", "matches!(self, Screen::Background(there) if there.profile.dir().as_os_str().is_empty())")]),
    ("Otomatis: notifikasi dibatasi", [(CLI + "notify.rs", "self.shown <= BURST", "self.shown <= BURST.saturating_mul(1000)")]),
    ("Otomatis: login ditolak tidak mematikan", [(CLI + "main.rs", "Err(e) if e.is_temporary() || background => {", "Err(e) if e.is_temporary() => {")]),
    ("Otomatis: folder unduhan tidak disentuh dini", [(CLI + "main.rs", "if any && !clean {", "if !clean {")]),
    ("Otomatis: nama folder aman di plist", [(CLI + "autostart.rs", """text.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;")""", "text.to_owned()")]),
    ("Otomatis: layanan gagal tidak ditinggalkan", [(CLI + "autostart.rs", "        std::fs::remove_file(&self.plist)?;\n        Err(CliError::Launchd(refused))", "        Err(CliError::Launchd(refused))")]),
]

FAILED = re.compile(r"^test (\S+) \.\.\. FAILED", re.M)
PASSED = re.compile(r"^test (\S+) \.\.\. ok", re.M)


def cargo_test(workdir, packages, timeout=420):
    args = ["cargo", "test", "--locked", "--no-fail-fast", "--tests"]
    for name in packages:
        args += ["-p", name]
    try:
        done = subprocess.run(args, cwd=workdir, capture_output=True, text=True, timeout=timeout)
    except subprocess.TimeoutExpired:
        return ["(macet)"], 0
    if "could not compile" in done.stderr:
        first = next((line for line in done.stderr.splitlines() if line.startswith("error")), "?")
        raise RuntimeError("tidak terkompilasi: " + first)
    out = done.stdout + done.stderr
    return sorted(set(FAILED.findall(out))), len(PASSED.findall(out))


def disable(workdir, edits):
    """Terapkan suntingan, dan kembalikan isi aslinya supaya bisa dipulihkan."""
    before = {}
    for name, old, new in edits:
        path = workdir / name
        text = path.read_text()
        before.setdefault(path, text)
        if text.count(old) != 1:
            raise RuntimeError(f"teks yang dicari muncul {text.count(old)} kali di {name}: {old.strip()[:60]!r}")
        path.write_text(text.replace(old, new))
    return before


def try_one(workdir, name, edits):
    started = time.time()
    before = disable(workdir, edits)
    try:
        failed, passed = cargo_test(workdir, ["clip-evil"])
        where = "relay jahat"
        if not failed:
            failed, passed = cargo_test(workdir, ["clip-core", "clip-cli", "clip-relay"])
            where = "test unit"
    finally:
        for path, text in before.items():
            path.write_text(text)
    return name, where, failed, passed, time.time() - started


def main():
    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    parser.add_argument("--hanya", default="", help="hanya pertahanan yang namanya memuat teks ini")
    parser.add_argument("--jobs", type=int, default=2)
    parser.add_argument("--tulis", help="tulis hasilnya sebagai tabel Markdown")
    args = parser.parse_args()
    chosen = [m for m in MUTATIONS if args.hanya.lower() in m[0].lower()]

    results, errors = {}, []
    with tempfile.TemporaryDirectory(prefix="matikan-") as tmp:
        free = queue.Queue()
        for n in range(min(args.jobs, len(chosen))):
            workdir = pathlib.Path(tmp) / str(n) / "clip-sync"
            shutil.copytree(ROOT, workdir, ignore=shutil.ignore_patterns("target", ".git", "docs", "dist", "corpus", "artifacts"))
            # Salinan APFS: cepat, dan tidak memakan disk selama isinya sama.
            if (ROOT / "target/debug").exists():
                (workdir / "target").mkdir()
                subprocess.run(["cp", "-cR", str(ROOT / "target/debug"), str(workdir / "target/debug")], check=False)
            free.put(workdir)

        def work(mutation):
            workdir = free.get()
            try:
                return try_one(workdir, *mutation)
            finally:
                free.put(workdir)

        with concurrent.futures.ThreadPoolExecutor(args.jobs) as pool:
            jobs = {pool.submit(work, m): m[0] for m in chosen}
            for job in concurrent.futures.as_completed(jobs):
                try:
                    name, where, failed, passed, took = job.result()
                    results[name] = (where, failed, passed)
                    verdict = f"{len(failed)} gagal di {where}" if failed else "LOLOS TANPA KETAHUAN"
                    print(f"{name:<48} {verdict:<32} {took:5.0f} detik  {', '.join(failed[:4])}", flush=True)
                except Exception as e:
                    errors.append((jobs[job], str(e)))
                    print(f"{jobs[job]:<48} SKRIP GAGAL: {e}", flush=True)

    survivors = [name for name, (_, failed, _) in results.items() if not failed]
    print(f"\n{len(results) - len(survivors)} dari {len(chosen)} pertahanan yang dimatikan ketahuan.")
    if args.tulis:
        lines = ["| Pertahanan yang dimatikan | Ketahuan oleh | Test yang gagal |", "| --- | --- | --- |"]
        for name, _ in chosen:
            where, failed, _ = results.get(name, ("-", [], 0))
            shown = ", ".join(f"`{t}`" for t in failed[:6]) + (f", dan {len(failed) - 6} lagi" if len(failed) > 6 else "")
            lines.append(f"| {name} | {where if failed else '**tidak ketahuan**'} | {shown or '-'} |")
        (ROOT / args.tulis).write_text("\n".join(lines) + "\n")
    sys.exit(1 if survivors or errors else 0)


if __name__ == "__main__":
    main()
