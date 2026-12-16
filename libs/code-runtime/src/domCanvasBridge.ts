// Shared, framework-agnostic DOM CanvasBridge (`dotwork.canvas-bridge/v1`) adapter for
// isolated host-app stages (React, Vue, Svelte, Web Components, Vite `/__dotwork/stage`).
// Zero React, zero Studio imports, zero wildcard `postMessage`.

import {
  createCanvasBridgeEnvelope,
  isCanvasBridgeEnvelope,
  isStudioToSurfaceMessage,
  type Box,
  type CanvasLogLevel,
  type CanvasSurfaceDiagnostic,
  type CanvasUpdateOutcome,
  type HitCandidate,
  type HitCandidateRole,
  type HitIntent,
  type SurfaceToStudioMessage,
} from '@dotwork/stage-protocol';

const PC_NODE_SELECTOR = '[data-pc-inst], [data-pc-virt-id], [data-pc-id]';

function resolveValidOrigin(raw: string | null | undefined): string | null {
  if (!raw || raw === '*') return null;
  try {
    const parsed = new URL(raw);
    return parsed.origin && parsed.origin !== 'null' ? parsed.origin : null;
  } catch {
    return null;
  }
}

function isEditableTarget(target: EventTarget | null): boolean {
  if (!target || typeof target !== 'object') return false;
  const el = target as { tagName?: string; isContentEditable?: boolean };
  const tag = typeof el.tagName === 'string' ? el.tagName.toUpperCase() : '';
  return tag === 'INPUT' || tag === 'TEXTAREA' || tag === 'SELECT' || el.isContentEditable === true;
}

function round2(n: number): number {
  return Math.round(n * 100) / 100;
}

/**
 * Measure an element's logical CSS bounding box.
 * When `display: contents` is used (e.g. dev provenance wrapper `<span data-pc-inst="..." style="display: contents">`),
 * `getBoundingClientRect()` returns `0x0`, so we compute the union bounding box across its rendered descendants.
 */
export function measureElementBounds(el: Element): Box | null {
  const direct = el.getBoundingClientRect();
  if (direct.width > 0 || direct.height > 0) {
    return {
      x: round2(direct.left),
      y: round2(direct.top),
      width: round2(direct.width),
      height: round2(direct.height),
    };
  }

  let isContents = false;
  if (typeof window !== 'undefined' && typeof window.getComputedStyle === 'function') {
    try {
      isContents = window.getComputedStyle(el).display === 'contents';
    } catch {
      isContents = false;
    }
  }
  if (!isContents && (el as HTMLElement).style?.display === 'contents') {
    isContents = true;
  }
  if (!isContents) return null;

  let minX = Number.POSITIVE_INFINITY;
  let minY = Number.POSITIVE_INFINITY;
  let maxX = Number.NEGATIVE_INFINITY;
  let maxY = Number.NEGATIVE_INFINITY;

  const stack: Element[] = Array.from(el.children);
  while (stack.length > 0) {
    const child = stack.pop()!;
    const r = child.getBoundingClientRect();
    if (r.width > 0 || r.height > 0) {
      if (r.left < minX) minX = r.left;
      if (r.top < minY) minY = r.top;
      if (r.right > maxX) maxX = r.right;
      if (r.bottom > maxY) maxY = r.bottom;
    } else if (child.children.length > 0) {
      for (let i = 0; i < child.children.length; i += 1) {
        stack.push(child.children[i]!);
      }
    }
  }

  if (!Number.isFinite(minX) || !Number.isFinite(minY) || maxX <= minX || maxY <= minY) {
    return null;
  }
  return {
    x: round2(minX),
    y: round2(minY),
    width: round2(maxX - minX),
    height: round2(maxY - minY),
  };
}

