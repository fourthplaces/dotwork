// Dedicated Brushwork WASM entry (`@dotwork/particle-host/brushwork-wasm`):
// Loads `wasm/pkg-brushwork/brushwork_wasm.js` (`WasmBrushworkEngine` over pure
// `dotwork-brushwork`). Kept strictly separate from lean `@dotwork/render-host/player-wasm` (< 1 MB).

import initBrushworkWasm, {
  initSync,
  WasmBrushworkEngine,
} from '../wasm/pkg-brushwork/brushwork_wasm.js';

export { WasmBrushworkEngine };

/** Canonical URL to the bundled `pkg-brushwork` `.wasm` binary (safe for Node `readFileSync` and browser preloads). */
export const BRUSHWORK_WASM_URL = new URL('../wasm/pkg-brushwork/brushwork_wasm_bg.wasm', import.meta.url);

export interface BrushworkEntityBound {
  id: string;
  visible: boolean;
  minX: number;
  minY: number;
  maxX: number;
  maxY: number;
  depth: number;
  presence: number;
}

export interface BrushworkEntityRange {
  id: string;
  entityIndex: number;
  first: number;
  count: number;
  depth: number;
}

let initPromise: Promise<void> | null = null;
let initialized = false;

/** Lazily initializes `pkg-brushwork` WASM once per runtime context. */
export function loadBrushworkWasm(moduleOrUrl?: Parameters<typeof initBrushworkWasm>[0]): Promise<void> {
  if (initialized) return Promise.resolve();
  if (!initPromise) {
    initPromise = Promise.resolve(initBrushworkWasm(moduleOrUrl))
      .then(() => {
        initialized = true;
      })
      .catch((err) => {
        initPromise = null;
        throw err;
      });
  }
  return initPromise;
}

/** Returns true once `pkg-brushwork` WASM has been initialized in this runtime context. */
export function isBrushworkWasmReady(): boolean {
  return initialized;
}

/** Synchronously initializes `pkg-brushwork` WASM from preloaded bytes (e.g. Node tests / inline embeds). */
export function initBrushworkWasmSync(bytes: BufferSource | WebAssembly.Module): void {
  if (initialized) return;
  initSync({ module: bytes });
  initialized = true;
}

/**
 * Constructs a `WasmBrushworkEngine` from a `skin.book` JSON string (or object) plus optional
 * `.dwpt` v1 binary painting assets keyed by bundle asset key (`sha256:...`).
 */
export function createBrushworkWasmEngine(
  book: string | Record<string, unknown>,
  assets?: ReadonlyMap<string, Uint8Array> | Record<string, Uint8Array> | null,
  maxInstances = 65_536,
): WasmBrushworkEngine {
  const bookJson = typeof book === 'string' ? book : JSON.stringify(book);
  const entries: Array<[string, Uint8Array]> = [];
  if (assets instanceof Map) {
    for (const [k, v] of assets.entries()) entries.push([k, v]);
  } else if (assets && typeof assets === 'object') {
    for (const [k, v] of Object.entries(assets)) {
      if (v instanceof Uint8Array) entries.push([k, v]);
    }
  }
  if (entries.length === 0) {
    return new WasmBrushworkEngine(bookJson, maxInstances);
  }
  let totalBytes = 0;
  for (const [, bytes] of entries) totalBytes += bytes.byteLength;
  const flat = new Uint8Array(totalBytes);
  const keys: string[] = [];
  const offsets = new Uint32Array(entries.length);
  const lengths = new Uint32Array(entries.length);
  let cursor = 0;
  for (let i = 0; i < entries.length; i++) {
    const [k, bytes] = entries[i]!;
    keys.push(k);
    offsets[i] = cursor;
    lengths[i] = bytes.byteLength;
    flat.set(bytes, cursor);
    cursor += bytes.byteLength;
  }
  return WasmBrushworkEngine.fromBookWithAssets(bookJson, keys, flat, offsets, lengths, maxInstances);
}

/**
 * Zero-copy read-only `Uint8Array` view over the latest stepped brushstroke instance buffer in
 * WASM linear memory. Valid only until the next `step` / `free` / WASM allocation.
 */
