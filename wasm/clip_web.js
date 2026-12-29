export class Client {
    static __wrap(ptr) {
        const obj = Object.create(Client.prototype);
        obj.__wbg_ptr = ptr;
        ClientFinalization.register(obj, obj.__wbg_ptr, obj);
        return obj;
    }
    __destroy_into_raw() {
        const ptr = this.__wbg_ptr;
        this.__wbg_ptr = 0;
        ClientFinalization.unregister(this);
        return ptr;
    }
    free() {
        const ptr = this.__destroy_into_raw();
        wasm.__wbg_client_free(ptr, 0);
    }
    /**
     * `undefined` kalau daftarnya ditolak; berikutnya baru boleh diambil 60 detik lagi. Melempar
     * error kalau Mac sudah mencabut perangkat ini.
     * @param {number} now
     * @param {Uint8Array | number[]} raw
     * @returns {Step | undefined}
     */
    acceptList(now, raw) {
        const val2 = +now;
        const ptr0 = passArray8ToWasm0(raw, wasm.__wbindgen_malloc);
        const len0 = WASM_VECTOR_LEN;
        const ret = wasm.client_acceptList(this.__wbg_ptr, val2, ptr0, len0);
        if (ret[2]) {
            throw takeFromExternrefTable0(ret[1]);
        }
        return ret[0] === 0 ? undefined : Step.__wrap(ret[0]);
    }
    /**
     * @param {bigint} seq
     * @returns {Step}
     */
    delivered(seq) {
        const ret = wasm.client_delivered(this.__wbg_ptr, seq);
        if (ret[2]) {
            throw takeFromExternrefTable0(ret[1]);
        }
        return Step.__wrap(ret[0]);
    }
    /**
     * @returns {DeviceInfo[]}
     */
    devices() {
        const ret = wasm.client_devices(this.__wbg_ptr);
        var v1 = getArrayJsValueFromWasm0(ret[0], ret[1]);
        wasm.__wbindgen_free(ret[0], ret[1] * 4, 4);
        return v1;
    }
    /**
     * Penyimpanan gagal: buang perubahannya. State lama tetap berlaku.
     * @param {Step} step
     */
    discard(step) {
        _assertClass(step, Step);
        var ptr0 = step.__destroy_into_raw();
        wasm.client_discard(this.__wbg_ptr, ptr0);
    }
    /**
     * @param {string} id
     * @returns {Step}
     */
    forget(id) {
        const ptr0 = passStringToWasm0(id, wasm.__wbindgen_malloc, wasm.__wbindgen_realloc);
        const len0 = WASM_VECTOR_LEN;
        const ret = wasm.client_forget(this.__wbg_ptr, ptr0, len0);
        if (ret[2]) {
            throw takeFromExternrefTable0(ret[1]);
        }
        return Step.__wrap(ret[0]);
    }
    /**
     * Item yang tersimpan, dibuka lagi setelah aplikasi dinyalakan.
     * @returns {Event[]}
     */
    kept() {
        const ret = wasm.client_kept(this.__wbg_ptr);
        var v1 = getArrayJsValueFromWasm0(ret[0], ret[1]);
        wasm.__wbindgen_free(ret[0], ret[1] * 4, 4);
        return v1;
    }
    /**
     * @returns {bigint}
     */
    get listVersion() {
        const ret = wasm.client_listVersion(this.__wbg_ptr);
        return BigInt.asUintN(64, ret);
    }
    /**
     * @param {Uint8Array | number[]} secret_key
     * @param {Uint8Array | number[]} state
     * @returns {Client}
     */
    static load(secret_key, state) {
        let ptr0, len0, ptr1, len1;
        try {
            ptr0 = passArray8ToWasm0(secret_key, wasm.__wbindgen_malloc);
            len0 = WASM_VECTOR_LEN;
            ptr1 = passArray8ToWasm0(state, wasm.__wbindgen_malloc);
            len1 = WASM_VECTOR_LEN;
        } catch (e) {
            if (ptr1) { wasm.__wbindgen_free(ptr1, len1 * 1, 1); }
            if (ptr0) { wasm.__wbindgen_free(ptr0, len0 * 1, 1); }
            throw e;
        }
        const ret = wasm.client_load(ptr0, len0, ptr1, len1);
        if (ret[2]) {
            throw takeFromExternrefTable0(ret[1]);
        }
        return Client.__wrap(ret[0]);
    }
    /**
     * Jawaban untuk tantangan login. Selain 32 byte ditolak.
     * @param {Uint8Array | number[]} challenge
     * @returns {Uint8Array}
     */
    login(challenge) {
        const ptr0 = passArray8ToWasm0(challenge, wasm.__wbindgen_malloc);
        const len0 = WASM_VECTOR_LEN;
        const ret = wasm.client_login(this.__wbg_ptr, ptr0, len0);
        if (ret[3]) {
            throw takeFromExternrefTable0(ret[2]);
        }
        var v2 = getArrayU8FromWasm0(ret[0], ret[1]).slice();
        wasm.__wbindgen_free(ret[0], ret[1] * 1, 1);
        return v2;
    }
    /**
     * @returns {Outgoing | undefined}
     */
    nextOutgoing() {
        const ret = wasm.client_nextOutgoing(this.__wbg_ptr);
        return ret === 0 ? undefined : Outgoing.__wrap(ret);
    }
    /**
     * Siapkan pembuka untuk satu file yang diterima. Kuncinya tetap di dalam WASM.
     * @param {string} id
     * @returns {FileOpener}
     */
    openFile(id) {
        const ptr0 = passStringToWasm0(id, wasm.__wbindgen_malloc, wasm.__wbindgen_realloc);
        const len0 = WASM_VECTOR_LEN;
        const ret = wasm.client_openFile(this.__wbg_ptr, ptr0, len0);
        if (ret[2]) {
            throw takeFromExternrefTable0(ret[1]);
        }
        return FileOpener.__wrap(ret[0]);
    }
    /**
     * Klaim versi yang daftarnya belum datang juga setelah satu menit.
     * @param {number} now
     * @returns {Event[]}
     */
    overdue(now) {
        const ret = wasm.client_overdue(this.__wbg_ptr, now);
        var v1 = getArrayJsValueFromWasm0(ret[0], ret[1]);
        wasm.__wbindgen_free(ret[0], ret[1] * 4, 4);
        return v1;
    }
    /**
     * @param {number} now
     * @param {Uint8Array | number[]} raw
     * @returns {Step}
     */
    receive(now, raw) {
        const val2 = +now;
        const ptr0 = passArray8ToWasm0(raw, wasm.__wbindgen_malloc);
        const len0 = WASM_VECTOR_LEN;
        const ret = wasm.client_receive(this.__wbg_ptr, val2, ptr0, len0);
        if (ret[2]) {
            throw takeFromExternrefTable0(ret[1]);
        }
        return Step.__wrap(ret[0]);
    }
    /**
     * @returns {string}
     */
    get relay() {
        let deferred1_0;
        let deferred1_1;
        try {
            const ret = wasm.client_relay(this.__wbg_ptr);
            deferred1_0 = ret[0];
            deferred1_1 = ret[1];
            return getStringFromWasm0(ret[0], ret[1]);
        } finally {
            wasm.__wbindgen_free(deferred1_0, deferred1_1, 1);
        }
    }
    /**
     * State yang diusulkan `step` sudah tersimpan. Baru sekarang isinya keluar.
     * @param {Step} step
     * @returns {Event[]}
     */
    saved(step) {
        _assertClass(step, Step);
        var ptr0 = step.__destroy_into_raw();
        const ret = wasm.client_saved(this.__wbg_ptr, ptr0);
        var v2 = getArrayJsValueFromWasm0(ret[0], ret[1]);
        wasm.__wbindgen_free(ret[0], ret[1] * 4, 4);
        return v2;
    }
    /**
     * Hanya untuk disimpan sekali, setelah bergabung.
     * @returns {Uint8Array}
     */
    secretKey() {
        const ret = wasm.client_secretKey(this.__wbg_ptr);
        var v1 = getArrayU8FromWasm0(ret[0], ret[1]).slice();
        wasm.__wbindgen_free(ret[0], ret[1] * 1, 1);
        return v1;
    }
    /**
     * Kirim manifest untuk file yang sudah selesai diunggah.
     * @param {number} now
     * @param {SealedUpload} file
     * @returns {Step}
     */
    sendFile(now, file) {
        _assertClass(file, SealedUpload);
        const ret = wasm.client_sendFile(this.__wbg_ptr, now, file.__wbg_ptr);
        if (ret[2]) {
            throw takeFromExternrefTable0(ret[1]);
        }
        return Step.__wrap(ret[0]);
    }
    /**
     * @param {number} now
     * @param {string} text
     * @returns {Step}
     */
    sendText(now, text) {
        const val2 = +now;
        const ptr0 = passStringToWasm0(text, wasm.__wbindgen_malloc, wasm.__wbindgen_realloc);
        const len0 = WASM_VECTOR_LEN;
        const ret = wasm.client_sendText(this.__wbg_ptr, val2, ptr0, len0);
        if (ret[2]) {
            throw takeFromExternrefTable0(ret[1]);
        }
        return Step.__wrap(ret[0]);
    }
    /**
     * @param {bigint} relay_says
     * @param {number} now
     * @returns {boolean}
     */
    shouldFetchList(relay_says, now) {
        const ret = wasm.client_shouldFetchList(this.__wbg_ptr, relay_says, now);
        return ret !== 0;
    }
    /**
     * @returns {Uint8Array}
     */
    stateBytes() {
        const ret = wasm.client_stateBytes(this.__wbg_ptr);
        var v1 = getArrayU8FromWasm0(ret[0], ret[1]).slice();
        wasm.__wbindgen_free(ret[0], ret[1] * 1, 1);
        return v1;
    }
    /**
     * Kenapa belum boleh mengirim, atau `undefined` kalau boleh.
     * @returns {string | undefined}
     */
    whyBlocked() {
        const ret = wasm.client_whyBlocked(this.__wbg_ptr);
        let v1;
        if (ret[0] !== 0) {
            v1 = getStringFromWasm0(ret[0], ret[1]);
            wasm.__wbindgen_free(ret[0], ret[1] * 1, 1);
        }
        return v1;
    }
}
if (Symbol.dispose) Client.prototype[Symbol.dispose] = Client.prototype.free;