export function getPcElementIdentity(el: Element): {
  runtimeId: string;
  rawId: string;
  mountPath: string[];
  sourceId: string;
  sourceFile?: string;
  externalName?: string;
  slotName?: string;
  trapsFocus: boolean;
} | null {
  const inst = el.getAttribute('data-pc-inst');
  const virtId = el.getAttribute('data-pc-virt-id');
  const id = el.getAttribute('data-pc-id');
  const rawId = inst || virtId || id;
  if (!rawId) return null;

  // Walk enclosing Paperclip component instance boundaries (elements carrying BOTH
  // `data-pc-inst` from the caller AND `data-pc-id` from the called component's root).
  // Repeated instances of the same component (e.g. two `<Card>`s each containing an
  // external `<Button>`) therefore receive distinct `mountPath` and `runtimeId` values
  // without breaking single-file slot nesting.
  const mountPath: string[] = [];
  let ancestor: Element | null = el.parentElement;
  while (ancestor) {
    const ancInst = ancestor.getAttribute?.('data-pc-inst');
    const ancId = ancestor.getAttribute?.('data-pc-id');
    if (ancInst && ancId && !ancestor.getAttribute?.('data-pc-external')) {
      mountPath.push(ancInst);
    }
    ancestor = ancestor.parentElement;
  }
  mountPath.reverse();
  const runtimeId = mountPath.length > 0 ? `${mountPath.join('/')}/${rawId}` : rawId;

  let sourceFile = el.getAttribute('data-pc-source-file') || undefined;
  let sourceId = el.getAttribute('data-pc-source-id') || rawId;
  if (inst && inst.includes('#')) {
    const hashIdx = inst.lastIndexOf('#');
    if (!sourceFile) sourceFile = inst.slice(0, hashIdx) || undefined;
    if (!el.getAttribute('data-pc-source-id')) {
      sourceId = inst.slice(hashIdx + 1) || inst;
    }
  } else if (rawId.includes('#')) {
    const hashIdx = rawId.lastIndexOf('#');
    if (!sourceFile) sourceFile = rawId.slice(0, hashIdx) || undefined;
    if (!el.getAttribute('data-pc-source-id')) {
      sourceId = rawId.slice(hashIdx + 1) || rawId;
    }
  }

  const externalName = el.getAttribute('data-pc-external') || undefined;
  const slotName = el.getAttribute('data-pc-slot') || undefined;
  const trapsFocus = el.getAttribute('data-pc-traps-focus') === 'true';

  return {
    runtimeId,
    rawId,
    mountPath,
    sourceId,
    sourceFile,
    externalName,
    slotName,
    trapsFocus,
  };
}

/**
 * Parse a `data-pc-reveal="<prop>=<jsonValue>"` attribute into `[prop, value]`.
 */
export function parseRevealAttribute(raw: string | null | undefined): [string, unknown] | null {
  if (!raw) return null;
  const eq = raw.indexOf('=');
  if (eq <= 0) return null;
  const prop = raw.slice(0, eq).trim();
  const valRaw = raw.slice(eq + 1).trim();
  if (!prop) return null;
  try {
    return [prop, JSON.parse(valRaw)];
  } catch {
    return [prop, valRaw];
  }
}

function normalizeSelectedNodeId(raw: string): string {
  let id = raw.trim();
  const hashIdx = id.lastIndexOf('#');
  if (hashIdx >= 0) id = id.slice(hashIdx + 1);
  const colonIdx = id.lastIndexOf('::');
  if (colonIdx >= 0) id = id.slice(colonIdx + 2);
  return id;
}

/**
 * Given a selected node ID (either canonical `file#sourceId`, `Component::sourceId`, or bare `sourceId`),
 * find the matching DOM element inside `root`, walk ancestors (including the node itself), AND check
 * `data-pc-reveal-descendants` on closed overlays (such as closed Dialogs/Drawers whose children are not
 * mounted in the DOM yet), returning transient `@reveal` prop overrides
 * (e.g. `{ "screen.pc#dialog_1": { isOpen: true } }`).
 * Zero `.pc` mutation — clearing selection cleanly closes revealed overlays!
 */
