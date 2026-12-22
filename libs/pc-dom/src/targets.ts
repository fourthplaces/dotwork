// Target adapter registry, live slot projection, and MountedTarget lifecycle.

export type RenderMode = "canvas" | "preview" | "export";

export type TargetAdapterFamily = "surface" | "ui";

export type TargetMountStatus = "missing" | "initializing" | "mounted" | "failed" | "disposed";

export interface TargetTokenBinding {
  readonly param: string;
  readonly tokenId: string;
  readonly fallback?: unknown;
  readonly scope?: string;
  readonly themeRevision?: number;
}

export interface SurfaceCue {
  readonly name: string;
  readonly seq: number;
  readonly payload?: unknown;
}

export interface TargetMountDiagnostic {
  readonly kind: "missing-adapter" | "mount-error" | "update-error" | "duplicate-slot-outlet" | "destroy-error";
  readonly target: string;
  readonly component: string;
  readonly message: string;
  readonly error?: unknown;
}

export interface TargetRegistry {
  register(
    key: string,
    adapter: TargetAdapterFn,
    opts?: { readonly family?: TargetAdapterFamily },
  ): () => void;
  resolve(target: string, component: string): { readonly adapter: TargetAdapterFn; readonly family?: TargetAdapterFamily } | null;
  has(key: string): boolean;
  keys(): readonly string[];
  clear(): void;
}

export interface PcDomCreateOptions {
  renderMode?: RenderMode;
  registry?: TargetRegistry;
  themeRevision?: number;
  onTargetDiagnostic?: (diag: TargetMountDiagnostic) => void;
}

export interface PcDomHandle<P = Record<string, any>> {
  readonly root: Element;
  readonly nodes: Record<string, Element>;
  readonly slots: Record<string, SlotHandle>;
  readonly slotGaps?: Readonly<Record<string, number>>;
  readonly primaryControl?: Element;
  readonly hasExitAnimation?: boolean;
  onSignal?(signal: string, handler: (payload?: unknown) => void): () => void;
  setSignalDisabled?(signal: string, disabled: boolean): void;
  snapshotTargets?(): Record<string, unknown>;
  restoreTargets?(state: Record<string, unknown>): void;
  setVar(cssVar: string, value: string | number | undefined): void;
  update(next: Partial<P>): void;
  destroy(): void;
}

export interface SlotHandle {
  readonly start: Comment;
  readonly end: Comment;
  readonly parent: Node | null;
  readonly soleChild: boolean;
  set(value: unknown): void;
  clear(): void;
  clearRaw(): void;
  insertBeforeEnd(node: Node): void;
  destroy(): void;
}

export interface MountedTargetSpec {
  target: string;
  component: string;
  sourceFile: string;
  params: Record<string, unknown>;
  /** Canonical `.pc` token bindings preserved alongside resolved values (never flattened to CSS strings). */
  tokenBindings?: readonly TargetTokenBinding[];
  /** Monotonic theme revision supplied by the host for theme-only invalidation. */
  themeRevision?: number;
  /** Calm `'canvas'` on the Studio edit stage; live interactive in `'preview'` / `'export'`. */
  renderMode?: RenderMode;
  /** Optional host-scoped target adapter registry (preferred over legacy global fallback). */
  registry?: TargetRegistry;
  /** Optional mount-scoped diagnostic sink for missing adapters, duplicate outlets, and recoverable faults. */
  onDiagnostic?: (diag: TargetMountDiagnostic) => void;
  /** Emit a typed `.pc` signal from a widget/engine back to the parent / `.rail` mount. */
  emit?: (signal: string, payload?: unknown) => void;
  /** Project a Paperclip-authored named slot (`insert pin { ... }`) into an outlet element owned by this widget. */
  mountSlot?: (name: string, outlet: Element) => () => void;
}

export interface MountedTargetHandle {
  readonly family?: TargetAdapterFamily;
  readonly status?: TargetMountStatus;
  update(params: Record<string, unknown>, renderMode?: RenderMode, themeRevision?: number): void;
  destroy(): void;
  /** Ordered non-coalescing cue delivery for visual surfaces (e.g. WGSL/Brushwork/Lottie). */
  dispatchCue?(cue: SurfaceCue): void;
  /** Optional state snapshot preserved across live HMR or Studio state swaps. */
  snapshot?(): unknown;
  /** Optional state restore invoked after a hot-swap. */
  restore?(state: unknown): void;
}

