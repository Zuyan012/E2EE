// Halaman PWA. Semua kripto dan semua keputusan ada di Rust; berkas ini hanya merangkai jaringan,
// penyimpanan, dan layar.
//
// Urutannya selalu sama: minta perubahan ke Rust, simpan state-nya ke IndexedDB, kirim ack, baru
// tampilkan isinya.

import init, { Client, FileSealer, Join, limits } from "./wasm/clip_web.js";
import { RELAY } from "./config.js";
import { Offline, Refused, Relay } from "./relay.js";
import * as store from "./store.js";
import { startScan } from "./scan.js";

const $ = (id) => document.getElementById(id);
const now = () => Math.floor(Date.now() / 1000);
const sleep = (ms) => new Promise((resolve) => setTimeout(resolve, ms));

let LIMITS;
let relay;
let client;
/** Versi daftar terakhir yang disebut relay. */
let seen = 0n;

// ---------------------------------------------------------------------------
// Layar
// ---------------------------------------------------------------------------

function showScreen(id) {
  for (const main of document.querySelectorAll("main")) main.hidden = main.id !== id;
}

function showMessage(title, text, action, work) {
  $("message-title").textContent = title;
  $("message-text").textContent = text;
  $("message-action").hidden = !action;
  $("message-action").textContent = action ?? "";
  $("message-action").onclick = work ?? null;
  showScreen("message");
}

function status(text) {
  $("status").textContent = text;
}

function notice(text) {
  const li = document.createElement("li");
  li.textContent = text;
  $("notices").prepend(li);
  while ($("notices").children.length > 4) $("notices").lastChild.remove();
  setTimeout(() => li.remove(), 12_000);
}

/** Jalankan pekerjaan dari satu ketukan, dan tampilkan masalahnya kalau ada. */
async function tapped(button, work) {
  button.disabled = true;
  try {
    await work();
  } catch (error) {
    notice(explain(error));
  } finally {
    button.disabled = false;
  }
}

function explain(error) {
  if (error instanceof Offline) return "Relay tidak terjangkau. Kiriman tersimpan dan dikirim saat tersambung lagi.";
  if (error instanceof Refused && error.status === 507) return "Tempat di relay penuh. Coba lagi nanti.";
  if (error?.name === "NotAllowedError") return "Browser menolak izinnya.";
  return error?.message ?? String(error);
}

function ago(secs) {
  const age = Math.max(0, now() - secs);
  if (age < 60) return "baru saja";
  if (age < 3600) return `${Math.floor(age / 60)} menit lalu`;
  if (age < 86_400) return `${Math.floor(age / 3600)} jam lalu`;
  return `${Math.floor(age / 86_400)} hari lalu`;
}

function size(bytes) {
  if (bytes < 1024) return `${bytes} byte`;
  if (bytes < 1024 * 1024) return `${Math.round(bytes / 1024)} KB`;
  return `${(bytes / 1024 / 1024).toLocaleString("id", { maximumFractionDigits: 1 })} MB`;
}

function selectTab(name) {
  for (const tab of ["receive", "send"]) {
    $(`tab-${tab}`).setAttribute("aria-pressed", String(tab === name));
    $(tab).toggleAttribute("data-inactive", tab !== name);
  }
}

function refreshInfo() {
  const why = client.whyBlocked();
  $("blocked").hidden = !why;
  $("blocked").textContent = why ? `Belum bisa mengirim: ${why}.` : "";
  $("devices").replaceChildren(
    ...client.devices().map((device) => {
      const li = document.createElement("li");
      const notes = [device.is_mac && "Mac", device.is_me && "perangkat ini"].filter(Boolean);
      li.textContent = notes.length ? `${device.name} (${notes.join(", ")})` : device.name;
      return li;
    }),
  );
}

// ---------------------------------------------------------------------------
// State: satu perubahan pada satu waktu, dan selalu tersimpan sebelum dipakai
// ---------------------------------------------------------------------------

let line = Promise.resolve();

/** Antrekan pekerjaan yang mengubah state. Rust menolak dua perubahan sekaligus; ini mencegahnya terjadi. */
function exclusive(work) {
  const result = line.then(work);
  line = result.catch(() => {});
  return result;
}