export function computeRevealOverrides(
  root: ParentNode,
  selectedNodeId: string | null,
): Record<string, Record<string, unknown>> {
  if (!selectedNodeId) return {};
  const bareSelected = normalizeSelectedNodeId(selectedNodeId);
  const overrides: Record<string, Record<string, unknown>> = {};

  const applyRevealFromElement = (el: Element) => {
    const revealAttr = el.getAttribute('data-pc-reveal');
    if (!revealAttr) return;
    const ident = getPcElementIdentity(el);
    const parsed = parseRevealAttribute(revealAttr);
    if (ident && parsed) {
      const [prop, val] = parsed;
      overrides[ident.rawId] = { ...(overrides[ident.rawId] ?? {}), [prop]: val };
    }
  };

  const nodes = root.querySelectorAll(PC_NODE_SELECTOR);
  let exactMatch: Element | null = null;
  let fallbackMatch: Element | null = null;
  for (let i = 0; i < nodes.length; i += 1) {
    const el = nodes[i];
    if (!el) continue;
    const ident = getPcElementIdentity(el);
    if (!ident) continue;

    // 1) Check closed overlays that list unmounted descendant sourceIds in `data-pc-reveal-descendants`.
    const revealAttr = el.getAttribute('data-pc-reveal');
    if (revealAttr) {
      const descAttr = el.getAttribute('data-pc-reveal-descendants');
      if (descAttr) {
        const ids = descAttr.split(',');
        if (ids.includes(selectedNodeId) || ids.includes(bareSelected)) {
          applyRevealFromElement(el);
        }
      }
    }

    // 2) Locate mounted selected node for ancestor walk (prefer exact scoped runtimeId match
    //    before falling back to rawId/bare sourceId so repeated component instances never misfire).
    if (!exactMatch && ident.runtimeId === selectedNodeId) {
      exactMatch = el;
    } else if (
      !fallbackMatch &&
      (ident.rawId === selectedNodeId ||
        ident.sourceId === selectedNodeId ||
        ident.sourceId === bareSelected)
    ) {
      fallbackMatch = el;
    }
  }
  const matchedEl = exactMatch ?? fallbackMatch;
  if (matchedEl) {
    let cur: Element | null = matchedEl;
    while (cur) {
      applyRevealFromElement(cur);
      if (cur === (root as unknown as Element)) break;
      cur = cur.parentElement;
    }
  }

  return overrides;
}

/**
 * Measure bounding boxes for all Paperclip-provenanced elements inside `root`
 * (including `display: contents` external component wrappers and portals in `document.body`).
 */
export function collectPcNodeRects(root: ParentNode): Record<string, Box> {
  const rects: Record<string, Box> = {};
  const nodes = root.querySelectorAll(PC_NODE_SELECTOR);
  nodes.forEach((el) => {
    const ident = getPcElementIdentity(el);
    if (!ident) return;
    const box = measureElementBounds(el);
    if (!box) return;
    rects[ident.runtimeId] = box;
    if (ident.rawId !== ident.runtimeId && !(ident.rawId in rects)) {
      rects[ident.rawId] = box;
    }
    if (ident.sourceId && ident.sourceId !== ident.runtimeId && !(ident.sourceId in rects)) {
      rects[ident.sourceId] = box;
    }
  });
  return rects;
}

export interface DomHitTestOptions {
  surfaceId: string;
  targetId: string;
  x: number;
  y: number;
  intent: HitIntent;
  deep?: boolean;
  doc?: Document;
}

/**
 * Hit-test logical CSS coordinates `(x, y)` against Paperclip-provenanced DOM nodes.
 * Walks ancestors from `elementsFromPoint(x, y)` so `display: contents` wrappers (which
 * `elementsFromPoint` omits) are always discovered in accurate innermost-to-outermost order.
 */
