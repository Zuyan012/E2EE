// Percakapan dengan relay. Semua jawabannya dianggap input musuh: ukurannya dibatasi, dan isinya
// baru dipercaya setelah lolos kode Rust.

/** Relay tidak terjangkau, atau sambungannya putus. */
export class Offline extends Error {}

/** Relay menjawab, tetapi menolak. */
export class Refused extends Error {
  constructor(status) {
    super(`relay menjawab dengan status ${status}`);
    this.status = status;
  }
}

const SILENCE = 40_000; // Relay memang diam sampai 25 detik saat antreannya kosong.

/** Sinyal yang batal kalau `signal` batal atau setelah `ms`. `AbortSignal.any` belum ada di browser lama. */
function limited(signal, ms) {
  const controller = new AbortController();
  const stop = () => controller.abort();
  if (signal?.aborted) stop();
  signal?.addEventListener("abort", stop, { once: true });
  if (ms) setTimeout(stop, ms);
  return controller.signal;
}

/** Baca paling banyak satu byte di atas `max`, lalu berhenti. Sisanya tidak pernah masuk memori. */
async function readLimited(response, max) {
  const reader = response.body?.getReader();
  if (!reader) return new Uint8Array(0);
  const parts = [];
  let size = 0;
  while (size <= max) {
    const { done, value } = await reader.read();
    if (done) break;
    parts.push(value);
    size += value.length;
  }
  if (size > max) reader.cancel().catch(() => {});
  const out = new Uint8Array(size);
  let at = 0;
  for (const part of parts) {
    out.set(part, at);
    at += part.length;
  }
  return out.subarray(0, max + 1);
}

function header(response, name) {
  const text = response.headers.get(name) ?? "";
  // Angkanya u64 di Rust, jadi harus BigInt di sini.
  if (!/^\d{1,20}$/.test(text)) throw new Offline("jawaban relay tidak masuk akal");
  return BigInt(text);
}

export class Relay {
  #url;
  #maxEnvelope;
  #token = null;

  constructor(url, maxEnvelope) {
    this.#url = url;
    this.#maxEnvelope = maxEnvelope;
  }

  async #fetch(method, path, { token, body, signal, accept, timeout = SILENCE } = {}) {
    let response;
    try {
      response = await fetch(this.#url + path, {
        method,
        body,
        headers: token ? { authorization: `Bearer ${token}` } : {},
        signal: limited(signal, timeout),
        cache: "no-store",
        credentials: "omit",
        redirect: "error",
        referrerPolicy: "no-referrer",
      });
    } catch (cause) {
      throw new Offline("relay tidak terjangkau", { cause });
    }
    if (!accept.includes(response.status)) throw new Refused(response.status);
    return response;
  }

  async #read(response, max) {
    try {
      return await readLimited(response, max);
    } catch (cause) {
      throw new Offline("sambungan ke relay putus", { cause });
    }
  }

  async #login(client) {
    const challenge = await this.#read(await this.#fetch("GET", "/v1/login", { accept: [200] }), 32);
    const proof = client.login(challenge);
    const reply = await this.#fetch("POST", "/v1/login", { body: proof, accept: [200] });
    return new TextDecoder().decode(await this.#read(reply, 200));
  }

  /** Jalankan `ask` dengan token. Kalau tokennya sudah lewat 15 menit, login lagi sekali. */
  async #authed(client, ask) {
    if (this.#token) {
      try {
        return await ask(this.#token);
      } catch (error) {
        if (error.status !== 401) throw error;
      }
    }
    this.#token = await this.#login(client);
    return await ask(this.#token);
  }

  /**
   * Amplop tertua. Kalau `wait`, relay menunggu sampai 25 detik saat antreannya kosong. `seen` adalah
   * versi daftar terakhir yang disebut relay.
   */
  inbox(client, seen, wait, signal) {
    return this.#authed(client, async (token) => {
      const path = `/v1/inbox?seen=${seen}${wait ? "" : "&wait=0"}`;
      const reply = await this.#fetch("GET", path, { token, signal, accept: [200, 204] });
      const version = header(reply, "x-clip-list-version");
      if (reply.status === 204) return { version, raw: null };
      return { version, id: header(reply, "x-clip-id"), raw: await this.#read(reply, this.#maxEnvelope) };
    });
  }

  ack(client, id) {
    return this.#authed(client, (token) => this.#fetch("POST", `/v1/ack?id=${id}`, { token, accept: [204] }));
  }

  /** Versi daftar di relay, dan amplopnya kalau lebih baru dari `after`. */
  list(client, after) {
    return this.#authed(client, async (token) => {
      const reply = await this.#fetch("GET", `/v1/list?after=${after}`, { token, accept: [200, 204] });
      const version = header(reply, "x-clip-list-version");
      return { version, raw: reply.status === 200 ? await this.#read(reply, this.#maxEnvelope) : null };
    });
  }

  send(client, raw, blob) {
    const query = blob ? `?blob=${blob}` : "";
    return this.#authed(client, (token) => this.#fetch("POST", `/v1/items${query}`, { token, body: raw, accept: [202] }));
  }

  putBlob(client, id, body) {
    // Tanpa batas waktu: 25 MB lewat jaringan seluler boleh lama.
    return this.#authed(client, (token) => this.#fetch("PUT", `/v1/blob/${id}`, { token, body, accept: [201], timeout: 0 }));
  }

  getBlob(client, id) {
    return this.#authed(client, (token) => this.#fetch("GET", `/v1/blob/${id}`, { token, accept: [200], timeout: 0 }));
  }

  // --- Pairing: tanpa login ---

  putMessage(room, n, body) {
    return this.#fetch("POST", `/v1/pair/${room}?n=${n}`, { body, accept: [201] });
  }

  /** Tunggu pesan pairing ke-`n`. Relay menutup ruangnya setelah dua menit; klien juga berhenti sendiri. */
  async waitMessage(room, n) {
    const deadline = Date.now() + 120_000;
    while (Date.now() < deadline) {
      const reply = await this.#fetch("GET", `/v1/pair/${room}?n=${n}`, { accept: [200, 204] });
      if (reply.status === 200) return await this.#read(reply, 65_535);
    }
    throw new Refused(404);
  }
}
