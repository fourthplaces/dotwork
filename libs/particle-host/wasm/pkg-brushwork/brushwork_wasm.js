/* @ts-self-types="./brushwork_wasm.d.ts" */

export class WasmBrushworkEngine {
    static __wrap(ptr) {
        const obj = Object.create(WasmBrushworkEngine.prototype);
        obj.__wbg_ptr = ptr;
        WasmBrushworkEngineFinalization.register(obj, obj.__wbg_ptr, obj);
        return obj;
    }
    __destroy_into_raw() {
        const ptr = this.__wbg_ptr;
        this.__wbg_ptr = 0;
        WasmBrushworkEngineFinalization.unregister(this);
        return ptr;
    }
    free() {
        const ptr = this.__destroy_into_raw();
        wasm.__wbg_wasmbrushworkengine_free(ptr, 0);
    }
    /**
     * @returns {number}
     */
    activeSceneIndex() {
        const ret = wasm.wasmbrushworkengine_activeSceneIndex(this.__wbg_ptr);
        return ret >>> 0;
    }
    /**
     * @returns {string}
     */
    activeSceneName() {
        let deferred1_0;
        let deferred1_1;
        try {
            const ret = wasm.wasmbrushworkengine_activeSceneName(this.__wbg_ptr);
            deferred1_0 = ret[0];
            deferred1_1 = ret[1];
            return getStringFromWasm0(ret[0], ret[1]);
        } finally {
            wasm.__wbindgen_free(deferred1_0, deferred1_1, 1);
        }
    }
    /**
     * Transactionally applies a live preview patch (entity placement/visibility/brush/dots +
     * concrete surface look knobs + theme role colour remaps) without rebuilding the engine.
     * @param {string} patch_json
     */
    applyPreviewPatchJson(patch_json) {
        const ptr0 = passStringToWasm0(patch_json, wasm.__wbindgen_malloc, wasm.__wbindgen_realloc);
        const len0 = WASM_VECTOR_LEN;
        const ret = wasm.wasmbrushworkengine_applyPreviewPatchJson(this.__wbg_ptr, ptr0, len0);
        if (ret[1]) {
            throw takeFromExternrefTable0(ret[0]);
        }
    }
    clearAllEntityOverrides() {
        wasm.wasmbrushworkengine_clearAllEntityOverrides(this.__wbg_ptr);
    }
    /**
     * @param {string} id
     * @returns {boolean}
     */
    clearEntityOverride(id) {
        const ptr0 = passStringToWasm0(id, wasm.__wbindgen_malloc, wasm.__wbindgen_realloc);
        const len0 = WASM_VECTOR_LEN;
        const ret = wasm.wasmbrushworkengine_clearEntityOverride(this.__wbg_ptr, ptr0, len0);
        return ret !== 0;
    }
    /**
     * Atomically restores authored `.pc` look & entity placements, clearing all live preview overrides.
     */
    clearPreviewPatch() {
        wasm.wasmbrushworkengine_clearPreviewPatch(this.__wbg_ptr);
    }
    /**
     * Clears all durable runtime theme role colour overrides.
     */
    clearRoleOverrides() {
        wasm.wasmbrushworkengine_clearRoleOverrides(this.__wbg_ptr);
    }
    /**
     * @returns {string}
     */
    entityBoundsJson() {
        let deferred1_0;
        let deferred1_1;
        try {
            const ret = wasm.wasmbrushworkengine_entityBoundsJson(this.__wbg_ptr);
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
    entityIdsJson() {
        let deferred1_0;
        let deferred1_1;
        try {
            const ret = wasm.wasmbrushworkengine_entityIdsJson(this.__wbg_ptr);
            deferred1_0 = ret[0];
            deferred1_1 = ret[1];
            return getStringFromWasm0(ret[0], ret[1]);
        } finally {
            wasm.__wbindgen_free(deferred1_0, deferred1_1, 1);
        }
    }
    /**
     * Latest-frame draw-order instance ranges (`[{ id, entityIndex, first, count, depth }]`)
     * for depth-interleaved rendering with backplates.
     * @returns {string}
     */
    entityRangesJson() {
        let deferred1_0;
        let deferred1_1;
        try {
            const ret = wasm.wasmbrushworkengine_entityRangesJson(this.__wbg_ptr);
            deferred1_0 = ret[0];
            deferred1_1 = ret[1];
            return getStringFromWasm0(ret[0], ret[1]);
        } finally {
            wasm.__wbindgen_free(deferred1_0, deferred1_1, 1);
        }
    }
    /**
     * Constructs a `WasmBrushworkEngine` from a `skin.book` JSON string plus packed binary
     * `.dwpt` v1 assets (`asset_keys[i]` occupies `asset_bytes[asset_offsets[i] .. +asset_lengths[i]]`).
     * @param {string} book_json
     * @param {string[]} asset_keys
     * @param {Uint8Array | number[]} asset_bytes
     * @param {Uint32Array | number[]} asset_offsets
     * @param {Uint32Array | number[]} asset_lengths
     * @param {number} max_instances
     * @returns {WasmBrushworkEngine}
     */
    static fromBookWithAssets(book_json, asset_keys, asset_bytes, asset_offsets, asset_lengths, max_instances) {
        const val6 = +max_instances;
        let ptr0, len0, ptr1, len1, ptr2, len2, ptr3, len3, ptr4, len4;
        try {
            ptr0 = passStringToWasm0(book_json, wasm.__wbindgen_malloc, wasm.__wbindgen_realloc);
            len0 = WASM_VECTOR_LEN;
            ptr1 = passArrayJsValueToWasm0(asset_keys, wasm.__wbindgen_malloc);
            len1 = WASM_VECTOR_LEN;
            ptr2 = passArray8ToWasm0(asset_bytes, wasm.__wbindgen_malloc);
            len2 = WASM_VECTOR_LEN;
            ptr3 = passArray32ToWasm0(asset_offsets, wasm.__wbindgen_malloc);
            len3 = WASM_VECTOR_LEN;
            ptr4 = passArray32ToWasm0(asset_lengths, wasm.__wbindgen_malloc);
            len4 = WASM_VECTOR_LEN;
        } catch (e) {
            if (ptr4) { wasm.__wbindgen_free(ptr4, len4 * 4, 4); }
            if (ptr3) { wasm.__wbindgen_free(ptr3, len3 * 4, 4); }
            if (ptr2) { wasm.__wbindgen_free(ptr2, len2 * 1, 1); }
            if (ptr1) { wasm.__externref_drop_slice(ptr1, len1); wasm.__wbindgen_free(ptr1, len1 * 4, 4); }
            if (ptr0) { wasm.__wbindgen_free(ptr0, len0 * 1, 1); }
            throw e;
        }
        const ret = wasm.wasmbrushworkengine_fromBookWithAssets(ptr0, len0, ptr1, len1, ptr2, len2, ptr3, len3, ptr4, len4, val6);
        if (ret[2]) {
            throw takeFromExternrefTable0(ret[1]);
        }
        return WasmBrushworkEngine.__wrap(ret[0]);
    }
    /**
     * @returns {number}
     */
    instanceByteLen() {
        const ret = wasm.wasmbrushworkengine_instanceByteLen(this.__wbg_ptr);
        return ret >>> 0;
    }
    /**
     * @returns {Uint8Array}
     */
    instanceBytes() {
        const ret = wasm.wasmbrushworkengine_instanceBytes(this.__wbg_ptr);
        var v1 = getArrayU8FromWasm0(ret[0], ret[1]).slice();
        wasm.__wbindgen_free(ret[0], ret[1] * 1, 1);
        return v1;
    }
    /**
     * @returns {number}
     */
    instancePtr() {
        const ret = wasm.wasmbrushworkengine_instancePtr(this.__wbg_ptr);
        return ret >>> 0;
    }
    /**
     * Per-instance byte stride emitted by `step` / `stepBetween`.
     * @returns {number}
     */
    static instanceStrideBytes() {
        const ret = wasm.wasmbrushworkengine_instanceStrideBytes();
        return ret >>> 0;
    }
    /**
     * Exposes this WASM module's linear `WebAssembly.Memory` for zero-copy typed-array views
     * at `instancePtr()` and `paramsPtr()`.
     * @returns {any}
     */
    static memory() {
        const ret = wasm.wasmbrushworkengine_memory();
        return ret;
    }
    /**
     * Returns canonical `dotwork_brushwork::native_gaps` JSON array for a `BookDocument` JSON
     * string with no external `.dwpt` binary assets.
     * @param {string} book_json
     * @returns {string}
     */
    static nativeGapsJson(book_json) {
        let deferred3_0;
        let deferred3_1;
        try {
            const ptr0 = passStringToWasm0(book_json, wasm.__wbindgen_malloc, wasm.__wbindgen_realloc);
            const len0 = WASM_VECTOR_LEN;
            const ret = wasm.wasmbrushworkengine_nativeGapsJson(ptr0, len0);
            var ptr2 = ret[0];
            var len2 = ret[1];
            if (ret[3]) {
                ptr2 = 0; len2 = 0;
                throw takeFromExternrefTable0(ret[2]);
            }
            deferred3_0 = ptr2;
            deferred3_1 = len2;
            return getStringFromWasm0(ptr2, len2);
        } finally {
            wasm.__wbindgen_free(deferred3_0, deferred3_1, 1);
        }
    }
    /**
     * Returns canonical `dotwork_brushwork::native_gaps` JSON array for a `BookDocument` JSON
     * string and packed binary `.dwpt` v1 assets (exact same single-source check used at export,
     * decoding real DWPT headers/parts so WASM and export gap reports always agree 100%).
     * @param {string} book_json
     * @param {string[]} asset_keys
     * @param {Uint8Array | number[]} asset_bytes
     * @param {Uint32Array | number[]} asset_offsets
     * @param {Uint32Array | number[]} asset_lengths
     * @returns {string}
     */
    static nativeGapsWithAssetsJson(book_json, asset_keys, asset_bytes, asset_offsets, asset_lengths) {
        let deferred7_0;
        let deferred7_1;
        try {
            let ptr0, len0, ptr1, len1, ptr2, len2, ptr3, len3, ptr4, len4;
            try {
                ptr0 = passStringToWasm0(book_json, wasm.__wbindgen_malloc, wasm.__wbindgen_realloc);
                len0 = WASM_VECTOR_LEN;
                ptr1 = passArrayJsValueToWasm0(asset_keys, wasm.__wbindgen_malloc);
                len1 = WASM_VECTOR_LEN;
                ptr2 = passArray8ToWasm0(asset_bytes, wasm.__wbindgen_malloc);
                len2 = WASM_VECTOR_LEN;
                ptr3 = passArray32ToWasm0(asset_offsets, wasm.__wbindgen_malloc);
                len3 = WASM_VECTOR_LEN;
                ptr4 = passArray32ToWasm0(asset_lengths, wasm.__wbindgen_malloc);
                len4 = WASM_VECTOR_LEN;
            } catch (e) {
                if (ptr4) { wasm.__wbindgen_free(ptr4, len4 * 4, 4); }
                if (ptr3) { wasm.__wbindgen_free(ptr3, len3 * 4, 4); }
                if (ptr2) { wasm.__wbindgen_free(ptr2, len2 * 1, 1); }
                if (ptr1) { wasm.__externref_drop_slice(ptr1, len1); wasm.__wbindgen_free(ptr1, len1 * 4, 4); }
                if (ptr0) { wasm.__wbindgen_free(ptr0, len0 * 1, 1); }
                throw e;
            }
            const ret = wasm.wasmbrushworkengine_nativeGapsWithAssetsJson(ptr0, len0, ptr1, len1, ptr2, len2, ptr3, len3, ptr4, len4);
            var ptr6 = ret[0];
            var len6 = ret[1];
            if (ret[3]) {
                ptr6 = 0; len6 = 0;
                throw takeFromExternrefTable0(ret[2]);
            }
            deferred7_0 = ptr6;
            deferred7_1 = len6;
            return getStringFromWasm0(ptr6, len6);
        } finally {
            wasm.__wbindgen_free(deferred7_0, deferred7_1, 1);
        }
    }
    /**
     * @param {string} book_json
     * @param {number} max_instances
     */
    constructor(book_json, max_instances) {
        const val2 = +max_instances;
        const ptr0 = passStringToWasm0(book_json, wasm.__wbindgen_malloc, wasm.__wbindgen_realloc);
        const len0 = WASM_VECTOR_LEN;
        const ret = wasm.wasmbrushworkengine_new(ptr0, len0, val2);
        if (ret[2]) {
            throw takeFromExternrefTable0(ret[1]);
        }
        this.__wbg_ptr = ret[0];
        WasmBrushworkEngineFinalization.register(this, this.__wbg_ptr, this);
        return this;
    }
    /**
     * Number of `f32` values in the `BrushworkParams` uniform block.
     * @returns {number}
     */
    static paramsF32Count() {
        const ret = wasm.wasmbrushworkengine_paramsF32Count();
        return ret >>> 0;
    }
    /**
     * @returns {Float32Array}
     */
    paramsF32() {
        const ret = wasm.wasmbrushworkengine_paramsF32(this.__wbg_ptr);
        var v1 = getArrayF32FromWasm0(ret[0], ret[1]).slice();
        wasm.__wbindgen_free(ret[0], ret[1] * 4, 4);
        return v1;
    }
    /**
     * @returns {number}
     */
    paramsPtr() {
        const ret = wasm.wasmbrushworkengine_paramsPtr(this.__wbg_ptr);
        return ret >>> 0;
    }
    /**
     * @param {number} x
     * @param {number} y
     * @param {number} tolerance
     * @returns {string | undefined}
     */
    pickEntity(x, y, tolerance) {
        const ret = wasm.wasmbrushworkengine_pickEntity(this.__wbg_ptr, x, y, tolerance);
        let v1;
        if (ret[0] !== 0) {
            v1 = getStringFromWasm0(ret[0], ret[1]);
            wasm.__wbindgen_free(ret[0], ret[1] * 1, 1);
        }
        return v1;
    }
    /**
     * @returns {string}
     */
    sceneNamesJson() {
        let deferred1_0;
        let deferred1_1;
        try {
            const ret = wasm.wasmbrushworkengine_sceneNamesJson(this.__wbg_ptr);
            deferred1_0 = ret[0];
            deferred1_1 = ret[1];
            return getStringFromWasm0(ret[0], ret[1]);
        } finally {
            wasm.__wbindgen_free(deferred1_0, deferred1_1, 1);
        }
    }
    /**
     * @param {string} id
     * @param {number} scale
     * @param {number} alpha
     * @param {number} dx
     * @param {number} dy
     * @returns {boolean}
     */
    setEntityOverride(id, scale, alpha, dx, dy) {
        const val2 = +scale;
        const val3 = +alpha;
        const val4 = +dx;
        const val5 = +dy;
        const ptr0 = passStringToWasm0(id, wasm.__wbindgen_malloc, wasm.__wbindgen_realloc);
        const len0 = WASM_VECTOR_LEN;
        const ret = wasm.wasmbrushworkengine_setEntityOverride(this.__wbg_ptr, ptr0, len0, val2, val3, val4, val5);
        return ret !== 0;
    }
    /**
     * @param {number} x_norm
     * @param {number} y_norm
     * @param {boolean} active
     * @param {boolean} down
     */
    setPointer(x_norm, y_norm, active, down) {
        wasm.wasmbrushworkengine_setPointer(this.__wbg_ptr, x_norm, y_norm, active, down);
    }
    /**
     * Installs or clears a durable runtime theme role colour override (`hex: undefined` clears).
     * @param {string} role
     * @param {string | null} [hex]
     */
    setRoleOverride(role, hex) {
        let ptr0, len0, ptr1, len1;
        try {
            ptr0 = passStringToWasm0(role, wasm.__wbindgen_malloc, wasm.__wbindgen_realloc);
            len0 = WASM_VECTOR_LEN;
            ptr1 = isLikeNone(hex) ? 0 : passStringToWasm0(hex, wasm.__wbindgen_malloc, wasm.__wbindgen_realloc);
            len1 = WASM_VECTOR_LEN;
        } catch (e) {
            if (ptr1) { wasm.__wbindgen_free(ptr1, len1 * 1, 1); }
            if (ptr0) { wasm.__wbindgen_free(ptr0, len0 * 1, 1); }
            throw e;
        }
        const ret = wasm.wasmbrushworkengine_setRoleOverride(this.__wbg_ptr, ptr0, len0, ptr1, len1);
        if (ret[1]) {
            throw takeFromExternrefTable0(ret[0]);
        }
    }
    /**
     * @param {number} life
     * @param {number} length
     * @param {number} size
     */
    setStrokeControls(life, length, size) {
        wasm.wasmbrushworkengine_setStrokeControls(this.__wbg_ptr, life, length, size);
    }
    /**
     * @param {string} painting
     * @param {Float32Array | number[]} rows
     */
    setStrokePose(painting, rows) {
        let ptr0, len0, ptr1, len1;
        try {
            ptr0 = passStringToWasm0(painting, wasm.__wbindgen_malloc, wasm.__wbindgen_realloc);
            len0 = WASM_VECTOR_LEN;
            ptr1 = passArrayF32ToWasm0(rows, wasm.__wbindgen_malloc);
            len1 = WASM_VECTOR_LEN;
        } catch (e) {
            if (ptr1) { wasm.__wbindgen_free(ptr1, len1 * 4, 4); }
            if (ptr0) { wasm.__wbindgen_free(ptr0, len0 * 1, 1); }
            throw e;
        }
        const ret = wasm.wasmbrushworkengine_setStrokePose(this.__wbg_ptr, ptr0, len0, ptr1, len1);
        if (ret[1]) {
            throw takeFromExternrefTable0(ret[0]);
        }
    }
    /**
     * @param {number} scene
     * @param {string} id
     * @param {number} arrow_index
     * @param {number} speed
     * @param {number} width
     * @param {number} time
     * @returns {boolean}
     */
    setSwirl(scene, id, arrow_index, speed, width, time) {
        const val2 = +scene;
        const val3 = +arrow_index;
        const val4 = +speed;
        const val5 = +width;
        const val6 = +time;
        const ptr0 = passStringToWasm0(id, wasm.__wbindgen_malloc, wasm.__wbindgen_realloc);
        const len0 = WASM_VECTOR_LEN;
        const ret = wasm.wasmbrushworkengine_setSwirl(this.__wbg_ptr, val2, ptr0, len0, val3, val4, val5, val6);
        return ret !== 0;
    }
    /**
     * @param {string} mode
     * @param {number} strength
     * @param {number} fade
     * @param {number} seed
     * @returns {boolean}
     */
    setTransition(mode, strength, fade, seed) {
        const val2 = +strength;
        const val3 = +fade;
        const val4 = +seed;
        const ptr0 = passStringToWasm0(mode, wasm.__wbindgen_malloc, wasm.__wbindgen_realloc);
        const len0 = WASM_VECTOR_LEN;
        const ret = wasm.wasmbrushworkengine_setTransition(this.__wbg_ptr, ptr0, len0, val2, val3, val4);
        return ret !== 0;
    }
    /**
     * @param {number} time_secs
     * @param {number} dt_secs
     * @param {number} width_px
     * @param {number} height_px
     * @param {number} from
     * @param {number} to
     * @param {number} progress
     * @param {boolean} calm
     * @returns {number}
     */
    stepBetween(time_secs, dt_secs, width_px, height_px, from, to, progress, calm) {
        const ret = wasm.wasmbrushworkengine_stepBetween(this.__wbg_ptr, time_secs, dt_secs, width_px, height_px, from, to, progress, calm);
        return ret >>> 0;
    }
    /**
     * @param {number} time_secs
     * @param {number} dt_secs
     * @param {number} width_px
     * @param {number} height_px
     * @param {string | null | undefined} scene_id
     * @param {number | null | undefined} storyboard
     * @param {boolean} calm
     * @returns {number}
     */
    step(time_secs, dt_secs, width_px, height_px, scene_id, storyboard, calm) {
        const val2 = +time_secs;
        const val3 = +dt_secs;
        const val4 = +width_px;
        const val5 = +height_px;
        const val6 = +(isLikeNone(storyboard) ? 0 : storyboard);
        const val7 = +calm;
        var ptr0 = isLikeNone(scene_id) ? 0 : passStringToWasm0(scene_id, wasm.__wbindgen_malloc, wasm.__wbindgen_realloc);
        var len0 = WASM_VECTOR_LEN;
        const ret = wasm.wasmbrushworkengine_step(this.__wbg_ptr, val2, val3, val4, val5, ptr0, len0, !isLikeNone(storyboard), val6, val7);
        return ret >>> 0;
    }
    /**
     * @returns {number}
     */
    totalDots() {
        const ret = wasm.wasmbrushworkengine_totalDots(this.__wbg_ptr);
        return ret >>> 0;
    }
    /**
     * @param {number} from
     * @param {number} to
     * @returns {number}
     */
    transitionDuration(from, to) {
        const ret = wasm.wasmbrushworkengine_transitionDuration(this.__wbg_ptr, from, to);
        return ret;
    }
}
if (Symbol.dispose) WasmBrushworkEngine.prototype[Symbol.dispose] = WasmBrushworkEngine.prototype.free;
function __wbg_get_imports() {
    const import0 = {
        __proto__: null,
        __wbg_Error_208446807d0d1e30: function(arg0, arg1) {
            const ret = Error(getStringFromWasm0(arg0, arg1));
            return ret;
        },
        __wbg___wbindgen_memory_17a1178bc3328ea3: function() {
            const ret = wasm.memory;
            return ret;
        },
        __wbg___wbindgen_string_get_7ce8eee7fd327545: function(arg0, arg1) {
            const obj = arg1;
            const ret = typeof(obj) === 'string' ? obj : undefined;
            var ptr1 = isLikeNone(ret) ? 0 : passStringToWasm0(ret, wasm.__wbindgen_malloc, wasm.__wbindgen_realloc);
            var len1 = WASM_VECTOR_LEN;
            getDataViewMemory0().setInt32((arg0 >>> 0) + 4 * 1, len1, true);
            getDataViewMemory0().setInt32((arg0 >>> 0) + 4 * 0, ptr1, true);
        },
        __wbg___wbindgen_throw_4c88d8bf264fd984: function(arg0, arg1) {
            throw new Error(getStringFromWasm0(arg0, arg1));
        },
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
        "./brushwork_wasm_bg.js": import0,
    };
}

const WasmBrushworkEngineFinalization = (typeof FinalizationRegistry === 'undefined')
    ? { register: () => {}, unregister: () => {} }
    : new FinalizationRegistry(ptr => wasm.__wbg_wasmbrushworkengine_free(ptr, 1));

function addToExternrefTable0(obj) {
    const idx = wasm.__externref_table_alloc();
    wasm.__wbindgen_externrefs.set(idx, obj);
    return idx;
}

function getArrayF32FromWasm0(ptr, len) {
    ptr = ptr >>> 0;
    return getFloat32ArrayMemory0().subarray(ptr / 4, ptr / 4 + len);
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

let cachedFloat32ArrayMemory0 = null;
function getFloat32ArrayMemory0() {
    if (cachedFloat32ArrayMemory0 === null || cachedFloat32ArrayMemory0.byteLength === 0) {
        cachedFloat32ArrayMemory0 = new Float32Array(wasm.memory.buffer);
    }
    return cachedFloat32ArrayMemory0;
}

function getStringFromWasm0(ptr, len) {
    ptr = ptr >>> 0;
    return decodeText(getUint8ArrayMemory0().subarray(ptr, ptr + len));
}

let cachedUint32ArrayMemory0 = null;
function getUint32ArrayMemory0() {
    if (cachedUint32ArrayMemory0 === null || cachedUint32ArrayMemory0.byteLength === 0) {
        cachedUint32ArrayMemory0 = new Uint32Array(wasm.memory.buffer);
    }
    return cachedUint32ArrayMemory0;
}

let cachedUint8ArrayMemory0 = null;
function getUint8ArrayMemory0() {
    if (cachedUint8ArrayMemory0 === null || cachedUint8ArrayMemory0.byteLength === 0) {
        cachedUint8ArrayMemory0 = new Uint8Array(wasm.memory.buffer);
    }
    return cachedUint8ArrayMemory0;
}

function isLikeNone(x) {
    return x === undefined || x === null;
}

function passArray32ToWasm0(arg, malloc) {
    const ptr = malloc(arg.length * 4, 4) >>> 0;
    getUint32ArrayMemory0().set(arg, ptr / 4);
    WASM_VECTOR_LEN = arg.length;
    return ptr;
}

function passArray8ToWasm0(arg, malloc) {
    const ptr = malloc(arg.length * 1, 1) >>> 0;
    getUint8ArrayMemory0().set(arg, ptr / 1);
    WASM_VECTOR_LEN = arg.length;
    return ptr;
}

function passArrayF32ToWasm0(arg, malloc) {
    const ptr = malloc(arg.length * 4, 4) >>> 0;
    getFloat32ArrayMemory0().set(arg, ptr / 4);
    WASM_VECTOR_LEN = arg.length;
    return ptr;
}

function passArrayJsValueToWasm0(array, malloc) {
    const ptr = malloc(array.length * 4, 4) >>> 0;
    for (let i = 0; i < array.length; i++) {
        const add = addToExternrefTable0(array[i]);
        getDataViewMemory0().setUint32(ptr + 4 * i, add, true);
    }
    WASM_VECTOR_LEN = array.length;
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
    cachedFloat32ArrayMemory0 = null;
    cachedUint32ArrayMemory0 = null;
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
        module_or_path = new URL('brushwork_wasm_bg.wasm', import.meta.url);
    }
    const imports = __wbg_get_imports();

    if (typeof module_or_path === 'string' || (typeof Request === 'function' && module_or_path instanceof Request) || (typeof URL === 'function' && module_or_path instanceof URL)) {
        module_or_path = fetch(module_or_path);
    }

    const { instance, module } = await __wbg_load(await module_or_path, imports);

    return __wbg_finalize_init(instance, module);
}

export { initSync, __wbg_init as default };