export class DeviceInfo {
    static __wrap(ptr) {
        const obj = Object.create(DeviceInfo.prototype);
        obj.__wbg_ptr = ptr;
        DeviceInfoFinalization.register(obj, obj.__wbg_ptr, obj);
        return obj;
    }
    __destroy_into_raw() {
        const ptr = this.__wbg_ptr;
        this.__wbg_ptr = 0;
        DeviceInfoFinalization.unregister(this);
        return ptr;
    }
    free() {
        const ptr = this.__destroy_into_raw();
        wasm.__wbg_deviceinfo_free(ptr, 0);
    }
    /**
     * @returns {boolean}
     */
    get is_mac() {
        const ret = wasm.__wbg_get_deviceinfo_is_mac(this.__wbg_ptr);
        return ret !== 0;
    }
    /**
     * @returns {boolean}
     */
    get is_me() {
        const ret = wasm.__wbg_get_deviceinfo_is_me(this.__wbg_ptr);
        return ret !== 0;
    }
    /**
     * @returns {string}
     */
    get name() {
        let deferred1_0;
        let deferred1_1;
        try {
            const ret = wasm.__wbg_get_deviceinfo_name(this.__wbg_ptr);
            deferred1_0 = ret[0];
            deferred1_1 = ret[1];
            return getStringFromWasm0(ret[0], ret[1]);
        } finally {
            wasm.__wbindgen_free(deferred1_0, deferred1_1, 1);
        }
    }
    /**
     * @param {boolean} arg0
     */
    set is_mac(arg0) {
        wasm.__wbg_set_deviceinfo_is_mac(this.__wbg_ptr, arg0);
    }
    /**
     * @param {boolean} arg0
     */
    set is_me(arg0) {
        wasm.__wbg_set_deviceinfo_is_me(this.__wbg_ptr, arg0);
    }
    /**
     * @param {string} arg0
     */
    set name(arg0) {
        const ptr0 = passStringToWasm0(arg0, wasm.__wbindgen_malloc, wasm.__wbindgen_realloc);
        const len0 = WASM_VECTOR_LEN;
        wasm.__wbg_set_deviceinfo_name(this.__wbg_ptr, ptr0, len0);
    }
}
if (Symbol.dispose) DeviceInfo.prototype[Symbol.dispose] = DeviceInfo.prototype.free;

/**
 * Satu kejadian untuk ditampilkan.
 */
