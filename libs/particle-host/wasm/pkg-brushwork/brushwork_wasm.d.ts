/* tslint:disable */
/* eslint-disable */

export class WasmBrushworkEngine {
    free(): void;
    [Symbol.dispose](): void;
    activeSceneIndex(): number;
    activeSceneName(): string;
    /**
     * Transactionally applies a live preview patch (entity placement/visibility/brush/dots +
     * concrete surface look knobs + theme role colour remaps) without rebuilding the engine.
     */
    applyPreviewPatchJson(patch_json: string): void;
    clearAllEntityOverrides(): void;
    clearEntityOverride(id: string): boolean;
    /**
     * Atomically restores authored `.pc` look & entity placements, clearing all live preview overrides.
     */
    clearPreviewPatch(): void;
    /**
     * Clears all durable runtime theme role colour overrides.
     */
    clearRoleOverrides(): void;
    entityBoundsJson(): string;
    entityIdsJson(): string;
    /**
     * Latest-frame draw-order instance ranges (`[{ id, entityIndex, first, count, depth }]`)
     * for depth-interleaved rendering with backplates.
     */
    entityRangesJson(): string;
    /**
     * Constructs a `WasmBrushworkEngine` from a `skin.book` JSON string plus packed binary
     * `.dwpt` v1 assets (`asset_keys[i]` occupies `asset_bytes[asset_offsets[i] .. +asset_lengths[i]]`).
     */
    static fromBookWithAssets(book_json: string, asset_keys: string[], asset_bytes: Uint8Array | number[], asset_offsets: Uint32Array | number[], asset_lengths: Uint32Array | number[], max_instances: number): WasmBrushworkEngine;
    instanceByteLen(): number;
    instanceBytes(): Uint8Array;
    instancePtr(): number;
    /**
     * Per-instance byte stride emitted by `step` / `stepBetween`.
     */
    static instanceStrideBytes(): number;
    /**
     * Exposes this WASM module's linear `WebAssembly.Memory` for zero-copy typed-array views
     * at `instancePtr()` and `paramsPtr()`.
     */
    static memory(): any;
    /**
     * Returns canonical `dotwork_brushwork::native_gaps` JSON array for a `BookDocument` JSON
     * string with no external `.dwpt` binary assets.
     */
    static nativeGapsJson(book_json: string): string;
    /**
     * Returns canonical `dotwork_brushwork::native_gaps` JSON array for a `BookDocument` JSON
     * string and packed binary `.dwpt` v1 assets (exact same single-source check used at export,
     * decoding real DWPT headers/parts so WASM and export gap reports always agree 100%).
     */
    static nativeGapsWithAssetsJson(book_json: string, asset_keys: string[], asset_bytes: Uint8Array | number[], asset_offsets: Uint32Array | number[], asset_lengths: Uint32Array | number[]): string;
    constructor(book_json: string, max_instances: number);
    /**
     * Number of `f32` values in the `BrushworkParams` uniform block.
     */
    static paramsF32Count(): number;
    paramsF32(): Float32Array;
    paramsPtr(): number;
    pickEntity(x: number, y: number, tolerance: number): string | undefined;
    sceneNamesJson(): string;
    setEntityOverride(id: string, scale: number, alpha: number, dx: number, dy: number): boolean;
    setPointer(x_norm: number, y_norm: number, active: boolean, down: boolean): void;
    /**
     * Installs or clears a durable runtime theme role colour override (`hex: undefined` clears).
     */
    setRoleOverride(role: string, hex?: string | null): void;
    setStrokeControls(life: number, length: number, size: number): void;
    setStrokePose(painting: string, rows: Float32Array | number[]): void;
    setSwirl(scene: number, id: string, arrow_index: number, speed: number, width: number, time: number): boolean;
    setTransition(mode: string, strength: number, fade: number, seed: number): boolean;
    stepBetween(time_secs: number, dt_secs: number, width_px: number, height_px: number, from: number, to: number, progress: number, calm: boolean): number;
    step(time_secs: number, dt_secs: number, width_px: number, height_px: number, scene_id: string | null | undefined, storyboard: number | null | undefined, calm: boolean): number;
    totalDots(): number;
    transitionDuration(from: number, to: number): number;
}

export type InitInput = RequestInfo | URL | Response | BufferSource | WebAssembly.Module;