export function viewBrushworkInstances(engine: WasmBrushworkEngine, instanceCount: number): Uint8Array {
  const stride = WasmBrushworkEngine.instanceStrideBytes();
  const byteLen = Math.max(0, instanceCount * stride);
  if (byteLen === 0) return new Uint8Array(0);
  const mem = WasmBrushworkEngine.memory() as WebAssembly.Memory;
  return new Uint8Array(mem.buffer, engine.instancePtr(), byteLen);
}

export interface BrushworkNativeGap {
  kind:
    | 'uncoveredBackplate'
    | 'unsupportedShape'
    | 'unsupportedEntity'
    | 'missingPainting'
    | 'unsupportedFlowOp'
    | 'unsupportedFormFeature'
    | 'unsupportedSceneFeature'
    | 'unsupportedHoldFeature'
    | 'unsupportedLookPreset'
    | 'unsupportedLookFeature';
  id?: string;
  scene?: string;
  hold?: string;
  entity?: string;
  form?: string;
  shape?: string;
  painting?: string;
  op?: string;
  reason?: string;
  jsSupported?: boolean;
  preset?: string;
  feature?: string;
  detail?: string;
}

/**
 * Queries the single-source Rust `dotwork_brushwork::native_gaps` check directly via WASM so
 * Studio and Web players share the exact same gap report (including real `.dwpt` content and
 * part tables) as `dotwork-compiler` export.
 */
export function nativeBrushworkGaps(
  book: string | Record<string, unknown>,
  assets?: ReadonlyMap<string, Uint8Array> | Record<string, Uint8Array>,
): BrushworkNativeGap[] {
  const bookJson = typeof book === 'string' ? book : JSON.stringify(book);
  const entries = assets
    ? assets instanceof Map
      ? Array.from(assets.entries())
      : Object.entries(assets)
    : [];
  if (entries.length === 0) {
    return JSON.parse(WasmBrushworkEngine.nativeGapsJson(bookJson)) as BrushworkNativeGap[];
  }
  const keys: string[] = [];
  const offsets = new Uint32Array(entries.length);
  const lengths = new Uint32Array(entries.length);
  let total = 0;
  for (let i = 0; i < entries.length; i++) {
    keys.push(entries[i]![0]);
    offsets[i] = total;
    lengths[i] = entries[i]![1].byteLength;
    total += entries[i]![1].byteLength;
  }
  const packed = new Uint8Array(total);
  for (let i = 0; i < entries.length; i++) {
    packed.set(entries[i]![1], offsets[i]!);
  }
  return JSON.parse(
    WasmBrushworkEngine.nativeGapsWithAssetsJson(bookJson, keys, packed, offsets, lengths),
  ) as BrushworkNativeGap[];
}

export interface BrushworkEntityPreviewPatch {
  offsetX?: number | null;
  offsetY?: number | null;
  scaleMul?: number | null;
  alphaMul?: number | null;
  rotationRad?: number | null;
  depthOffset?: number | null;
  visible?: boolean | null;
  highlightKeep?: boolean | null;
  highlightHide?: boolean | null;
  highlightDim?: boolean | null;
  brush?: number | null;
  dots?: number | null;
}

export interface BrushworkPreviewPatch {
  replace?: boolean;
  look?: Record<string, unknown> | null;
  roles?: Record<string, string | null> | null;
  entities?: Record<string, BrushworkEntityPreviewPatch | null> | null;
}

/**
 * Transactionally applies a live Studio preview patch (entity placement/visibility/brush/dots +
 * concrete native look knobs) onto an existing `WasmBrushworkEngine` without rebuilding it.
 */
export function applyBrushworkPreviewPatch(
  engine: WasmBrushworkEngine,
  patch: BrushworkPreviewPatch,
): void {
  engine.applyPreviewPatchJson(JSON.stringify(patch));
}

/**
 * Atomically clears all live Studio preview overrides on `engine`, restoring exact authored `.pc` state.
 */
export function clearBrushworkPreviewPatch(engine: WasmBrushworkEngine): void {
  engine.clearPreviewPatch();
}

/**
 * Zero-copy read-only `Uint8Array` view over the latest `BrushworkParams` uniform block in
 * WASM linear memory. Valid only until the next `step` / `free` / WASM allocation.
 */
export function viewBrushworkParams(engine: WasmBrushworkEngine): Uint8Array {
  const byteLen = WasmBrushworkEngine.paramsF32Count() * 4;
  const mem = WasmBrushworkEngine.memory() as WebAssembly.Memory;
  return new Uint8Array(mem.buffer, engine.paramsPtr(), byteLen);
}