export class Event {
    static __wrap(ptr) {
        const obj = Object.create(Event.prototype);
        obj.__wbg_ptr = ptr;
        EventFinalization.register(obj, obj.__wbg_ptr, obj);
        return obj;
    }
    __destroy_into_raw() {
        const ptr = this.__wbg_ptr;
        this.__wbg_ptr = 0;
        EventFinalization.unregister(this);
        return ptr;
    }
    free() {
        const ptr = this.__destroy_into_raw();
        wasm.__wbg_event_free(ptr, 0);
    }
    /**
     * @returns {number}
     */
    get count() {
        const ret = wasm.__wbg_get_event_count(this.__wbg_ptr);
        return ret;
    }
    /**
     * @returns {string}
     */
    get from() {
        let deferred1_0;
        let deferred1_1;
        try {
            const ret = wasm.__wbg_get_event_from(this.__wbg_ptr);
            deferred1_0 = ret[0];
            deferred1_1 = ret[1];
            return getStringFromWasm0(ret[0], ret[1]);
        } finally {
            wasm.__wbindgen_free(deferred1_0, deferred1_1, 1);
        }
    }
    /**
     * Nomor pengirim dan nomor urut, untuk [`Client::forget`] dan [`Client::open_file`].
     * @returns {string}
     */
    get id() {
        let deferred1_0;
        let deferred1_1;
        try {
            const ret = wasm.__wbg_get_event_id(this.__wbg_ptr);
            deferred1_0 = ret[0];
            deferred1_1 = ret[1];
            return getStringFromWasm0(ret[0], ret[1]);
        } finally {
            wasm.__wbindgen_free(deferred1_0, deferred1_1, 1);
        }
    }
    /**
     * `teks`, `file`, `tidak-sampai`, `ditolak`, `ditahan`, `daftar-lama`, `perangkat-baru`,
     * `perangkat-dicabut`, `batal-terkirim`, `daftar-terlambat`, atau `masuk-antrean`.
     * @returns {string}
     */
    get kind() {
        let deferred1_0;
        let deferred1_1;
        try {
            const ret = wasm.__wbg_get_event_kind(this.__wbg_ptr);
            deferred1_0 = ret[0];
            deferred1_1 = ret[1];
            return getStringFromWasm0(ret[0], ret[1]);
        } finally {
            wasm.__wbindgen_free(deferred1_0, deferred1_1, 1);
        }
    }
    /**
     * Nama file yang sudah dibersihkan.
     * @returns {string | undefined}
     */
    get name() {
        const ret = wasm.__wbg_get_event_name(this.__wbg_ptr);
        let v1;
        if (ret[0] !== 0) {
            v1 = getStringFromWasm0(ret[0], ret[1]);
            wasm.__wbindgen_free(ret[0], ret[1] * 1, 1);
        }
        return v1;
    }
    /**
     * @returns {number}
     */
    get size() {
        const ret = wasm.__wbg_get_event_size(this.__wbg_ptr);
        return ret;
    }
    /**
     * @returns {string | undefined}
     */
    get text() {
        const ret = wasm.__wbg_get_event_text(this.__wbg_ptr);
        let v1;
        if (ret[0] !== 0) {
            v1 = getStringFromWasm0(ret[0], ret[1]);
            wasm.__wbindgen_free(ret[0], ret[1] * 1, 1);
        }
        return v1;
    }
    /**
     * @returns {number}
     */
    get time() {
        const ret = wasm.__wbg_get_event_time(this.__wbg_ptr);
        return ret;
    }
    /**
     * @param {number} arg0
     */
    set count(arg0) {
        wasm.__wbg_set_event_count(this.__wbg_ptr, arg0);
    }
    /**
     * @param {string} arg0
     */
    set from(arg0) {
        const ptr0 = passStringToWasm0(arg0, wasm.__wbindgen_malloc, wasm.__wbindgen_realloc);
        const len0 = WASM_VECTOR_LEN;
        wasm.__wbg_set_event_from(this.__wbg_ptr, ptr0, len0);
    }
    /**
     * Nomor pengirim dan nomor urut, untuk [`Client::forget`] dan [`Client::open_file`].
     * @param {string} arg0
     */
    set id(arg0) {
        const ptr0 = passStringToWasm0(arg0, wasm.__wbindgen_malloc, wasm.__wbindgen_realloc);
        const len0 = WASM_VECTOR_LEN;
        wasm.__wbg_set_event_id(this.__wbg_ptr, ptr0, len0);
    }
    /**
     * `teks`, `file`, `tidak-sampai`, `ditolak`, `ditahan`, `daftar-lama`, `perangkat-baru`,
     * `perangkat-dicabut`, `batal-terkirim`, `daftar-terlambat`, atau `masuk-antrean`.
     * @param {string} arg0
     */
    set kind(arg0) {
        const ptr0 = passStringToWasm0(arg0, wasm.__wbindgen_malloc, wasm.__wbindgen_realloc);
        const len0 = WASM_VECTOR_LEN;
        wasm.__wbg_set_event_kind(this.__wbg_ptr, ptr0, len0);
    }
    /**
     * Nama file yang sudah dibersihkan.
     * @param {string | null} [arg0]
     */
    set name(arg0) {
        var ptr0 = isLikeNone(arg0) ? 0 : passStringToWasm0(arg0, wasm.__wbindgen_malloc, wasm.__wbindgen_realloc);
        var len0 = WASM_VECTOR_LEN;
        wasm.__wbg_set_event_name(this.__wbg_ptr, ptr0, len0);
    }
    /**
     * @param {number} arg0
     */
    set size(arg0) {
        wasm.__wbg_set_event_size(this.__wbg_ptr, arg0);
    }
    /**
     * @param {string | null} [arg0]
     */
    set text(arg0) {
        var ptr0 = isLikeNone(arg0) ? 0 : passStringToWasm0(arg0, wasm.__wbindgen_malloc, wasm.__wbindgen_realloc);
        var len0 = WASM_VECTOR_LEN;
        wasm.__wbg_set_event_text(this.__wbg_ptr, ptr0, len0);
    }
    /**
     * @param {number} arg0
     */
    set time(arg0) {
        wasm.__wbg_set_event_time(this.__wbg_ptr, arg0);
    }
}
if (Symbol.dispose) Event.prototype[Symbol.dispose] = Event.prototype.free;