/** Surface Driver execution family: WGSL skins, Brushwork, Portable GPU, Lottie, custom visual engines. */
export interface SurfaceDriverHandle extends MountedTargetHandle {
  readonly family: "surface";
  setPaused?(paused: boolean, reason?: "user" | "background" | "hidden"): void;
  setViewport?(widthPx: number, heightPx: number, dpr: number): void;
  dispatchCue?(cue: SurfaceCue): void;
  onDeviceLost?(): void;
  recover?(): void;
}

/** UI Adapter execution family: React/Prism, Svelte, Vue, native controls with framework subtree ownership. */
export interface UiAdapterHandle extends MountedTargetHandle {
  readonly family: "ui";
  setThemeRevision?(rev: number): void;
  focus?(): void;
}

export type TargetAdapterFn = (el: Element, spec: MountedTargetSpec) => MountedTargetHandle | void;

const targetAdapters = new Map<string, { adapter: TargetAdapterFn; family?: TargetAdapterFamily }>();

export function registerTargetAdapter(
  target: string,
  adapter: TargetAdapterFn,
  opts?: { readonly family?: TargetAdapterFamily },
): () => void {
  const entry = { adapter, family: opts?.family };
  targetAdapters.set(target, entry);
  return () => {
    if (targetAdapters.get(target) === entry) {
      targetAdapters.delete(target);
    }
  };
}

/**
 * Create a host-scoped target adapter registry with explicit registration lifetimes and strict
 * qualified lookup (`${target}:${component}` then `${target}` — no bare component-only fallback).
 */
export function createTargetRegistry(): TargetRegistry {
  const entries = new Map<string, { adapter: TargetAdapterFn; family?: TargetAdapterFamily }>();
  return {
    register(key, adapter, opts) {
      const entry = { adapter, family: opts?.family };
      entries.set(key, entry);
      return () => {
        if (entries.get(key) === entry) {
          entries.delete(key);
        }
      };
    },
    resolve(target, component) {
      return entries.get(`${target}:${component}`) ?? entries.get(target) ?? null;
    },
    has(key) {
      return entries.has(key);
    },
    keys() {
      return Array.from(entries.keys());
    },
    clear() {
      entries.clear();
    },
  };
}

const NOOP_MOUNT_SLOT = (_name: string, _outlet: Element): (() => void) => () => {};

/** Live child instance projected into a named outlet owned by a `MountedTarget` UI adapter or surface driver. */
export interface LiveSlotChild {
  readonly root: Node;
  update(props?: Record<string, unknown>): void;
  destroy(): void;
}

export type LiveSlotFactory = (initialProps?: Record<string, unknown>) => LiveSlotChild;

export interface LiveSlotProjector {
  readonly mountSlot: (name: string, outlet: Element) => () => void;
  update(nextProps?: Record<string, unknown>): void;
  destroy(): void;
}

function isLiveSlotChild(v: unknown): v is LiveSlotChild {
  return (
    v !== null &&
    typeof v === "object" &&
    "root" in v &&
    typeof (v as LiveSlotChild).update === "function" &&
    typeof (v as LiveSlotChild).destroy === "function"
  );
}

/**
 * Create a live-child-owning slot projector (`mountSlot` + `update` + `destroy`) for a `MountedTarget`.
 *
 * Ownership guarantees:
 * - Parent owns child instances and propagates live prop updates without detaching/recreating DOM nodes.
 * - Adapter owns outlet elements and attaches via `mountSlot(name, outlet)` (strictly 1 active outlet per
 *   named slot in v1; duplicate active attachments fail loudly via `onDiagnostic` / Error instead of clobbering).
 * - Release functions are generation-fenced and idempotent; stale release callbacks are safe no-ops.
 */