/** Simpan perubahan dari `propose`, baru ambil isinya. */
function change(propose) {
  return exclusive(async () => {
    const step = propose();
    if (!step) return [];
    try {
      await store.saveState(step.state);
    } catch (error) {
      client.discard(step);
      throw error;
    }
    return client.saved(step);
  });
}

// ---------------------------------------------------------------------------
// Menerima
// ---------------------------------------------------------------------------

function show(events) {
  for (const e of events) {
    switch (e.kind) {
      case "teks":
      case "file":
        addItem(e);
        break;
      case "tidak-sampai":
        notice(`${e.count} item dari ${e.from} tidak sampai.`);
        break;
      case "ditolak":
        notice("Item ditolak.");
        break;
      case "ditahan":
        notice(`Item dari ${e.from} menunggu daftar perangkat versi ${e.count}. Mengirim dihentikan dulu.`);
        break;
      case "daftar-lama":
        notice(`${e.from} masih memakai daftar perangkat yang lama.`);
        break;
      case "daftar-terlambat":
        notice(`${e.from} menyebut daftar versi ${e.count}, tetapi daftarnya belum datang. Relay menahannya, atau ${e.from} berbohong.`);
        break;
      case "perangkat-baru":
        notice(`Perangkat baru di grup: ${e.from}.`);
        break;
      case "perangkat-dicabut":
        notice(`Perangkat dicabut dari grup: ${e.from}.`);
        break;
      case "batal-terkirim":
        notice(`${e.count} item yang belum terkirim dibatalkan, karena penerimanya dicabut.`);
        break;
    }
  }
  refreshInfo();
}

/** Isinya sudah terbuka sebelum tombolnya muncul, jadi `writeText` jalan langsung di dalam ketukan. */
function addItem(e) {
  const li = $("item").content.firstElementChild.cloneNode(true);
  const [from, body, use, remove] = [".from", ".body", ".use", ".remove"].map((s) => li.querySelector(s));
  from.textContent = `${e.from} · ${ago(e.time)}`;
  if (e.kind === "teks") {
    body.textContent = e.text;
    use.textContent = "Salin";
    use.onclick = () => {
      const writing = navigator.clipboard.writeText(e.text);
      tapped(use, async () => {
        await writing;
        use.textContent = "Tersalin";
        setTimeout(() => (use.textContent = "Salin"), 2000);
      });
    };
  } else {
    body.textContent = `${e.name} (${size(e.size)})`;
    use.textContent = "Ambil file";
    use.onclick = () =>
      tapped(use, async () => {
        const file = await download(e, (part) => (use.textContent = `Mengambil ${Math.round(part * 100)}%`)).catch((error) => {
          use.textContent = "Ambil file";
          throw error;
        });
        use.textContent = "Simpan";
        use.onclick = () => tapped(use, () => save(file));
      });
  }
  remove.onclick = () =>
    tapped(remove, async () => {
      await change(() => client.forget(e.id));
      li.remove();
      countItems();
    });
  li.dataset.kind = e.kind;
  $("items").prepend(li);
  countItems();
}

function countItems() {
  $("empty").hidden = $("items").children.length > 0;
  $("kept-hint").hidden = document.querySelectorAll('#items li[data-kind="teks"]').length <= LIMITS.kept;
}

/** Relay menyebut versi daftarnya. Ambil kalau lebih baru dari milik kita. */
async function syncList(version) {
  if (!client.shouldFetchList(version, now())) return;
  const { raw } = await relay.list(client, client.listVersion);
  show(await change(() => client.acceptList(now(), raw ?? new Uint8Array(0))));
}

async function refreshList() {
  const { version, raw } = await relay.list(client, client.listVersion);
  seen = version;
  if (raw && client.shouldFetchList(version, now())) show(await change(() => client.acceptList(now(), raw)));
}

