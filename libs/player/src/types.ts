// Public types of @dotwork/player (docs/export-and-player-api.md, sections 2-3).
//
// `DotworkBundleRef<T>` is what `dotwork-export`'s TypeScript codegen (`typescript(&bundle, name)`,
// `--types`) declares a `.dotwork` import as:
//
//   import type { DotworkBundleRef } from '@dotwork/player';
//   export interface CurrentsConfig { params: {...}; roles: {...}; slots: {...}; scenes: ...;
//     states: {...}; drivers: {...}; cues: ...; parts: never; }
//   declare const bundle: DotworkBundleRef<CurrentsConfig>;
//
// Every generated `<Name>Config` satisfies `DotworkConfigShape`; the React props, the element and the
// player's methods are typed from it, so a host gets the bundle's own ids and value types.

import type { PublishedBundle, RenderDocument, RenderPlan } from '@dotwork/render-host/player-wasm';
import type { DotworkBundleJson } from './bundle.ts';
import type { LoadedDotwork } from './container.ts';

/** What a generated `<Name>Config` declares. Empty id sets are `Record<string, never>` / `never`. */
export interface DotworkConfigShape {
  params: object;
  roles: object;
  slots: object;
  scenes: string;
  states: object;
  drivers: object;
  cues: string;
  parts: string;
}

/** The config of a bundle whose ids aren't known at compile time. */
export interface AnyDotworkConfig {
  params: Record<string, ParamInput>;
  roles: Record<string, string>;
  slots: Record<string, SlotInput>;
  scenes: string;
  states: Record<string, string>;
  drivers: Record<string, number>;
  cues: string;
  parts: string;
}

declare const dotworkConfig: unique symbol;

/**
 * A `.dotwork` a host passes to the player: a URL (the file, or a progressive manifest with its
 * `.dotwork.assets/` chunks beside it), the file's bytes, a `Blob`/`Response`, the parsed bundle
 * (JSON `.dotwork` or legacy `render-bundle/v2`), or an already-read bundle. Branded with its config
 * so typed hosts autocomplete its ids. Pure data: no player code ever travels inside it.
 */
export type DotworkBundleRef<T extends DotworkConfigShape = AnyDotworkConfig> = DotworkSource & {
  readonly [dotworkConfig]?: T;
};

export type DotworkSource =
  | string
  | URL
  | ArrayBuffer
  | Uint8Array
  | Blob
  | Response
  | DotworkBundleJson
  | PublishedBundle
  | LoadedDotwork;

/** The config a bundle ref was generated with (`AnyDotworkConfig` for an untyped ref). */
export type ConfigOf<R> = R extends { readonly [dotworkConfig]?: infer T }
  ? T extends DotworkConfigShape
    ? T
    : AnyDotworkConfig
  : AnyDotworkConfig;

/** A part id: the generated union, or any entity id while parts have no schema (`never`). */
export type PartId<T extends DotworkConfigShape> = [T['parts']] extends [never] ? string : T['parts'];
/** A scene id: the generated union, or any id when the bundle declares none. */
export type SceneId<T extends DotworkConfigShape> = [T['scenes']] extends [never] ? string : T['scenes'];
export type CueId<T extends DotworkConfigShape> = [T['cues']] extends [never] ? string : T['cues'];
export type DriverId<T extends DotworkConfigShape> = Extract<keyof T['drivers'], string> | BuiltInDriver;

/** Drivers every player feeds when the skin binds them. */
export type BuiltInDriver = 'scroll' | 'aspect' | 'pointerX' | 'pointerY' | 'hover';

export type ParamInput = number | boolean | string | [number, number] | [number, number, number];

