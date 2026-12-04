// Lean public reader for @dotwork/render-host (`@dotwork/render-host/reader`).
//
// The shared reader WASM (`wasm/pkg-reader`, `WasmRenderPlayer`) behind a typed JSON adapter, plus the
// pure plan helper that blends a scene transition's passes. This is the only way a consumer player
// reaches the reader: it imports nothing from the studio (no `pkg-studio`, no `RenderWasmSession`, no
// stage protocol, no inspector) and nothing from this package's root barrel.
//
// Loading the WASM:
// - `loadReader()` fetches `runtime_wasm_bg.wasm` beside the glue (`new URL(..., import.meta.url)`, which
//   Vite and esbuild resolve as an ordinary asset). Pass a URL, `Response`, bytes or a compiled
//   `WebAssembly.Module` to load it from elsewhere.
// - `initReaderSync(bytes)` instantiates it synchronously (Node, tests, workers that already hold the
//   bytes).

import initReaderWasm, {
  initSync,
  seedToVec4 as wasmSeedToVec4,
  WasmRenderPlayer,
} from '../wasm/pkg-reader/runtime_wasm.js';
import type {
  PublicInterface,
  PublishedBundle,
  RenderPlan,
  SlotInputValue,
} from './runtime/types.ts';

export type {
  BundledAsset,
  CanvasEngine,
  CompiledShaderBundle,
  EvaluatedPass,
  FrameUniforms,
  GraphNode,
  ModuleManifest,
  PackedDials,
  ParamSpec,
  ParamValue,
  PresetSpec,
  PublicInterface,
  PublishedBundle,
  RenderDocument,
  RenderFrameInput,
  RenderPlan,
  RenderPlanTransition,
  SlotInputValue,
  SlotKind,
} from './runtime/types.ts';
export { resolveBlendedPass } from './runtime/utils.ts';
export { ArtworkPlayer, ARTWORK_STATUS, type ArtworkFramePlan, type ArtworkPassPlan, type ArtworkPreflight, type ArtworkEvent, type ArtworkNodeRoll, type ArtworkPlayerOptions } from './artworkReader.ts';

/** Where the reader WASM comes from when it isn't beside the glue. */
export type ReaderWasmSource =
  | BufferSource
  | WebAssembly.Module
  | URL
  | string
  | Response
  | Promise<Response>;

/** The surface a frame is evaluated for, in backing pixels. */
export interface ReaderViewport {
  width: number;
  height: number;
  backing_scale: number;
  /** Millimetres per backing pixel, when the host knows the display's physical size. */
  mm_per_px?: number | null;
}

/** The host's clocks for one evaluation (dotwork-eval `FrameClock`). */
export interface ReaderClock {
  /** Drives scene transitions and driver filters. Monotonic player time. */
  transition_secs: number;
  /** Drives module states (taps, loops). */
  cue_clock: { mode: 'free_running' | 'paused'; secs: number };
  /** Drives ambient motion. */
  ambient_secs: number;
  since_last_input_secs: number;
  /** Reduced motion: transitions land at once and nothing animates on its own. */
  calm: boolean;
}

/** How to go to a scene (dotwork-eval `SceneTransitionRequest`); missing members take the defaults. */
export interface ReaderTransition {
  duration_secs?: number;
  /** `spring(0)`, `spring(0.15)`, `easeOut`, `linear`, `cubic(a,b,c,d)`, ... */
  curve?: string;
  mode?: 'auto' | 'native_engine' | 'cross_dissolve' | 'cut';
}

export type ReaderDriverValue = { kind: 'scalar'; value: number } | { kind: 'bool'; value: boolean };

export type ReaderRollMode = 'sweet_only' | 'explore15' | 'full_range';

let readyPromise: Promise<void> | null = null;
let ready = false;

/** Whether the reader WASM is instantiated. */
export function isReaderReady(): boolean {
  return ready;
}

/** Instantiate the reader WASM synchronously from its bytes or a compiled module. Idempotent. */
export function initReaderSync(module: BufferSource | WebAssembly.Module): void {
  if (ready) return;
  initSync({ module });
  ready = true;
  readyPromise = Promise.resolve();
}