/** Ambil paling banyak satu amplop. `true` kalau ada. */
async function poll(wait, signal) {
  await flush();
  const inbox = await relay.inbox(client, seen, wait, signal);
  seen = inbox.version;
  await syncList(inbox.version);
  if (inbox.raw) {
    // Simpan, ack, baru pakai. Kalau ack-nya gagal, isinya tetap dipakai: nomornya sudah tercatat,
    // jadi kiriman ulangnya akan ditolak.
    const events = await change(() => client.receive(now(), inbox.raw));
    const acked = relay.ack(client, inbox.id).then(() => null, (error) => error);
    const failure = await acked;
    show(events);
    if (failure) throw failure;
  }
  reportOverdue();
  return Boolean(inbox.raw);
}

const told = new Set();
function reportOverdue() {
  const fresh = client.overdue(now()).filter((e) => !told.has(`${e.from}:${e.count}`));
  fresh.forEach((e) => told.add(`${e.from}:${e.count}`));
  if (fresh.length) show(fresh);
}

let waiting = null;

/** iOS memutus sambungan saat PWA di latar belakang, jadi mulai lagi setiap kali halamannya terlihat. */
document.addEventListener("visibilitychange", () => waiting?.abort());

function visible() {
  if (!document.hidden) return Promise.resolve();
  return new Promise((resolve) => {
    const check = () => {
      if (document.hidden) return;
      document.removeEventListener("visibilitychange", check);
      resolve();
    };
    document.addEventListener("visibilitychange", check);
  });
}

async function listen() {
  let pause = 1000;
  // Yang pertama tidak menunggu, supaya statusnya langsung benar.
  let connected = false;
  for (;;) {
    await visible();
    waiting = new AbortController();
    const { signal } = waiting;
    const started = performance.now();
    try {
      const found = await poll(connected, signal);
      // Relay yang menjawab "kosong" tanpa menunggu tidak boleh membuat halaman ini berputar terus.
      if (connected && !found && performance.now() - started < 1000) await sleep(1000);
      connected = true;
      status("Tersambung");
      pause = 1000;
    } catch (error) {
      connected = false;
      if (signal.aborted) continue;
      if (error instanceof Refused && error.status === 401) return expelled("Relay menolak login. Perangkat ini mungkin sudah dicabut.");
      if (!(error instanceof Offline || error instanceof Refused)) {
        if (/sudah dicabut/.test(error?.message)) return expelled("Mac sudah mencabut perangkat ini dari grup.");
        notice(explain(error));
      }
      status("Relay tidak terjangkau, mencoba lagi…");
      await sleep(pause);
      pause = Math.min(pause * 2, 30_000);
    }
  }
}

function expelled(text) {
  status("Tidak tersambung");
  showMessage("Perangkat ini sudah tidak di grup", text, "Pasangkan ulang", forgetGroup);
}

// ---------------------------------------------------------------------------
// Mengirim
// ---------------------------------------------------------------------------

let sending = Promise.resolve();

/** Kosongkan kotak keluar, tertua lebih dulu. Hasilnya nomor item yang file-nya hilang dari relay. */
function flush() {
  const result = sending.then(async () => {
    const lost = [];
    for (let out; (out = client.nextOutgoing()); ) {
      try {
        await relay.send(client, out.raw, out.blob);
      } catch (error) {
        if (error.status !== 410) throw error;
        lost.push(out.seq);
      }
      await change(() => client.delivered(out.seq));
    }
    return lost;
  });
  sending = result.catch(() => {});
  return result;
}

/** Selesai tanpa error berarti teksnya aman di kotak keluar, walaupun relay sedang tidak terjangkau. */
async function sendText(text) {
  if (!text) throw new Error("Tidak ada teks untuk dikirim.");
  const keepGoing = (error) => {
    if (error instanceof Offline) return error;
    throw error;
  };
  let offline = await refreshList().then(() => null, keepGoing);
  await change(() => client.sendText(now(), text));
  offline ??= await flush().then(() => null, keepGoing);
  notice(offline ? explain(offline) : "Terkirim.");
}

/** Baca dan enkripsi per 64 KiB. Ciphertext-nya dikumpulkan sebagai potongan Blob, di luar memori WASM. */
async function seal(file, progress) {
  const sealer = new FileSealer();
  const parts = [];
  const read = async (from, to) => new Uint8Array(await file.slice(from, to).arrayBuffer());
  let at = 0;
  while (file.size - at > LIMITS.chunk) {
    parts.push(new Blob([sealer.next(await read(at, at + LIMITS.chunk))]));
    at += LIMITS.chunk;
    progress(at / file.size);
  }
  const upload = sealer.last(await read(at, file.size), file.name);
  parts.push(new Blob([upload.sealed]));
  return { upload, body: new Blob(parts) };
}