/** A live slot fill: text, JSON data, a URL, or a live image/video/canvas/stream (uploaded per frame). */
export type SlotInput =
  | string
  | { text: string }
  | { json: unknown }
  | { asset: string }
  | { url: string; crossOrigin?: '' | 'anonymous' | 'use-credentials' }
  | HTMLImageElement
  | HTMLCanvasElement
  | HTMLVideoElement
  | ImageBitmap
  | OffscreenCanvas
  | MediaStream
  | null;

export type TypedParams<T extends DotworkConfigShape> = {
  [K in keyof T['params']]?: T['params'][K];
};
export type TypedRoles<T extends DotworkConfigShape> = { [K in keyof T['roles']]?: string };
export type TypedSlots<T extends DotworkConfigShape> = {
  [K in keyof T['slots']]?: T['slots'][K] extends string ? string | { text: string } | null : SlotInput;
};
export type TypedStates<T extends DotworkConfigShape> = { [K in keyof T['states']]?: T['states'][K] };

/** A subscribable 60fps signal: Framer Motion `MotionValue`, a GSAP/Lenis/signal wrapper, ... */
export interface DriverSubscribable {
  get(): number;
  on?(event: 'change', listener: (value: number) => void): (() => void) | void;
  subscribe?(listener: (value: number) => void): (() => void) | { unsubscribe(): void } | void;
}

/** A driver's source: a value, a callback polled each frame, or a subscribable. Never a React state. */
export type DriverInput = number | boolean | (() => number) | DriverSubscribable;

export type TypedDrivers<T extends DotworkConfigShape> = {
  [K in Extract<keyof T['drivers'], string> | BuiltInDriver]?: DriverInput;
};

/**
 * A transition override. Shader skins read `curve` and `duration`; Brushwork books read `kind`
 * (`wind`, `river`, `whirl`, `burst`, `morph`, `cut`), `mode` (a Fluid Wind mode) and the rest as
 * that transition's own fields.
 */
export interface TransitionInput {
  /** Seconds. */
  duration?: number;
  /** `spring(0)` Smooth, `spring(0.15)` Snappy, `spring(0.35)` Bouncy, `easeOut`, `linear`, `cubic(...)`. */
  curve?: string;
  mode?: 'auto' | 'native_engine' | 'cross_dissolve' | 'cut' | string;
  kind?: 'wind' | 'river' | 'whirl' | 'burst' | 'morph' | 'cut' | string;
  [field: string]: unknown;
}

export type RollMode = 'sweet_only' | 'explore15' | 'full_range';
export type Fit = 'cover' | 'contain' | 'fill';
export type CalmSetting = boolean | 'auto';
export type PreloadPolicy = 'initial' | 'lazy' | 'all';
export type RuntimeClass = 'sandboxed-gpu' | 'brushwork' | 'web-frame' | 'portable-gpu';
export type Capability =
  | 'wgsl'
  | 'brushwork-gpu'
  | 'brushwork-js'
  | 'web-frame'
  | 'portable-gpu'
  | 'gpu-engine-js';

/**
 * Host trust policy governing execution of optional `behavior.js` scripts bundled in `.dotwork`
 * archives (matches Apple `DotworkScriptTrustPolicy`). Defaults to `'refuse'` so untrusted
 * `sandboxed-gpu` / `brushwork` bundles never run arbitrary executable JS in the host page.
 */
export type ScriptTrustPolicy =
  | { mode: 'refuse' }
  | { mode: 'allow-verified'; sha256: readonly string[] }
  | { mode: 'allow-all' };

export type CueSource = 'host' | 'crossing' | 'interaction';

export interface CueEvent {
  id: string;
  source: CueSource;
  /** Player time it fired at, in seconds. */
  time: number;
}

export interface PlayerStateEvent {
  scene: string | null;
  /** The active state of each layer. */
  layers: Record<string, string | null>;
  transitioning: boolean;
}

export type DotworkErrorCode =
  | 'invalid-bundle'
  | 'unsupported-runtime'
  | 'network'
  | 'integrity'
  | 'webgl-unavailable'
  | 'engine'
  | 'unknown-id'
  | 'invalid-value'
  | 'disposed';

