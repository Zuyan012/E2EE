// Penyimpanan di IndexedDB: satu tempat dengan dua catatan.
//
//   "kunci"  private key. Dienkripsi sekali dengan kunci AES-GCM yang tidak bisa diekspor, lalu
//            tidak pernah ditulis ulang.
//   "state"  daftar perangkat, nomor urut, kotak tunggu, dan kotak keluar. Selalu satu tulisan
//            dalam satu transaksi. Amplop di dalamnya tetap tertutup.
//
// Kunci AES-GCM itu tidak menahan XSS atau host PWA yang diretas. Yang ia tahan hanya orang yang
// menyalin berkas basis data dari disk, dan itu pun bergantung pada browsernya.

const PLACE = "catatan";

function open() {
  return new Promise((resolve, reject) => {
    const request = indexedDB.open("clip", 1);
    request.onupgradeneeded = () => request.result.createObjectStore(PLACE);
    request.onsuccess = () => resolve(request.result);
    request.onerror = () => reject(request.error);
  });
}

// Selesai setelah transaksinya benar-benar tersimpan, bukan setelah permintaan terakhirnya dijawab.
// Transaksi IndexedDB menutup sendiri begitu tidak ada permintaan yang tertunda, jadi `work` tidak
// boleh menunggu apa pun yang lain.
async function transaction(mode, work) {
  const db = await open();
  try {
    return await new Promise((resolve, reject) => {
      const tx = db.transaction(PLACE, mode, { durability: "strict" });
      const result = work(tx.objectStore(PLACE));
      tx.oncomplete = () => resolve(result);
      tx.onerror = () => reject(tx.error);
      tx.onabort = () => reject(tx.error ?? new Error("penyimpanan dibatalkan browser"));
    });
  } finally {
    db.close();
  }
}

/** Simpan perangkat yang baru bergabung. Gagal kalau sudah ada, supaya kunci tidak pernah tertimpa. */
export async function create(secretKey, state) {
  const wrap = await crypto.subtle.generateKey({ name: "AES-GCM", length: 256 }, false, ["encrypt", "decrypt"]);
  const iv = crypto.getRandomValues(new Uint8Array(12));
  const sealed = await crypto.subtle.encrypt({ name: "AES-GCM", iv }, wrap, secretKey);
  secretKey.fill(0);
  await transaction("readwrite", (place) => {
    place.add({ wrap, iv, sealed }, "kunci");
    place.add(state, "state");
  });
}

/** Muat perangkat ini, atau `null` kalau belum pernah bergabung. */
export async function load() {
  const found = await transaction("readonly", (place) => ({ key: place.get("kunci"), state: place.get("state") }));
  const key = found.key.result;
  const state = found.state.result;
  if (!key || !state) return null;
  const secretKey = await crypto.subtle.decrypt({ name: "AES-GCM", iv: key.iv }, key.wrap, key.sealed);
  return { secretKey: new Uint8Array(secretKey), state };
}

export async function saveState(state) {
  await transaction("readwrite", (place) => place.put(state, "state"));
}

/** Lupakan perangkat ini, untuk memasangkan ulang dari awal. */
export async function erase() {
  await transaction("readwrite", (place) => place.clear());
}