export function createLiveSlotProjector(
  factories: Record<string, LiveSlotFactory | (() => Node)>,
  initialProps?: Record<string, unknown>,
  onDiagnostic?: (diag: TargetMountDiagnostic) => void,
  meta?: { readonly target: string; readonly component: string },
): LiveSlotProjector {
  let latestProps: Record<string, unknown> | undefined = initialProps ? { ...initialProps } : undefined;
  let disposed = false;
  let nextGen = 1;
  const active = new Map<
    string,
    {
      gen: number;
      outlet: Element;
      inserted: Node[];
      child: LiveSlotChild | null;
    }
  >();

  const detachEntry = (name: string, entry: { inserted: Node[]; child: LiveSlotChild | null }) => {
    active.delete(name);
    if (entry.child) {
      try {
        entry.child.destroy();
      } catch (err) {
        onDiagnostic?.({
          kind: "destroy-error",
          target: meta?.target ?? "",
          component: meta?.component ?? "",
          message: `Slot "${name}" child destroy threw`,
          error: err,
        });
      }
    }
    for (let i = 0; i < entry.inserted.length; i++) {
      const n = entry.inserted[i];
      if (n.parentNode) n.parentNode.removeChild(n);
    }
    entry.inserted.length = 0;
  };

  return {
    mountSlot(name: string, outlet: Element): () => void {
      if (disposed) return () => {};
      const factory = factories[name];
      if (!factory) return () => {};
      if (active.has(name)) {
        const msg = `Duplicate active outlet attachment for slot "${name}" (only 1 active outlet per named slot is permitted)`;
        if (onDiagnostic) {
          onDiagnostic({
            kind: "duplicate-slot-outlet",
            target: meta?.target ?? "",
            component: meta?.component ?? "",
            message: msg,
          });
          return () => {};
        }
        throw new Error(msg);
      }

      const produced = (factory as (p?: Record<string, unknown>) => LiveSlotChild | Node)(latestProps);
      const child = isLiveSlotChild(produced) ? produced : null;
      const node: Node = child ? child.root : (produced as Node);
      const inserted: Node[] = [];
      if (node.nodeType === 11 /* DocumentFragment */) {
        let ch = node.firstChild;
        while (ch) {
          inserted.push(ch);
          ch = ch.nextSibling;
        }
        outlet.appendChild(node);
      } else {
        inserted.push(node);
        outlet.appendChild(node);
      }

      const gen = nextGen++;
      const entry = { gen, outlet, inserted, child };
      active.set(name, entry);

      return () => {
        const cur = active.get(name);
        if (!cur || cur.gen !== gen) return;
        detachEntry(name, cur);
      };
    },
    update(nextProps?: Record<string, unknown>) {
      if (disposed || !nextProps) return;
      latestProps = latestProps ? { ...latestProps, ...nextProps } : { ...nextProps };
      for (const entry of active.values()) {
        if (entry.child) {
          entry.child.update(nextProps);
        }
      }
    },
    destroy() {
      if (disposed) return;
      disposed = true;
      for (const [name, entry] of Array.from(active.entries())) {
        detachEntry(name, entry);
      }
      active.clear();
    },
  };
}

/**
 * Create a clean `mountSlot(name, outlet)` projector from compiled `.pc` slot factories.
 * Tracks every inserted node so the returned disposer removes only what it projected.
 */
export function createSlotProjector(
  factories: Record<string, LiveSlotFactory | (() => Node)>,
): (name: string, outlet: Element) => () => void {
  return createLiveSlotProjector(factories).mountSlot;
}

/**
 * Unify legacy `BackingComponentModule` (`target: "web"`, e.g. `interactive-map.ts`) into the
 * single `MountedTarget` widget contract with full `renderMode`, `mountSlot`, `emit`, `snapshot`,
 * and `restore` fidelity.
 */
export function adaptBackingComponent(
  mountFn: (
    ctx: {
      el: HTMLElement;
      renderMode: RenderMode;
      mountSlot: (name: string, outletEl: HTMLElement) => () => void;
      emit: (event: string, payload?: unknown) => void;
      setVariant: (name: string, active: boolean) => void;
      getSiblingRects: () => Array<{ id: string; rect: { x: number; y: number; width: number; height: number } }>;
    },
    props: Record<string, unknown>,
    variants: Record<string, boolean>,
  ) =>
    | {
        update?: (nextProps: Record<string, unknown>, nextVariants: Record<string, boolean>, renderMode: RenderMode) => void;
        snapshot?: () => unknown;
        restore?: (state: unknown) => void;
        unmount?: () => void;
      }
    | (() => void)
    | void,
): TargetAdapterFn {
  return (el: Element, spec: MountedTargetSpec) => {
    const mode: RenderMode = spec.renderMode ?? "preview";
    const ctx = {
      el: el as HTMLElement,
      renderMode: mode,
      mountSlot: (name: string, outletEl: HTMLElement) => (spec.mountSlot ?? NOOP_MOUNT_SLOT)(name, outletEl),
      emit: (event: string, payload?: unknown) => spec.emit?.(event, payload),
      setVariant: (name: string, active: boolean) => {
        el.classList?.toggle?.(`v-${name}`, active);
      },
      getSiblingRects: () => [],
    };
    const res = mountFn(ctx, spec.params, {});
    if (typeof res === "function") {
      return {
        update() {},
        destroy() {
          res();
        },
      };
    }
    return {
      update(nextParams: Record<string, unknown>, nextMode?: RenderMode) {
        if (nextMode) ctx.renderMode = nextMode;
        res?.update?.(nextParams, {}, ctx.renderMode);
      },
      snapshot: res?.snapshot ? () => res.snapshot!() : undefined,
      restore: res?.restore ? (s: unknown) => res.restore!(s) : undefined,
      destroy() {
        res?.unmount?.();
      },
    };
  };
}