export class FileOpener {
    static __wrap(ptr) {
        const obj = Object.create(FileOpener.prototype);
        obj.__wbg_ptr = ptr;
        FileOpenerFinalization.register(obj, obj.__wbg_ptr, obj);
        return obj;
    }
    __destroy_into_raw() {
        const ptr = this.__wbg_ptr;
        this.__wbg_ptr = 0;
        FileOpenerFinalization.unregister(this);
        return ptr;
    }
    free() {
        const ptr = this.__destroy_into_raw();
        wasm.__wbg_fileopener_free(ptr, 0);
    }
    /**
     * @returns {string}
     */
    get blob() {
        let deferred1_0;
        let deferred1_1;
        try {
            const ret = wasm.fileopener_blob(this.__wbg_ptr);
            deferred1_0 = ret[0];
            deferred1_1 = ret[1];
            return getStringFromWasm0(ret[0], ret[1]);
        } finally {
            wasm.__wbindgen_free(deferred1_0, deferred1_1, 1);
        }
    }
    /**
     * Chunk terakhir, lalu ukuran, lalu hash. File baru boleh ditawarkan kalau ini berhasil.
     * @param {Uint8Array | number[]} sealed
     * @returns {Uint8Array}
     */
    last(sealed) {
        let ptr, ptr0, len0;
        try {
            ptr = this.__destroy_into_raw();
            ptr0 = passArray8ToWasm0(sealed, wasm.__wbindgen_malloc);
            len0 = WASM_VECTOR_LEN;
        } catch (e) {
            if (ptr0) { wasm.__wbindgen_free(ptr0, len0 * 1, 1); }
            if (ptr) wasm.__wbg_fileopener_free(ptr, 1);
            throw e;
        }
        const ret = wasm.fileopener_last(ptr, ptr0, len0);
        if (ret[3]) {
            throw takeFromExternrefTable0(ret[2]);
        }
        var v2 = getArrayU8FromWasm0(ret[0], ret[1]).slice();
        wasm.__wbindgen_free(ret[0], ret[1] * 1, 1);
        return v2;
    }
    /**
     * @param {Uint8Array | number[]} sealed
     * @returns {Uint8Array}
     */
    next(sealed) {
        const ptr0 = passArray8ToWasm0(sealed, wasm.__wbindgen_malloc);
        const len0 = WASM_VECTOR_LEN;
        const ret = wasm.fileopener_next(this.__wbg_ptr, ptr0, len0);
        if (ret[3]) {
            throw takeFromExternrefTable0(ret[2]);
        }
        var v2 = getArrayU8FromWasm0(ret[0], ret[1]).slice();
        wasm.__wbindgen_free(ret[0], ret[1] * 1, 1);
        return v2;
    }
    /**
     * Ukuran ciphertext yang dijanjikan manifest.
     * @returns {number}
     */
    get sealedSize() {
        const ret = wasm.fileopener_sealedSize(this.__wbg_ptr);
        return ret;
    }
}
if (Symbol.dispose) FileOpener.prototype[Symbol.dispose] = FileOpener.prototype.free;

/**
 * Enkripsi satu file dengan kunci baru. Unggahan yang diulang harus membuat objek baru.
 */
export class FileSealer {
    __destroy_into_raw() {
        const ptr = this.__wbg_ptr;
        this.__wbg_ptr = 0;
        FileSealerFinalization.unregister(this);
        return ptr;
    }
    free() {
        const ptr = this.__destroy_into_raw();
        wasm.__wbg_filesealer_free(ptr, 0);
    }
    /**
     * Chunk terakhir, boleh pendek. Menghabiskan objek ini.
     * @param {Uint8Array | number[]} chunk
     * @param {string} name
     * @returns {SealedUpload}
     */
    last(chunk, name) {
        let ptr, ptr0, len0, ptr1, len1;
        try {
            ptr = this.__destroy_into_raw();
            ptr0 = passArray8ToWasm0(chunk, wasm.__wbindgen_malloc);
            len0 = WASM_VECTOR_LEN;
            ptr1 = passStringToWasm0(name, wasm.__wbindgen_malloc, wasm.__wbindgen_realloc);
            len1 = WASM_VECTOR_LEN;
        } catch (e) {
            if (ptr1) { wasm.__wbindgen_free(ptr1, len1 * 1, 1); }
            if (ptr0) { wasm.__wbindgen_free(ptr0, len0 * 1, 1); }
            if (ptr) wasm.__wbg_filesealer_free(ptr, 1);
            throw e;
        }
        const ret = wasm.filesealer_last(ptr, ptr0, len0, ptr1, len1);
        if (ret[2]) {
            throw takeFromExternrefTable0(ret[1]);
        }
        return SealedUpload.__wrap(ret[0]);
    }
    constructor() {
        const ret = wasm.filesealer_new();
        if (ret[2]) {
            throw takeFromExternrefTable0(ret[1]);
        }
        this.__wbg_ptr = ret[0];
        FileSealerFinalization.register(this, this.__wbg_ptr, this);
        return this;
    }
    /**
     * Satu chunk penuh yang bukan terakhir.
     * @param {Uint8Array | number[]} chunk
     * @returns {Uint8Array}
     */
    next(chunk) {
        const ptr0 = passArray8ToWasm0(chunk, wasm.__wbindgen_malloc);
        const len0 = WASM_VECTOR_LEN;
        const ret = wasm.filesealer_next(this.__wbg_ptr, ptr0, len0);
        if (ret[3]) {
            throw takeFromExternrefTable0(ret[2]);
        }
        var v2 = getArrayU8FromWasm0(ret[0], ret[1]).slice();
        wasm.__wbindgen_free(ret[0], ret[1] * 1, 1);
        return v2;
    }
}
if (Symbol.dispose) FileSealer.prototype[Symbol.dispose] = FileSealer.prototype.free;

/**
 * Pesan pertama siap dikirim. Belum ada kode di sini.
 */
