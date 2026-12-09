// Framework-agnostic contracts for Dotwork live backing components (`target: "web"`)
// and portable zero-DOM behavior scripts (`target: "behavior"` -> `behavior.js`).

import type { MountControl } from '@dotwork/stage-protocol';

export type RenderMode = 'canvas' | 'preview' | 'export';

export interface CodeBoxRect {
  x: number;
  y: number;
  width: number;
  height: number;
}

export interface BackingComponentContext {
  /** Container DOM element owned by this backing widget mount. */
  el: HTMLElement;
  /** Calm `'canvas'` on the edit stage, live interactive in `'preview'` / `'export'`. */
  renderMode: RenderMode;
  /** Project a Paperclip-authored named slot (`slot pin`, `slot overlay`) inside this widget. */
  mountSlot: (name: string, outletEl: HTMLElement) => () => void;
  /** Emit a structured semantic event back to the host / Studio. */
  emit: (event: string, payload?: unknown) => void;
  /** Toggle a Paperclip component variant on the owning node. */
  setVariant: (name: string, active: boolean) => void;
  /** Read measured sibling rects in canvas space (useful for HUD/widget coordination). */
  getSiblingRects: () => Array<{ id: string; rect: CodeBoxRect }>;
  /**
   * Send a canonical target-agnostic `MountControl` (`scene`, `driver`, `param`, `cue`, `role`,
   * `playing`, `calm`) to a mounted cross-target child engine inside this component, addressed by
   * `HTMLElement`, `data-pc-name`, `data-pc-mount-component`, `virtId`, or `'*'` (first mount).
   */
  controlMount?: (target: string | HTMLElement, control: MountControl) => boolean;
  /** Resolve a workspace asset relative path pinned to the active live or historical `TreeView`. */
  assetUrl?: (relPath: string) => string;
}

export interface BackingComponentInstance {
  /** Update props/variants in-place without tearing down WebGL/Map/Canvas state. */
  update?: (
    nextProps: Record<string, unknown>,
    nextVariants: Record<string, boolean>,
    renderMode: RenderMode,
  ) => void;
  /** Optional per-frame tick (called only in `'preview'` or `'export'` modes unless opted in). */
  tick?: (dt: number, input: BehaviorInput) => void;
  /** Optional state snapshot preserved across live HMR or History Mode script swaps. */
  snapshot?: () => unknown;
  /** Optional state restore invoked inside a guarded try/catch after a script swap. */
  restore?: (state: unknown) => void;
  /** Tear down event listeners, animation frames, and GPU resources. */
  unmount?: () => void;
}

export interface BackingComponentModule {
  mount: (
    ctx: BackingComponentContext,
    props: Record<string, unknown>,
    variants: Record<string, boolean>,
  ) => BackingComponentInstance | void;
}

export interface CodeRuntimeError {
  moduleName: string;
  phase: 'load' | 'mount' | 'update' | 'tick' | 'unmount';
  message: string;
  stack?: string;
  file?: string;
  line?: number;
  column?: number;
}

export interface ActorTransform {
  /** Normalized canvas X center (0..1) or target X position. */
  x?: number;
  /** Normalized canvas Y center (0..1) or target Y position. */
  y?: number;
  /** Depth offset in scene units. */
  z?: number;
  /** Uniform scale multiplier (1 = unchanged). */
  scale?: number;
  /** Opacity multiplier (0..1). */
  opacity?: number;
}

export interface ActorHitRect {
  id: string;
  x: number;
  y: number;
  width: number;
  height: number;
}

export interface BehaviorInput {
  time: number;
  pointerX?: number;
  pointerY?: number;
  pointerDown?: boolean;
  scrollY?: number;
  viewportWidth?: number;
  viewportHeight?: number;
  /** Currently pressed key names (e.g. `['ArrowLeft', 'Space']`). */
  keys?: string[];
}

export type BehaviorCommand =
  | { kind: 'setParam'; name: string; value: number | string | boolean }
  | { kind: 'setVariant'; name: string; active: boolean }
  | { kind: 'setHold'; name: string; active: boolean }
  | { kind: 'fireCue'; name: string; payload?: Record<string, unknown> }
  | { kind: 'snapThread'; id: string; x: number; y: number }
  | { kind: 'goToScene'; scene: string }
  | { kind: 'setActorTransform'; id: string; transform: ActorTransform };

export interface BehaviorWorld {
  setParam: (name: string, value: number | string | boolean) => void;
  setVariant: (name: string, active: boolean) => void;
  setHold: (name: string, active: boolean) => void;
  fireCue: (name: string, payload?: Record<string, unknown>) => void;
  snapThread: (id: string, x: number, y: number) => void;
  goToScene: (scene: string) => void;
  getParam: (name: string) => number | string | boolean | undefined;
  /** Move/scale a live scene actor (e.g. a Brushwork entity or orb) in normalized canvas space. */
  setActorTransform: (id: string, transform: ActorTransform) => void;
  /** Read the current transform of a scene actor if set. */
  getActorTransform: (id: string) => ActorTransform | undefined;
  /** Zero-DOM normalized hit-test (0..1 canvas space): returns topmost actor id at `(x, y)` or `null`. */
  hitTest: (x: number, y: number) => string | null;
  /** List all current actors and their normalized bounding rects. */
  listActors: () => ActorHitRect[];
}

export interface BehaviorRunner {
  tick: (dt: number, input: BehaviorInput) => BehaviorCommand[];
  dispatchEvent: (event: string, payload?: Record<string, unknown>) => BehaviorCommand[];
  setParamSnapshot: (params: Record<string, number | string | boolean>) => void;
  setActorSnapshot: (
    actors: ActorHitRect[],
    transforms?: Record<string, ActorTransform>,
  ) => void;
  lastError: () => string | null;
  dispose: () => void;
}
