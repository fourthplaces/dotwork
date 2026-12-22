/**
 * @dotwork/pc-dom — Zero-React, zero-dependency Direct-DOM runtime for Paperclip (`pc-dom` v0.2).
 *
 * Provides:
 * - SVG-namespace-safe `<template>` caching (`tpl`) + O(1) `first()`/`next()` tree walks
 * - Comment-anchor `SlotHandle` with automatic `.pc` default fallback restoration
 * - `safeUrl` sink sanitizer + `faultBoundary` + `MountedTarget` registry
 * - Top-down coalesced mount-tree flush scheduler (eliminates mid-drain tearing & zombie children)
 * - Keyed LIS reconciler (`reconcileKeyed`) with 1 Shadow-DOM-safe delegated listener per list
 * - Pooled virtual list (`reconcileVirtual`) for 10k+ flattened rows
 * - 4 UX Craft Primitives: exit-animation-aware unmount, IME-safe `bindInput` (`commit`/`cancel` +
 *   `autofocus` + `<select>` post-flush sync), global top-layer dismiss & focus stack, and
 *   viewport-safe popover clamp + `scrollIntoViewNearest`.
 */

const SVG_NS = "http://www.w3.org/2000/svg";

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

// ---------------------------------------------------------------------------
// 1. Template Caching & O(1) Compile-Time Pointer Walks (ZERO querySelector)
// ---------------------------------------------------------------------------

/**
 * Compile a static HTML/SVG fragment into a reusable `<template>` cloner.
 * When `isSvg` is true, parses inside `<svg xmlns="http://www.w3.org/2000/svg">`
 * so both `<svg>` roots and `<g>`/`<path>`/`<circle>` fragments are true `SVGElement`s.
 */
export function tpl(html: string, isSvg = false): () => Element {
  let cached: Node | null = null;
  return () => {
    if (!cached) {
      const t = document.createElement("template");
      if (isSvg) {
        const trimmed = html.trimStart();
        if (trimmed.startsWith("<svg")) {
          t.innerHTML = trimmed;
          cached = t.content.firstChild;
        } else {
          t.innerHTML = `<svg xmlns="${SVG_NS}">${html}</svg>`;
          cached = t.content.firstChild?.firstChild ?? null;
        }
      } else {
        t.innerHTML = html;
        cached = t.content.firstChild;
      }
    }
    return cached!.cloneNode(true) as Element;
  };
}

/**
 * Compile a static HTML fragment (0..N sibling nodes) into a reusable `<template>` fragment cloner,
 * used for `insert <slot> { ... }` projection inside unified `MountedTarget` widgets.
 */
export function tplFrag(html: string): () => DocumentFragment {
  let cached: DocumentFragment | null = null;
  return () => {
    if (!cached) {
      const t = document.createElement("template");
      t.innerHTML = html;
      cached = t.content;
    }
    return cached.cloneNode(true) as DocumentFragment;
  };
}

export function first(node: Node): Node | null {
  return node.firstChild;
}

export function next(node: Node | null, count = 1): Node | null {
  let cur = node;
  for (let i = 0; i < count && cur; i++) {
    cur = cur.nextSibling;
  }
  return cur;
}

// ---------------------------------------------------------------------------
// 2. Sink Sanitizer & Fault Boundary
// ---------------------------------------------------------------------------

export type UrlDestination = "any" | "navigation" | "image" | "bundledAsset";