export class Join {
    __destroy_into_raw() {
        const ptr = this.__wbg_ptr;
        this.__wbg_ptr = 0;
        JoinFinalization.unregister(this);
        return ptr;
    }
    free() {
        const ptr = this.__destroy_into_raw();
        wasm.__wbg_join_free(ptr, 0);
    }
    /**
     * @returns {Uint8Array}
     */
    get message() {
        const ret = wasm.join_message(this.__wbg_ptr);
        var v1 = getArrayU8FromWasm0(ret[0], ret[1]).slice();
        wasm.__wbindgen_free(ret[0], ret[1] * 1, 1);
        return v1;
    }
    /**
     * @param {string} qr
     * @param {string} name
     */
    constructor(qr, name) {
        let ptr0, len0, ptr1, len1;
        try {
            ptr0 = passStringToWasm0(qr, wasm.__wbindgen_malloc, wasm.__wbindgen_realloc);
            len0 = WASM_VECTOR_LEN;
            ptr1 = passStringToWasm0(name, wasm.__wbindgen_malloc, wasm.__wbindgen_realloc);
            len1 = WASM_VECTOR_LEN;
        } catch (e) {
            if (ptr1) { wasm.__wbindgen_free(ptr1, len1 * 1, 1); }
            if (ptr0) { wasm.__wbindgen_free(ptr0, len0 * 1, 1); }
            throw e;
        }
        const ret = wasm.join_new(ptr0, len0, ptr1, len1);
        if (ret[2]) {
            throw takeFromExternrefTable0(ret[1]);
        }
        this.__wbg_ptr = ret[0];
        JoinFinalization.register(this, this.__wbg_ptr, this);
        return this;
    }
    /**
     * Balasan Mac. Kode baru dibuat setelah lawan bicaranya terbukti Mac.
     * @param {Uint8Array | number[]} message
     * @returns {JoinCode}
     */
    onProof(message) {
        let ptr, ptr0, len0;
        try {
            ptr = this.__destroy_into_raw();
            ptr0 = passArray8ToWasm0(message, wasm.__wbindgen_malloc);
            len0 = WASM_VECTOR_LEN;
        } catch (e) {
            if (ptr0) { wasm.__wbindgen_free(ptr0, len0 * 1, 1); }
            if (ptr) wasm.__wbg_join_free(ptr, 1);
            throw e;
        }
        const ret = wasm.join_onProof(ptr, ptr0, len0);
        if (ret[2]) {
            throw takeFromExternrefTable0(ret[1]);
        }
        return JoinCode.__wrap(ret[0]);
    }
    /**
     * @returns {string}
     */
    get relay() {
        let deferred1_0;
        let deferred1_1;
        try {
            const ret = wasm.join_relay(this.__wbg_ptr);
            deferred1_0 = ret[0];
            deferred1_1 = ret[1];
            return getStringFromWasm0(ret[0], ret[1]);
        } finally {
            wasm.__wbindgen_free(deferred1_0, deferred1_1, 1);
        }
    }
    /**
     * @returns {string}
     */
    get room() {
        let deferred1_0;
        let deferred1_1;
        try {
            const ret = wasm.join_room(this.__wbg_ptr);
            deferred1_0 = ret[0];
            deferred1_1 = ret[1];
            return getStringFromWasm0(ret[0], ret[1]);
        } finally {
            wasm.__wbindgen_free(deferred1_0, deferred1_1, 1);
        }
    }
}
if (Symbol.dispose) Join.prototype[Symbol.dispose] = Join.prototype.free;

/**
 * Kode boleh ditampilkan. Pesan ketiga siap dikirim.
 */
export class JoinCode {
    static __wrap(ptr) {
        const obj = Object.create(JoinCode.prototype);
        obj.__wbg_ptr = ptr;
        JoinCodeFinalization.register(obj, obj.__wbg_ptr, obj);
        return obj;
    }
    __destroy_into_raw() {
        const ptr = this.__wbg_ptr;
        this.__wbg_ptr = 0;
        JoinCodeFinalization.unregister(this);
        return ptr;
    }
    free() {
        const ptr = this.__destroy_into_raw();
        wasm.__wbg_joincode_free(ptr, 0);
    }
    /**
     * @returns {string}
     */
    get code() {
        let deferred1_0;
        let deferred1_1;
        try {
            const ret = wasm.joincode_code(this.__wbg_ptr);
            deferred1_0 = ret[0];
            deferred1_1 = ret[1];
            return getStringFromWasm0(ret[0], ret[1]);
        } finally {
            wasm.__wbindgen_free(deferred1_0, deferred1_1, 1);
        }
    }
    /**
     * @returns {Uint8Array}
     */
    get message() {
        const ret = wasm.joincode_message(this.__wbg_ptr);
        var v1 = getArrayU8FromWasm0(ret[0], ret[1]).slice();
        wasm.__wbindgen_free(ret[0], ret[1] * 1, 1);
        return v1;
    }
    /**
     * @param {Uint8Array | number[]} message
     * @returns {Client}
     */
    onWelcome(message) {
        let ptr, ptr0, len0;
        try {
            ptr = this.__destroy_into_raw();
            ptr0 = passArray8ToWasm0(message, wasm.__wbindgen_malloc);
            len0 = WASM_VECTOR_LEN;
        } catch (e) {
            if (ptr0) { wasm.__wbindgen_free(ptr0, len0 * 1, 1); }
            if (ptr) wasm.__wbg_joincode_free(ptr, 1);
            throw e;
        }
        const ret = wasm.joincode_onWelcome(ptr, ptr0, len0);
        if (ret[2]) {
            throw takeFromExternrefTable0(ret[1]);
        }
        return Client.__wrap(ret[0]);
    }
}
if (Symbol.dispose) JoinCode.prototype[Symbol.dispose] = JoinCode.prototype.free;

export class Limits {
    static __wrap(ptr) {
        const obj = Object.create(Limits.prototype);
        obj.__wbg_ptr = ptr;
        LimitsFinalization.register(obj, obj.__wbg_ptr, obj);
        return obj;
    }
    __destroy_into_raw() {
        const ptr = this.__wbg_ptr;
        this.__wbg_ptr = 0;
        LimitsFinalization.unregister(this);
        return ptr;
    }
    free() {
        const ptr = this.__destroy_into_raw();
        wasm.__wbg_limits_free(ptr, 0);
    }
    /**
     * @returns {number}
     */
    get chunk() {
        const ret = wasm.__wbg_get_limits_chunk(this.__wbg_ptr);
        return ret >>> 0;
    }
    /**
     * Teks yang masih tersimpan setelah halaman ditutup.
     * @returns {number}
     */
    get kept() {
        const ret = wasm.__wbg_get_limits_kept(this.__wbg_ptr);
        return ret >>> 0;
    }
    /**
     * @returns {number}
     */
    get max_envelope() {
        const ret = wasm.__wbg_get_limits_max_envelope(this.__wbg_ptr);
        return ret >>> 0;
    }
    /**
     * @returns {number}
     */
    get max_file() {
        const ret = wasm.__wbg_get_limits_max_file(this.__wbg_ptr);
        return ret;
    }
    /**
     * @returns {number}
     */
    get sealed_chunk() {
        const ret = wasm.__wbg_get_limits_sealed_chunk(this.__wbg_ptr);
        return ret >>> 0;
    }
    /**
     * @param {number} arg0
     */
    set chunk(arg0) {
        wasm.__wbg_set_limits_chunk(this.__wbg_ptr, arg0);
    }
    /**
     * Teks yang masih tersimpan setelah halaman ditutup.
     * @param {number} arg0
     */
    set kept(arg0) {
        wasm.__wbg_set_limits_kept(this.__wbg_ptr, arg0);
    }
    /**
     * @param {number} arg0
     */
    set max_envelope(arg0) {
        wasm.__wbg_set_limits_max_envelope(this.__wbg_ptr, arg0);
    }
    /**
     * @param {number} arg0
     */
    set max_file(arg0) {
        wasm.__wbg_set_limits_max_file(this.__wbg_ptr, arg0);
    }
    /**
     * @param {number} arg0
     */
    set sealed_chunk(arg0) {
        wasm.__wbg_set_limits_sealed_chunk(this.__wbg_ptr, arg0);
    }
}
if (Symbol.dispose) Limits.prototype[Symbol.dispose] = Limits.prototype.free;