export class DotworkError extends Error {
  readonly code: DotworkErrorCode;
  readonly detail?: unknown;
  constructor(code: DotworkErrorCode, message: string, detail?: unknown) {
    super(message);
    this.name = 'DotworkError';
    this.code = code;
    this.detail = detail;
  }
}

/** A public param, read from the bundle's interface and its module's dial. */
export interface InterfaceParam {
  id: string;
  label: string | null;
  node: string;
  param: string;
  kind: 'number' | 'bool' | 'color' | 'choice' | 'seed' | 'vec2' | 'vec3' | 'camera3d' | string;
  default: unknown;
  min: number | null;
  max: number | null;
  step: number | null;
  /** `[lo, hi]` of a `sweet_range` press policy. */
  sweet: [number, number] | null;
  options: string[] | null;
}

export interface InterfaceSlot {
  id: string;
  label: string | null;
  kind: 'text' | 'image' | 'mask' | 'video' | 'data' | 'surface' | string;
  node: string;
  port: string;
  /** Text for a text slot, an asset key for an image or mask slot. */
  fallback: string | null;
}

export interface InterfaceLayer {
  id: string;
  node: string;
  layer: string;
  states: string[];
}

/** Everything a host can touch: the resolved public interface plus capabilities (`onReady`). */
export interface PlayerInterface {
  runtimeClass: RuntimeClass | string;
  engine: 'wgsl' | 'brushwork' | 'web-frame' | 'portable-gpu';
  skinHash: string | null;
  params: InterfaceParam[];
  roles: Array<{ role: string; targets: Array<{ node: string; param: string }> }>;
  slots: InterfaceSlot[];
  scenes: Array<{ id: string; label: string | null }>;
  states: InterfaceLayer[];
  cues: Array<{ id: string; label: string | null }>;
  drivers: Array<{ id: string; label: string | null; kind: string }>;
  parts: Array<{ id: string; label: string | null }>;
  capabilities: {
    required: string[];
    supported: string[];
    deterministic: boolean;
    capture: boolean;
    parts: boolean;
    liveMedia: boolean;
  };
}

export interface RollResult {
  seed: string;
  mode: RollMode;
  /** Rolled values by node then param, as the reader reports them. */
  diceLedger: unknown;
}

/** `getSnapshot()`: exactly what is showing, for bookmarks, shareable URLs and press scoring. */
export interface PlayerSnapshot {
  time: number;
  scene: string | null;
  layers: Record<string, string | null>;
  transitioning: boolean;
  params: Record<string, unknown>;
  roles: Record<string, string>;
  drivers: Record<string, number | boolean>;
  diceLedger: RenderPlan['dice_ledger'] | null;
  receipt: {
    seed: string | null;
    skinHash: string | null;
    diceLedger: RenderPlan['dice_ledger'] | null;
    inputHashes: Record<string, string>;
    gpuMs: number | null;
  };
  frame: { width: number; height: number; dpr: number; fps: number; lastFrameMs: number | null; frames: number };
}

/** One frame made for a controlled time (`renderFrameAt`). */
export interface RenderedFrame {
  time: number;
  width: number;
  height: number;
  plan: RenderPlan | null;
  canvas: HTMLCanvasElement | null;
  /** What the kept controls did up to `time`, oldest first. */
  events: CueEvent[];
  toBlob(type?: string, quality?: number): Promise<Blob>;
}

export interface CaptureOptions {
  width?: number;
  height?: number;
  /** Backing pixels per CSS pixel; default the live canvas's. */
  scale?: number;
  /** A region of the frame, in CSS pixels of the output. */
  region?: { x: number; y: number; width: number; height: number };
  /** Player time; default now. */
  time?: number;
}

export type { DotworkBundleJson, LoadedDotwork, PublishedBundle, RenderDocument, RenderPlan };