const SAFE_DATA_IMG_RE = /^data:image\/(png|jpe?g|webp|gif|avif);base64,[a-z0-9+/=\s]+$/i;
const SAFE_HTTP_RE = /^https?:/i;
const SAFE_NAV_SCHEME_RE = /^(https?:|mailto:|tel:|\/(?![/\\])|#|\.\.?\/)/i;
const SAFE_REL_PATH_RE = /^(\/(?![/\\])|\.\.?\/)/;

export function safeUrl(raw: unknown, destination: UrlDestination = "any"): string {
  if (raw == null) return "about:blank";
  // Strip ASCII control characters & leading/trailing whitespace to block obfuscated schemes
  const cleaned = String(raw).replace(/[\u0000-\u001F\u007F]+/g, "").trim();
  if (!cleaned || /^(?:\/\/|\/\\|\\)/.test(cleaned)) return "about:blank";

  const isDataImg = SAFE_DATA_IMG_RE.test(cleaned);
  const isHttp = SAFE_HTTP_RE.test(cleaned);
  const colonIdx = cleaned.indexOf(":");
  const slashIdx = cleaned.indexOf("/");
  const isPlainRelative = colonIdx === -1 || (slashIdx !== -1 && slashIdx < colonIdx);

  if (destination === "navigation") {
    if (SAFE_NAV_SCHEME_RE.test(cleaned) || isPlainRelative) return cleaned;
    return "about:blank";
  }
  if (destination === "image") {
    if (isHttp || isDataImg || SAFE_REL_PATH_RE.test(cleaned) || isPlainRelative) return cleaned;
    return "about:blank";
  }
  if (destination === "bundledAsset") {
    if (isDataImg || SAFE_REL_PATH_RE.test(cleaned) || isPlainRelative) return cleaned;
    return "about:blank";
  }

  // Default "any" (backwards-compatible superset of navigation + image, still blocking //, /\, \, javascript:, data:text/html, svg)
  if (SAFE_NAV_SCHEME_RE.test(cleaned) || isDataImg || isPlainRelative) {
    return cleaned;
  }
  return "about:blank";
}

export function faultBoundary<T>(
  slot: SlotHandle,
  mountFn: () => T,
  onError?: (err: unknown) => void,
): T | null {
  try {
    return mountFn();
  } catch (err) {
    onError?.(err);
    slot.clearRaw();
    const box = document.createElement("div");
    box.setAttribute("role", "alert");
    box.setAttribute("data-pc-fault", "true");
    box.textContent = err instanceof Error ? err.message : String(err);
    slot.insertBeforeEnd(box);
    return null;
  }
}

// ---------------------------------------------------------------------------
// 3. Comment-Anchor Slot with Lazy `.pc` Default Fallback Restoration
// ---------------------------------------------------------------------------

export function createSlot(
  start: Comment,
  end: Comment,
  hasFallback = true,
  soleChild = false,
): SlotHandle {
  let fallbackNodes: Node[] | null = null;
  let capturedFallback = !hasFallback;
  let showingFallback = hasFallback;
  let ownedText: Text | null = null;

  function captureFallbackIfNeeded() {
    if (capturedFallback) return;
    capturedFallback = true;
    const nodes: Node[] = [];
    let cur = start.nextSibling;
    while (cur && cur !== end) {
      const nxt = cur.nextSibling;
      cur.parentNode?.removeChild(cur);
      nodes.push(cur);
      cur = nxt;
    }
    if (nodes.length > 0) {
      fallbackNodes = nodes;
    }
  }

  function removeBetween() {
    let cur = start.nextSibling;
    while (cur && cur !== end) {
      const nxt = cur.nextSibling;
      cur.parentNode?.removeChild(cur);
      cur = nxt;
    }
    ownedText = null;
  }

  function restoreFallback() {
    removeBetween();
    if (fallbackNodes && end.parentNode) {
      for (let i = 0; i < fallbackNodes.length; i++) {
        end.parentNode.insertBefore(fallbackNodes[i], end);
      }
    }
    showingFallback = true;
  }

  function clearRaw() {
    captureFallbackIfNeeded();
    removeBetween();
    showingFallback = false;
  }

  function clear() {
    if (showingFallback) return;
    restoreFallback();
  }

  function set(value: unknown) {
    if (value === undefined || value === null || value === false) {
      clear();
      return;
    }
    captureFallbackIfNeeded();
    if (typeof value === "string" || typeof value === "number") {
      const str = String(value);
      if (ownedText && ownedText.parentNode === end.parentNode) {
        if (ownedText.data !== str) ownedText.data = str;
      } else {
        removeBetween();
        ownedText = document.createTextNode(str);
        end.parentNode?.insertBefore(ownedText, end);
      }
      showingFallback = false;
      return;
    }
    removeBetween();
    if (Array.isArray(value)) {
      for (const n of value) {
        if (n instanceof Node) end.parentNode?.insertBefore(n, end);
        else if (n != null) end.parentNode?.insertBefore(document.createTextNode(String(n)), end);
      }
    } else if (typeof Node !== "undefined" && value instanceof Node) {
      end.parentNode?.insertBefore(value, end);
    } else {
      ownedText = document.createTextNode(String(value));
      end.parentNode?.insertBefore(ownedText, end);
    }
    showingFallback = false;
  }

  function insertBeforeEnd(node: Node) {
    captureFallbackIfNeeded();
    showingFallback = false;
    end.parentNode?.insertBefore(node, end);
  }

  function destroy() {
    removeBetween();
    fallbackNodes = null;
  }

  return {
    start,
    end,
    soleChild,
    get parent() {
      return end.parentNode;
    },
    set,
    clear,
    clearRaw,
    insertBeforeEnd,
    destroy,
  };
}

// ---------------------------------------------------------------------------
// 4. Top-Down Coalesced Mount-Tree Flush Scheduler
// ---------------------------------------------------------------------------

export interface PostFlushHook {
  read?(): void;
  write?(): void;
}

export interface MountTask {
  readonly depth: number;
  alive: boolean;
  preFlush?(): void;
  flush(): void;
}

export interface FlushScheduler {
  schedule(task: MountTask): void;
  schedulePost(hook: PostFlushHook): void;
  flushSync(): void;
  readonly pendingCount: number;
}

export function createScheduler(onError?: (err: unknown) => void): FlushScheduler {
  const dirty = new Set<MountTask>();
  const postHooks = new Set<PostFlushHook>();
  let scheduled = false;
  let flushing = false;

  const reportError = (err: unknown) => {
    if (onError) onError(err);
    else if (typeof console !== "undefined" && typeof console.error === "function") {
      console.error("[pc-dom] flush error:", err);
    }
  };

  function flushSync() {
    if (flushing) return;
    flushing = true;
    scheduled = false;
    try {
      while (dirty.size > 0 || postHooks.size > 0) {
        if (dirty.size > 0) {
          // Strict top-down order by mount depth so parent `when`/`match` ALWAYS reconciles
          // and sets `child.alive = false` BEFORE any child task can read stale views!
          const batch = Array.from(dirty).sort((a, b) => a.depth - b.depth);
          dirty.clear();
          // Phase 1 (Pre-Read): snapshot pre-mutation geometry on dirty tasks before any DOM writes.
          for (let i = 0; i < batch.length; i++) {
            const task = batch[i];
            if (!task.alive || !task.preFlush) continue;
            try {
              task.preFlush();
            } catch (err) {
              reportError(err);
            }
          }
          // Phase 2 (Write): apply all DOM mutations top-down with zero interleaved layout reads.
          for (let i = 0; i < batch.length; i++) {
            const task = batch[i];
            if (!task.alive) continue;
            try {
              task.flush();
            } catch (err) {
              reportError(err);
            }
            // Preserve strict top-down ordering if task.flush() reentrantly scheduled new tasks
            if (dirty.size > 0 && i + 1 < batch.length) {
              for (let j = i + 1; j < batch.length; j++) {
                if (batch[j].alive) dirty.add(batch[j]);
              }
              break;
            }
          }
          if (dirty.size > 0) continue;
        }
        // Phase 3 (Post-Read -> Post-Write): batch all post-DOM layout reads, then all writes
        // so M dirty scrollports incur at most 1 browser layout total per frame.
        if (postHooks.size > 0) {
          const hooks = Array.from(postHooks);
          postHooks.clear();
          for (let i = 0; i < hooks.length; i++) {
            try {
              hooks[i].read?.();
            } catch (err) {
              reportError(err);
            }
          }
          for (let i = 0; i < hooks.length; i++) {
            try {
              hooks[i].write?.();
            } catch (err) {
              reportError(err);
            }
          }
        }
      }
    } finally {
      flushing = false;
    }
  }

  function schedule(task: MountTask) {
    if (!task.alive) return;
    dirty.add(task);
    if (!scheduled && !flushing) {
      scheduled = true;
      queueMicrotask(flushSync);
    }
  }

  function schedulePost(hook: PostFlushHook) {
    postHooks.add(hook);
    if (!scheduled && !flushing) {
      scheduled = true;
      queueMicrotask(flushSync);
    }
  }

  return {
    schedule,
    schedulePost,
    flushSync,
    get pendingCount() {
      return dirty.size + postHooks.size;
    },
  };
}

// ---------------------------------------------------------------------------
// 5. Keyed LIS Reconciler + 1 Shadow-DOM-Safe Delegated Listener Per List
// ---------------------------------------------------------------------------

export type RowSignalSpec<T> = Array<{
  tag?: string;
  signal: string;
  handler: (item: T, payload: unknown, handle: PcDomHandle) => void;
}>;

export interface KeyedListOptions<T> {
  key: (item: T) => string | number;
  tag?: (item: T) => string;
  create: (item: T, tag: string) => PcDomHandle;
  update: (handle: PcDomHandle, item: T, prevItem: T | undefined) => void;
  delegates?: Record<
    string,
    Array<{ tag?: string; port?: string; handler: (item: T, event: Event, handle: PcDomHandle) => void }>
  >;
  signals?: RowSignalSpec<T>;
}

export interface KeyedListHandle<T> {
  reconcile(items: readonly T[]): void;
  readonly size: number;
  destroy(): void;
}

interface RowRecord<T> {
  key: string | number;
  tag: string;
  item: T;
  handle: PcDomHandle;
}

/** Longest Increasing Subsequence indices over `arr` (ignoring -1 entries). */
function lisIndices(arr: number[]): number[] {
  const n = arr.length;
  const tails: number[] = [];
  const prev = new Int32Array(n).fill(-1);
  for (let i = 0; i < n; i++) {
    const val = arr[i];
    if (val < 0) continue;
    let lo = 0;
    let hi = tails.length;
    while (lo < hi) {
      const mid = (lo + hi) >> 1;
      if (arr[tails[mid]] < val) lo = mid + 1;
      else hi = mid;
    }
    if (lo > 0) prev[i] = tails[lo - 1];
    tails[lo] = i;
  }
  const out = new Array<number>(tails.length);
  let k = tails.length ? tails[tails.length - 1] : -1;
  for (let i = tails.length - 1; i >= 0; i--) {
    out[i] = k;
    k = prev[k];
  }
  return out;
}

export type DelegateSpec<T> = Record<
  string,
  Array<{ tag?: string; port?: string; handler: (item: T, event: Event, handle: PcDomHandle) => void }>
>;

interface DelegateRecord<T> {
  key?: string | number;
  tag: string;
  item: T;
  handle: PcDomHandle;
}

function matchAndDispatchDelegate<T>(
  ev: Event,
  parentEl: Node,
  handlers: Array<{ tag?: string; port?: string; handler: (item: T, event: Event, handle: PcDomHandle) => void }>,
  lookup: (el: Element) => DelegateRecord<T> | undefined,
): boolean {
  const path = typeof ev.composedPath === "function" ? ev.composedPath() : [ev.target];
  let matchedRec: DelegateRecord<T> | undefined;
  let hitIdx = -1;
  for (let i = 0; i < path.length; i++) {
    const n = path[i];
    if (n instanceof Element) {
      const rec = lookup(n);
      if (rec) {
        matchedRec = rec;
        hitIdx = i;
        break;
      }
    }
    if (n === parentEl) break;
  }
  if (!matchedRec) return false;
  // Innermost-first dispatch: when a nested control (e.g. a `+` action button) sits inside a
  // clickable row, only dispatch the closest matching port(s) so clicking `+` never also fires
  // the outer row click!
  let bestDepth = hitIdx + 1;
  const matched: Array<{ handler: (item: T, event: Event, handle: PcDomHandle) => void }> = [];
  for (let h = 0; h < handlers.length; h++) {
    const spec = handlers[h];
    if (spec.tag && spec.tag !== matchedRec.tag) continue;
    let depth = -1;
    if (!spec.port) {
      depth = hitIdx;
    } else {
      const portEl = matchedRec.handle.nodes[spec.port];
      if (!portEl) continue;
      for (let i = 0; i <= hitIdx; i++) {
        if (path[i] === portEl) {
          depth = i;
          break;
        }
      }
    }
    if (depth === -1) continue;
    if (depth < bestDepth) {
      bestDepth = depth;
      matched.length = 0;
      matched.push(spec);
    } else if (depth === bestDepth) {
      matched.push(spec);
    }
  }
  for (let i = 0; i < matched.length; i++) {
    matched[i].handler(matchedRec.item, ev, matchedRec.handle);
  }
  return matched.length > 0;
}

function attachDelegates<T>(
  parentEl: Node | null,
  delegates: DelegateSpec<T> | undefined,
  lookup: (el: Element) => DelegateRecord<T> | undefined,
  cleanups: Array<() => void>,
): void {
  if (!delegates || !parentEl) return;
  const commitHandlers = delegates.commit;
  const cancelHandlers = delegates.cancel;

  for (const [eventType, handlers] of Object.entries(delegates)) {
    if (eventType === "commit" || eventType === "cancel") continue;
    if (eventType === "pointerover" || eventType === "mouseover") {
      // Deduplicate row hover by logical row identity (safe across virtual row recycling and list whitespace).
      let lastHoveredId: unknown = null;
      const listener = (ev: Event) => {
        const path = typeof ev.composedPath === "function" ? ev.composedPath() : [ev.target];
        let hitId: unknown = null;
        for (let i = 0; i < path.length; i++) {
          const n = path[i];
          if (n instanceof Element) {
            const rec = lookup(n);
            if (rec) {
              hitId = rec.key !== undefined ? rec.key : rec.item;
              break;
            }
          }
          if (n === parentEl) break;
        }
        if (hitId === null) {
          lastHoveredId = null;
          return;
        }
        if (hitId === lastHoveredId) return;
        lastHoveredId = hitId;
        matchAndDispatchDelegate(ev, parentEl, handlers, lookup);
      };
      const onLeave = () => {
        lastHoveredId = null;
      };
      parentEl.addEventListener(eventType, listener);
      parentEl.addEventListener("pointerleave", onLeave);
      cleanups.push(() => {
        parentEl.removeEventListener(eventType, listener);
        parentEl.removeEventListener("pointerleave", onLeave);
      });
      continue;
    }
    const listener = (ev: Event) => {
      matchAndDispatchDelegate(ev, parentEl, handlers, lookup);
    };
    parentEl.addEventListener(eventType, listener);
    cleanups.push(() => parentEl.removeEventListener(eventType, listener));
  }

  // Unified IME-safe delegated `commit` (Enter / dirty blur / change) & `cancel` (Escape revert)
  // for inline editors inside `each` lists — 1 listener per list, zero per-row allocations!
  if (commitHandlers || cancelHandlers) {
    let composingEl: EventTarget | null = null;
    const baseline = new WeakMap<Element, string>();

    const getVal = (el: EventTarget | null): string | null =>
      el && typeof (el as HTMLInputElement).value === "string"
        ? (el as HTMLInputElement).value
        : null;

    const onCompStart = (ev: Event) => {
      composingEl = ev.target;
    };
    const onCompEnd = (ev: Event) => {
      if (composingEl === ev.target) composingEl = null;
    };
    const onFocusIn = (ev: Event) => {
      if (ev.target instanceof Element) {
        const v = getVal(ev.target);
        if (v !== null) baseline.set(ev.target, v);
      }
    };
    const onKeyDown = (ev: Event) => {
      const ke = ev as KeyboardEvent;
      const t = ev.target;
      if (!(t instanceof Element) || composingEl === t || ke.isComposing) return;
      const val = getVal(t);
      if (val === null) return;
      if (ke.key === "Enter" && commitHandlers) {
        baseline.set(t, val);
        matchAndDispatchDelegate(ev, parentEl, commitHandlers, lookup);
      } else if (ke.key === "Escape") {
        const prev = baseline.get(t) ?? (t as HTMLInputElement).defaultValue ?? "";
        (t as HTMLInputElement).value = prev;
        baseline.set(t, prev);
        if (cancelHandlers) {
          matchAndDispatchDelegate(ev, parentEl, cancelHandlers, lookup);
        }
      }
    };
    const onFocusOut = (ev: Event) => {
      if (!commitHandlers) return;
      const t = ev.target;
      if (!(t instanceof Element) || composingEl === t) return;
      const val = getVal(t);
      if (val === null) return;
      const prev = baseline.get(t) ?? (t as HTMLInputElement).defaultValue ?? "";
      if (val !== prev) {
        baseline.set(t, val);
        matchAndDispatchDelegate(ev, parentEl, commitHandlers, lookup);
      }
    };
    const onChange = (ev: Event) => {
      if (!commitHandlers) return;
      const t = ev.target;
      if (!(t instanceof Element) || composingEl === t) return;
      const val = getVal(t);
      if (val === null) return;
      if (baseline.get(t) !== val) {
        baseline.set(t, val);
        matchAndDispatchDelegate(ev, parentEl, commitHandlers, lookup);
      }
    };

    parentEl.addEventListener("compositionstart", onCompStart);
    parentEl.addEventListener("compositionend", onCompEnd);
    parentEl.addEventListener("focusin", onFocusIn);
    parentEl.addEventListener("keydown", onKeyDown);
    parentEl.addEventListener("focusout", onFocusOut);
    parentEl.addEventListener("change", onChange);
    cleanups.push(() => {
      parentEl.removeEventListener("compositionstart", onCompStart);
      parentEl.removeEventListener("compositionend", onCompEnd);
      parentEl.removeEventListener("focusin", onFocusIn);
      parentEl.removeEventListener("keydown", onKeyDown);
      parentEl.removeEventListener("focusout", onFocusOut);
      parentEl.removeEventListener("change", onChange);
    });
  }
}

function attachRowSignals<T>(
  rec: { tag: string; item: T; handle: PcDomHandle; visible?: boolean },
  signals: RowSignalSpec<T> | undefined,
): void {
  if (!signals || typeof rec.handle.onSignal !== "function") return;
  for (let i = 0; i < signals.length; i++) {
    const spec = signals[i];
    if (spec.tag && spec.tag !== rec.tag) continue;
    rec.handle.onSignal(spec.signal, (payload) => {
      if (rec.visible === false) return;
      spec.handler(rec.item, payload, rec.handle);
    });
  }
}

export function reconcileKeyed<T>(
  slot: SlotHandle,
  opts: KeyedListOptions<T>,
): KeyedListHandle<T> {
  let records: RowRecord<T>[] = [];
  const rootToRecord = new WeakMap<Element, RowRecord<T>>();
  const cleanups: Array<() => void> = [];

  attachDelegates(slot.parent, opts.delegates, (el) => rootToRecord.get(el), cleanups);

  function mountRow(item: T, tag: string): RowRecord<T> {
    const handle = opts.create(item, tag);
    opts.update(handle, item, undefined);
    const rec: RowRecord<T> = { key: opts.key(item), tag, item, handle };
    attachRowSignals(rec, opts.signals);
    rootToRecord.set(handle.root, rec);
    return rec;
  }

  function destroyRow(rec: RowRecord<T>) {
    rootToRecord.delete(rec.handle.root);
    rec.handle.destroy();
  }

  function updateRow(rec: RowRecord<T>, nextItem: T) {
    const wasSelected = rec.handle.root.getAttribute?.("aria-selected") === "true";
    opts.update(rec.handle, nextItem, rec.item);
    rec.item = nextItem;
    if (!wasSelected && rec.handle.root.getAttribute?.("aria-selected") === "true") {
      scrollIntoViewNearest(rec.handle.root);
    }
  }

  function reconcile(items: readonly T[]) {
    const nextLen = items.length;
    const prevLen = records.length;

    // Fast path 1: empty list -> destroy all & restore .pc slot fallback
    if (nextLen === 0) {
      if (prevLen > 0) {
        const parentEl = slot.parent;
        if (slot.soleChild && parentEl) {
          // Single C++ clear for sole-child list containers (clears 10k rows in <0.5ms!)
          parentEl.textContent = "";
          parentEl.appendChild(slot.start);
          parentEl.appendChild(slot.end);
          for (let i = 0; i < prevLen; i++) {
            const rec = records[i];
            rootToRecord.delete(rec.handle.root);
            rec.handle.destroy();
          }
        } else {
          for (let i = 0; i < prevLen; i++) destroyRow(records[i]);
        }
        records = [];
        slot.clear();
      }
      return;
    }

    const parent = slot.parent;
    if (!parent) return;

    // Fast path 2: mounting into empty slot
    if (prevLen === 0) {
      slot.clearRaw();
      const frag = document.createDocumentFragment();
      const nextRecs = new Array<RowRecord<T>>(nextLen);
      for (let i = 0; i < nextLen; i++) {
        const item = items[i];
        const tag = opts.tag ? opts.tag(item) : "";
        const rec = mountRow(item, tag);
        nextRecs[i] = rec;
        frag.appendChild(rec.handle.root);
      }
      parent.insertBefore(frag, slot.end);
      records = nextRecs;
      for (let i = 0; i < nextRecs.length; i++) {
        if (focusAutofocus(nextRecs[i].handle.root)) break;
      }
      for (let i = 0; i < nextRecs.length; i++) {
        if (nextRecs[i].handle.root.getAttribute?.("aria-selected") === "true") {
          scrollIntoViewNearest(nextRecs[i].handle.root);
          break;
        }
      }
      return;
    }

    // Fast path 3: common prefix narrowing
    let start = 0;
    let prevEnd = prevLen - 1;
    let nextEnd = nextLen - 1;

    while (start <= prevEnd && start <= nextEnd) {
      const prevRec = records[start];
      const nextItem = items[start];
      const nextKey = opts.key(nextItem);
      const nextTag = opts.tag ? opts.tag(nextItem) : "";
      if (prevRec.key !== nextKey || prevRec.tag !== nextTag) break;
      if (prevRec.item !== nextItem) {
        updateRow(prevRec, nextItem);
      }
      start++;
    }

    // Fast path 4: common suffix narrowing
    while (prevEnd >= start && nextEnd >= start) {
      const prevRec = records[prevEnd];
      const nextItem = items[nextEnd];
      const nextKey = opts.key(nextItem);
      const nextTag = opts.tag ? opts.tag(nextItem) : "";
      if (prevRec.key !== nextKey || prevRec.tag !== nextTag) break;
      if (prevRec.item !== nextItem) {
        updateRow(prevRec, nextItem);
      }
      prevEnd--;
      nextEnd--;
    }

    // Fast path 5: pure insertion in middle/end
    if (start > prevEnd) {
      if (start <= nextEnd) {
        const anchor: Node = nextEnd + 1 < nextLen && records[prevEnd + 1]
          ? records[prevEnd + 1].handle.root
          : slot.end;
        const frag = document.createDocumentFragment();
        const inserted: RowRecord<T>[] = [];
        for (let i = start; i <= nextEnd; i++) {
          const item = items[i];
          const tag = opts.tag ? opts.tag(item) : "";
          const rec = mountRow(item, tag);
          inserted.push(rec);
          frag.appendChild(rec.handle.root);
        }
        parent.insertBefore(frag, anchor);
        records.splice(start, 0, ...inserted);
        for (let i = 0; i < inserted.length; i++) {
          if (focusAutofocus(inserted[i].handle.root)) break;
        }
      }
      return;
    }

    // Fast path 6: pure deletion in middle/end
    if (start > nextEnd) {
      for (let i = start; i <= prevEnd; i++) destroyRow(records[i]);
      records.splice(start, prevEnd - start + 1);
      return;
    }

    // General keyed reorder / patch / mount / unmount using Longest Increasing Subsequence (LIS)
    const midLen = nextEnd - start + 1;
    const nextKeyToIdx = new Map<string | number, number>();
    for (let i = start; i <= nextEnd; i++) {
      nextKeyToIdx.set(opts.key(items[i]), i);
    }

    const newIndexToOldIndex = new Array<number>(midLen).fill(-1);
    const nextMid = new Array<RowRecord<T> | undefined>(midLen);
    let moved = false;
    let maxNewIdx = -1;

    for (let i = start; i <= prevEnd; i++) {
      const oldRec = records[i];
      const newIdx = nextKeyToIdx.get(oldRec.key);
      if (newIdx === undefined) {
        destroyRow(oldRec);
      } else {
        const nextItem = items[newIdx];
        const nextTag = opts.tag ? opts.tag(nextItem) : "";
        if (oldRec.tag !== nextTag) {
          // Polymorphic arm switched tag for same key: cleanly replace handle
          destroyRow(oldRec);
        } else {
          if (oldRec.item !== nextItem) {
            updateRow(oldRec, nextItem);
          }
          const rel = newIdx - start;
          nextMid[rel] = oldRec;
          newIndexToOldIndex[rel] = i;
          if (newIdx < maxNewIdx) moved = true;
          else maxNewIdx = newIdx;
        }
      }
    }

    const lis = moved ? lisIndices(newIndexToOldIndex) : [];
    let lisPtr = lis.length - 1;

    // Walk backward from nextEnd..start inserting only non-LIS / newly created nodes!
    let nextSiblingAnchor: Node =
      prevEnd + 1 < prevLen ? records[prevEnd + 1].handle.root : slot.end;

    const finalMid = new Array<RowRecord<T>>(midLen);
    let newlyFocused = false;
    for (let rel = midLen - 1; rel >= 0; rel--) {
      const item = items[start + rel];
      let rec = nextMid[rel];
      if (!rec) {
        const tag = opts.tag ? opts.tag(item) : "";
        rec = mountRow(item, tag);
        parent.insertBefore(rec.handle.root, nextSiblingAnchor);
        if (!newlyFocused && focusAutofocus(rec.handle.root)) {
          newlyFocused = true;
        }
      } else if (moved) {
        if (lisPtr >= 0 && lis[lisPtr] === rel) {
          lisPtr--;
        } else {
          parent.insertBefore(rec.handle.root, nextSiblingAnchor);
        }
      }
      finalMid[rel] = rec;
      nextSiblingAnchor = rec.handle.root;
    }

    records.splice(start, prevEnd - start + 1, ...finalMid);
  }

  function destroy() {
    for (let i = 0; i < cleanups.length; i++) cleanups[i]();
    cleanups.length = 0;
    for (let i = 0; i < records.length; i++) destroyRow(records[i]);
    records = [];
  }

  return {
    reconcile,
    get size() {
      return records.length;
    },
    destroy,
  };
}

// ---------------------------------------------------------------------------
// 6. Pooled Virtual List (`reconcileVirtual` — Polymorphic + Windowed + Delegated)
// ---------------------------------------------------------------------------

export interface VirtualWindowSource<T> {
  total: () => number;
  slice: (start: number, count: number) => readonly T[];
  /** Optional revision token for revision-consistent reads across `total`/`slice`/`indexOfKey`. */
  revision?: () => number;
  /** Optional O(1) key-to-index lookup in the same revision as `total()`/`slice()`. */
  indexOfKey?: (key: string) => number;
}

export interface VirtualListOptions<T> {
  scrollContainer: HTMLElement;
  /** Default uniform row height in logical px (used when `itemHeightFor` is omitted). */
  itemHeight: number;
  /** Optional inter-row gap in logical px (preserves `.pc` flex gap geometry in virtualized lists). */
  gap?: number;
  /** Optional per-item logical height resolver (enables exact mixed-height prefix-sum geometry). */
  itemHeightFor?: (item: T, index: number) => number;
  /** Optional stable logical row key (enables keyed visible rows + pinned-editor node identity). */
  key?: (item: T) => string;
  /** Optional predicate to pin stateful/editing rows across offscreen scrolling (bounded set). */
  isPinned?: (item: T, key: string) => boolean;
  /** Auto-correct per-tag height estimates from rendered DOM `getBoundingClientRect().height` (default true). */
  measureHeights?: boolean;
  overscan?: number;
  tag?: (item: T) => string;
  create: (item: T, tag: string) => PcDomHandle;
  update: (handle: PcDomHandle, item: T, prevItem: T | undefined) => void;
  delegates?: DelegateSpec<T>;
  signals?: RowSignalSpec<T>;
  window?: VirtualWindowSource<T>;
}

export interface VirtualListHandle<T> {
  reconcile(items?: readonly T[], forceUpdate?: boolean): void;
  /** Reveal an item by stable key (using prefix-sum offset) and re-render the visible window. */
  scrollToKey(key: string): boolean;
  readonly poolSize: number;
  /** Number of currently mounted visible + pinned row handles (bounded independent of total list size). */
  readonly liveCount: number;
  destroy(): void;
}

interface VirtualSlot<T> {
  handle: PcDomHandle;
  key: string | undefined;
  tag: string;
  item: T;
  visible: boolean;
  pinned: boolean;
  autofocused: boolean;
}

function getActiveElementInRoot(el: Element): Element | null {
  try {
    const root = el.getRootNode?.();
    if (root && "activeElement" in root) {
      return (root as Document | ShadowRoot).activeElement;
    }
  } catch {
    // ignore
  }
  return typeof document !== "undefined" ? document.activeElement : null;
}

function slotHasActiveFocus(rootEl: Element): boolean {
  const act = getActiveElementInRoot(rootEl);
  if (!act) return false;
  return act === rootEl || Boolean(rootEl.contains?.(act));
}

export function reconcileVirtual<T>(
  slot: SlotHandle,
  opts: VirtualListOptions<T>,
): VirtualListHandle<T> {
  const overscan = opts.overscan ?? 4;
  const gap = opts.gap ?? 0;
  const keyedMode = typeof opts.key === "function";
  const measureHeights = opts.measureHeights !== false;
  let items: readonly T[] = [];
  let destroyed = false;
  let measurePending = false;
  const measuredByTag = new Map<string, number>();
  const active: Array<VirtualSlot<T> | undefined> = [];
  const keyedSlots = new Map<string, VirtualSlot<T>>();
  const freeByTag = new Map<string, Array<VirtualSlot<T>>>();
  const allSlots: Array<VirtualSlot<T>> = [];
  const rootToSlot = new WeakMap<Element, VirtualSlot<T>>();
  const cleanups: Array<() => void> = [];

  // Cached mixed-height prefix-sum table (rebuilt only when total or items reference changes)
  let prefixSourceItems: readonly T[] | null = null;
  let prefixTotal = 0;
  let prefixOffsets: Float64Array | null = null;
  let prefixHeights: Float64Array | null = null;
  let totalHeightCache = 0;

  const viewport = document.createElement("div");
  viewport.style.position = "relative";
  viewport.style.width = "100%";
  viewport.style.flexShrink = "0";
  slot.clearRaw();
  slot.insertBeforeEnd(viewport);

  attachDelegates(viewport, opts.delegates, (el) => {
    const s = rootToSlot.get(el);
    return s && (s.visible || s.pinned) ? s : undefined;
  }, cleanups);

  function ensureGeometry(total: number) {
    const hasDynamicHeights = Boolean(opts.itemHeightFor) || measuredByTag.size > 0;
    if (!hasDynamicHeights) {
      prefixOffsets = null;
      prefixHeights = null;
      const stride = opts.itemHeight + gap;
      totalHeightCache = total > 0 ? total * stride - gap : 0;
      return;
    }
    if (!opts.window && prefixSourceItems === items && prefixTotal === total && prefixOffsets && prefixHeights) {
      return;
    }
    prefixSourceItems = opts.window ? null : items;
    prefixTotal = total;
    const offsets = new Float64Array(total + 1);
    const heights = new Float64Array(total);
    let y = 0;
    const allSlice = opts.window ? opts.window.slice(0, total) : items;
    for (let i = 0; i < total; i++) {
      const it = allSlice[i];
      let h = opts.itemHeight;
      if (it !== undefined) {
        const t = opts.tag ? opts.tag(it) : "";
        const measured = measuredByTag.get(t);
        h = measured !== undefined ? measured : (opts.itemHeightFor ? opts.itemHeightFor(it, i) : opts.itemHeight);
      }
      offsets[i] = y;
      heights[i] = h;
      y += h + (i + 1 < total ? gap : 0);
    }
    offsets[total] = y;
    prefixOffsets = offsets;
    prefixHeights = heights;
    totalHeightCache = y;
  }

  function maybeMeasureRow(rootEl: HTMLElement, item: T, idx: number, tag: string) {
    if (!measureHeights || destroyed || !rootEl.isConnected || typeof rootEl.getBoundingClientRect !== "function") {
      return;
    }
    const rectH = rootEl.getBoundingClientRect().height;
    if (!(rectH > 0) || !Number.isFinite(rectH)) return;
    const rounded = Math.round(rectH * 2) / 2;
    const assumed = measuredByTag.get(tag) ?? (opts.itemHeightFor ? opts.itemHeightFor(item, idx) : opts.itemHeight);
    if (Math.abs(rounded - assumed) >= 1) {
      measuredByTag.set(tag, rounded);
      prefixSourceItems = null;
      if (!measurePending) {
        measurePending = true;
        queueMicrotask(() => {
          measurePending = false;
          if (!destroyed) renderWindow(false);
        });
      }
    }
  }

  function offsetOfIndex(idx: number): number {
    if (prefixOffsets && idx >= 0 && idx < prefixOffsets.length) {
      return prefixOffsets[idx];
    }
    return idx * (opts.itemHeight + gap);
  }

  function findFirstIndexAtOrAfter(y: number, total: number): number {
    if (total === 0) return 0;
    if (!prefixOffsets || !prefixHeights) {
      const stride = Math.max(1, opts.itemHeight + gap);
      return Math.max(0, Math.min(total - 1, Math.floor(y / stride)));
    }
    let lo = 0;
    let hi = total - 1;
    while (lo < hi) {
      const mid = (lo + hi) >>> 1;
      if (prefixOffsets[mid] + prefixHeights[mid] <= y) lo = mid + 1;
      else hi = mid;
    }
    return lo;
  }

  function findLastIndexBefore(yEnd: number, total: number): number {
    if (total === 0) return 0;
    if (!prefixOffsets) {
      const stride = Math.max(1, opts.itemHeight + gap);
      return Math.min(total, Math.ceil(yEnd / stride));
    }
    let lo = 0;
    let hi = total;
    while (lo < hi) {
      const mid = (lo + hi) >>> 1;
      if (prefixOffsets[mid] < yEnd) lo = mid + 1;
      else hi = mid;
    }
    return lo;
  }

  function releaseSlot(s: VirtualSlot<T>) {
    s.visible = false;
    s.pinned = false;
    s.key = undefined;
    s.autofocused = false;
    (s.handle.root as HTMLElement).style.display = "none";
    let bucket = freeByTag.get(s.tag);
    if (!bucket) {
      bucket = [];
      freeByTag.set(s.tag, bucket);
    }
    bucket.push(s);
  }

  function acquireSlot(item: T, tag: string, key: string | undefined): VirtualSlot<T> {
    const bucket = freeByTag.get(tag);
    if (bucket && bucket.length > 0) {
      const s = bucket.pop()!;
      s.visible = true;
      s.pinned = false;
      s.key = key;
      s.autofocused = false;
      (s.handle.root as HTMLElement).style.display = "";
      return s;
    }
    const handle = opts.create(item, tag);
    const rootEl = handle.root as HTMLElement;
    rootEl.style.position = "absolute";
    rootEl.style.left = "0";
    rootEl.style.right = "0";
    rootEl.style.top = "0";
    viewport.appendChild(rootEl);
    const s: VirtualSlot<T> = { handle, key, tag, item, visible: true, pinned: false, autofocused: false };
    attachRowSignals(s, opts.signals);
    allSlots.push(s);
    rootToSlot.set(handle.root, s);
    return s;
  }

  function renderWindow(forceUpdate = false) {
    if (destroyed) return;
    const total = opts.window ? opts.window.total() : items.length;
    if (total === 0) {
      if (keyedMode) {
        for (const s of keyedSlots.values()) releaseSlot(s);
        keyedSlots.clear();
      } else {
        for (let i = 0; i < active.length; i++) {
          const cur = active[i];
          if (cur) {
            releaseSlot(cur);
            active[i] = undefined;
          }
        }
        active.length = 0;
      }
      viewport.style.height = "0px";
      if (viewport.parentNode) viewport.remove();
      slot.clear();
      return;
    }
    if (!viewport.parentNode) {
      slot.clearRaw();
      slot.insertBeforeEnd(viewport);
    }
    ensureGeometry(total);
    const totalHeight = totalHeightCache;
    viewport.style.height = `${totalHeight}px`;
    const viewH = opts.scrollContainer.clientHeight || (opts.itemHeight + gap) * 10;
    const maxScroll = Math.max(0, totalHeight - viewH);
    let scrollTop = opts.scrollContainer.scrollTop || 0;
    if (scrollTop > maxScroll) {
      scrollTop = maxScroll;
      opts.scrollContainer.scrollTop = maxScroll;
    }
    const firstVis = findFirstIndexAtOrAfter(scrollTop, total);
    const lastVis = findLastIndexBefore(scrollTop + viewH, total);
    const startIdx = Math.max(0, firstVis - overscan);
    const endIdx = Math.min(total, lastVis + overscan);
    const needed = Math.max(0, endIdx - startIdx);
    const slice = opts.window ? opts.window.slice(startIdx, needed) : null;

    if (!keyedMode) {
      for (let i = needed; i < active.length; i++) {
        const cur = active[i];
        if (cur) {
          releaseSlot(cur);
          active[i] = undefined;
        }
      }
      active.length = needed;

      for (let i = 0; i < needed; i++) {
        const idx = startIdx + i;
        const item = slice ? slice[i] : items[idx];
        if (item === undefined) continue;
        const tag = opts.tag ? opts.tag(item) : "";
        let s = active[i];
        let prevItem: T | undefined;
        if (!s || s.tag !== tag) {
          if (s) releaseSlot(s);
          s = acquireSlot(item, tag, undefined);
          active[i] = s;
        } else {
          prevItem = s.item;
        }
        const rootEl = s.handle.root as HTMLElement;
        rootEl.style.transform = `translate3d(0, ${offsetOfIndex(idx)}px, 0)`;
        if (forceUpdate || prevItem !== item) {
          s.item = item;
          opts.update(s.handle, item, prevItem);
        }
        maybeMeasureRow(rootEl, item, idx, tag);
      }
      return;
    }

    const getKey = opts.key!;
    const wantedVisible = new Map<string, { idx: number; item: T; tag: string }>();
    for (let i = 0; i < needed; i++) {
      const idx = startIdx + i;
      const item = slice ? slice[i] : items[idx];
      if (item === undefined) continue;
      const k = getKey(item);
      const tag = opts.tag ? opts.tag(item) : "";
      wantedVisible.set(k, { idx, item, tag });
    }

    const pinnedKeep = new Map<string, { idx: number; item: T; tag: string }>();
    let keyIndexMap: Map<string, number> | null = null;
    const resolveKeyIndex = (k: string): number => {
      if (opts.window?.indexOfKey) return opts.window.indexOfKey(k);
      if (!opts.window) {
        if (!keyIndexMap) {
          keyIndexMap = new Map<string, number>();
          for (let i = 0; i < items.length; i++) {
            keyIndexMap.set(getKey(items[i]), i);
          }
        }
        return keyIndexMap.get(k) ?? -1;
      }
      return -1;
    };

    for (const [k, existing] of keyedSlots.entries()) {
      if (wantedVisible.has(k)) continue;
      const hasFocus = slotHasActiveFocus(existing.handle.root);
      const explicitPin = opts.isPinned ? opts.isPinned(existing.item, k) : false;
      if (!hasFocus && !explicitPin) continue;
      const idx = resolveKeyIndex(k);
      if (idx < 0 || idx >= total) {
        continue;
      }
      const freshItem = opts.window ? opts.window.slice(idx, 1)[0] : items[idx];
      if (freshItem === undefined) continue;
      const freshTag = opts.tag ? opts.tag(freshItem) : "";
      if (freshTag !== existing.tag) {
        if (opts.isPinned?.(freshItem, k)) {
          pinnedKeep.set(k, { idx, item: freshItem, tag: freshTag });
        }
        continue;
      }
      if (hasFocus || opts.isPinned?.(freshItem, k)) {
        pinnedKeep.set(k, { idx, item: freshItem, tag: freshTag });
      }
    }

    for (const [k, existing] of Array.from(keyedSlots.entries())) {
      const target = wantedVisible.get(k) ?? pinnedKeep.get(k);
      if (!target || target.tag !== existing.tag) {
        keyedSlots.delete(k);
        releaseSlot(existing);
      }
    }

    const applyRow = (k: string, idx: number, item: T, tag: string, isVis: boolean) => {
      let s = keyedSlots.get(k);
      let prevItem: T | undefined;
      let isFresh = false;
      if (!s) {
        s = acquireSlot(item, tag, k);
        keyedSlots.set(k, s);
        isFresh = true;
      } else {
        prevItem = s.item;
        s.visible = isVis;
        s.pinned = !isVis;
      }
      const rootEl = s.handle.root as HTMLElement;
      rootEl.style.transform = `translate3d(0, ${offsetOfIndex(idx)}px, 0)`;
      if (isFresh || forceUpdate || prevItem !== item) {
        s.item = item;
        opts.update(s.handle, item, prevItem);
      }
      if (isVis) {
        maybeMeasureRow(rootEl, item, idx, tag);
      }
      if (isFresh && !s.autofocused && isVis) {
        s.autofocused = focusAutofocus(rootEl);
      }
    };

    for (const [k, info] of wantedVisible.entries()) {
      applyRow(k, info.idx, info.item, info.tag, true);
    }
    for (const [k, info] of pinnedKeep.entries()) {
      applyRow(k, info.idx, info.item, info.tag, false);
    }
  }

  const onScroll = () => renderWindow();
  opts.scrollContainer.addEventListener("scroll", onScroll, { passive: true });
  cleanups.push(() => opts.scrollContainer.removeEventListener("scroll", onScroll));
  if (typeof ResizeObserver !== "undefined") {
    const ro = new ResizeObserver(() => renderWindow());
    ro.observe(opts.scrollContainer);
    cleanups.push(() => ro.disconnect());
  }

  return {
    reconcile(nextItems?: readonly T[], forceUpdate = false) {
      if (nextItems !== undefined) items = nextItems;
      renderWindow(forceUpdate);
    },
    scrollToKey(key: string): boolean {
      const total = opts.window ? opts.window.total() : items.length;
      if (total === 0) return false;
      ensureGeometry(total);
      let idx = -1;
      if (opts.window?.indexOfKey) {
        idx = opts.window.indexOfKey(key);
      } else if (opts.key && !opts.window) {
        for (let i = 0; i < items.length; i++) {
          if (opts.key(items[i]) === key) {
            idx = i;
            break;
          }
        }
      }
      if (idx < 0 || idx >= total) return false;
      const y = offsetOfIndex(idx);
      const viewH = opts.scrollContainer.clientHeight || (opts.itemHeight + gap) * 10;
      const rowH = prefixHeights ? prefixHeights[idx] : opts.itemHeight;
      const curTop = opts.scrollContainer.scrollTop || 0;
      if (y < curTop) {
        opts.scrollContainer.scrollTop = y;
      } else if (y + rowH > curTop + viewH) {
        opts.scrollContainer.scrollTop = Math.max(0, y + rowH - viewH);
      }
      renderWindow();
      return true;
    },
    get poolSize() {
      return allSlots.length;
    },
    get liveCount() {
      if (keyedMode) return keyedSlots.size;
      let n = 0;
      for (let i = 0; i < active.length; i++) {
        if (active[i]?.visible) n++;
      }
      return n;
    },
    destroy() {
      destroyed = true;
      for (let i = 0; i < cleanups.length; i++) cleanups[i]();
      cleanups.length = 0;
      for (let i = 0; i < allSlots.length; i++) allSlots[i].handle.destroy();
      allSlots.length = 0;
      active.length = 0;
      keyedSlots.clear();
      freeByTag.clear();
      viewport.remove();
    },
  };
}

// ---------------------------------------------------------------------------
// 6b. Reusable Rust `.machine` WASM <-> Paperclip Metal Context Bridge
// ---------------------------------------------------------------------------

export type WasmDirtySignal = number | bigint | readonly string[];

export interface WasmStepResult {
  readonly outcome: "accepted" | "rejected" | "ignoredStale";
  readonly commitRev: number;
  readonly dirtyViews: WasmDirtySignal;
}

export interface WasmCoreLike {
  dispatch(event: string, payloadJson: string): WasmDirtySignal | WasmStepResult;
  can_accept(event: string, key?: string): boolean;
  state_epoch(): number;
  commit_revision?(): number;
  dispose?(): void;
}

export interface WasmViewSpec<V = any> {
  bit: number | bigint;
  pull: () => V;
  /** Optional sparse delta updater for non-virtualized large arrays (receives cached value, returns next). */
  patch?: (prev: V) => V;
}

export interface WasmContextBridge {
  readonly views: Record<string, () => any>;
  subscribeView(name: string, listener: () => void): () => void;
  send(event: string, payload?: unknown): void;
  canAccept(event: string, key?: string): boolean;
  getStateEpoch(): number;
  getCommitRevision(): number;
  refresh(): void;
  dispose(): void;
}

function isViewDirty(signal: WasmDirtySignal, name: string, bit: number | bigint): boolean {
  if (typeof signal === "number") {
    if (typeof bit === "bigint") {
      return (BigInt(signal >>> 0) & bit) !== 0n;
    }
    return (signal & bit) !== 0;
  }
  if (typeof signal === "bigint") {
    const maskBit = typeof bit === "bigint" ? bit : BigInt(bit >>> 0);
    return (signal & maskBit) !== 0n;
  }
  return signal.includes(name);
}

export function createWasmContextBridge(
  core: WasmCoreLike,
  viewSpecs: Record<string, WasmViewSpec>,
): WasmContextBridge {
  const entries = Object.entries(viewSpecs);
  const cache: Record<string, any> = {};
  const subs: Record<string, Set<() => void>> = {};
  const views: Record<string, () => any> = {};
  let disposed = false;
  let commitRev = typeof core.commit_revision === "function" ? core.commit_revision() : 0;

  for (let i = 0; i < entries.length; i++) {
    const [name, spec] = entries[i];
    cache[name] = spec.pull();
    subs[name] = new Set();
    views[name] = () => cache[name];
  }

  function notify(signal: WasmDirtySignal) {
    if (disposed) return;
    // Phase 1: Pull ALL dirty view snapshots atomically BEFORE firing any listener,
    // so a listener on view A never observes a stale snapshot of view B.
    const dirtyNames: string[] = [];
    for (let i = 0; i < entries.length; i++) {
      const [name, spec] = entries[i];
      if (isViewDirty(signal, name, spec.bit)) {
        cache[name] = spec.patch ? spec.patch(cache[name]) : spec.pull();
        dirtyNames.push(name);
      }
    }
    // Phase 2: Deliver notifications in deterministic view order, guarding disposal mid-flush.
    for (let i = 0; i < dirtyNames.length; i++) {
      if (disposed) return;
      const listeners = [...subs[dirtyNames[i]]];
      for (let j = 0; j < listeners.length; j++) {
        if (disposed) return;
        listeners[j]();
      }
    }
  }

  return {
    views,
    subscribeView(name: string, listener: () => void) {
      if (disposed) return () => {};
      const set = subs[name];
      if (!set) return () => {};
      set.add(listener);
      return () => set.delete(listener);
    },
    send(event: string, payload?: unknown) {
      if (disposed) return;
      const res = core.dispatch(event, JSON.stringify(payload ?? {}));
      if (disposed) return;
      if (res !== null && typeof res === "object" && !Array.isArray(res) && "outcome" in res) {
        commitRev = res.commitRev;
        if (res.outcome !== "accepted") return;
        notify(res.dirtyViews);
        return;
      }
      if (typeof core.commit_revision === "function") {
        commitRev = core.commit_revision();
      } else {
        commitRev += 1;
      }
      notify(res as WasmDirtySignal);
    },
    canAccept(event: string, key?: string) {
      if (disposed) return false;
      return core.can_accept(event, key);
    },
    getStateEpoch() {
      return core.state_epoch();
    },
    getCommitRevision() {
      return typeof core.commit_revision === "function" ? core.commit_revision() : commitRev;
    },
    refresh() {
      if (disposed) return;
      for (let i = 0; i < entries.length; i++) {
        const [name, spec] = entries[i];
        cache[name] = spec.pull();
      }
      for (let i = 0; i < entries.length; i++) {
        if (disposed) return;
        const listeners = [...subs[entries[i][0]]];
        for (let j = 0; j < listeners.length; j++) {
          if (disposed) return;
          listeners[j]();
        }
      }
    },
    dispose() {
      if (disposed) return;
      disposed = true;
      for (let i = 0; i < entries.length; i++) {
        subs[entries[i][0]].clear();
      }
      core.dispose?.();
    },
  };
}

// ---------------------------------------------------------------------------
// 7. Four UX Craft Primitives
// ---------------------------------------------------------------------------

/**
 * Craft #1: Exit-animation-aware `when` unmount.
 * Waits for CSS transition/animation when duration > 0; destroys synchronously when 0s.
 * Returns a `cancel()` handle in case `when` flips back `true` mid-exit.
 */
export function unmountWithExit(
  handle: PcDomHandle,
  onFinished?: () => void,
): { cancel: () => void } {
  // Fast path: compile-time `hasExitAnimation === false` skips `getComputedStyle(el)` completely,
  // avoiding forced synchronous style recalc across sibling DOM trees!
  if (handle.hasExitAnimation === false) {
    handle.destroy();
    onFinished?.();
    return { cancel() {} };
  }

  const el = handle.root as HTMLElement;
  let cancelled = false;
  let finished = false;
  let timer: ReturnType<typeof setTimeout> | null = null;

  const finalize = () => {
    if (finished || cancelled) return;
    finished = true;
    el.removeEventListener("transitionend", onEnd);
    el.removeEventListener("animationend", onEnd);
    if (timer !== null) clearTimeout(timer);
    handle.destroy();
    onFinished?.();
  };

  const onEnd = (ev: Event) => {
    if (ev.target === el) finalize();
  };

  el.setAttribute("data-pc-exiting", "");
  el.classList.add("v-exiting");

  let maxMs = 0;
  if (typeof getComputedStyle === "function") {
    const cs = getComputedStyle(el);
    const parseList = (raw: string | undefined): number[] => {
      if (!raw) return [0];
      return raw.split(",").map((part) => {
        const s = part.trim();
        return s.endsWith("ms") ? parseFloat(s) || 0 : s.endsWith("s") ? (parseFloat(s) || 0) * 1000 : 0;
      });
    };
    const parseMaxCombined = (durRaw: string | undefined, delayRaw: string | undefined) => {
      const durs = parseList(durRaw);
      const delays = parseList(delayRaw);
      let m = 0;
      for (let i = 0; i < durs.length; i++) {
        const dur = durs[i];
        if (dur > 0) {
          const total = dur + Math.max(0, delays[i % delays.length] ?? 0);
          if (total > m) m = total;
        }
      }
      return m;
    };
    maxMs = Math.max(
      parseMaxCombined(cs.transitionDuration, cs.transitionDelay),
      parseMaxCombined(cs.animationDuration, cs.animationDelay),
    );
  }

  if (maxMs <= 0) {
    finalize();
  } else {
    el.addEventListener("transitionend", onEnd);
    el.addEventListener("animationend", onEnd);
    timer = setTimeout(finalize, maxMs + 50);
  }

  return {
    cancel() {
      cancelled = true;
      el.removeEventListener("transitionend", onEnd);
      el.removeEventListener("animationend", onEnd);
      if (timer !== null) clearTimeout(timer);
      el.removeAttribute("data-pc-exiting");
      el.classList.remove("v-exiting");
    },
  };
}

/**
 * Craft #2: Rock-solid IME-safe `bindInput` (`input`/`change`/`commit`/`cancel`,
 * `<select>` post-flush sync, `form.submit` preventDefault, and `autofocus` on mount).
 */
export interface BindInputOptions {
  onInput?: (value: string, ev: Event) => void;
  onChange?: (value: string, ev: Event) => void;
  onCommit?: (value: string, ev: Event) => void;
  /** Enter key without blur-commit (ideal for search/command boxes). */
  onEnter?: (value: string, ev: Event) => void;
  /** Cmd+Enter / Ctrl+Enter secondary submit action. */
  onAltEnter?: (value: string, ev: Event) => void;
  onCancel?: (ev: Event) => void;
  /** Blur without committing (ideal for cancel-on-blur inline rename inputs). */
  onBlur?: (ev: Event) => void;
  /** ArrowDown list navigation (IME-safe, calls preventDefault). */
  onMoveNext?: (ev: Event) => void;
  /** ArrowUp list navigation (IME-safe, calls preventDefault). */
  onMovePrev?: (ev: Event) => void;
  /** Tab semantic action (IME-safe, calls preventDefault; ignores Shift+Tab so reverse focus trap works). */
  onTab?: (ev: Event) => void;
  /** Cmd+, / Ctrl+, settings shortcut while input is focused. */
  onSettings?: (ev: Event) => void;
  flushSync?: () => void;
}

export interface BoundInputHandle {
  syncValue(next: string): void;
  destroy(): void;
}

export function bindInput(el: Element, opts: BindInputOptions): BoundInputHandle {
  const field = el as HTMLInputElement | HTMLTextAreaElement | HTMLSelectElement;
  let composing = false;
  let focused = false;
  let dirty = false;
  let settled = false;
  let committedValue = String(field.value ?? "");
  let lastEmittedValue: string | null = null;

  const onFocus = () => {
    focused = true;
    settled = false;
    lastEmittedValue = null;
  };
  const onCompStart = () => {
    composing = true;
    settled = false;
  };
  const onCompEnd = (ev: Event) => {
    composing = false;
    dirty = true;
    settled = false;
    lastEmittedValue = field.value;
    opts.onInput?.(field.value, ev);
    opts.flushSync?.();
  };
  const onInputEv = (ev: Event) => {
    if (composing) return;
    dirty = true;
    settled = false;
    lastEmittedValue = field.value;
    opts.onInput?.(field.value, ev);
    opts.flushSync?.();
  };
  const onChangeEv = (ev: Event) => {
    if (composing) return;
    opts.onChange?.(field.value, ev);
    opts.flushSync?.();
  };
  const onKeyDown = (ev: Event) => {
    const kev = ev as KeyboardEvent;
    // Guard active IME composition AND WebKit/Safari post-compositionend IME Enter (keyCode === 229).
    if (composing || kev.isComposing || kev.keyCode === 229) {
      return;
    }
    const isTextarea = field.tagName === "TEXTAREA";
    if (kev.key === "Enter" && (!isTextarea || !kev.shiftKey)) {
      if ((kev.metaKey || kev.ctrlKey) && opts.onAltEnter) {
        kev.preventDefault();
        kev.stopPropagation();
        settled = true;
        opts.onAltEnter(field.value, ev);
        opts.flushSync?.();
      } else if (opts.onEnter) {
        kev.preventDefault();
        kev.stopPropagation();
        settled = true;
        opts.onEnter(field.value, ev);
        opts.flushSync?.();
      } else if (!isTextarea && opts.onCommit) {
        kev.preventDefault();
        dirty = false;
        settled = true;
        committedValue = field.value;
        opts.onCommit(field.value, ev);
        opts.flushSync?.();
      }
    } else if (kev.key === "," && (kev.metaKey || kev.ctrlKey) && opts.onSettings) {
      kev.preventDefault();
      kev.stopPropagation();
      opts.onSettings(ev);
      opts.flushSync?.();
    } else if (kev.key === "ArrowDown" && opts.onMoveNext) {
      kev.preventDefault();
      opts.onMoveNext(ev);
      opts.flushSync?.();
    } else if (kev.key === "ArrowUp" && opts.onMovePrev) {
      kev.preventDefault();
      opts.onMovePrev(ev);
      opts.flushSync?.();
    } else if (kev.key === "Tab" && !kev.shiftKey && opts.onTab) {
      kev.preventDefault();
      kev.stopPropagation();
      opts.onTab(ev);
      opts.flushSync?.();
    } else if (kev.key === "Escape") {
      if (opts.onCancel) {
        kev.preventDefault();
        kev.stopPropagation();
        dirty = false;
        settled = true;
        field.value = committedValue;
        opts.onCancel(ev);
        opts.flushSync?.();
      }
    }
  };
  const onBlur = (ev: Event) => {
    focused = false;
    if (settled) {
      dirty = false;
      return;
    }
    if (opts.onCommit && dirty) {
      dirty = false;
      settled = true;
      committedValue = field.value;
      opts.onCommit(field.value, ev);
      opts.flushSync?.();
    } else if (opts.onBlur && !composing) {
      dirty = false;
      settled = true;
      opts.onBlur(ev);
      opts.flushSync?.();
    }
  };

  const needsKeyDown = Boolean(
    opts.onCommit || opts.onEnter || opts.onAltEnter || opts.onCancel || opts.onMoveNext || opts.onMovePrev || opts.onTab || opts.onSettings,
  );
  field.addEventListener("focus", onFocus);
  field.addEventListener("compositionstart", onCompStart);
  field.addEventListener("compositionend", onCompEnd);
  if (opts.onInput || opts.onCommit) field.addEventListener("input", onInputEv);
  if (opts.onChange) field.addEventListener("change", onChangeEv);
  if (needsKeyDown) field.addEventListener("keydown", onKeyDown);
  if (opts.onCommit || opts.onBlur) field.addEventListener("blur", onBlur);

  return {
    syncValue(next: string) {
      const s = next ?? "";
      if (!focused && !dirty) {
        committedValue = s;
      }
      if (composing) return;
      if (focused && lastEmittedValue !== null && s === lastEmittedValue && field.value !== s) {
        return;
      }
      if (field.value !== s) {
        field.value = s;
      }
    },
    destroy() {
      field.removeEventListener("focus", onFocus);
      field.removeEventListener("compositionstart", onCompStart);
      field.removeEventListener("compositionend", onCompEnd);
      if (opts.onInput || opts.onCommit) field.removeEventListener("input", onInputEv);
      if (opts.onChange) field.removeEventListener("change", onChangeEv);
      if (needsKeyDown) field.removeEventListener("keydown", onKeyDown);
      if (opts.onCommit || opts.onBlur) field.removeEventListener("blur", onBlur);
    },
  };
}

/** Focus any `[autofocus]` element inside a freshly mounted subtree (browsers ignore autofocus on dynamic clones). */
export function focusAutofocus(root: Element): boolean {
  const stack: Node[] = [root];
  while (stack.length > 0) {
    const cur = stack.pop()!;
    if (cur instanceof Element) {
      if (cur.hasAttribute("autofocus") && typeof (cur as HTMLElement).focus === "function") {
        (cur as HTMLElement).focus({ preventScroll: true });
        if (typeof (cur as HTMLInputElement).select === "function") {
          (cur as HTMLInputElement).select();
        }
        return true;
      }
      for (let c = cur.lastChild; c; c = c.previousSibling) {
        stack.push(c);
      }
    }
  }
  return false;
}

/**
 * Craft #3: Global Top-Layer Dismiss & Focus Stack.
 * `Escape` dismisses ONLY the topmost modal/popover; restores trigger focus on close.
 */
interface TopLayerEntry {
  el: Element;
  onDismiss: () => void;
  prevFocus: Element | null;
  trapFocus: boolean;
  dismissOnOutsidePointer: boolean;
  armed: boolean;
}

const topLayerStack: TopLayerEntry[] = [];
let globalKeyListenerAttached = false;

function nodeInside(container: Element, target: Node | null): boolean {
  if (!target) return false;
  if (typeof container.contains === "function") return container.contains(target);
  let cur: Node | null = target;
  while (cur) {
    if (cur === container) return true;
    cur = cur.parentNode;
  }
  return false;
}

function handleTopLayerPointerDown(ev: Event) {
  if (topLayerStack.length === 0) return;
  const top = topLayerStack[topLayerStack.length - 1];
  if (!top.dismissOnOutsidePointer || !top.armed) return;
  const target = (ev.target as Node | null) ?? null;
  if (target && !nodeInside(top.el, target)) {
    top.onDismiss();
  }
}

function handleTopLayerKeyDown(ev: KeyboardEvent) {
  if (topLayerStack.length === 0) return;
  if (ev.isComposing || ev.defaultPrevented) return;
  const top = topLayerStack[topLayerStack.length - 1];
  if (ev.key === "Escape") {
    ev.preventDefault();
    ev.stopPropagation();
    top.onDismiss();
  } else if (ev.key === "Tab" && top.trapFocus) {
    const focusables = collectFocusables(top.el);
    if (focusables.length === 0) return;
    const firstEl = focusables[0];
    const lastEl = focusables[focusables.length - 1];
    const rootNode = typeof top.el.getRootNode === "function" ? top.el.getRootNode() : null;
    const active = (rootNode && "activeElement" in rootNode
      ? (rootNode as Document | ShadowRoot).activeElement
      : null) ?? document.activeElement;
    const inside = nodeInside(top.el, active);
    if (!inside) {
      ev.preventDefault();
      ev.stopPropagation();
      (ev.shiftKey ? lastEl : firstEl).focus();
    } else if (ev.shiftKey && active === firstEl) {
      ev.preventDefault();
      ev.stopPropagation();
      lastEl.focus();
    } else if (!ev.shiftKey && active === lastEl) {
      ev.preventDefault();
      ev.stopPropagation();
      firstEl.focus();
    } else {
      ev.stopPropagation();
    }
  }
}

function isHiddenNode(el: HTMLElement): boolean {
  if (el.hidden || el.hasAttribute("inert")) return true;
  if (el.style?.display === "none" || el.style?.visibility === "hidden") return true;
  if (typeof getComputedStyle === "function") {
    const cs = getComputedStyle(el);
    if (cs.display === "none" || cs.visibility === "hidden") return true;
  }
  return false;
}

function collectFocusables(root: Element): HTMLElement[] {
  const out: HTMLElement[] = [];
  const walk = (node: Node) => {
    if (node instanceof HTMLElement) {
      if (isHiddenNode(node)) return;
      const tag = node.tagName;
      const disabled = (node as HTMLButtonElement).disabled;
      if (
        !disabled &&
        (tag === "BUTTON" ||
          tag === "INPUT" ||
          tag === "SELECT" ||
          tag === "TEXTAREA" ||
          (tag === "A" && node.hasAttribute("href")) ||
          node.tabIndex >= 0)
      ) {
        out.push(node);
      }
      for (let c = node.firstChild; c; c = c.nextSibling) walk(c);
    }
  };
  walk(root);
  return out;
}

export function pushTopLayer(
  el: Element,
  opts: { onDismiss: () => void; restoreFocus?: boolean; trapFocus?: boolean; dismissOnOutsidePointer?: boolean },
): () => void {
  const prevFocus = opts.restoreFocus !== false && typeof document !== "undefined" ? document.activeElement : null;
  const entry: TopLayerEntry = {
    el,
    onDismiss: opts.onDismiss,
    prevFocus,
    trapFocus: Boolean(opts.trapFocus),
    dismissOnOutsidePointer: Boolean(opts.dismissOnOutsidePointer),
    armed: false,
  };
  queueMicrotask(() => {
    entry.armed = true;
  });
  topLayerStack.push(entry);
  if (!globalKeyListenerAttached && typeof document !== "undefined") {
    document.addEventListener("keydown", handleTopLayerKeyDown, false);
    document.addEventListener("pointerdown", handleTopLayerPointerDown, false);
    globalKeyListenerAttached = true;
  }
  return () => {
    entry.armed = false;
    const idx = topLayerStack.indexOf(entry);
    const wasTop = idx === topLayerStack.length - 1;
    if (idx !== -1) topLayerStack.splice(idx, 1);
    if (topLayerStack.length === 0 && globalKeyListenerAttached && typeof document !== "undefined") {
      document.removeEventListener("keydown", handleTopLayerKeyDown, false);
      document.removeEventListener("pointerdown", handleTopLayerPointerDown, false);
      globalKeyListenerAttached = false;
    }
    const prev = entry.prevFocus as HTMLElement | null;
    if (wasTop && prev && prev.isConnected !== false && typeof prev.focus === "function") {
      prev.focus({ preventScroll: true });
    }
  };
}

/**
 * Craft #4: Viewport-safe popover clamp + `scrollIntoViewNearest`.
 */
export function positionPopover(popoverEl: HTMLElement, anchorEl: Element, gap = 6): void {
  const anchor = anchorEl.getBoundingClientRect();
  const pop = popoverEl.getBoundingClientRect();
  const vw = window.innerWidth;
  const vh = window.innerHeight;
  const margin = 8;

  let top = anchor.bottom + gap;
  if (top + pop.height > vh - margin && anchor.top - gap - pop.height >= margin) {
    top = anchor.top - gap - pop.height;
  }
  let left = anchor.left;
  if (left + pop.width > vw - margin) {
    left = Math.max(margin, vw - pop.width - margin);
  }
  left = Math.max(margin, left);
  top = Math.max(margin, top);

  popoverEl.style.position = "fixed";
  popoverEl.style.left = `${Math.round(left)}px`;
  popoverEl.style.top = `${Math.round(top)}px`;
}

function parentHtmlElement(el: Node | null | undefined): HTMLElement | null {
  if (!el) return null;
  if ((el as HTMLElement).parentElement) return (el as HTMLElement).parentElement;
  const p = el.parentNode as HTMLElement | null | undefined;
  return p && (p.nodeType === 1 || typeof p.style === "object") ? p : null;
}

function scrollElementWithinNearestContainer(el: HTMLElement): boolean {
  if (typeof el.getBoundingClientRect !== "function") return false;
  const gcs = typeof getComputedStyle === "function" ? getComputedStyle : null;
  let cur = parentHtmlElement(el);
  while (cur) {
    const style = gcs ? gcs(cur) : cur.style;
    const oy = style?.overflowY ?? "";
    const ox = style?.overflowX ?? "";
    const canY =
      cur.clientHeight > 0 &&
      cur.scrollHeight > cur.clientHeight + 1 &&
      (oy === "auto" || oy === "scroll" || oy === "overlay");
    const canX =
      cur.clientWidth > 0 &&
      cur.scrollWidth > cur.clientWidth + 1 &&
      (ox === "auto" || ox === "scroll" || ox === "overlay" || cur.getAttribute?.("role") === "tablist");
    if (canY || canX) {
      if (typeof cur.getBoundingClientRect !== "function") return false;
      const box = el.getBoundingClientRect();
      const bounds = cur.getBoundingClientRect();
      if (canY) {
        if (box.top < bounds.top) cur.scrollTop -= Math.ceil(bounds.top - box.top);
        else if (box.bottom > bounds.bottom) cur.scrollTop += Math.ceil(box.bottom - bounds.bottom);
      }
      if (canX) {
        if (box.left < bounds.left) cur.scrollLeft -= Math.ceil(bounds.left - box.left);
        else if (box.right > bounds.right) cur.scrollLeft += Math.ceil(box.right - bounds.right);
      }
      return true;
    }
    cur = parentHtmlElement(cur);
  }
  return false;
}

export function scrollIntoViewNearest(el: Element | null | undefined): void {
  if (!el) return;
  const h = el as HTMLElement;
  const run = () => {
    if (h.isConnected === false) return;
    // Scroll only the nearest scrollable ancestor so outer split panes never shift.
    if (scrollElementWithinNearestContainer(h)) return;
    if (typeof h.scrollIntoView === "function") {
      h.scrollIntoView({ block: "nearest", inline: "nearest" });
    }
  };
  if (h.isConnected === false) {
    queueMicrotask(run);
    return;
  }
  run();
}

// ── Generic `.pcm` (`paperclip-mount`) <-> Tinkertank Direct-DOM Bridge ──────

export interface PcmMachineCtxLike {
  readonly views?: object;
  readonly in?: object;
  dispatch?(fact: string, payload?: unknown): void;
  send?(fact: string, payload?: unknown): void;
  canAccept?(fact: never): boolean;
  subscribeView?(view: never, listener: () => void): () => void;
  subscribe?(listener: () => void): () => void;
}

export interface PcmDomExternHandleLike {
  readonly root: unknown;
  update(data: unknown): void;
  destroy(): void;
}

export interface PcmDomRuntimeLike {
  getViews(): Readonly<Record<string, unknown>>;
  send(fact: string, payload?: Readonly<Record<string, unknown>>): void;
  canAccept(fact: string): boolean;
  subscribe(listener: () => void): () => void;
  subscribeView?(view: string, listener: () => void): () => void;
  readonly scheduler?: FlushScheduler;
  readonly components?: Readonly<Record<string, () => PcDomHandle>>;
  readonly externs?: Readonly<Record<string, (data: unknown) => PcmDomExternHandleLike>>;
  readonly transforms?: Readonly<Record<string, (value: unknown) => unknown>>;
}

export interface PcmPanelMountOptions {
  readonly scheduler?: FlushScheduler;
  readonly externs?: Readonly<Record<string, (data: unknown) => PcmDomExternHandleLike>>;
  readonly transforms?: Readonly<Record<string, (value: unknown) => unknown>>;
  readonly injectCss?: boolean;
  readonly cssText?: string;
  readonly cssId?: string;
}

function isSingleMachineCtx(v: unknown): v is PcmMachineCtxLike {
  if (!v || typeof v !== "object") return false;
  const o = v as Record<string, unknown>;
  return (
    (typeof o.views === "object" && o.views !== null) ||
    typeof o.dispatch === "function" ||
    typeof o.send === "function" ||
    typeof o.subscribeView === "function"
  );
}

/**
 * Adapts a Tinkertank `.machine` context (or multi-context map) + `.pc.dom.ts` component factories
 * into a high-performance `PcmDomRuntime` backed by per-view caching, `subscribeView`, and
 * `@dotwork/pc-dom`'s top-down `FlushScheduler`.
 */
export function createPcmDomRuntime(
  ctxOrMap: PcmMachineCtxLike | Readonly<Record<string, PcmMachineCtxLike>>,
  components: Readonly<Record<string, () => PcDomHandle>>,
  opts?: PcmPanelMountOptions,
): PcmDomRuntimeLike {
  const single = isSingleMachineCtx(ctxOrMap);
  const singleCtx = single ? ctxOrMap : null;
  const ctxMap = single ? null : (ctxOrMap as Readonly<Record<string, PcmMachineCtxLike>>);
  const scheduler = opts?.scheduler ?? createScheduler();

  // Per-view snapshot cache so untouched views are not re-evaluated on unrelated dirty notifications.
  const viewCache: Record<string, unknown> = {};
  const dirtySet = new Set<string>();
  let allDirty = true;

  const evalSingleView = (ctx: PcmMachineCtxLike, viewName: string): unknown => {
    const viewsRec = ctx.views as Readonly<Record<string, () => unknown>> | undefined;
    const fn = viewsRec?.[viewName];
    return typeof fn === "function" ? fn() : undefined;
  };

  const getViews = (): Readonly<Record<string, unknown>> => {
    if (singleCtx) {
      const viewsObj = singleCtx.views ?? {};
      if (allDirty) {
        for (const k of Object.keys(viewsObj)) {
          viewCache[k] = evalSingleView(singleCtx, k);
        }
        allDirty = false;
        dirtySet.clear();
      } else if (dirtySet.size > 0) {
        for (const k of dirtySet) {
          viewCache[k] = evalSingleView(singleCtx, k);
        }
        dirtySet.clear();
      }
      return viewCache;
    }
    if (ctxMap) {
      if (allDirty) {
        for (const [ctxName, ctx] of Object.entries(ctxMap)) {
          const bag: Record<string, unknown> = {};
          for (const k of Object.keys(ctx.views ?? {})) {
            bag[k] = evalSingleView(ctx, k);
          }
          viewCache[ctxName] = bag;
        }
        allDirty = false;
        dirtySet.clear();
      } else if (dirtySet.size > 0) {
        for (const full of dirtySet) {
          const dot = full.indexOf(".");
          if (dot > 0) {
            const ctxName = full.slice(0, dot);
            const viewName = full.slice(dot + 1);
            const ctx = ctxMap[ctxName];
            if (ctx) {
              const bag = (viewCache[ctxName] as Record<string, unknown> | undefined) ?? {};
              bag[viewName] = evalSingleView(ctx, viewName);
              viewCache[ctxName] = bag;
            }
          }
        }
        dirtySet.clear();
      }
    }
    return viewCache;
  };

  const resolveCtxAndFact = (fact: string): { ctx: PcmMachineCtxLike | null; name: string } => {
    if (singleCtx) {
      const dot = fact.indexOf(".");
      return { ctx: singleCtx, name: dot > 0 ? fact.slice(dot + 1) : fact };
    }
    const dot = fact.indexOf(".");
    if (dot > 0 && ctxMap) {
      const ctxName = fact.slice(0, dot);
      return { ctx: ctxMap[ctxName] ?? null, name: fact.slice(dot + 1) };
    }
    return { ctx: null, name: fact };
  };

  const send = (fact: string, payload?: Readonly<Record<string, unknown>>): void => {
    const { ctx, name } = resolveCtxAndFact(fact);
    if (!ctx) return;
    const inRec = ctx.in as Readonly<Record<string, (p?: unknown) => void>> | undefined;
    const inputFn = inRec?.[name];
    if (typeof inputFn === "function") {
      inputFn(payload);
    } else if (typeof ctx.dispatch === "function") {
      ctx.dispatch(name, payload);
    } else if (typeof ctx.send === "function") {
      ctx.send(name, payload);
    }
  };

  const canAccept = (fact: string): boolean => {
    const { ctx, name } = resolveCtxAndFact(fact);
    if (!ctx || typeof ctx.canAccept !== "function") return true;
    return (ctx.canAccept as (f: string) => boolean)(name);
  };

  const subscribeView = (viewKey: string, listener: () => void): (() => void) => {
    if (singleCtx) {
      const onDirty = () => {
        dirtySet.add(viewKey);
        listener();
      };
      if (typeof singleCtx.subscribeView === "function") {
        return (singleCtx.subscribeView as (v: string, l: () => void) => () => void)(viewKey, onDirty);
      }
      if (typeof singleCtx.subscribe === "function") {
        return singleCtx.subscribe(() => {
          allDirty = true;
          listener();
        });
      }
      return () => {};
    }
    const dot = viewKey.indexOf(".");
    if (dot > 0 && ctxMap) {
      const ctxName = viewKey.slice(0, dot);
      const viewName = viewKey.slice(dot + 1);
      const ctx = ctxMap[ctxName];
      if (!ctx) return () => {};
      const onDirty = () => {
        dirtySet.add(viewKey);
        listener();
      };
      if (typeof ctx.subscribeView === "function") {
        return (ctx.subscribeView as (v: string, l: () => void) => () => void)(viewName, onDirty);
      }
      if (typeof ctx.subscribe === "function") {
        return ctx.subscribe(() => {
          allDirty = true;
          listener();
        });
      }
    }
    return () => {};
  };

  const subscribe = (listener: () => void): (() => void) => {
    const onAny = () => {
      allDirty = true;
      listener();
    };
    if (singleCtx) {
      return typeof singleCtx.subscribe === "function" ? singleCtx.subscribe(onAny) : () => {};
    }
    const unsubs: Array<() => void> = [];
    if (ctxMap) {
      for (const ctx of Object.values(ctxMap)) {
        if (typeof ctx.subscribe === "function") unsubs.push(ctx.subscribe(onAny));
      }
    }
    return () => {
      for (const u of unsubs) u();
    };
  };

  return {
    getViews,
    send,
    canAccept,
    subscribe,
    subscribeView,
    scheduler,
    components,
    externs: opts?.externs,
    transforms: opts?.transforms,
  };
}

/**
 * Mounts any `paperclip-mount` (`.pcm`) Direct-DOM panel cleanly onto a container element
 * with deduplicated CSS injection, shared scheduler, autofocus, and deterministic teardown.
 */
export function mountPcmPanel(
  rootEl: Element,
  mountDomFn: (handle: PcDomHandle, rt: PcmDomRuntimeLike) => () => void,
  rootFactory: () => PcDomHandle,
  ctxOrMap: PcmMachineCtxLike | Readonly<Record<string, PcmMachineCtxLike>>,
  components: Readonly<Record<string, () => PcDomHandle>>,
  opts?: PcmPanelMountOptions,
): {
  readonly root: Element;
  readonly nodes: Record<string, Element>;
  readonly flushSync: () => void;
  destroy(): void;
} {
  if (opts?.cssText && opts.injectCss !== false) {
    const doc = rootEl.ownerDocument ?? document;
    const rootNode = typeof rootEl.getRootNode === "function" ? rootEl.getRootNode() : doc;
    const target = (rootNode as ShadowRoot).host ? (rootNode as ShadowRoot) : doc.head;
    if (target) {
      const id = opts.cssId ?? "pc-dom-css-pcm";
      let exists = false;
      for (let c = target.firstChild; c; c = c.nextSibling) {
        if (c.nodeType === 1 && (c as Element).getAttribute("data-pc-dom") === id) {
          exists = true;
          break;
        }
      }
      if (!exists) {
        const st = doc.createElement("style");
        st.setAttribute("data-pc-dom", id);
        st.textContent = opts.cssText;
        target.appendChild(st);
      }
    }
  }
  const scheduler = opts?.scheduler ?? createScheduler();
  const rt = createPcmDomRuntime(ctxOrMap, components, { ...opts, scheduler });
  const handle = rootFactory();
  const dispose = mountDomFn(handle, rt);
  rootEl.appendChild(handle.root);
  focusAutofocus(handle.root);
  return {
    root: handle.root,
    nodes: handle.nodes,
    flushSync: scheduler.flushSync,
    destroy() {
      dispose();
    },
  };
}

// ── Shared `paperclip-mount` (`.pcm`) Direct-DOM Runtime Helpers ─────────────
// Imported by generated `*.mount.dom.ts` files compiled with `--dom-runtime-import @dotwork/pc-dom`
// so every panel shares one canonical copy instead of duplicating ~270 lines of preamble.

export type PcmTransformFn = (value: unknown) => unknown;
export type PcmTransformRegistry = Readonly<Record<string, PcmTransformFn>>;

export interface PcmDomSlot {
  readonly start?: unknown;
  readonly end?: unknown;
  readonly parent?: unknown;
  readonly soleChild?: boolean;
  set(value: unknown): void;
  clear(): void;
  clearRaw?(): void;
}

export interface PcmDomHandle {
  readonly root: unknown;
  readonly nodes?: Readonly<Record<string, Element>>;
  readonly slots?: Readonly<Record<string, PcmDomSlot>>;
  readonly slotGaps?: Readonly<Record<string, number>>;
  update(patch: Readonly<Record<string, unknown>>): void;
  destroy(): void;
  onSignal?(signal: string, handler: (payload?: unknown) => void): () => void;
  setSignalDisabled?(signal: string, disabled: boolean): void;
}

export interface PcmDomExternHandle {
  readonly root: unknown;
  update(data: unknown): void;
  destroy(): void;
}

export interface PcmDomPostHook {
  read?(): void;
  write?(): void;
}

export interface PcmDomFlushTask {
  readonly depth: number;
  alive: boolean;
  preFlush?(): void;
  flush(): void;
}

export interface PcmDomScheduler {
  schedule(task: PcmDomFlushTask): void;
  schedulePost?(hook: PcmDomPostHook): void;
  flushSync(): void;
}

export interface PcmDomComponentFactory {
  (): PcmDomHandle;
  readonly intrinsicHeight?: number;
  readonly slotGaps?: Readonly<Record<string, number>>;
}
export type PcmDomExternFactory = (data: unknown) => PcmDomExternHandle;

export interface PcmDomRuntime {
  getViews(): Readonly<Record<string, unknown>>;
  send(fact: string, payload?: Readonly<Record<string, unknown>>): void;
  canAccept(fact: string): boolean;
  subscribe(listener: () => void): () => void;
  subscribeView?(view: string, listener: () => void): () => void;
  readonly scheduler?: PcmDomScheduler;
  readonly components?: Readonly<Record<string, PcmDomComponentFactory>>;
  readonly externs?: Readonly<Record<string, PcmDomExternFactory>>;
  readonly transforms?: PcmTransformRegistry;
}

interface PcmDomNodeLike {
  readonly parentNode?: unknown;
  readonly nextSibling?: unknown;
  getAttribute?(name: string): string | null;
  hasAttribute?(name: string): boolean;
  querySelector?(sel: string): unknown;
  focus?(): void;
  select?(): void;
  scrollIntoView?(opts?: Readonly<Record<string, unknown>>): void;
  readonly isConnected?: boolean;
}

interface PcmDomParentLike {
  insertBefore(node: unknown, ref: unknown): unknown;
}

export function pcmGetPath(root: unknown, segs: readonly string[]): unknown {
  let cur: unknown = root;
  for (let i = 0; i < segs.length; i += 1) {
    if (cur === null || cur === undefined || typeof cur !== "object") return undefined;
    cur = (cur as Readonly<Record<string, unknown>>)[segs[i]];
  }
  return cur;
}

export function pcmApplyTransforms(
  value: unknown,
  names: readonly string[],
  transforms: PcmTransformRegistry,
): unknown {
  let cur: unknown = value;
  for (let i = 0; i < names.length; i += 1) {
    const name = names[i];
    const fn = transforms[name];
    if (typeof fn !== "function") {
      throw new Error(`pcm: missing required transform "${name}"`);
    }
    cur = fn(cur);
  }
  return cur;
}

export function pcmSafeUrl(raw: unknown): string {
  if (typeof raw !== "string") return "about:blank";
  return safeUrl(raw);
}

export function pcmAsCollection(raw: unknown, slot: string): ReadonlyArray<Readonly<Record<string, unknown>>> {
  if (raw === null || raw === undefined) return [];
  if (!Array.isArray(raw)) {
    throw new Error(`pcm: expected array collection for slot "${slot}"`);
  }
  return raw as ReadonlyArray<Readonly<Record<string, unknown>>>;
}

export function pcmCheckedKey(
  item: Readonly<Record<string, unknown>>,
  keyField: string,
  slot: string,
  seen: Set<string>,
): string {
  const raw = item[keyField];
  if (raw === null || raw === undefined || raw === "") {
    throw new Error(`pcm: missing collection key "${keyField}" in slot "${slot}"`);
  }
  const k = String(raw);
  if (seen.has(k)) {
    throw new Error(`pcm: duplicate collection key "${k}" in slot "${slot}"`);
  }
  seen.add(k);
  return k;
}

export function pcmDiscriminant(raw: unknown): string {
  if (raw !== null && typeof raw === "object" && "kind" in raw) {
    return String((raw as Readonly<Record<string, unknown>>).kind ?? "");
  }
  return String(raw ?? "");
}

export function pcmReadPayloadField(payload: unknown, key: string): unknown {
  if (payload !== null && typeof payload === "object") {
    return (payload as Readonly<Record<string, unknown>>)[key];
  }
  return payload;
}

export function pcmCreateDomComp(rt: PcmDomRuntime, name: string): PcmDomHandle {
  const factory = rt.components?.[name];
  if (typeof factory !== "function") {
    throw new Error(`pcm: missing registered DOM component factory "${name}"`);
  }
  return factory();
}

export function pcmCreateDomExtern(rt: PcmDomRuntime, adapter: string, data: unknown): PcmDomExternHandle {
  const factory = rt.externs?.[adapter];
  if (typeof factory !== "function") {
    throw new Error(`pcm: missing registered DOM extern adapter "${adapter}"`);
  }
  return factory(data);
}

export function pcmFocusAutofocus(root: unknown): boolean {
  const n = root as PcmDomNodeLike | null | undefined;
  if (!n) return false;
  const target = (
    n.hasAttribute?.("autofocus") ? n : n.querySelector?.("[autofocus]")
  ) as PcmDomNodeLike | null | undefined;
  if (target && typeof target.focus === "function") {
    target.focus();
    if (typeof target.select === "function") target.select();
    return true;
  }
  return false;
}

export function pcmScrollNearest(root: unknown): void {
  const n = root as HTMLElement | null | undefined;
  if (!n) return;
  scrollIntoViewNearest(n);
}

export function pcmIsSelected(root: unknown): boolean {
  const n = root as PcmDomNodeLike | null | undefined;
  return (
    n?.getAttribute?.("aria-selected") === "true" ||
    n?.getAttribute?.("data-selected") === "true" ||
    n?.getAttribute?.("data-cursor") === "true"
  );
}

export function pcmCommitSlot(
  handle: PcmDomHandle,
  slot: string,
  value: unknown,
  patch: Record<string, unknown>,
  changed = true,
): void {
  const sh = handle.slots?.[slot];
  if (sh) {
    if (!changed) return;
    if (value === null || value === undefined || (Array.isArray(value) && value.length === 0)) {
      sh.clear();
    } else {
      sh.set(value);
    }
  } else {
    patch[slot] = value;
  }
}

export function pcmCommitSlotList(
  handle: PcmDomHandle,
  slot: string,
  roots: readonly unknown[],
  patch: Record<string, unknown>,
  wasMounted: boolean,
): boolean {
  const sh = handle.slots?.[slot];
  if (!sh) {
    patch[slot] = roots;
    return roots.length > 0;
  }
  if (roots.length === 0) {
    sh.clear();
    return false;
  }
  const parent = sh.parent as PcmDomParentLike | null | undefined;
  if (parent && typeof parent.insertBefore === "function" && sh.end && typeof sh.clearRaw === "function") {
    if (!wasMounted) {
      sh.clearRaw();
    }
    let anchor: unknown = sh.end;
    for (let i = roots.length - 1; i >= 0; i -= 1) {
      const node = roots[i] as PcmDomNodeLike;
      if (node.parentNode !== parent || node.nextSibling !== anchor) {
        parent.insertBefore(node, anchor);
      }
      anchor = node;
    }
    return true;
  }
  sh.set(roots);
  return true;
}

export function pcmClearSlot(handle: PcmDomHandle, slot: string): void {
  const sh = handle.slots?.[slot];
  if (sh) sh.clear();
}

export interface PcmDomVirtualChild {
  readonly variant: string;
  readonly handle: PcmDomHandle;
  sync(views: Readonly<Record<string, unknown>>, item?: Readonly<Record<string, unknown>>): void;
  dispose(): void;
}

export interface PcmDomVirtualListOptions {
  readonly keyField: string;
  readonly tagOf: (row: Readonly<Record<string, unknown>>) => string;
  readonly compOf: (tag: string) => string;
  readonly isPinned?: (row: Readonly<Record<string, unknown>>, tag: string) => boolean;
  readonly createRow: (row: Readonly<Record<string, unknown>>, tag: string) => PcmDomVirtualChild;
  readonly rt: PcmDomRuntime;
}

export interface PcmDomVirtualList {
  sync(
    views: Readonly<Record<string, unknown>>,
    col: ReadonlyArray<Readonly<Record<string, unknown>>>,
    patch: Record<string, unknown>,
  ): void;
  destroy(): void;
}

function resolveVirtualScrollContainer(parent: HTMLElement): HTMLElement {
  let cur: HTMLElement | null = parent;
  const gcs = typeof getComputedStyle === "function" ? getComputedStyle : null;
  while (cur) {
    const inlineOy = cur.style?.overflowY;
    if (inlineOy === "auto" || inlineOy === "scroll") return cur;
    if (gcs) {
      try {
        const oy = gcs(cur).overflowY;
        if (oy === "auto" || oy === "scroll") return cur;
      } catch {
        // ignore synthetic/detached nodes
      }
    }
    cur = cur.parentElement;
  }
  return parent;
}

/**
 * `.pcm`-target virtualized keyed list backed by `reconcileVirtual`, deriving per-arm heights
 * from compiled `.pc` `intrinsicHeight` + container `slotGaps` (zero hardcoded pixels in `.pcm`)
 * with automatic DOM measurement correction and recursive `_PcmChildInstance` disposal.
 */
export function pcmCreateVirtualList(
  handle: PcmDomHandle,
  slot: string,
  opts: PcmDomVirtualListOptions,
): PcmDomVirtualList {
  const sh = handle.slots?.[slot] as (SlotHandle & PcmDomSlot) | undefined;
  const hasRealDom = Boolean(
    sh
    && typeof sh.insertBeforeEnd === "function"
    && sh.parent
    && typeof document !== "undefined"
    && typeof (sh.parent as HTMLElement).addEventListener === "function",
  );

  if (!hasRealDom) {
    const list = new Map<string, PcmDomVirtualChild>();
    let mounted = false;
    return {
      sync(views, col, patch) {
        const seen = new Set<string>();
        const roots: unknown[] = [];
        const newRoots: unknown[] = [];
        let scrollRoot: unknown = null;
        for (let i = 0; i < col.length; i += 1) {
          const row = col[i];
          const key = pcmCheckedKey(row, opts.keyField, slot, seen);
          const tag = opts.tagOf(row);
          let entry = list.get(key);
          if (entry && entry.variant !== tag) {
            entry.dispose();
            list.delete(key);
            entry = undefined;
          }
          if (!entry) {
            entry = opts.createRow(row, tag);
            try {
              entry.sync(views, row);
            } catch (err) {
              entry.dispose();
              throw err;
            }
            list.set(key, entry);
            newRoots.push(entry.handle.root);
            if (!scrollRoot && pcmIsSelected(entry.handle.root)) scrollRoot = entry.handle.root;
          } else {
            const wasSel = pcmIsSelected(entry.handle.root);
            entry.sync(views, row);
            if (!wasSel && !scrollRoot && pcmIsSelected(entry.handle.root)) scrollRoot = entry.handle.root;
          }
          roots.push(entry.handle.root);
        }
        for (const [oldKey, oldEntry] of Array.from(list.entries())) {
          if (!seen.has(oldKey)) {
            oldEntry.dispose();
            list.delete(oldKey);
          }
        }
        mounted = pcmCommitSlotList(handle, slot, roots, patch, mounted);
        for (let i = 0; i < newRoots.length; i += 1) {
          if (pcmFocusAutofocus(newRoots[i])) break;
        }
        if (scrollRoot) pcmScrollNearest(scrollRoot);
      },
      destroy() {
        for (const entry of list.values()) entry.dispose();
        list.clear();
        mounted = false;
        pcmClearSlot(handle, slot);
      },
    };
  }

  const slotHandle = sh!;
  const scrollContainer = resolveVirtualScrollContainer(slotHandle.parent as HTMLElement);
  const gap = handle.slotGaps?.[slot] ?? 0;

  let defaultHeight = 28;
  const comps = opts.rt.components;
  if (comps) {
    for (const factory of Object.values(comps)) {
      if (typeof factory?.intrinsicHeight === "number" && factory.intrinsicHeight > 0) {
        defaultHeight = factory.intrinsicHeight;
        break;
      }
    }
  }

  const heightForTag = (tag: string): number => {
    const compName = opts.compOf(tag);
    const h = opts.rt.components?.[compName]?.intrinsicHeight;
    return typeof h === "number" && h > 0 ? h : defaultHeight;
  };

  let curViews: Readonly<Record<string, unknown>> = {};
  let prevCol: ReadonlyArray<Readonly<Record<string, unknown>>> | null = null;
  let prevSelectedKey: string | null = null;
  let pendingRevealKey: string | null = null;
  let destroyed = false;
  const handleToChild = new WeakMap<object, PcmDomVirtualChild>();

  const vl = reconcileVirtual<Readonly<Record<string, unknown>>>(slotHandle, {
    scrollContainer,
    itemHeight: defaultHeight,
    gap,
    itemHeightFor: (row) => heightForTag(opts.tagOf(row)),
    key: (row) => String(row[opts.keyField]),
    tag: opts.tagOf,
    isPinned: opts.isPinned ? (row) => opts.isPinned!(row, opts.tagOf(row)) : undefined,
    create(row, tag) {
      const child = opts.createRow(row, tag);
      const wrapped: PcDomHandle = {
        root: child.handle.root as Element,
        nodes: {},
        slots: {},
        setVar() {},
        update() {},
        destroy() {
          child.dispose();
        },
      };
      handleToChild.set(wrapped, child);
      return wrapped;
    },
    update(wrapped, row) {
      const child = handleToChild.get(wrapped);
      if (child) child.sync(curViews, row);
    },
  });

  // If the initial active row was requested before the panel was connected/laid out, reveal once attached!
  let revealRo: ResizeObserver | null = null;
  if (typeof ResizeObserver !== "undefined") {
    revealRo = new ResizeObserver(() => {
      if (destroyed || !pendingRevealKey) return;
      if (scrollContainer.isConnected && scrollContainer.clientHeight > 0) {
        const k = pendingRevealKey;
        pendingRevealKey = null;
        vl.scrollToKey(k);
      }
    });
    revealRo.observe(scrollContainer);
  }

  return {
    sync(views, col, _patch) {
      if (destroyed) return;
      const viewsChanged = views !== curViews;
      curViews = views;
      let selectedKey: string | null = null;
      if (col !== prevCol) {
        const seen = new Set<string>();
        for (let i = 0; i < col.length; i += 1) {
          const row = col[i];
          const k = pcmCheckedKey(row, opts.keyField, slot, seen);
          if (!selectedKey && (row["active"] === true || row["selected"] === true)) {
            selectedKey = k;
          }
        }
        prevCol = col;
      }
      vl.reconcile(col, viewsChanged);
      if (selectedKey && selectedKey !== prevSelectedKey) {
        prevSelectedKey = selectedKey;
        if (scrollContainer.isConnected && scrollContainer.clientHeight > 0) {
          pendingRevealKey = null;
          vl.scrollToKey(selectedKey);
        } else {
          pendingRevealKey = selectedKey;
          queueMicrotask(() => {
            if (!destroyed && pendingRevealKey && scrollContainer.isConnected && scrollContainer.clientHeight > 0) {
              const k = pendingRevealKey;
              pendingRevealKey = null;
              vl.scrollToKey(k);
            }
          });
        }
      } else if (!selectedKey && col.length === 0) {
        prevSelectedKey = null;
        pendingRevealKey = null;
      }
    },
    destroy() {
      if (destroyed) return;
      destroyed = true;
      if (revealRo) {
        revealRo.disconnect();
        revealRo = null;
      }
      vl.destroy();
      pcmClearSlot(handle, slot);
    },
  };
}

// ---------------------------------------------------------------------------
// 8. Craft #5: Declarative Scrollport (`pcmCreateScrollport`) — 3-Phase FastDOM
// ---------------------------------------------------------------------------

const STICKY_REPIN_THRESHOLD_PX = 16;
const STICKY_AWAY_THRESHOLD_PX = 120;

export interface PcmDomScrollportOptions {
  readonly pin?: "bottom";
  readonly reveal?: "selected";
  readonly onAway?: (away: boolean) => void;
}

export interface PcmDomScrollportSyncInput {
  readonly scope?: unknown;
  readonly snap?: unknown;
  readonly smooth?: unknown;
  readonly anchor?: boolean;
  readonly reset?: unknown;
  readonly changed?: boolean;
}

export interface PcmDomScrollport {
  sync(input: PcmDomScrollportSyncInput): void;
  destroy(): void;
}

function resolveScrollportViewport(content: HTMLElement, preferHorizontal: boolean): HTMLElement {
  let cur: HTMLElement | null = content;
  const gcs = typeof getComputedStyle === "function" ? getComputedStyle : null;
  while (cur) {
    const style = gcs ? gcs(cur) : cur.style;
    const oy = style?.overflowY ?? "";
    const ox = style?.overflowX ?? "";
    if (preferHorizontal) {
      if (ox === "auto" || ox === "scroll" || ox === "overlay" || cur.getAttribute?.("role") === "tablist") {
        return cur;
      }
    } else if (oy === "auto" || oy === "scroll" || oy === "overlay") {
      return cur;
    }
    cur = parentHtmlElement(cur);
  }
  return content;
}

function hasScrollableDescendantUp(target: EventTarget | null, boundary: HTMLElement, win: Window | null): boolean {
  let el: HTMLElement | null =
    target && typeof (target as HTMLElement).scrollHeight === "number"
      ? (target as HTMLElement)
      : parentHtmlElement(target as Node | null);
  while (el && el !== boundary) {
    if (el.scrollTop > 0 && el.scrollHeight > el.clientHeight + 1) {
      const oy = win && typeof win.getComputedStyle === "function" ? win.getComputedStyle(el).overflowY : el.style?.overflowY ?? "";
      if (oy === "auto" || oy === "scroll" || oy === "overlay") return true;
    }
    el = parentHtmlElement(el);
  }
  return false;
}

function findFirstVisibleChild(content: HTMLElement, viewportTop: number): { el: HTMLElement; offset: number } | null {
  const children = content.children;
  const len = children?.length ?? 0;
  if (len === 0) return null;
  // O(log N) binary search over monotonically ordered vertical flow children.
  let lo = 0;
  let hi = len - 1;
  let found = -1;
  while (lo <= hi) {
    const mid = (lo + hi) >>> 1;
    const el = children[mid] as HTMLElement | undefined;
    if (!el || typeof el.getBoundingClientRect !== "function") break;
    const rect = el.getBoundingClientRect();
    if (rect.height === 0 && rect.width === 0) {
      // Skip hidden elements linearly around mid without breaking O(log N) for visible rows.
      lo = mid + 1;
      continue;
    }
    if (rect.bottom > viewportTop) {
      found = mid;
      hi = mid - 1;
    } else {
      lo = mid + 1;
    }
  }
  if (found < 0) return null;
  const el = children[found] as HTMLElement;
  return { el, offset: el.getBoundingClientRect().top - viewportTop };
}

/**
 * Craft #5: Per-instance, zero-querySelector scrollport bound directly to a compiled `.pc` slot.
 * Schedules all DOM reads and writes through `FlushScheduler`'s 3-phase FastDOM loop so M
 * concurrent streaming panes incur at most 1 browser layout total per frame.
 */
export function pcmCreateScrollport(
  handle: PcmDomHandle,
  slot: string,
  rt: PcmDomRuntime,
  opts: PcmDomScrollportOptions,
): PcmDomScrollport {
  const sh = handle.slots?.[slot] as (SlotHandle & PcmDomSlot) | undefined;
  const content = (sh?.parent as HTMLElement | null | undefined) ?? null;
  const hasRealDom = Boolean(
    content &&
    typeof content.addEventListener === "function",
  );
  if (!hasRealDom || !content) {
    return {
      sync() {},
      destroy() {},
    };
  }

  const viewport = resolveScrollportViewport(content, opts.reveal === "selected" && opts.pin !== "bottom");
  const win = viewport.ownerDocument?.defaultView ?? (typeof window !== "undefined" ? window : null);

  let destroyed = false;
  let initialized = false;
  let pinned = opts.pin === "bottom";
  let away = false;
  let lastScope: unknown = undefined;
  let lastSnap: unknown = undefined;
  let lastSmooth: unknown = undefined;
  let lastAnchor = false;
  let lastReset: unknown = undefined;

  let lastScrollTop = 0;
  let lastScrollHeight = 0;
  let lastClientHeight = 0;
  let smoothActive = false;
  let programmaticFlush = false;
  let upwardGesture = false;
  let pointerDown = false;
  let lastTouchY: number | null = null;
  let anchorRecord: { el: HTMLElement; offset: number } | null = null;

  // Pending Phase-3 flags coalesced across one flush / ResizeObserver batch.
  let pendingSnap = false;
  let pendingSmooth = false;
  let pendingResize = false;
  let pendingCaptureAnchor = false;
  let pendingRestoreAnchor = false;
  let pendingReset = false;
  let pendingReveal = false;

  // Snapshot measured during Phase 3a (`read`) and applied during Phase 3b (`write`).
  let readScrollHeight = 0;
  let readClientHeight = 0;
  let readScrollTop = 0;
  let readAnchorDelta = 0;
  let readRevealDx = 0;
  let readRevealDy = 0;

  const emitAway = (next: boolean) => {
    if (next === away) return;
    away = next;
    opts.onAway?.(next);
  };

  const computeAway = (scrollHeight: number, clientHeight: number, distFromBottom: number): boolean =>
    !pinned && scrollHeight > clientHeight + STICKY_AWAY_THRESHOLD_PX && distFromBottom > STICKY_AWAY_THRESHOLD_PX;

  const postHook: PcmDomPostHook = {
    read() {
      if (destroyed) return;
      readScrollHeight = viewport.scrollHeight;
      readClientHeight = viewport.clientHeight;
      readScrollTop = viewport.scrollTop;
      readAnchorDelta = 0;
      readRevealDx = 0;
      readRevealDy = 0;

      if (pendingCaptureAnchor && typeof viewport.getBoundingClientRect === "function") {
        anchorRecord = findFirstVisibleChild(content, viewport.getBoundingClientRect().top);
      }
      if (pendingRestoreAnchor && anchorRecord && !pinned && anchorRecord.el.isConnected &&
          typeof viewport.getBoundingClientRect === "function" &&
          typeof anchorRecord.el.getBoundingClientRect === "function") {
        readAnchorDelta =
          anchorRecord.el.getBoundingClientRect().top -
          viewport.getBoundingClientRect().top -
          anchorRecord.offset;
      }
      if (pendingReveal && typeof viewport.getBoundingClientRect === "function") {
        const children = content.children;
        let selected: HTMLElement | null = null;
        for (let i = 0; i < (children?.length ?? 0); i += 1) {
          const ch = children[i] as HTMLElement;
          if (pcmIsSelected(ch)) {
            selected = ch;
            break;
          }
        }
        if (selected && typeof selected.getBoundingClientRect === "function") {
          const item = selected.getBoundingClientRect();
          const bounds = viewport.getBoundingClientRect();
          if (viewport.clientWidth > 0 && viewport.scrollWidth > viewport.clientWidth + 1) {
            if (item.left < bounds.left) readRevealDx = -Math.ceil(bounds.left - item.left);
            else if (item.right > bounds.right) readRevealDx = Math.ceil(item.right - bounds.right);
          }
          if (viewport.clientHeight > 0 && viewport.scrollHeight > viewport.clientHeight + 1) {
            if (item.top < bounds.top) readRevealDy = -Math.ceil(bounds.top - item.top);
            else if (item.bottom > bounds.bottom) readRevealDy = Math.ceil(item.bottom - bounds.bottom);
          }
        }
      }
    },
    write() {
      if (destroyed) return;
      const doReset = pendingReset;
      const doRestoreAnchor = pendingRestoreAnchor;
      const doSmooth = pendingSmooth;
      const doSnap = pendingSnap;
      const doResize = pendingResize;
      const doReveal = pendingReveal;
      pendingReset = false;
      pendingCaptureAnchor = false;
      pendingRestoreAnchor = false;
      pendingSmooth = false;
      pendingSnap = false;
      pendingResize = false;
      pendingReveal = false;

      if (doReset) {
        viewport.scrollTop = 0;
        lastScrollTop = 0;
      }

      if (doReveal) {
        if (readRevealDx !== 0) viewport.scrollLeft += readRevealDx;
        if (readRevealDy !== 0) viewport.scrollTop += readRevealDy;
      }

      if (opts.pin !== "bottom") return;

      const maxScroll = Math.max(0, readScrollHeight - readClientHeight);
      const clampedTop = Math.max(0, Math.min(readScrollTop, maxScroll));
      const distFromBottom = Math.max(0, maxScroll - clampedTop);

      if (doRestoreAnchor) {
        anchorRecord = null;
        if (!pinned && readAnchorDelta !== 0) {
          programmaticFlush = true;
          viewport.scrollTop = Math.max(0, readScrollTop + readAnchorDelta);
          const nextTop = Math.max(0, Math.min(viewport.scrollTop, maxScroll));
          lastScrollTop = nextTop;
          lastScrollHeight = readScrollHeight;
          lastClientHeight = readClientHeight;
          emitAway(computeAway(readScrollHeight, readClientHeight, Math.max(0, maxScroll - nextTop)));
          queueMicrotask(() => {
            programmaticFlush = false;
          });
          return;
        }
      }

      if (doSmooth && typeof viewport.scrollTo === "function") {
        pinned = true;
        upwardGesture = false;
        smoothActive = true;
        emitAway(false);
        viewport.scrollTo({ top: readScrollHeight, behavior: "smooth" });
        return;
      }

      if (pinned && (doSnap || (doResize && distFromBottom > 1))) {
        smoothActive = false;
        upwardGesture = false;
        if (distFromBottom > 1 || doSnap) {
          programmaticFlush = true;
          viewport.scrollTop = readScrollHeight;
          lastScrollTop = maxScroll;
          lastScrollHeight = readScrollHeight;
          lastClientHeight = readClientHeight;
          emitAway(false);
          queueMicrotask(() => {
            programmaticFlush = false;
          });
          return;
        }
      }

      lastScrollTop = clampedTop;
      lastScrollHeight = readScrollHeight;
      lastClientHeight = readClientHeight;
      emitAway(computeAway(readScrollHeight, readClientHeight, distFromBottom));
    },
  };

  const schedulePost = () => {
    if (destroyed) return;
    if (typeof rt.scheduler?.schedulePost === "function") {
      rt.scheduler.schedulePost(postHook);
    } else {
      postHook.read?.();
      postHook.write?.();
    }
  };

  const onScroll = () => {
    if (destroyed || opts.pin !== "bottom") return;
    const scrollHeight = viewport.scrollHeight;
    const clientHeight = viewport.clientHeight;
    const maxScroll = Math.max(0, scrollHeight - clientHeight);
    const clampedTop = Math.max(0, Math.min(viewport.scrollTop, maxScroll));
    const distFromBottom = Math.max(0, maxScroll - clampedTop);

    if (smoothActive && distFromBottom <= 1) {
      smoothActive = false;
    }

    const userUpActive = pointerDown || upwardGesture;
    const layoutChanged =
      (lastScrollHeight > 0 && scrollHeight !== lastScrollHeight) ||
      (lastClientHeight > 0 && clientHeight !== lastClientHeight);
    const movedUp = clampedTop < lastScrollTop - 1;
    const movedDown = clampedTop > lastScrollTop + 1;

    if (pinned && (programmaticFlush || smoothActive) && !userUpActive) {
      // Programmatic writes/smooth scroll animations never unpin.
    } else if (pinned && layoutChanged && !userUpActive) {
      // Layout-induced clamping (status collapse, composer resize) never unpins without user gesture.
    } else if (movedUp && distFromBottom > 1) {
      pinned = false;
      smoothActive = false;
    } else if (
      distFromBottom <= STICKY_REPIN_THRESHOLD_PX &&
      (movedDown || distFromBottom <= 1 || scrollHeight <= clientHeight + 2)
    ) {
      pinned = true;
      upwardGesture = false;
    }

    if (!pointerDown && movedUp) {
      upwardGesture = false;
    }

    lastScrollTop = clampedTop;
    lastScrollHeight = scrollHeight;
    lastClientHeight = clientHeight;
    emitAway(computeAway(scrollHeight, clientHeight, distFromBottom));

    if (lastAnchor && !pinned && typeof viewport.getBoundingClientRect === "function") {
      anchorRecord = findFirstVisibleChild(content, viewport.getBoundingClientRect().top);
    }
  };

  const onWheel = (event: WheelEvent) => {
    if (destroyed || opts.pin !== "bottom") return;
    if (event.deltaY === 0 || Math.abs(event.deltaY) < Math.abs(event.deltaX)) return;
    if (event.deltaY < 0 && hasScrollableDescendantUp(event.target, viewport, win)) return;
    if (event.deltaY < 0 && viewport.scrollHeight > viewport.clientHeight) {
      upwardGesture = true;
      pinned = false;
      smoothActive = false;
      pendingSnap = false;
      pendingSmooth = false;
    } else if (event.deltaY > 0) {
      upwardGesture = false;
    }
  };

  const onTouchStart = (event: TouchEvent) => {
    lastTouchY = event.touches?.[0]?.clientY ?? null;
  };

  const onTouchMove = (event: TouchEvent) => {
    if (destroyed || opts.pin !== "bottom") return;
    const y = event.touches?.[0]?.clientY;
    if (typeof y === "number" && lastTouchY !== null) {
      if (y > lastTouchY + 2 && viewport.scrollHeight > viewport.clientHeight &&
          !hasScrollableDescendantUp(event.target, viewport, win)) {
        upwardGesture = true;
        pinned = false;
        smoothActive = false;
        pendingSnap = false;
        pendingSmooth = false;
      } else if (y < lastTouchY - 2) {
        upwardGesture = false;
      }
      lastTouchY = y;
    }
  };

  const onTouchEnd = () => {
    lastTouchY = null;
  };

  const onPointerStart = () => {
    pointerDown = true;
  };

  const onPointerEnd = () => {
    pointerDown = false;
  };

  const onKeyDown = (event: KeyboardEvent) => {
    if (destroyed || opts.pin !== "bottom") return;
    const target = event.target as HTMLElement | null;
    if (target && (target.tagName === "INPUT" || target.tagName === "TEXTAREA" || target.isContentEditable)) return;
    if (target && target !== viewport.ownerDocument?.body && !viewport.contains(target)) return;
    if (event.key === "ArrowUp" || event.key === "PageUp" || event.key === "Home" ||
        (event.key === " " && event.shiftKey)) {
      upwardGesture = true;
    }
  };

  if (opts.pin === "bottom") {
    viewport.addEventListener("scroll", onScroll, { passive: true });
    viewport.addEventListener("wheel", onWheel, { passive: true });
    viewport.addEventListener("touchstart", onTouchStart, { passive: true });
    viewport.addEventListener("touchmove", onTouchMove, { passive: true });
    viewport.addEventListener("touchend", onTouchEnd, { passive: true });
    viewport.addEventListener("mousedown", onPointerStart, { passive: true });
    viewport.addEventListener("pointerdown", onPointerStart, { passive: true });
    win?.addEventListener("mouseup", onPointerEnd, { passive: true });
    win?.addEventListener("pointerup", onPointerEnd, { passive: true });
    win?.addEventListener("pointercancel", onPointerEnd, { passive: true });
    win?.addEventListener("keydown", onKeyDown, { passive: true });
  }

  let ro: ResizeObserver | null = null;
  if (typeof ResizeObserver !== "undefined" && (opts.pin === "bottom" || opts.reveal === "selected")) {
    ro = new ResizeObserver(() => {
      if (destroyed) return;
      if (opts.pin === "bottom") pendingResize = true;
      if (opts.reveal === "selected") pendingReveal = true;
      schedulePost();
    });
    ro.observe(viewport);
    if (content !== viewport) ro.observe(content);
  }

  return {
    sync(input) {
      if (destroyed) return;
      let dirty = false;

      if (!initialized) {
        initialized = true;
        lastScope = input.scope;
        lastSnap = input.snap;
        lastSmooth = input.smooth;
        lastAnchor = Boolean(input.anchor);
        lastReset = input.reset;
        if (opts.pin === "bottom") {
          pinned = true;
          pendingSnap = true;
          dirty = true;
        }
        if (opts.reveal === "selected") {
          pendingReveal = true;
          dirty = true;
        }
        if (dirty) schedulePost();
        return;
      }

      if (input.reset !== undefined && input.reset !== lastReset) {
        lastReset = input.reset;
        pendingReset = true;
        dirty = true;
      }

      if (opts.reveal === "selected" && input.changed) {
        pendingReveal = true;
        dirty = true;
      }

      if (opts.pin === "bottom") {
        let scopeChanged = false;
        if (input.scope !== undefined && input.scope !== lastScope) {
          lastScope = input.scope;
          scopeChanged = true;
          pinned = true;
          upwardGesture = false;
          smoothActive = false;
          anchorRecord = null;
          lastAnchor = false;
          lastScrollTop = 0;
          lastScrollHeight = 0;
          lastClientHeight = 0;
          pendingSnap = true;
          emitAway(false);
          dirty = true;
        }

        if (input.snap !== undefined && input.snap !== lastSnap) {
          lastSnap = input.snap;
          pinned = true;
          upwardGesture = false;
          smoothActive = false;
          pendingSnap = true;
          emitAway(false);
          dirty = true;
        }

        if (input.smooth !== undefined && input.smooth !== lastSmooth) {
          lastSmooth = input.smooth;
          pinned = true;
          upwardGesture = false;
          pendingSmooth = true;
          emitAway(false);
          dirty = true;
        }

        const nextAnchor = Boolean(input.anchor);
        const wasAnchor = lastAnchor;
        if (nextAnchor !== lastAnchor) {
          lastAnchor = nextAnchor;
          if (nextAnchor) {
            pinned = false;
            pendingCaptureAnchor = true;
            dirty = true;
          } else if (anchorRecord) {
            pendingRestoreAnchor = true;
            dirty = true;
          }
        }

        if (!scopeChanged && !wasAnchor && !nextAnchor && input.changed) {
          if (pinned) {
            pendingSnap = true;
            dirty = true;
          } else if (lastClientHeight > 0 && !upwardGesture) {
            // Re-pin if user was already sitting idle at the bottom before the new content arrived
            // (pure in-memory check using pre-mutation metrics — zero DOM reads during Phase 2).
            const prevMaxScroll = Math.max(0, lastScrollHeight - lastClientHeight);
            if (prevMaxScroll - lastScrollTop <= STICKY_REPIN_THRESHOLD_PX) {
              pinned = true;
              pendingSnap = true;
              dirty = true;
            }
          }
        }
      }

      if (dirty) schedulePost();
    },
    destroy() {
      if (destroyed) return;
      destroyed = true;
      ro?.disconnect();
      ro = null;
      if (opts.pin === "bottom") {
        viewport.removeEventListener("scroll", onScroll);
        viewport.removeEventListener("wheel", onWheel);
        viewport.removeEventListener("touchstart", onTouchStart);
        viewport.removeEventListener("touchmove", onTouchMove);
        viewport.removeEventListener("touchend", onTouchEnd);
        viewport.removeEventListener("mousedown", onPointerStart);
        viewport.removeEventListener("pointerdown", onPointerStart);
        win?.removeEventListener("mouseup", onPointerEnd);
        win?.removeEventListener("pointerup", onPointerEnd);
        win?.removeEventListener("pointercancel", onPointerEnd);
        win?.removeEventListener("keydown", onKeyDown);
      }
      anchorRecord = null;
    },
  };
}