/**
 * Amplop yang menunggu dikirim.
 */
export class Outgoing {
    static __wrap(ptr) {
        const obj = Object.create(Outgoing.prototype);
        obj.__wbg_ptr = ptr;
        OutgoingFinalization.register(obj, obj.__wbg_ptr, obj);
        return obj;
    }
    __destroy_into_raw() {
        const ptr = this.__wbg_ptr;
        this.__wbg_ptr = 0;
        OutgoingFinalization.unregister(this);
        return ptr;
    }
    free() {
        const ptr = this.__destroy_into_raw();
        wasm.__wbg_outgoing_free(ptr, 0);
    }
    /**
     * @returns {string | undefined}
     */
    get blob() {
        const ret = wasm.__wbg_get_outgoing_blob(this.__wbg_ptr);
        let v1;
        if (ret[0] !== 0) {
            v1 = getStringFromWasm0(ret[0], ret[1]);
            wasm.__wbindgen_free(ret[0], ret[1] * 1, 1);
        }
        return v1;
    }
    /**
     * @returns {Uint8Array}
     */
    get raw() {
        const ret = wasm.__wbg_get_outgoing_raw(this.__wbg_ptr);
        var v1 = getArrayU8FromWasm0(ret[0], ret[1]).slice();
        wasm.__wbindgen_free(ret[0], ret[1] * 1, 1);
        return v1;
    }
    /**
     * @returns {bigint}
     */
    get seq() {
        const ret = wasm.__wbg_get_outgoing_seq(this.__wbg_ptr);
        return BigInt.asUintN(64, ret);
    }
    /**
     * @param {string | null} [arg0]
     */
    set blob(arg0) {
        var ptr0 = isLikeNone(arg0) ? 0 : passStringToWasm0(arg0, wasm.__wbindgen_malloc, wasm.__wbindgen_realloc);
        var len0 = WASM_VECTOR_LEN;
        wasm.__wbg_set_outgoing_blob(this.__wbg_ptr, ptr0, len0);
    }
    /**
     * @param {Uint8Array | number[]} arg0
     */
    set raw(arg0) {
        const ptr0 = passArray8ToWasm0(arg0, wasm.__wbindgen_malloc);
        const len0 = WASM_VECTOR_LEN;
        wasm.__wbg_set_outgoing_raw(this.__wbg_ptr, ptr0, len0);
    }
    /**
     * @param {bigint} arg0
     */
    set seq(arg0) {
        wasm.__wbg_set_outgoing_seq(this.__wbg_ptr, arg0);
    }
}
if (Symbol.dispose) Outgoing.prototype[Symbol.dispose] = Outgoing.prototype.free;

/**
 * File yang sudah terenkripsi seluruhnya, siap diunggah.
 */
export class SealedUpload {
    static __wrap(ptr) {
        const obj = Object.create(SealedUpload.prototype);
        obj.__wbg_ptr = ptr;
        SealedUploadFinalization.register(obj, obj.__wbg_ptr, obj);
        return obj;
    }
    __destroy_into_raw() {
        const ptr = this.__wbg_ptr;
        this.__wbg_ptr = 0;
        SealedUploadFinalization.unregister(this);
        return ptr;
    }
    free() {
        const ptr = this.__destroy_into_raw();
        wasm.__wbg_sealedupload_free(ptr, 0);
    }
    /**
     * @returns {string}
     */
    get blob() {
        let deferred1_0;
        let deferred1_1;
        try {
            const ret = wasm.sealedupload_blob(this.__wbg_ptr);
            deferred1_0 = ret[0];
            deferred1_1 = ret[1];
            return getStringFromWasm0(ret[0], ret[1]);
        } finally {
            wasm.__wbindgen_free(deferred1_0, deferred1_1, 1);
        }
    }
    /**
     * Ciphertext chunk terakhir.
     * @returns {Uint8Array}
     */
    get sealed() {
        const ret = wasm.sealedupload_sealed(this.__wbg_ptr);
        var v1 = getArrayU8FromWasm0(ret[0], ret[1]).slice();
        wasm.__wbindgen_free(ret[0], ret[1] * 1, 1);
        return v1;
    }
}
if (Symbol.dispose) SealedUpload.prototype[Symbol.dispose] = SealedUpload.prototype.free;

/**
 * Perubahan yang **belum tersimpan**. JavaScript hanya bisa membaca [`Step::state`].
 */
export class Step {
    static __wrap(ptr) {
        const obj = Object.create(Step.prototype);
        obj.__wbg_ptr = ptr;
        StepFinalization.register(obj, obj.__wbg_ptr, obj);
        return obj;
    }
    __destroy_into_raw() {
        const ptr = this.__wbg_ptr;
        this.__wbg_ptr = 0;
        StepFinalization.unregister(this);
        return ptr;
    }
    free() {
        const ptr = this.__destroy_into_raw();
        wasm.__wbg_step_free(ptr, 0);
    }
    /**
     * Byte yang harus disimpan sebelum memanggil [`Client::saved`].
     * @returns {Uint8Array}
     */
    get state() {
        const ret = wasm.step_state(this.__wbg_ptr);
        var v1 = getArrayU8FromWasm0(ret[0], ret[1]).slice();
        wasm.__wbindgen_free(ret[0], ret[1] * 1, 1);
        return v1;
    }
}
if (Symbol.dispose) Step.prototype[Symbol.dispose] = Step.prototype.free;

/**
 * Angka yang juga dibutuhkan JavaScript, supaya hanya ditulis di satu tempat.
 * @returns {Limits}
 */
export function limits() {
    const ret = wasm.limits();
    return Limits.__wrap(ret);
}

/**
 * Cari QR di satu gambar kamera (RGBA). `undefined` kalau belum ketemu.
 * @param {number} width
 * @param {number} height
 * @param {Uint8Array | number[]} rgba
 * @returns {string | undefined}
 */