async function sendFile(file) {
  if (file.size > LIMITS.max_file) throw new Error("File di atas 25 MB harus dikirim lewat Mac.");
  await refreshList();
  const why = client.whyBlocked();
  if (why) throw new Error(`Belum bisa mengirim: ${why}.`);
  const bar = $("progress");
  bar.hidden = false;
  try {
    for (let attempt = 0; attempt < 3; attempt++) {
      const { upload, body } = await seal(file, (part) => (bar.value = part * 0.5));
      bar.removeAttribute("value");
      await relay.putBlob(client, upload.blob, body);
      const [queued] = await change(() => client.sendFile(now(), upload));
      const lost = await flush();
      // Relay sudah membersihkan file itu. Ulangi dari awal, dengan kunci dan ID baru.
      if (!lost.includes(BigInt(queued.count))) {
        notice(`${file.name} terkirim.`);
        return;
      }
    }
    throw new Error("Relay terus kehilangan file ini. Coba lagi nanti.");
  } finally {
    bar.hidden = true;
  }
}

// ---------------------------------------------------------------------------
// Mengambil file
// ---------------------------------------------------------------------------

async function download(e, progress) {
  const opener = client.openFile(e.id);
  let reply;
  try {
    reply = await relay.getBlob(client, opener.blob);
  } catch (error) {
    if (error.status === 404) throw new Error("File ini sudah tidak ada di relay.");
    throw error;
  }
  const total = opener.sealedSize;
  const chunk = new Uint8Array(LIMITS.sealed_chunk);
  const parts = [];
  let filled = 0;
  let got = 0;
  const reader = reply.body.getReader();
  for (;;) {
    const { done, value } = await reader.read().catch((cause) => {
      throw new Offline("sambungan putus", { cause });
    });
    if (done) break;
    got += value.length;
    if (got > total) {
      reader.cancel().catch(() => {});
      throw new Error("File ditolak: isinya bukan yang dibuat pengirim.");
    }
    for (let at = 0; at < value.length; ) {
      // Chunk yang penuh baru diolah setelah ada byte berikutnya. Kalau tidak ada, itulah yang terakhir.
      if (filled === chunk.length) {
        parts.push(new Blob([opener.next(chunk)]));
        filled = 0;
      }
      const n = Math.min(chunk.length - filled, value.length - at);
      chunk.set(value.subarray(at, at + n), filled);
      filled += n;
      at += n;
    }
    progress(got / total);
  }
  // Ukuran dan hash diperiksa di sini. File baru ada setelah semuanya benar.
  parts.push(new Blob([opener.last(chunk.subarray(0, filled))]));
  return new File(parts, e.name, { type: "application/octet-stream" });
}

/**
 * Di iPhone dan iPad, jalan ke aplikasi File adalah lembar Bagikan. Di tempat lain dipakai unduhan biasa:
 * Chromium menolak membagikan jenis file di luar daftarnya, padahal `canShare` menjawab bisa.
 */
async function save(file) {
  const ios = "standalone" in navigator;
  if (ios && navigator.canShare?.({ files: [file] })) {
    await navigator.share({ files: [file] }).catch((error) => {
      if (error.name !== "AbortError") throw error;
    });
    return;
  }
  const link = document.createElement("a");
  link.href = URL.createObjectURL(file);
  link.download = file.name;
  link.click();
  setTimeout(() => URL.revokeObjectURL(link.href), 60_000);
}

// ---------------------------------------------------------------------------
// Bergabung
// ---------------------------------------------------------------------------