export interface InitOutput {
    readonly memory: WebAssembly.Memory;
    readonly __wbg_wasmbrushworkengine_free: (a: number, b: number) => void;
    readonly wasmbrushworkengine_activeSceneIndex: (a: number) => number;
    readonly wasmbrushworkengine_activeSceneName: (a: number) => [number, number];
    readonly wasmbrushworkengine_applyPreviewPatchJson: (a: number, b: number, c: number) => [number, number];
    readonly wasmbrushworkengine_clearAllEntityOverrides: (a: number) => void;
    readonly wasmbrushworkengine_clearEntityOverride: (a: number, b: number, c: number) => number;
    readonly wasmbrushworkengine_clearPreviewPatch: (a: number) => void;
    readonly wasmbrushworkengine_clearRoleOverrides: (a: number) => void;
    readonly wasmbrushworkengine_entityBoundsJson: (a: number) => [number, number];
    readonly wasmbrushworkengine_entityIdsJson: (a: number) => [number, number];
    readonly wasmbrushworkengine_entityRangesJson: (a: number) => [number, number];
    readonly wasmbrushworkengine_fromBookWithAssets: (a: number, b: number, c: number, d: number, e: number, f: number, g: number, h: number, i: number, j: number, k: number) => [number, number, number];
    readonly wasmbrushworkengine_instanceByteLen: (a: number) => number;
    readonly wasmbrushworkengine_instanceBytes: (a: number) => [number, number];
    readonly wasmbrushworkengine_instancePtr: (a: number) => number;
    readonly wasmbrushworkengine_instanceStrideBytes: () => number;
    readonly wasmbrushworkengine_memory: () => any;
    readonly wasmbrushworkengine_nativeGapsJson: (a: number, b: number) => [number, number, number, number];
    readonly wasmbrushworkengine_nativeGapsWithAssetsJson: (a: number, b: number, c: number, d: number, e: number, f: number, g: number, h: number, i: number, j: number) => [number, number, number, number];
    readonly wasmbrushworkengine_new: (a: number, b: number, c: number) => [number, number, number];
    readonly wasmbrushworkengine_paramsF32: (a: number) => [number, number];
    readonly wasmbrushworkengine_paramsF32Count: () => number;
    readonly wasmbrushworkengine_paramsPtr: (a: number) => number;
    readonly wasmbrushworkengine_pickEntity: (a: number, b: number, c: number, d: number) => [number, number];
    readonly wasmbrushworkengine_sceneNamesJson: (a: number) => [number, number];
    readonly wasmbrushworkengine_setEntityOverride: (a: number, b: number, c: number, d: number, e: number, f: number, g: number) => number;
    readonly wasmbrushworkengine_setPointer: (a: number, b: number, c: number, d: number, e: number) => void;
    readonly wasmbrushworkengine_setRoleOverride: (a: number, b: number, c: number, d: number, e: number) => [number, number];
    readonly wasmbrushworkengine_setStrokeControls: (a: number, b: number, c: number, d: number) => void;
    readonly wasmbrushworkengine_setStrokePose: (a: number, b: number, c: number, d: number, e: number) => [number, number];
    readonly wasmbrushworkengine_setSwirl: (a: number, b: number, c: number, d: number, e: number, f: number, g: number, h: number) => number;
    readonly wasmbrushworkengine_setTransition: (a: number, b: number, c: number, d: number, e: number, f: number) => number;
    readonly wasmbrushworkengine_step: (a: number, b: number, c: number, d: number, e: number, f: number, g: number, h: number, i: number, j: number) => number;
    readonly wasmbrushworkengine_stepBetween: (a: number, b: number, c: number, d: number, e: number, f: number, g: number, h: number, i: number) => number;
    readonly wasmbrushworkengine_totalDots: (a: number) => number;
    readonly wasmbrushworkengine_transitionDuration: (a: number, b: number, c: number) => number;
    readonly __wbindgen_malloc: (a: number, b: number) => number;
    readonly __wbindgen_realloc: (a: number, b: number, c: number, d: number) => number;
    readonly __wbindgen_free: (a: number, b: number, c: number) => void;
    readonly __wbindgen_externrefs: WebAssembly.Table;
    readonly __externref_table_dealloc: (a: number) => void;
    readonly __externref_table_alloc: () => number;
    readonly __externref_drop_slice: (a: number, b: number) => void;
    readonly __wbindgen_start: () => void;
}

export type SyncInitInput = BufferSource | WebAssembly.Module;

/**
 * Instantiates the given `module`, which can either be bytes or
 * a precompiled `WebAssembly.Module`.
 *
 * @param {{ module: SyncInitInput }} module - Passing `SyncInitInput` directly is deprecated.
 *
 * @returns {InitOutput}
 */
export function initSync(module: { module: SyncInitInput } | SyncInitInput): InitOutput;

/**
 * If `module_or_path` is {RequestInfo} or {URL}, makes a request and
 * for everything else, calls `WebAssembly.instantiate` directly.
 *
 * @param {{ module_or_path: InitInput | Promise<InitInput> }} module_or_path - Passing `InitInput` directly is deprecated.
 *
 * @returns {Promise<InitOutput>}
 */
export default function __wbg_init (module_or_path?: { module_or_path: InitInput | Promise<InitInput> } | InitInput | Promise<InitInput>): Promise<InitOutput>;