export function hitTestPcDom(
  root: ParentNode,
  opts: DomHitTestOptions,
): { target: HitCandidate | null; path: HitCandidate[] } {
  const doc = opts.doc ?? (typeof document !== 'undefined' ? document : null);
  if (!doc || typeof doc.elementsFromPoint !== 'function') {
    return { target: null, path: [] };
  }

  const rawElements = doc.elementsFromPoint(opts.x, opts.y);
  const seen = new Set<string>();
  const path: HitCandidate[] = [];
  const trapsFocusIds = new Set<string>();

  for (const hitEl of rawElements) {
    let cur: Element | null = hitEl;
    while (cur) {
      if (cur.matches?.(PC_NODE_SELECTOR)) {
        const ident = getPcElementIdentity(cur);
        if (ident && !seen.has(ident.runtimeId)) {
          seen.add(ident.runtimeId);
          const box = measureElementBounds(cur);
          if (box) {
            const role: HitCandidateRole = ident.slotName
              ? 'slot'
              : ident.externalName
                ? 'instance'
                : 'object';
            const label =
              ident.externalName ??
              (ident.slotName ? `slot:${ident.slotName}` : cur.tagName.toLowerCase());
            if (ident.trapsFocus) {
              trapsFocusIds.add(ident.runtimeId);
            }
            path.push({
              ref: {
                targetId: opts.targetId,
                surfaceId: opts.surfaceId,
                mountPath: ident.mountPath,
                runtimeId: ident.runtimeId,
                virtId: ident.sourceId,
                sourceId: ident.sourceId,
                ...(ident.sourceFile ? { sourceFile: ident.sourceFile } : {}),
                ...(ident.slotName ? { slotName: ident.slotName } : {}),
              },
              label,
              role,
              selectable: true,
              drillable: Boolean(ident.externalName) || Boolean(ident.slotName),
              overlays: [
                {
                  id: `hit:${ident.runtimeId}`,
                  shape: { kind: 'rect', box },
                  tone: opts.intent === 'hover' ? 'hover' : ident.externalName ? 'component' : 'selection',
                  label,
                },
              ],
            });
          }
        }
      }
      if (cur === (root as unknown as Element)) break;
      cur = cur.parentElement;
    }
  }

  const deep = opts.deep === true || opts.intent === 'deep-select';
  let target: HitCandidate | null = path[0] ?? null;

  // Respect `@trapsFocus`: when not deep-selecting, promote the outermost focus-trapping
  // component boundary above its inner focusable descendants so clicking selects the widget cleanly.
  if (!deep && trapsFocusIds.size > 0) {
    for (let i = path.length - 1; i >= 0; i -= 1) {
      const cand = path[i]!;
      if (trapsFocusIds.has(cand.ref.runtimeId)) {
        target = cand;
        break;
      }
    }
  }

  return { target, path };
}

export interface DomCanvasBridgeOptions {
  /** DOM root containing the rendered stage (defaults to `document.body`). */
  root?: HTMLElement | null;
  /** Target ID reported in hit-test `NodeRef`s (defaults to `'html'`). */
  targetId?: string;
  /** Session ID pinned on CanvasBridge envelopes (reads `?session=` if omitted). */
  sessionId?: string;
  /** Parent Studio origin pinned for strict `postMessage` (reads `?parentOrigin=` if omitted). */
  parentOrigin?: string | null;
  /** Per-mount 128-bit bridge token validated on every envelope (reads `?token=` if omitted). */
  bridgeToken?: string | null;
  /** Initial canvas mode (`'design'` or `'preview'`; reads `?mode=` if omitted). */
  initialMode?: 'design' | 'preview';
  /** Debounce window (ms) after DOM mutations before emitting `rectsUpdated` (default 16ms / rAF). */
  settleDebounceMs?: number;
  /** Called when Studio switches between `'design'` and `'preview'` mode. */
  onModeChange?: (mode: 'design' | 'preview') => void;
  /** Called when Studio toggles `.pc` variants. */
  onVariantsChange?: (variants: Record<string, boolean>) => void;
  /** Called when Studio streams live token/CSS var patches. */
  onPatchVars?: (vars: Record<string, string | number>) => void;
  /** Called when Studio streams live 60fps per-node prop/style overrides (`patchNodeOverrides`). */
  onPatchNodeOverrides?: (nodeId: string, overrides: Record<string, unknown>) => void;
  /** Called when Studio selects or clears a node (`selectNode` -> drives `@reveal` disclosure!). */
  onSelectNode?: (nodeId: string | null) => void;
  /** Optional hot-payload handler. `supportsHotPatch` is advertised true ONLY when provided. */
  onApplyPayload?: (payload: unknown, revision: number) => CanvasUpdateOutcome | void;
  /** Called when Studio requests resetting transient stage state. */
  onReset?: () => void;
}