export function scan_qr(width, height, rgba) {
    const val2 = +width;
    const val3 = +height;
    const ptr0 = passArray8ToWasm0(rgba, wasm.__wbindgen_malloc);
    const len0 = WASM_VECTOR_LEN;
    const ret = wasm.scan_qr(val2, val3, ptr0, len0);
    let v4;
    if (ret[0] !== 0) {
        v4 = getStringFromWasm0(ret[0], ret[1]);
        wasm.__wbindgen_free(ret[0], ret[1] * 1, 1);
    }
    return v4;
}
function __wbg_get_imports() {
    const import0 = {
        __proto__: null,
        __wbg_Error_562e9416b3d784fb: function(arg0, arg1) {
            const ret = Error(getStringFromWasm0(arg0, arg1));
            return ret;
        },
        __wbg___wbindgen_throw_a69a1cfc42edeaa0: function(arg0, arg1) {
            throw new Error(getStringFromWasm0(arg0, arg1));
        },
        __wbg_deviceinfo_new: function(arg0) {
            const ret = DeviceInfo.__wrap(arg0);
            return ret;
        },
        __wbg_event_new: function(arg0) {
            const ret = Event.__wrap(arg0);
            return ret;
        },
        __wbg_getRandomValues_2dd18d196cda08aa: function() { return handleError(function (arg0, arg1) {
            globalThis.crypto.getRandomValues(getArrayU8FromWasm0(arg0, arg1));
        }, arguments); },
        __wbindgen_init_externref_table: function() {
            const table = wasm.__wbindgen_externrefs;
            table.set(0, undefined);
            table.set(1024, undefined);
            table.set(1025, null);
            table.set(1026, true);
            table.set(1027, false);
        },
    };
    return {
        __proto__: null,
        "./clip_web_bg.js": import0,
    };
}

const ClientFinalization = (typeof FinalizationRegistry === 'undefined')
    ? { register: () => {}, unregister: () => {} }
    : new FinalizationRegistry(ptr => wasm.__wbg_client_free(ptr, 1));
const DeviceInfoFinalization = (typeof FinalizationRegistry === 'undefined')
    ? { register: () => {}, unregister: () => {} }
    : new FinalizationRegistry(ptr => wasm.__wbg_deviceinfo_free(ptr, 1));
const EventFinalization = (typeof FinalizationRegistry === 'undefined')
    ? { register: () => {}, unregister: () => {} }
    : new FinalizationRegistry(ptr => wasm.__wbg_event_free(ptr, 1));
const FileOpenerFinalization = (typeof FinalizationRegistry === 'undefined')
    ? { register: () => {}, unregister: () => {} }
    : new FinalizationRegistry(ptr => wasm.__wbg_fileopener_free(ptr, 1));
const FileSealerFinalization = (typeof FinalizationRegistry === 'undefined')
    ? { register: () => {}, unregister: () => {} }
    : new FinalizationRegistry(ptr => wasm.__wbg_filesealer_free(ptr, 1));
const JoinFinalization = (typeof FinalizationRegistry === 'undefined')
    ? { register: () => {}, unregister: () => {} }
    : new FinalizationRegistry(ptr => wasm.__wbg_join_free(ptr, 1));
const JoinCodeFinalization = (typeof FinalizationRegistry === 'undefined')
    ? { register: () => {}, unregister: () => {} }
    : new FinalizationRegistry(ptr => wasm.__wbg_joincode_free(ptr, 1));
const LimitsFinalization = (typeof FinalizationRegistry === 'undefined')
    ? { register: () => {}, unregister: () => {} }
    : new FinalizationRegistry(ptr => wasm.__wbg_limits_free(ptr, 1));
const OutgoingFinalization = (typeof FinalizationRegistry === 'undefined')
    ? { register: () => {}, unregister: () => {} }
    : new FinalizationRegistry(ptr => wasm.__wbg_outgoing_free(ptr, 1));
const SealedUploadFinalization = (typeof FinalizationRegistry === 'undefined')
    ? { register: () => {}, unregister: () => {} }
    : new FinalizationRegistry(ptr => wasm.__wbg_sealedupload_free(ptr, 1));
const StepFinalization = (typeof FinalizationRegistry === 'undefined')
    ? { register: () => {}, unregister: () => {} }
    : new FinalizationRegistry(ptr => wasm.__wbg_step_free(ptr, 1));

function addToExternrefTable0(obj) {
    const idx = wasm.__externref_table_alloc();
    wasm.__wbindgen_externrefs.set(idx, obj);
    return idx;
}

function _assertClass(instance, klass) {
    if (!(instance instanceof klass)) {
        throw new Error(`expected instance of ${klass.name}`);
    }
}

function getArrayJsValueFromWasm0(ptr, len) {
    ptr = ptr >>> 0;
    const mem = getDataViewMemory0();
    const result = [];
    for (let i = ptr; i < ptr + 4 * len; i += 4) {
        result.push(wasm.__wbindgen_externrefs.get(mem.getUint32(i, true)));
    }
    wasm.__externref_drop_slice(ptr, len);
    return result;
}

function getArrayU8FromWasm0(ptr, len) {
    ptr = ptr >>> 0;
    return getUint8ArrayMemory0().subarray(ptr / 1, ptr / 1 + len);
}

let cachedDataViewMemory0 = null;
function getDataViewMemory0() {
    if (cachedDataViewMemory0 === null || cachedDataViewMemory0.buffer.detached === true || (cachedDataViewMemory0.buffer.detached === undefined && cachedDataViewMemory0.buffer !== wasm.memory.buffer)) {
        cachedDataViewMemory0 = new DataView(wasm.memory.buffer);
    }
    return cachedDataViewMemory0;
}

function getStringFromWasm0(ptr, len) {
    ptr = ptr >>> 0;
    if (len <= 12) {
        const mem = getUint8ArrayMemory0();
        const end = ptr + len;
        let str = '';
        let i = ptr;
        for (; i + 4 <= end; i += 4) {
            const a = mem[i], b = mem[i + 1], c = mem[i + 2], d = mem[i + 3];
            if ((a | b | c | d) > 0x7F) break;
            str += String.fromCharCode(a, b, c, d);
        }
        for (; i < end; i++) {
            if (mem[i] > 0x7F) break;
            str += String.fromCharCode(mem[i]);
        }
        if (i === end) return str;
    }
    return decodeText(getUint8ArrayMemory0().subarray(ptr, ptr + len));
}