/**
 * Instantiate the reader WASM once per page. Without `source` the glue's own
 * `new URL('runtime_wasm_bg.wasm', import.meta.url)` is fetched. A failed load can be retried.
 */
export function loadReader(source?: ReaderWasmSource): Promise<void> {
  if (ready) return Promise.resolve();
  if (!readyPromise) {
    const pending = (async () => {
      if (source === undefined) await initReaderWasm();
      else await initReaderWasm({ module_or_path: source });
      ready = true;
    })();
    readyPromise = pending;
    pending.catch(() => {
      if (readyPromise === pending) readyPromise = null;
    });
  }
  return readyPromise;
}

function parse(text: string): unknown {
  try {
    return JSON.parse(text) as unknown;
  } catch {
    return text;
  }
}

/** Four floats in 0..1 from a seed string (the reader's `seedToVec4`). */
export function seedToVec4(seed: string): Float32Array {
  if (!ready) throw new Error('The Dotwork reader WASM is not loaded yet: await loadReader() first.');
  return wasmSeedToVec4(seed);
}

/**
 * One `render-bundle/v2`, playing in the reader WASM: JSON in, JSON out, typed. Every method throws
 * what the reader throws (a refused id or value) and nothing else; nothing here touches the DOM.
 */
export class ReaderPlayer {
  private inner: WasmRenderPlayer | null;

  constructor(bundle: PublishedBundle | string) {
    if (!ready) throw new Error('The Dotwork reader WASM is not loaded yet: await loadReader() first.');
    this.inner = new WasmRenderPlayer(typeof bundle === 'string' ? bundle : JSON.stringify(bundle));
  }

  get disposed(): boolean {
    return this.inner === null;
  }

  private get player(): WasmRenderPlayer {
    if (!this.inner) throw new Error('This reader player was freed.');
    return this.inner;
  }

  /** The bundle's public interface: params, roles, slots, cues, drivers. */
  getInterface(): PublicInterface {
    return JSON.parse(this.player.getInterfaceJson()) as PublicInterface;
  }

  setPublicParam(id: string, value: unknown): unknown {
    return parse(this.player.setPublicParamJson(id, JSON.stringify(value)));
  }

  setRoleColor(role: string, hex: string): unknown {
    return parse(this.player.setRoleColorJson(role, hex));
  }

  setInput(slot: string, input: SlotInputValue): unknown {
    return parse(this.player.setInputJson(slot, JSON.stringify(input)));
  }

  fireCue(cueId: string, clock: ReaderClock): unknown {
    return parse(this.player.fireCueJson(cueId, JSON.stringify(clock)));
  }

  setCueBeats(beats: unknown): void {
    this.player.setCueBeatsJson(JSON.stringify(beats));
  }

  setDriver(driver: string, value: number | boolean | ReaderDriverValue, clock: ReaderClock): unknown {
    const wire: ReaderDriverValue =
      typeof value === 'boolean'
        ? { kind: 'bool', value }
        : typeof value === 'number'
          ? { kind: 'scalar', value }
          : value;
    return parse(this.player.setDriverJson(driver, JSON.stringify(wire), JSON.stringify(clock)));
  }

  goToScene(sceneId: string, transition: ReaderTransition | null, clock: ReaderClock): unknown {
    return parse(
      this.player.goToSceneJson(sceneId, transition ? JSON.stringify(transition) : null, JSON.stringify(clock)),
    );
  }

  roll(
    seed: string,
    mode: ReaderRollMode = 'sweet_only',
    policy = 'respect_locks',
    locked: ReadonlyArray<{ node: string; param: string }> = [],
  ): unknown {
    return parse(
      this.player.rollJson(seed, JSON.stringify(mode), JSON.stringify(policy), JSON.stringify(locked)),
    );
  }

  resetSim(): void {
    this.player.resetSim();
  }

  /** Evaluate the frame for a viewport and clock. */
  tick(viewport: ReaderViewport, clock: ReaderClock): RenderPlan {
    return JSON.parse(this.player.tickJson(JSON.stringify(viewport), JSON.stringify(clock))) as RenderPlan;
  }

  free(): void {
    const inner = this.inner;
    this.inner = null;
    inner?.free();
  }
}