export interface DomCanvasBridgeHandle {
  getMode(): 'design' | 'preview';
  getRevision(): number;
  notifyUpdated(outcome?: 'hot' | 'restarted' | 'failed'): void;
  emitRectsNow(): void;
  scheduleRects(): void;
  reportLog(level: CanvasLogLevel, text: string): void;
  reportError(diagnostic: CanvasSurfaceDiagnostic, fatal?: boolean): void;
  dispose(): void;
}

const DESIGN_SHIELD_STYLE_ID = 'dw-stage-design-shield-style';

function syncDesignShieldStyle(doc: Document, active: boolean): void {
  let styleEl = doc.getElementById(DESIGN_SHIELD_STYLE_ID) as HTMLStyleElement | null;
  if (!active) {
    if (styleEl) styleEl.remove();
    return;
  }
  if (!styleEl) {
    styleEl = doc.createElement('style');
    styleEl.id = DESIGN_SHIELD_STYLE_ID;
    doc.head.appendChild(styleEl);
  }
  styleEl.textContent = `
    vite-error-overlay, nextjs-portal, #webpack-dev-server-client-overlay {
      display: none !important;
    }
    body[data-dw-stage-mode="design"] {
      user-select: none;
      -webkit-user-select: none;
    }
  `;
}

/**
 * Attach the single-source-of-truth `dotwork.canvas-bridge/v1` listener + Design-mode shield
 * + geometry observer to any live DOM host stage (Vite React/Vue/Svelte app or standalone preview).
 */