async function join(qr) {
  const hello = new Join(qr, $("name").value);
  if (hello.relay !== RELAY) {
    throw new Error(`QR ini untuk relay ${hello.relay}, sedangkan halaman ini hanya boleh menghubungi ${RELAY}.`);
  }
  const room = hello.room;
  try {
    await relay.putMessage(room, 0, hello.message);
    const code = hello.onProof(await relay.waitMessage(room, 1));
    await relay.putMessage(room, 2, code.message);
    $("digits").textContent = code.code;
    showScreen("code");
    const joined = code.onWelcome(await relay.waitMessage(room, 3));
    await store.create(joined.secretKey(), joined.stateBytes());
    client = joined;
  } catch (error) {
    showScreen("join");
    if (error.status === 409) throw new Error("QR ini sudah pernah dipakai. Buat QR baru di Mac.");
    if (error.status === 404) throw new Error("QR sudah lewat dua menit atau dibatalkan. Buat QR baru di Mac.");
    throw error;
  }
  start();
}

function guessName() {
  const agent = navigator.userAgent;
  if (/iPhone/.test(agent)) return "iphone";
  if (/iPad/.test(agent)) return "ipad";
  if (/MatePad|HUAWEI|HarmonyOS|OpenHarmony/i.test(agent)) return "matepad";
  if (/Android/.test(agent)) return "android";
  return "browser";
}

function showJoin() {
  const installed = matchMedia("(display-mode: standalone)").matches || navigator.standalone === true;
  $("install-hint").hidden = installed || !/iPhone|iPad/.test(navigator.userAgent);
  $("name").value = guessName();
  status("Belum bergabung");
  showScreen("join");
}

async function forgetGroup() {
  await store.erase();
  location.reload();
}

// ---------------------------------------------------------------------------
// Mulai
// ---------------------------------------------------------------------------

function start() {
  seen = client.listVersion;
  showScreen("home");
  selectTab("receive");
  show(client.kept());
  status("Menyambung…");
  // Supaya Safari tidak menghapus kunci saat ruang penyimpanan menipis.
  navigator.storage?.persist?.();
  listen();
}

function wire() {
  let stopScan = null;
  $("scan").onclick = () =>
    tapped($("scan"), async () => {
      $("camera").hidden = false;
      stopScan?.();
      stopScan = await startScan($("camera"), (text) => {
        $("camera").hidden = true;
        tapped($("scan"), () => join(text));
      });
    });
  $("join-text").onclick = () => {
    stopScan?.();
    $("camera").hidden = true;
    tapped($("join-text"), () => join($("qr-text").value));
  };
  $("tab-receive").onclick = () => selectTab("receive");
  $("tab-send").onclick = () => selectTab("send");
  // `readText` harus dipanggil langsung di dalam ketukan. Di luar itu Safari menolaknya.
  $("send-clipboard").onclick = () => {
    const reading = navigator.clipboard.readText();
    tapped($("send-clipboard"), async () => sendText(await reading));
  };
  $("send-text").onclick = () =>
    tapped($("send-text"), async () => {
      await sendText($("text").value);
      $("text").value = "";
    });
  $("file").onchange = () => {
    const [file] = $("file").files;
    $("file").value = "";
    if (file) tapped($("send-clipboard"), () => sendFile(file));
  };
  $("leave").onclick = () => {
    if (confirm("Kunci perangkat ini dihapus, dan kamu harus memasangkannya lagi dari Mac. Lanjutkan?")) forgetGroup();
  };
}

async function main() {
  await init();
  LIMITS = limits();
  relay = new Relay(RELAY, LIMITS.max_envelope);
  wire();
  const saved = await store.load();
  if (!saved) return showJoin();
  client = Client.load(saved.secretKey, saved.state);
  saved.secretKey.fill(0);
  start();
}

async function begin(lock) {
  if (!lock) {
    status("");
    showMessage("clip sudah terbuka di tab lain", "Tutup tab itu, lalu muat ulang halaman ini.", "Muat ulang", () => location.reload());
    return;
  }
  await main().catch((error) => showMessage("clip tidak bisa dimulai", explain(error), "Muat ulang", () => location.reload()));
  // Kuncinya dipegang selama halaman ini terbuka.
  await new Promise(() => {});
}

// Dua tab berarti dua penulis nomor urut, jadi hanya satu yang boleh aktif.
if (navigator.locks) {
  navigator.locks.request("clip", { ifAvailable: true }, begin);
} else {
  showMessage("Browser ini belum didukung", "clip butuh Web Locks supaya dua tab tidak saling menimpa. Perbarui browsernya, atau pakai browser lain.");
}
