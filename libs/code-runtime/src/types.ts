// Framework-agnostic contracts for Dotwork live backing components (`target: "web"`)
// and portable zero-DOM behavior scripts (`target: "behavior"` -> `behavior.js`).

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
}

export interface BehaviorInput {
  time: number;
  pointerX?: number;
  pointerY?: number;
  pointerDown?: boolean;
  scrollY?: number;
  viewportWidth?: number;
  viewportHeight?: number;
}

export type BehaviorCommand =
  | { kind: 'setParam'; name: string; value: number | string | boolean }
  | { kind: 'setVariant'; name: string; active: boolean }
  | { kind: 'setHold'; name: string; active: boolean }
  | { kind: 'fireCue'; name: string; payload?: Record<string, unknown> }
  | { kind: 'snapThread'; id: string; x: number; y: number }
  | { kind: 'goToScene'; scene: string };

export interface BehaviorWorld {
  setParam: (name: string, value: number | string | boolean) => void;
  setVariant: (name: string, active: boolean) => void;
  setHold: (name: string, active: boolean) => void;
  fireCue: (name: string, payload?: Record<string, unknown>) => void;
  snapThread: (id: string, x: number, y: number) => void;
  goToScene: (scene: string) => void;
  getParam: (name: string) => number | string | boolean | undefined;
}

export interface BehaviorRunner {
  tick: (dt: number, input: BehaviorInput) => BehaviorCommand[];
  dispatchEvent: (event: string, payload?: Record<string, unknown>) => BehaviorCommand[];
  setParamSnapshot: (params: Record<string, number | string | boolean>) => void;
  lastError: () => string | null;
  dispose: () => void;
}