export function setControlDisabled(el: Element | undefined | null, disabled: boolean): void {
  if (!el) return;
  const tag = (el.tagName || "").toUpperCase();
  if (tag === "BUTTON" || tag === "INPUT" || tag === "SELECT" || tag === "TEXTAREA" || tag === "FIELDSET") {
    (el as HTMLButtonElement).disabled = disabled;
  }
  if (disabled) {
    el.setAttribute?.("aria-disabled", "true");
    el.setAttribute?.("data-disabled", "true");
  } else {
    el.removeAttribute?.("aria-disabled");
    el.removeAttribute?.("data-disabled");
  }
}

export function mountTarget(el: Element, spec: MountedTargetSpec): MountedTargetHandle | null {
  const resolved = spec.registry
    ? spec.registry.resolve(spec.target, spec.component)
    : (targetAdapters.get(`${spec.target}:${spec.component}`) ??
      targetAdapters.get(spec.component) ??
      targetAdapters.get(spec.target) ??
      null);
  if (!resolved) {
    spec.onDiagnostic?.({
      kind: "missing-adapter",
      target: spec.target,
      component: spec.component,
      message: `No target adapter registered for "${spec.target}:${spec.component}"`,
    });
    return null;
  }

  let status: TargetMountStatus = "initializing";
  let destroyed = false;
  const normalized: MountedTargetSpec = {
    ...spec,
    renderMode: spec.renderMode ?? "preview",
    mountSlot: spec.mountSlot ?? NOOP_MOUNT_SLOT,
  };

  let inner: MountedTargetHandle | null = null;
  try {
    inner = resolved.adapter(el, normalized) ?? null;
    status = "mounted";
  } catch (err) {
    status = "failed";
    spec.onDiagnostic?.({
      kind: "mount-error",
      target: spec.target,
      component: spec.component,
      message: `Target adapter "${spec.target}:${spec.component}" failed during mount`,
      error: err,
    });
    return null;
  }
  if (!inner) return null;

  const family = inner.family ?? resolved.family;
  return {
    get family() {
      return family;
    },
    get status() {
      return status;
    },
    update(params: Record<string, unknown>, renderMode?: RenderMode, themeRevision?: number) {
      if (destroyed || status === "failed") return;
      try {
        inner!.update(params, renderMode, themeRevision);
      } catch (err) {
        status = "failed";
        spec.onDiagnostic?.({
          kind: "update-error",
          target: spec.target,
          component: spec.component,
          message: `Target adapter "${spec.target}:${spec.component}" failed during update`,
          error: err,
        });
      }
    },
    dispatchCue: inner.dispatchCue
      ? (cue: SurfaceCue) => {
          if (destroyed || status === "failed") return;
          inner!.dispatchCue!(cue);
        }
      : undefined,
    snapshot: inner.snapshot ? () => (destroyed ? undefined : inner!.snapshot!()) : undefined,
    restore: inner.restore
      ? (state: unknown) => {
          if (!destroyed) inner!.restore!(state);
        }
      : undefined,
    destroy() {
      if (destroyed) return;
      destroyed = true;
      status = "disposed";
      try {
        inner!.destroy();
      } catch (err) {
        spec.onDiagnostic?.({
          kind: "destroy-error",
          target: spec.target,
          component: spec.component,
          message: `Target adapter "${spec.target}:${spec.component}" failed during destroy`,
          error: err,
        });
      }
    },
  };
}