export function attachDomCanvasBridge(options: DomCanvasBridgeOptions = {}): DomCanvasBridgeHandle {
  const searchParams =
    typeof window !== 'undefined' && window.location
      ? new URLSearchParams(window.location.search)
      : new URLSearchParams();

  const targetId = options.targetId ?? 'html';
  const sessionId = options.sessionId ?? searchParams.get('session') ?? 'host-stage';
  const pinnedParentOrigin = resolveValidOrigin(
    options.parentOrigin ?? searchParams.get('parentOrigin'),
  );
  const bridgeToken = options.bridgeToken ?? searchParams.get('token') ?? undefined;
  const embedded = typeof window !== 'undefined' && Boolean(window.parent && window.parent !== window);

  const queryMode = searchParams.get('mode');
  let mode: 'design' | 'preview' =
    queryMode === 'design' || queryMode === 'preview'
      ? queryMode
      : options.initialMode ?? (embedded ? 'design' : 'preview');
  let revision = 0;
  let disposed = false;
  let rafId = 0;
  let settleTimer: ReturnType<typeof setTimeout> | null = null;

  const getRoot = (): HTMLElement | null => {
    if (options.root) return options.root;
    if (typeof document !== 'undefined') return document.body;
    return null;
  };

  const postToParent = (message: SurfaceToStudioMessage) => {
    if (disposed || !embedded || !pinnedParentOrigin) return;
    try {
      window.parent.postMessage(
        createCanvasBridgeEnvelope(sessionId, revision, message, bridgeToken),
        pinnedParentOrigin,
      );
    } catch {
      // Ignore transient detached-parent postMessage failures
    }
  };

  const emitRectsNow = () => {
    if (disposed) return;
    // Measure against document.body so Radix/React Aria portals are captured alongside stage root!
    const root =
      typeof document !== 'undefined' && document.body ? document.body : getRoot();
    if (!root) return;
    const rects = collectPcNodeRects(root);
    postToParent({ type: 'rectsUpdated', revision, rects });
  };

  const scheduleRects = () => {
    if (disposed) return;
    const debounceMs = options.settleDebounceMs ?? 0;
    if (debounceMs > 0) {
      if (settleTimer !== null) clearTimeout(settleTimer);
      settleTimer = setTimeout(() => {
        settleTimer = null;
        if (typeof requestAnimationFrame === 'function') {
          if (rafId) cancelAnimationFrame(rafId);
          rafId = requestAnimationFrame(() => {
            rafId = 0;
            emitRectsNow();
          });
        } else {
          emitRectsNow();
        }
      }, debounceMs);
      return;
    }
    if (rafId) return;
    if (typeof requestAnimationFrame === 'function') {
      rafId = requestAnimationFrame(() => {
        rafId = 0;
        emitRectsNow();
      });
    } else {
      queueMicrotask(() => emitRectsNow());
    }
  };

  const applyMode = (nextMode: 'design' | 'preview') => {
    mode = nextMode;
    if (typeof document !== 'undefined' && document.body) {
      document.body.setAttribute('data-dw-stage-mode', mode);
      document.body.inert = mode === 'design';
      syncDesignShieldStyle(document, mode === 'design');
      if (mode === 'design') {
        const active = document.activeElement as { blur?: () => void } | null;
        if (active && active !== document.body && typeof active.blur === 'function') {
          active.blur();
        }
      }
    }
    options.onModeChange?.(mode);
    scheduleRects();
  };

  // Design-mode capture shield covering document.body (including React Aria / Radix portals)
  const blockDesignInteraction = (ev: Event) => {
    if (disposed || mode !== 'design') return;
    ev.preventDefault();
    ev.stopPropagation();
  };

  // In Design mode, never allow mounted overlays (e.g. React Aria FocusScope / autoFocus Dialogs
  // opened via @reveal) to steal keyboard focus from Dotwork Studio's parent window.
  const blockDesignFocus = (ev: Event) => {
    if (disposed || mode !== 'design') return;
    ev.stopPropagation();
    const target = ev.target as { blur?: () => void } | null;
    if (target && typeof target.blur === 'function') {
      target.blur();
    }
  };

  const onKeyDown = (ev: KeyboardEvent) => {
    if (disposed) return;
    if (mode === 'preview' && ev.key === 'Escape' && !isEditableTarget(ev.target)) {
      postToParent({ type: 'requestExit' });
      return;
    }
    if (mode === 'design' && !isEditableTarget(ev.target)) {
      ev.preventDefault();
      ev.stopPropagation();
    }
  };

  const onMessage = (ev: MessageEvent) => {
    if (disposed || !embedded || !pinnedParentOrigin) return;
    if (ev.origin !== pinnedParentOrigin) return;
    if (ev.source !== window.parent) return;
    if (!isCanvasBridgeEnvelope(ev.data, sessionId, bridgeToken)) return;
    const msg = ev.data.message;
    if (!isStudioToSurfaceMessage(msg)) return;

    switch (msg.type) {
      case 'handshake':
        applyMode(msg.mode);
        emitRectsNow();
        break;
      case 'setMode':
        applyMode(msg.mode);
        break;
      case 'setPaused':
        break;
      case 'patchVars':
        if (typeof document !== 'undefined') {
          const docEl = document.documentElement;
          for (const [k, v] of Object.entries(msg.vars)) {
            const cssName = k.startsWith('--') ? k : `--${k}`;
            docEl.style.setProperty(cssName, String(v));
          }
        }
        options.onPatchVars?.(msg.vars);
        scheduleRects();
        break;
      case 'patchNodeOverrides':
        options.onPatchNodeOverrides?.(msg.nodeId, msg.overrides);
        scheduleRects();
        break;
      case 'selectNode':
        options.onSelectNode?.(msg.nodeId);
        scheduleRects();
        break;
      case 'setVariants':
        options.onVariantsChange?.(msg.variants);
        scheduleRects();
        break;
      case 'applyPayload': {
        revision = Math.max(revision, msg.revision);
        if (options.onApplyPayload) {
          let outcome: CanvasUpdateOutcome = 'hot';
          try {
            const res = options.onApplyPayload(msg.payload, revision);
            if (res) outcome = res;
          } catch {
            outcome = 'failed';
          }
          postToParent({ type: 'updated', revision, outcome });
          scheduleRects();
        } else {
          // Never falsely report `'hot'` when no payload handler is attached.
          postToParent({ type: 'updated', revision, outcome: 'failed' });
        }
        break;
      }
      case 'reset':
        options.onReset?.();
        scheduleRects();
        break;
      case 'hitTest': {
        const root =
          typeof document !== 'undefined' && document.body ? document.body : getRoot();
        const result = root
          ? hitTestPcDom(root, {
              surfaceId: msg.surfaceId,
              targetId,
              x: msg.x,
              y: msg.y,
              intent: msg.intent,
              deep: msg.deep,
            })
          : { target: null, path: [] };
        postToParent({
          type: 'hitTestResult',
          requestId: msg.requestId,
          revision,
          target: result.target,
          path: result.path,
        });
        break;
      }
    }
  };

  let resizeObserver: ResizeObserver | null = null;
  let mutationObserver: MutationObserver | null = null;

  if (typeof window !== 'undefined') {
    window.addEventListener('message', onMessage);
    window.addEventListener('resize', scheduleRects);
    window.addEventListener('scroll', scheduleRects, true);
  }
  if (typeof document !== 'undefined') {
    const captureOpts: AddEventListenerOptions = { capture: true };
    document.addEventListener('click', blockDesignInteraction, captureOpts);
    document.addEventListener('mousedown', blockDesignInteraction, captureOpts);
    document.addEventListener('pointerdown', blockDesignInteraction, captureOpts);
    document.addEventListener('submit', blockDesignInteraction, captureOpts);
    document.addEventListener('focusin', blockDesignFocus, captureOpts);
    document.addEventListener('keydown', onKeyDown, captureOpts);

    if (document.body) {
      document.body.setAttribute('data-dw-stage-mode', mode);
      document.body.inert = mode === 'design';
      syncDesignShieldStyle(document, mode === 'design');

      if (typeof ResizeObserver === 'function') {
        resizeObserver = new ResizeObserver(() => scheduleRects());
        resizeObserver.observe(document.body);
      }
      if (typeof MutationObserver === 'function') {
        mutationObserver = new MutationObserver(() => scheduleRects());
        mutationObserver.observe(document.body, {
          childList: true,
          subtree: true,
          attributes: true,
          attributeFilter: ['class', 'style', 'data-pc-inst', 'data-pc-virt-id', 'data-pc-id', 'hidden', 'open'],
        });
      }
    }
    if (document.fonts && typeof document.fonts.ready?.then === 'function') {
      void document.fonts.ready.then(() => scheduleRects());
    }
  }

  // Announce readiness to Studio with truthful hot-patch capability.
  postToParent({
    type: 'ready',
    capabilities: { supportsHotPatch: Boolean(options.onApplyPayload) },
  });
  scheduleRects();

  return {
    getMode: () => mode,
    getRevision: () => revision,
    notifyUpdated(outcome = 'hot') {
      revision += 1;
      postToParent({ type: 'updated', revision, outcome });
      scheduleRects();
    },
    emitRectsNow,
    scheduleRects,
    reportLog(level, text) {
      postToParent({ type: 'log', level, text });
    },
    reportError(diagnostic, fatal = false) {
      postToParent({ type: 'error', diagnostic, fatal });
    },
    dispose() {
      if (disposed) return;
      disposed = true;
      if (rafId && typeof cancelAnimationFrame === 'function') {
        cancelAnimationFrame(rafId);
        rafId = 0;
      }
      if (settleTimer !== null) {
        clearTimeout(settleTimer);
        settleTimer = null;
      }
      resizeObserver?.disconnect();
      mutationObserver?.disconnect();
      if (typeof window !== 'undefined') {
        window.removeEventListener('message', onMessage);
        window.removeEventListener('resize', scheduleRects);
        window.removeEventListener('scroll', scheduleRects, true);
      }
      if (typeof document !== 'undefined') {
        const captureOpts: AddEventListenerOptions = { capture: true };
        document.removeEventListener('click', blockDesignInteraction, captureOpts);
        document.removeEventListener('mousedown', blockDesignInteraction, captureOpts);
        document.removeEventListener('pointerdown', blockDesignInteraction, captureOpts);
        document.removeEventListener('submit', blockDesignInteraction, captureOpts);
        document.removeEventListener('focusin', blockDesignFocus, captureOpts);
        document.removeEventListener('keydown', onKeyDown, captureOpts);
        if (document.body) document.body.inert = false;
        syncDesignShieldStyle(document, false);
      }
    },
  };
}