let cachedUint8ArrayMemory0 = null;
function getUint8ArrayMemory0() {
    if (cachedUint8ArrayMemory0 === null || cachedUint8ArrayMemory0.byteLength === 0) {
        cachedUint8ArrayMemory0 = new Uint8Array(wasm.memory.buffer);
    }
    return cachedUint8ArrayMemory0;
}

function handleError(f, args) {
    try {
        return f.apply(this, args);
    } catch (e) {
        const idx = addToExternrefTable0(e);
        wasm.__wbindgen_exn_store(idx);
        return null;
    }
}

function isLikeNone(x) {
    return x === undefined || x === null;
}

function passArray8ToWasm0(arg, malloc) {
    const ptr = malloc(arg.length * 1, 1) >>> 0;
    getUint8ArrayMemory0().set(arg, ptr / 1);
    WASM_VECTOR_LEN = arg.length;
    return ptr;
}

function passStringToWasm0(arg, malloc, realloc) {
    if (realloc === undefined) {
        const buf = cachedTextEncoder.encode(arg);
        const ptr = malloc(buf.length, 1) >>> 0;
        getUint8ArrayMemory0().subarray(ptr, ptr + buf.length).set(buf);
        WASM_VECTOR_LEN = buf.length;
        return ptr;
    }

    let len = arg.length;
    let ptr = malloc(len, 1) >>> 0;

    const mem = getUint8ArrayMemory0();

    let offset = 0;

    for (; offset < len; offset++) {
        const code = arg.charCodeAt(offset);
        if (code > 0x7F) break;
        mem[ptr + offset] = code;
    }
    if (offset !== len) {
        if (offset !== 0) {
            arg = arg.slice(offset);
        }
        ptr = realloc(ptr, len, len = offset + arg.length * 3, 1) >>> 0;
        const view = getUint8ArrayMemory0().subarray(ptr + offset, ptr + len);
        const ret = cachedTextEncoder.encodeInto(arg, view);

        offset += ret.written;
        ptr = realloc(ptr, len, offset, 1) >>> 0;
    }

    WASM_VECTOR_LEN = offset;
    return ptr;
}

function takeFromExternrefTable0(idx) {
    const value = wasm.__wbindgen_externrefs.get(idx);
    wasm.__externref_table_dealloc(idx);
    return value;
}

let cachedTextDecoder = new TextDecoder('utf-8', { ignoreBOM: true });
cachedTextDecoder.decode();
const MAX_SAFARI_DECODE_BYTES = 2146435072;
let numBytesDecoded = 0;
function decodeText(bytes) {
    numBytesDecoded += bytes.length;
    if (numBytesDecoded >= MAX_SAFARI_DECODE_BYTES) {
        cachedTextDecoder = new TextDecoder('utf-8', { ignoreBOM: true });
        cachedTextDecoder.decode();
        numBytesDecoded = bytes.length;
    }
    return cachedTextDecoder.decode(bytes);
}

const cachedTextEncoder = new TextEncoder();

if (!('encodeInto' in cachedTextEncoder)) {
    cachedTextEncoder.encodeInto = function (arg, view) {
        const buf = cachedTextEncoder.encode(arg);
        view.set(buf);
        return {
            read: arg.length,
            written: buf.length
        };
    };
}

let WASM_VECTOR_LEN = 0;

let wasmModule, wasmInstance, wasm;
function __wbg_finalize_init(instance, module) {
    wasmInstance = instance;
    wasm = instance.exports;
    wasmModule = module;
    cachedDataViewMemory0 = null;
    cachedUint8ArrayMemory0 = null;
    wasm.__wbindgen_start();
    return wasm;
}

async function __wbg_load(module, imports) {
    if (typeof Response === 'function' && module instanceof Response) {
        if (!module.ok) {
            throw new Error(`failed to fetch Wasm: ${module.status} ${module.statusText} fetching '${module.url}'`);
        }

        if (typeof WebAssembly.instantiateStreaming === 'function') {
            try {
                return await WebAssembly.instantiateStreaming(module, imports);
            } catch (e) {
                const validResponse = expectedResponseType(module.type);

                if (validResponse && module.headers.get('Content-Type') !== 'application/wasm') {
                    console.warn("`WebAssembly.instantiateStreaming` failed because your server does not serve Wasm with `application/wasm` MIME type. Falling back to `WebAssembly.instantiate` which is slower. Original error:\n", e);

                } else { throw e; }
            }
        }

        const bytes = await module.arrayBuffer();
        return await WebAssembly.instantiate(bytes, imports);
    } else {
        const instance = await WebAssembly.instantiate(module, imports);

        if (instance instanceof WebAssembly.Instance) {
            return { instance, module };
        } else {
            return instance;
        }
    }

    function expectedResponseType(type) {
        switch (type) {
            case 'basic': case 'cors': case 'default': return true;
        }
        return false;
    }
}

function initSync(module) {
    if (wasm !== undefined) return wasm;


    if (module !== undefined) {
        if (Object.getPrototypeOf(module) === Object.prototype) {
            ({module} = module)
        } else {
            console.warn('using deprecated parameters for `initSync()`; pass a single object instead')
        }
    }

    const imports = __wbg_get_imports();
    if (!(module instanceof WebAssembly.Module)) {
        module = new WebAssembly.Module(module);
    }
    const instance = new WebAssembly.Instance(module, imports);
    return __wbg_finalize_init(instance, module);
}

let __wbg_init_promise;
async function __wbg_init(module_or_path) {
    if (wasm !== undefined) return wasm;
    if (__wbg_init_promise === undefined) {
        __wbg_init_promise = __wbg_init_once(module_or_path);
        __wbg_init_promise.catch(() => { __wbg_init_promise = undefined; });
    }
    return __wbg_init_promise;
}

async function __wbg_init_once(module_or_path) {

    if (module_or_path !== undefined) {
        if (Object.getPrototypeOf(module_or_path) === Object.prototype) {
            ({module_or_path} = module_or_path)
        } else {
            console.warn('using deprecated parameters for the initialization function; pass a single object instead')
        }
    }

    if (module_or_path === undefined) {
        module_or_path = new URL('clip_web_bg.wasm', import.meta.url);
    }
    const imports = __wbg_get_imports();

    if (typeof module_or_path === 'string' || (typeof Request === 'function' && module_or_path instanceof Request) || (typeof URL === 'function' && module_or_path instanceof URL)) {
        module_or_path = fetch(module_or_path);
    }

    const { instance, module } = await __wbg_load(await module_or_path, imports);

    return __wbg_finalize_init(instance, module);
}

export { initSync, __wbg_init as default };
