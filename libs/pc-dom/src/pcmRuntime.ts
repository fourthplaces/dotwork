import type { PcDomHandle } from "./targets.ts";
import { safeUrl } from "./slots.ts";
import { createScheduler, type FlushScheduler } from "./scheduler.ts";
import { focusAutofocus, scrollIntoViewNearest } from "./interaction.ts";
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
