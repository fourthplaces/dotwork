// Single-source-of-truth isolated `Surface::Web` runtime for `dotwork-server`.
// Compiled into `libs/rust/dotwork-server/assets/surface-runtime.js` and served via
// `/api/dotwork/surface-runtime.js` — zero inline JS duplication in Rust!

import {
  createCanvasBridgeEnvelope,
  isCanvasBridgeEnvelope,
  isStudioToSurfaceMessage,
  RenderEngineRegistry,
  type Box,
  type CanvasLogLevel,
  type CanvasSurfaceDiagnostic,
  type HitCandidate,
  type HitIntent,
  type RenderEnginePlugin,
  type StageHost,
  type StudioToSurfaceMessage,
  type SurfaceToStudioMessage,
} from '@dotwork/stage-protocol';
import {
  captureEngineSnapshot,
  guardEnginePlugin,
  installGlobalEngineKit,
  restoreEngineSnapshot,
} from './engineLoader.ts';
import { bootMatrixMounts, type MatrixEngineMountConfig } from './matrixMounts.ts';

export interface SurfaceScriptMeta {
  component: string;
  src: string;
  name?: string | null;
}

export interface MountedArtifactBootstrap {
  targetId?: string;
  payload?: unknown;
  artifactKey?: {
    sourceFile?: string;
    componentName?: string;
  };
}

export interface DotworkSurfaceBootConfig {
  sessionId: string;
  entryPath: string;
  targetId: string;
  initialMode?: 'design' | 'preview';
  engineEntryPath?: string | null;
  engineEntries?: Record<string, string> | null;
  mountedArtifacts?: Record<string, MountedArtifactBootstrap> | null;
  initialPayload?: unknown;
  scripts?: SurfaceScriptMeta[];
  parentOrigin?: string | null;
  bridgeToken?: string | null;
}

interface MountedHtmlController {
  update?: (
    nextProps: Record<string, unknown>,
    nextVariants: Record<string, boolean>,
    mode: 'canvas' | 'preview',
  ) => void;
  unmount?: () => void;
}

function isEditableTarget(target: EventTarget | null): boolean {
  if (!target || typeof target !== 'object') return false;
  const el = target as { tagName?: string; isContentEditable?: boolean };
  const tag = typeof el.tagName === 'string' ? el.tagName.toUpperCase() : '';
  return tag === 'INPUT' || tag === 'TEXTAREA' || tag === 'SELECT' || el.isContentEditable === true;
}

function resolveValidOrigin(raw: string | null | undefined): string | null {
  if (!raw || raw === '*') return null;
  try {
    const parsed = new URL(raw);
    return parsed.origin && parsed.origin !== 'null' ? parsed.origin : null;
  } catch {
    return null;
  }
}

function safeToString(value: unknown): string {
  if (typeof value === 'string') return value;
  if (typeof value === 'symbol') return value.toString();
  if (value === null) return 'null';
  if (value === undefined) return 'undefined';
  try {
    return String(value);
  } catch {
    try {
      return JSON.stringify(value);
    } catch {
      return '[Unprintable]';
    }
  }
}

function escapeCssAttrValue(value: string): string {
  if (typeof CSS !== 'undefined' && typeof CSS.escape === 'function') {
    return CSS.escape(value);
  }
  return value.replace(/["\\]/g, '\\$&');
}

function encodePathSegments(raw: string): string {
  return raw
    .replace(/^\/+/, '')
    .split('/')
    .filter((seg) => seg.length > 0 && seg !== '.' && seg !== '..')
    .map((seg) => encodeURIComponent(seg))
    .join('/');
}

const UNSAFE_HTML_TAGS = new Set([
  'script',
  'iframe',
  'object',
  'embed',
  'base',
  'meta',
  'link',
  'style',
  'template',
  'foreignobject',
]);

const URL_ATTRS = new Set([
  'href',
  'src',
  'action',
  'formaction',
  'xlink:href',
  'poster',
  'data',
  'srcset',
]);

const ACTIVE_SVG_BLOCKED_URL_ATTRS = new Set([
  'href',
  'action',
  'formaction',
  'xlink:href',
  'data',
]);

function isUnsafeHtmlUrl(url: string, blockSvgData: boolean): boolean {
  const compact = url.replace(/[\u0000-\u0020]+/g, '').toLowerCase();
  if (
    compact.startsWith('javascript:') ||
    compact.startsWith('vbscript:') ||
    compact.startsWith('data:text/html')
  ) {
    return true;
  }
  if (blockSvgData && compact.startsWith('data:image/svg')) {
    return true;
  }
  return false;
}

function isSafeHtmlTag(tag: string): boolean {
  if (!/^[a-zA-Z][a-zA-Z0-9-]*$/.test(tag)) return false;
  return !UNSAFE_HTML_TAGS.has(tag.toLowerCase());
}

function isSafeHtmlAttr(name: string, value: string): boolean {
  if (!/^[a-zA-Z0-9_:-]+$/.test(name)) return false;
  const lower = name.toLowerCase();
  if (lower.startsWith('on') || lower === 'srcdoc') return false;
  if (URL_ATTRS.has(lower)) {
    const blockSvgData = ACTIVE_SVG_BLOCKED_URL_ATTRS.has(lower);
    if (lower === 'srcset') {
      for (const candidate of value.split(',')) {
        const urlTok = candidate.trim().split(/\s+/)[0] ?? '';
        if (urlTok && isUnsafeHtmlUrl(urlTok, false)) return false;
      }
      return true;
    }
    if (isUnsafeHtmlUrl(value, blockSvgData)) {
      return false;
    }
  }
  return true;
}

interface HtmlNodeJson {
  kind?: string;
  tag?: string;
  className?: string | null;
  sourceId?: string | null;
  virtId?: string | null;
  attrs?: Record<string, string>;
  children?: HtmlNodeJson[];
  value?: string;
  name?: string;
  target?: string;
  componentName?: string;
  sourceFile?: string;
}

interface HtmlCssOutputJson {
  css?: string;
  frames?: Array<[string, HtmlNodeJson]>;
  components?: Array<{
    name: string;
    root: HtmlNodeJson;
    scripts?: Array<{ src?: string; target?: string; name?: string | null }>;
  }>;
}

function appendHtmlNodeSequence(doc: Document, container: Node, nodes: HtmlNodeJson[]): void {
  const stack: Node[] = [container];
  for (const node of nodes) {
    if (!node || typeof node !== 'object') continue;
    const parent = stack[stack.length - 1] ?? container;
    if (node.kind === 'slotStart') {
      const span = doc.createElement('span');
      span.setAttribute('data-pc-slot', String(node.name ?? ''));
      if (node.virtId) span.setAttribute('data-pc-virt-id', node.virtId);
      if (node.sourceId) span.setAttribute('data-pc-source-id', node.sourceId);
      parent.appendChild(span);
      stack.push(span);
      continue;
    }
    if (node.kind === 'slotEnd') {
      if (stack.length > 1) stack.pop();
      continue;
    }
    const built = buildSafeHtmlNode(doc, node);
    if (built) parent.appendChild(built);
  }
}

function buildSafeHtmlNode(doc: Document, node: HtmlNodeJson): Node | null {
  if (!node || typeof node !== 'object') return null;
  if (node.kind === 'element') {
    const rawTag = typeof node.tag === 'string' ? node.tag : 'div';
    const el = doc.createElement(isSafeHtmlTag(rawTag) ? rawTag : 'div');
    if (node.className) el.setAttribute('class', node.className);
    const sourceId = node.sourceId ?? '';
    const effectiveVirt = node.virtId || sourceId;
    if (effectiveVirt) el.setAttribute('data-pc-virt-id', effectiveVirt);
    if (sourceId) {
      el.setAttribute('data-pc-source-id', sourceId);
      el.setAttribute('data-pc-id', sourceId);
    }
    if (node.attrs && typeof node.attrs === 'object') {
      for (const [k, v] of Object.entries(node.attrs)) {
        if (typeof v === 'string' && isSafeHtmlAttr(k, v)) {
          el.setAttribute(k, v);
        }
      }
    }
    if (Array.isArray(node.children) && node.children.length > 0) {
      appendHtmlNodeSequence(doc, el, node.children);
    }
    return el;
  }
  if (node.kind === 'text') {
    const textVal = typeof node.value === 'string' ? node.value : '';
    if (node.className) {
      const span = doc.createElement('span');
      span.setAttribute('class', node.className);
      const sourceId = node.sourceId ?? '';
      const effectiveVirt = node.virtId || sourceId;
      if (effectiveVirt) span.setAttribute('data-pc-virt-id', effectiveVirt);
      if (sourceId) {
        span.setAttribute('data-pc-source-id', sourceId);
        span.setAttribute('data-pc-id', sourceId);
      }
      span.textContent = textVal;
      return span;
    }
    return doc.createTextNode(textVal);
  }
  if (node.kind === 'mountedTarget') {
    const div = doc.createElement('div');
    if (node.className) div.setAttribute('class', node.className);
    div.setAttribute('data-pc-mount', String(node.componentName ?? ''));
    div.setAttribute('data-pc-target', String(node.target ?? ''));
    div.setAttribute('data-pc-source-file', String(node.sourceFile ?? ''));
    const sourceId = node.sourceId ?? '';
    const effectiveVirt = node.virtId || sourceId;
    if (effectiveVirt) div.setAttribute('data-pc-virt-id', effectiveVirt);
    if (sourceId) {
      div.setAttribute('data-pc-source-id', sourceId);
      div.setAttribute('data-pc-id', sourceId);
    }
    return div;
  }
  return null;
}

export function buildHtmlOutputFragment(doc: Document, out: HtmlCssOutputJson): DocumentFragment | null {
  const hasFrames = Array.isArray(out.frames) && out.frames.length > 0;
  const hasComps = Array.isArray(out.components) && out.components.length > 0;
  if (!hasFrames && !hasComps) return null;
  const frag = doc.createDocumentFragment();
  if (hasFrames) {
    for (const pair of out.frames!) {
      if (Array.isArray(pair) && pair[1]) {
        const built = buildSafeHtmlNode(doc, pair[1]);
        if (built) frag.appendChild(built);
      }
    }
  } else {
    for (const comp of out.components!) {
      if (!comp || !comp.root) continue;
      const wrap = doc.createElement('div');
      wrap.setAttribute('data-pc-component', String(comp.name ?? ''));
      const built = buildSafeHtmlNode(doc, comp.root);
      if (built) wrap.appendChild(built);
      frag.appendChild(wrap);
    }
  }
  return frag;
}

export async function resolveImportErrorDiagnostic(
  url: string,
  fallbackFile: string,
  err: unknown,
  fetchImpl: typeof fetch | undefined = typeof fetch === 'function' ? fetch : undefined,
): Promise<CanvasSurfaceDiagnostic> {
  if (fetchImpl) {
    try {
      const resp = await fetchImpl(url, { headers: { accept: 'application/json' } });
      if (!resp.ok) {
        const text = await resp.text();
        try {
          const parsed = JSON.parse(text) as {
            error?: string;
            diagnostics?: Array<{
              file?: string;
              line?: number;
              column?: number;
              message?: string;
            }>;
          };
          const first = Array.isArray(parsed.diagnostics) ? parsed.diagnostics[0] : undefined;
          if (first && typeof first.message === 'string' && first.message.trim().length > 0) {
            return {
              file: first.file || fallbackFile,
              line: typeof first.line === 'number' ? first.line : undefined,
              column: typeof first.column === 'number' ? first.column : undefined,
              message: first.message,
            };
          }
          if (typeof parsed.error === 'string' && parsed.error.trim().length > 0) {
            return { file: fallbackFile, message: parsed.error };
          }
        } catch {
          if (text.trim().length > 0) {
            return { file: fallbackFile, message: text.trim().slice(0, 400) };
          }
        }
      }
    } catch {
      // Fall through to original import error
    }
  }
  return {
    file: fallbackFile,
    message: err instanceof Error ? err.message : String(err),
    stack: err instanceof Error ? err.stack : undefined,
  };
}

function snapshotElementAttrs(el: Element): Map<string, string> {
  const map = new Map<string, string>();
  const attrs = el.attributes;
  if (attrs) {
    for (let i = 0; i < attrs.length; i++) {
      const attr = attrs[i];
      if (attr) map.set(attr.name, attr.value);
    }
  }
  return map;
}

export function seedPcAttrBaseline(root: Node, tracker: WeakMap<Element, Map<string, string>>): void {
  if (root.nodeType === 1) {
    const el = root as Element;
    tracker.set(el, snapshotElementAttrs(el));
    if (el.hasAttribute('data-pc-mount') && el.hasAttribute('data-pc-target')) {
      return;
    }
  }
  for (let i = 0; i < root.childNodes.length; i++) {
    const ch = root.childNodes[i];
    if (ch) seedPcAttrBaseline(ch, tracker);
  }
}

function splitClasses(raw: string | undefined): string[] {
  if (!raw) return [];
  return raw
    .trim()
    .split(/\s+/)
    .filter((c) => c.length > 0);
}

function syncMorphedAttributes(
  liveEl: Element,
  nextEl: Element,
  tracker: WeakMap<Element, Map<string, string>>,
): void {
  const prevAttrs = tracker.get(liveEl) ?? snapshotElementAttrs(liveEl);
  const nextAttrs = snapshotElementAttrs(nextEl);

  for (const [name, nextVal] of nextAttrs.entries()) {
    const prevVal = prevAttrs.get(name);
    if (prevVal === nextVal) continue;
    if (name === 'class') {
      const prevSet = new Set(splitClasses(prevVal));
      const nextList = splitClasses(nextVal);
      const nextSet = new Set(nextList);
      const currentList = splitClasses(liveEl.getAttribute('class') ?? undefined);
      const runtimeAdded = currentList.filter((cls) => !prevSet.has(cls) && !nextSet.has(cls));
      const merged = [...nextList, ...runtimeAdded].join(' ');
      if ((liveEl.getAttribute('class') ?? '') !== merged) {
        liveEl.setAttribute('class', merged);
      }
    } else {
      liveEl.setAttribute(name, nextVal);
    }
  }

  for (const [name, prevVal] of prevAttrs.entries()) {
    if (nextAttrs.has(name)) continue;
    if (name === 'class') {
      const prevSet = new Set(splitClasses(prevVal));
      const remaining = splitClasses(liveEl.getAttribute('class') ?? undefined).filter(
        (cls) => !prevSet.has(cls),
      );
      if (remaining.length > 0) liveEl.setAttribute('class', remaining.join(' '));
      else liveEl.removeAttribute('class');
    } else {
      liveEl.removeAttribute(name);
    }
  }

  tracker.set(liveEl, nextAttrs);
}

function elementMorphKey(el: Element): string | null {
  const virt = el.getAttribute('data-pc-virt-id');
  if (virt) return `v:${el.tagName}:${virt}`;
  const comp = el.getAttribute('data-pc-component');
  if (comp) return `c:${el.tagName}:${comp}`;
  const slot = el.getAttribute('data-pc-slot');
  if (slot) return `s:${el.tagName}:${slot}`;
  const id = el.getAttribute('id');
  if (id) return `i:${el.tagName}:${id}`;
  return null;
}

function isSameMountedTarget(liveEl: Element, nextEl: Element): boolean {
  return (
    liveEl.hasAttribute('data-pc-mount') &&
    liveEl.hasAttribute('data-pc-target') &&
    liveEl.getAttribute('data-pc-mount') === nextEl.getAttribute('data-pc-mount') &&
    liveEl.getAttribute('data-pc-target') === nextEl.getAttribute('data-pc-target') &&
    (liveEl.getAttribute('data-pc-source-file') ?? '') ===
      (nextEl.getAttribute('data-pc-source-file') ?? '')
  );
}

/**
 * Virt-ID-keyed in-place DOM morpher for `target html` live `.pc` hot-reload.
 * Preserves live element identities (active SPA tabs, click listeners, input focus/value,
 * scroll offsets, and running `[data-pc-mount]` child engine canvases) while updating only
 * changed text nodes, changed Paperclip attributes/classes, and added/removed/reordered nodes.
 */
export function morphHtmlContainer(
  liveParent: Node,
  nextParent: Node,
  tracker: WeakMap<Element, Map<string, string>>,
): void {
  const existingByKey = new Map<string, Element>();
  for (let i = 0; i < liveParent.childNodes.length; i++) {
    const child = liveParent.childNodes[i];
    if (child && child.nodeType === 1) {
      const key = elementMorphKey(child as Element);
      if (key && !existingByKey.has(key)) {
        existingByKey.set(key, child as Element);
      }
    }
  }

  const nextNodes = Array.from(nextParent.childNodes);
  const kept = new Set<Node>();

  for (let idx = 0; idx < nextNodes.length; idx++) {
    const nextNode = nextNodes[idx]!;
    const currentAtIdx = liveParent.childNodes[idx] ?? null;

    if (nextNode.nodeType === 3) {
      if (currentAtIdx && currentAtIdx.nodeType === 3 && !kept.has(currentAtIdx)) {
        if (currentAtIdx.nodeValue !== nextNode.nodeValue) {
          currentAtIdx.nodeValue = nextNode.nodeValue;
        }
        kept.add(currentAtIdx);
      } else {
        liveParent.insertBefore(nextNode, currentAtIdx);
        kept.add(nextNode);
      }
      continue;
    }

    if (nextNode.nodeType === 1) {
      const nextEl = nextNode as Element;
      const key = elementMorphKey(nextEl);
      let match: Element | null = key ? (existingByKey.get(key) ?? null) : null;
      if (match && kept.has(match)) {
        match = null;
      }
      if (
        !match &&
        !key &&
        currentAtIdx &&
        currentAtIdx.nodeType === 1 &&
        !kept.has(currentAtIdx) &&
        (currentAtIdx as Element).tagName === nextEl.tagName &&
        !elementMorphKey(currentAtIdx as Element)
      ) {
        match = currentAtIdx as Element;
      }

      if (match) {
        kept.add(match);
        if (currentAtIdx !== match) {
          liveParent.insertBefore(match, currentAtIdx);
        }
        syncMorphedAttributes(match, nextEl, tracker);
        if (!isSameMountedTarget(match, nextEl)) {
          morphHtmlContainer(match, nextEl, tracker);
        }
      } else {
        seedPcAttrBaseline(nextEl, tracker);
        liveParent.insertBefore(nextEl, currentAtIdx);
        kept.add(nextEl);
      }
      continue;
    }

    liveParent.insertBefore(nextNode, currentAtIdx);
    kept.add(nextNode);
  }

  for (let i = liveParent.childNodes.length - 1; i >= 0; i--) {
    const child = liveParent.childNodes[i];
    if (child && !kept.has(child)) {
      liveParent.removeChild(child);
    }
  }
}

export function bootDotworkSurface(boot: DotworkSurfaceBootConfig): { dispose: () => void } {
  installGlobalEngineKit();

  const embedded = typeof window !== 'undefined' && Boolean(window.parent && window.parent !== window);
  const searchParams =
    typeof window !== 'undefined' && window.location
      ? new URLSearchParams(window.location.search)
      : new URLSearchParams();

  const pinnedParentOrigin = resolveValidOrigin(
    boot.parentOrigin ?? searchParams.get('parentOrigin'),
  );
  const bridgeToken = boot.bridgeToken ?? searchParams.get('token') ?? undefined;
  const queryMode = searchParams.get('mode');
  const resolvedInitialMode: 'design' | 'preview' =
    queryMode === 'design' || queryMode === 'preview'
      ? queryMode
      : boot.initialMode === 'design' || boot.initialMode === 'preview'
        ? boot.initialMode
        : embedded
          ? 'design'
          : 'preview';

  let mode: 'design' | 'preview' = resolvedInitialMode;
  let paused = mode !== 'preview';
  let revision = 0;
  let disposed = false;
  let activeHost: StageHost | null = null;
  let lastPayload: unknown = boot.initialPayload ?? null;
  let currentVariants: Record<string, boolean> = {};
  let controllerGen = 0;
  let engineBootGen = 0;
  let mountHydrateGen = 0;
  let moduleBustSeq = 0;
  let pcFetchGen = 0;
  let htmlRectsRafId = 0;
  let htmlRectsQueued = false;
  const nextCacheBust = () => `${Date.now()}-${++moduleBustSeq}`;
  const localRegistry = new RenderEngineRegistry();
  const mountedHtmlControllers: MountedHtmlController[] = [];
  const mountedChildHosts: Array<{
    el: HTMLElement;
    instanceKey: string;
    targetId: string;
    componentName: string;
    host: StageHost;
  }> = [];
  let mountedArtifactsMap: Record<string, MountedArtifactBootstrap> = {
    ...(boot.mountedArtifacts ?? {}),
  };

  const rootEl = typeof document !== 'undefined' ? document.getElementById('dw-surface-root') : null;
  let initialHtmlMarkup = boot.targetId === 'html' && rootEl ? rootEl.innerHTML : '';
  const pcAttrTracker = new WeakMap<Element, Map<string, string>>();
  if (boot.targetId === 'html' && rootEl) {
    seedPcAttrBaseline(rootEl, pcAttrTracker);
  }
  const errorBoxEl = typeof document !== 'undefined' ? document.getElementById('dw-surface-error') : null;
  const hudEl = typeof document !== 'undefined' ? document.getElementById('dw-standalone-hud') : null;
  const hudBadgeEl = typeof document !== 'undefined' ? document.getElementById('dw-hud-badge') : null;
  const hudModeBtn = typeof document !== 'undefined' ? document.getElementById('dw-hud-mode') : null;
  const hudResetBtn = typeof document !== 'undefined' ? document.getElementById('dw-hud-reset') : null;

  const postToParent = (message: SurfaceToStudioMessage) => {
    if (disposed || !embedded || !pinnedParentOrigin) return;
    try {
      window.parent.postMessage(
        createCanvasBridgeEnvelope(boot.sessionId, revision, message, bridgeToken),
        pinnedParentOrigin,
      );
    } catch {
      // Ignore transient detached-parent postMessage failures
    }
  };

  const showError = (diagnostic: CanvasSurfaceDiagnostic, fatal = false) => {
    if (errorBoxEl) {
      errorBoxEl.style.display = 'block';
      const loc = diagnostic.file
        ? `${diagnostic.file}${diagnostic.line ? `:${diagnostic.line}${diagnostic.column ? `:${diagnostic.column}` : ''}` : ''}`
        : boot.targetId;
      errorBoxEl.textContent = `Surface error (${loc}):\n${diagnostic.message}`;
    }
    postToParent({ type: 'error', diagnostic, fatal });
  };

  const clearError = () => {
    if (errorBoxEl) {
      errorBoxEl.style.display = 'none';
      errorBoxEl.textContent = '';
    }
  };

  const syncStandaloneHud = () => {
    if (embedded || !hudEl) return;
    hudEl.style.display = 'flex';
    if (hudBadgeEl) {
      hudBadgeEl.textContent = `${boot.targetId} · ${mode}`;
    }
    if (hudModeBtn) {
      hudModeBtn.textContent = mode === 'preview' ? 'Design' : 'Play';
    }
  };

  // --- HTML Target Helpers ---
  const emitHtmlRects = () => {
    if (disposed || boot.targetId !== 'html' || !rootEl) return;
    const rects: Record<string, Box> = {};
    rootEl.querySelectorAll('[data-pc-virt-id], [data-pc-id]').forEach((el) => {
      const id = el.getAttribute('data-pc-virt-id') || el.getAttribute('data-pc-id');
      if (!id) return;
      const r = el.getBoundingClientRect();
      if (r.width > 0 || r.height > 0) {
        rects[id] = { x: r.left, y: r.top, width: r.width, height: r.height };
      }
    });
    postToParent({ type: 'rectsUpdated', revision, rects });
  };

  const scheduleHtmlRects = () => {
    if (disposed || htmlRectsQueued) return;
    htmlRectsQueued = true;
    if (typeof requestAnimationFrame === 'function') {
      htmlRectsRafId = requestAnimationFrame(() => {
        htmlRectsRafId = 0;
        htmlRectsQueued = false;
        emitHtmlRects();
      });
    } else {
      queueMicrotask(() => {
        htmlRectsQueued = false;
        emitHtmlRects();
      });
    }
  };

  const unmountHtmlControllers = (restoreMarkup: boolean) => {
    controllerGen += 1;
    while (mountedHtmlControllers.length > 0) {
      const inst = mountedHtmlControllers.pop();
      try {
        inst?.unmount?.();
      } catch {
        // Isolate teardown errors
      }
    }
    if (restoreMarkup && rootEl && boot.targetId === 'html') {
      disposeMountedChildHosts();
      rootEl.innerHTML = initialHtmlMarkup;
      seedPcAttrBaseline(rootEl, pcAttrTracker);
    }
  };

  const syncHtmlControllers = async () => {
    if (disposed || boot.targetId !== 'html' || !rootEl) return;
    if (mode !== 'preview') {
      const hadControllers = mountedHtmlControllers.length > 0;
      unmountHtmlControllers(hadControllers);
      if (hadControllers) {
        await hydrateMountedTargets(false);
      }
      emitHtmlRects();
      return;
    }
    const scripts = boot.scripts ?? [];
    if (scripts.length === 0) return;
    if (mountedHtmlControllers.length > 0) {
      for (const inst of mountedHtmlControllers) {
        try {
          inst.update?.({}, currentVariants, 'preview');
        } catch {
          // Ignore update faults
        }
      }
      return;
    }

    const gen = ++controllerGen;
    for (const s of scripts) {
      const cleanRel = encodePathSegments(
        String(s.src || '')
          .replace(/^\.\//, '')
          .replace(/^code\//, ''),
      );
      if (!cleanRel) continue;
      const url = `/api/dotwork/sessions/${encodeURIComponent(boot.sessionId)}/code-esm/${cleanRel}?v=${nextCacheBust()}`;
      try {
        const mod = (await import(/* @vite-ignore */ url)) as {
          mount?: (
            ctx: Record<string, unknown>,
            props: Record<string, unknown>,
          ) => MountedHtmlController | Promise<MountedHtmlController>;
        };
        if (gen !== controllerGen || mode !== 'preview' || disposed) return;
        if (typeof mod.mount !== 'function') continue;

        const outlet =
          rootEl.querySelector(`[data-pc-component="${escapeCssAttrValue(s.component)}"]`) ??
          rootEl.querySelector('[data-pc-slot]')?.parentElement ??
          rootEl;
        const slotNodes = new Map<string, Element>();
        outlet.querySelectorAll('[data-pc-slot]').forEach((el) => {
          const slotName = el.getAttribute('data-pc-slot');
          if (slotName && !slotNodes.has(slotName)) slotNodes.set(slotName, el);
        });
        const ctx = {
          el: outlet,
          renderMode: 'preview' as const,
          variants: { ...currentVariants },
          emit(ev: string, detail: unknown) {
            postToParent({
              type: 'log',
              level: 'log',
              text: `[event:${ev}] ${JSON.stringify(detail ?? {})}`,
            });
          },
          mountSlot(name: string, target: HTMLElement) {
            const node = slotNodes.get(name);
            if (!node || !target) return () => {};
            const origParent = node.parentNode;
            const origNext = node.nextSibling;
            target.appendChild(node);
            return () => {
              if (origParent) {
                origParent.insertBefore(node, origNext && origNext.parentNode === origParent ? origNext : null);
              }
            };
          },
          controlMount(target: string | HTMLElement, control: { kind: string; [k: string]: unknown }) {
            const matched = mountedChildHosts.find((entry) => {
              if (typeof target !== 'string') return entry.el === target;
              return (
                target === '*' ||
                entry.componentName === target ||
                entry.el.getAttribute('data-pc-mount') === target ||
                entry.el.getAttribute('data-pc-name') === target ||
                entry.el.getAttribute('data-pc-virt-id') === target ||
                entry.el.getAttribute('id') === target
              );
            });
            if (!matched) return false;
            matched.host.send({
              kind: 'applyControl',
              control: control as never,
            });
            return true;
          },
        };
        const inst = await mod.mount(ctx, {});
        if (gen !== controllerGen || mode !== 'preview' || disposed) {
          try {
            inst?.unmount?.();
          } catch {
            // Ignore
          }
          return;
        }
        if (inst) mountedHtmlControllers.push(inst);
      } catch (err) {
        const diag = await resolveImportErrorDiagnostic(url, s.src, err);
        if (gen !== controllerGen || disposed) return;
        showError(diag, false);
      }
    }
    emitHtmlRects();
  };

  const hitTestHtml = (
    requestId: number,
    surfaceId: string,
    x: number,
    y: number,
    intent: HitIntent,
  ) => {
    if (typeof document === 'undefined') return;
    const els = document.elementsFromPoint(x, y);
    const seen = new Set<string>();
    const path: HitCandidate[] = [];
    for (const el of els) {
      const pcEl = el.closest?.('[data-pc-virt-id], [data-pc-id]');
      if (!pcEl) continue;
      const virtId = pcEl.getAttribute('data-pc-virt-id') || pcEl.getAttribute('data-pc-id');
      const sourceId = pcEl.getAttribute('data-pc-source-id') || virtId;
      if (!virtId || !sourceId || seen.has(virtId)) continue;
      seen.add(virtId);
      const r = pcEl.getBoundingClientRect();
      const label = pcEl.tagName.toLowerCase();
      path.push({
        ref: {
          targetId: 'html',
          surfaceId,
          mountPath: [],
          runtimeId: virtId,
          virtId,
          sourceId,
        },
        label,
        role: 'object',
        selectable: true,
        drillable: false,
        overlays: [
          {
            id: `hit:${virtId}`,
            shape: { kind: 'rect', box: { x: r.left, y: r.top, width: r.width, height: r.height } },
            tone: intent === 'hover' ? 'hover' : 'selection',
            label,
          },
        ],
      });
    }
    path.reverse();
    postToParent({
      type: 'hitTestResult',
      requestId,
      revision,
      target: path.length > 0 ? path[path.length - 1]! : null,
      path,
    });
  };

  // --- Custom Engine Boot / Hot Reload (generation-guarded, swap-after-mount) ---
  const bootCustomEngine = async (payload: unknown, preserveState = false) => {
    if (disposed || !rootEl) return;
    const entry = boot.engineEntryPath;
    if (!entry) {
      showError(
        { message: `No custom engine module found for target "${boot.targetId}"`, file: boot.entryPath },
        true,
      );
      return;
    }
    const gen = ++engineBootGen;
    clearError();
    const savedSnap = preserveState ? captureEngineSnapshot(activeHost) : undefined;
    const encodedEntry = encodePathSegments(entry);
    const url = `/api/dotwork/sessions/${encodeURIComponent(boot.sessionId)}/engines-esm/${encodedEntry}?v=${nextCacheBust()}`;
    try {
      const mod = (await import(/* @vite-ignore */ url)) as {
        default?: RenderEnginePlugin;
        engine?: RenderEnginePlugin;
        plugin?: RenderEnginePlugin;
      };
      if (disposed || gen !== engineBootGen) return;
      const rawPlugin = mod.default ?? mod.engine ?? mod.plugin;
      if (!rawPlugin || typeof rawPlugin.createHost !== 'function') {
        throw new Error(`Engine module ${entry} did not export a RenderEnginePlugin`);
      }
      const guarded = guardEnginePlugin(rawPlugin, {
        sourceFile: `engines/${entry}`,
        onError: (e) =>
          showError(
            { message: e.message, file: e.file, line: e.line, column: e.column, stack: e.stack },
            false,
          ),
      });
      // Always boot with the latest `lastPayload` in case Studio's `applyPayload` arrived during `await import()`
      const nextHost = guarded.createHost({
        registry: localRegistry,
        initialPayload: lastPayload ?? payload,
      });
      if (disposed || gen !== engineBootGen) {
        nextHost.dispose();
        return;
      }
      const prevHost = activeHost;
      activeHost = nextHost;
      prevHost?.dispose();
      nextHost.subscribe((fact) => {
        if (fact.kind === 'rectsUpdated') {
          postToParent({ type: 'rectsUpdated', revision, rects: fact.rects });
        }
      });
      nextHost.authoring?.attachSurfaceElement?.('main', rootEl);
      if (savedSnap !== undefined) {
        restoreEngineSnapshot(nextHost, savedSnap);
      }
      if (Object.keys(currentVariants).length > 0) {
        nextHost.send({ kind: 'setVariants', variants: currentVariants });
      }
      nextHost.send({ kind: 'setMode', mode });
      nextHost.send({ kind: 'setPlaying', playing: !paused });
    } catch (err) {
      const diag = await resolveImportErrorDiagnostic(url, entry, err);
      if (gen !== engineBootGen || disposed) return;
      showError(diag, !activeHost);
    }
  };

  const disposeMountedChildHosts = () => {
    mountHydrateGen += 1;
    while (mountedChildHosts.length > 0) {
      const entry = mountedChildHosts.pop();
      try {
        entry?.host.dispose();
      } catch {
        // Ignore teardown faults
      }
    }
  };

  const findArtifactPayload = (targetId: string, componentName: string, sourceFile?: string | null): unknown => {
    for (const art of Object.values(mountedArtifactsMap)) {
      if (!art) continue;
      if (art.targetId === targetId) {
        const nameMatch = !componentName || art.artifactKey?.componentName === componentName;
        const fileMatch = !sourceFile || !art.artifactKey?.sourceFile || art.artifactKey.sourceFile === sourceFile;
        if (nameMatch && fileMatch) return art.payload ?? null;
      }
    }
    for (const art of Object.values(mountedArtifactsMap)) {
      if (art?.targetId === targetId) return art.payload ?? null;
    }
    return null;
  };

  const resolveMountInstanceKey = (
    el: HTMLElement,
    targetId: string,
    componentName: string,
    ordinal: number,
  ): string => {
    // Prioritize per-instance virtual identity (`data-pc-virt-id`) over source-level `data-pc-id`
    // so repeated rendered instances of the same `<Mount>` source never collide on snapshots.
    const instanceId =
      el.getAttribute('data-pc-virt-id')?.trim() || el.getAttribute('data-pc-id')?.trim();
    return instanceId
      ? `${targetId}:${componentName}:${instanceId}`
      : `${targetId}:${componentName}#${ordinal}`;
  };

  const hydrateSingleMountElement = async (
    el: HTMLElement,
    gen: number,
    savedByKey: Map<string, unknown>,
    ordinal: number,
  ): Promise<boolean> => {
    const entries = boot.engineEntries ?? {};
    const targetId = el.getAttribute('data-pc-target') ?? '';
    const componentName = el.getAttribute('data-pc-mount') ?? '';
    const sourceFile = el.getAttribute('data-pc-source-file');
    const entryPath = entries[targetId];
    if (!entryPath) return true;
    const encodedEntry = encodePathSegments(entryPath);
    const url = `/api/dotwork/sessions/${encodeURIComponent(boot.sessionId)}/engines-esm/${encodedEntry}?v=${nextCacheBust()}`;
    try {
      const mod = (await import(/* @vite-ignore */ url)) as {
        default?: RenderEnginePlugin;
        engine?: RenderEnginePlugin;
        plugin?: RenderEnginePlugin;
      };
      if (disposed || gen !== mountHydrateGen) return true;
      const rawPlugin = mod.default ?? mod.engine ?? mod.plugin;
      if (!rawPlugin || typeof rawPlugin.createHost !== 'function') return true;
      const guarded = guardEnginePlugin(rawPlugin, {
        sourceFile: `engines/${entryPath}`,
        onError: (e) =>
          showError(
            { message: e.message, file: e.file, line: e.line, column: e.column, stack: e.stack },
            false,
          ),
      });
      const childPayload = findArtifactPayload(targetId, componentName, sourceFile);
      const childHost = guarded.createHost({
        registry: localRegistry,
        initialPayload: childPayload,
      });
      if (disposed || gen !== mountHydrateGen) {
        childHost.dispose();
        return true;
      }
      const instanceKey = resolveMountInstanceKey(el, targetId, componentName, ordinal);
      childHost.authoring?.attachSurfaceElement?.(`mount:${instanceKey}`, el);
      const prevSnap = savedByKey.get(instanceKey);
      if (prevSnap !== undefined) {
        restoreEngineSnapshot(childHost, prevSnap);
      }
      if (Object.keys(currentVariants).length > 0) {
        childHost.send({ kind: 'setVariants', variants: currentVariants });
      }
      childHost.send({ kind: 'setMode', mode });
      childHost.send({ kind: 'setPlaying', playing: !paused });
      mountedChildHosts.push({ el, instanceKey, targetId, componentName, host: childHost });
      return true;
    } catch (err) {
      const diag = await resolveImportErrorDiagnostic(url, entryPath, err);
      if (disposed || gen !== mountHydrateGen) return false;
      showError(diag, false);
      return false;
    }
  };

  const hydrateMountedTargets = async (
    preserveState = false,
    externalSaved?: Map<string, unknown>,
  ) => {
    if (disposed || boot.targetId !== 'html' || !rootEl) return;
    const mountEls = Array.from(rootEl.querySelectorAll<HTMLElement>('[data-pc-mount][data-pc-target]'));
    if (mountEls.length === 0) return;

    const savedByKey = new Map<string, unknown>(externalSaved ?? []);
    if (preserveState) {
      for (const m of mountedChildHosts) {
        const snap = captureEngineSnapshot(m.host);
        if (snap !== undefined) savedByKey.set(m.instanceKey, snap);
      }
    }
    disposeMountedChildHosts();
    const gen = ++mountHydrateGen;
    let hadMountError = false;

    for (let idx = 0; idx < mountEls.length; idx++) {
      const ok = await hydrateSingleMountElement(mountEls[idx]!, gen, savedByKey, idx);
      if (!ok) hadMountError = true;
    }
    if (!hadMountError && gen === mountHydrateGen) {
      clearError();
    }
    emitHtmlRects();
  };

  /**
   * Reconcile mounted child engines in-place after `morphHtmlContainer`:
   * - Kept `[data-pc-mount]` containers keep their live canvas running with zero flicker
   *   and receive an in-place `applyPayload` update if their compiled artifact changed.
   * - Removed `[data-pc-mount]` containers dispose cleanly.
   * - Newly added `[data-pc-mount]` containers hydrate without disturbing existing ones.
   */
  const reconcileMountedTargets = async () => {
    if (disposed || boot.targetId !== 'html' || !rootEl) return;
    const mountEls = Array.from(rootEl.querySelectorAll<HTMLElement>('[data-pc-mount][data-pc-target]'));
    const liveSet = new Set<HTMLElement>(mountEls);

    for (let i = mountedChildHosts.length - 1; i >= 0; i--) {
      const entry = mountedChildHosts[i]!;
      if (!liveSet.has(entry.el)) {
        mountedChildHosts.splice(i, 1);
        try {
          entry.host.dispose();
        } catch {
          // Ignore teardown faults
        }
      } else {
        const sourceFile = entry.el.getAttribute('data-pc-source-file');
        const nextPayload = findArtifactPayload(entry.targetId, entry.componentName, sourceFile);
        if (nextPayload !== null) {
          try {
            entry.host.send({ kind: 'applyPayload', payload: nextPayload });
          } catch {
            // Guarded host reports its own runtime errors
          }
        }
      }
    }

    const alreadyMounted = new Set<HTMLElement>(mountedChildHosts.map((m) => m.el));
    const missing = mountEls.filter((el) => !alreadyMounted.has(el));
    if (missing.length === 0) return;
    const gen = ++mountHydrateGen;
    const emptySaved = new Map<string, unknown>();
    let hadError = false;
    for (let idx = 0; idx < missing.length; idx++) {
      const el = missing[idx]!;
      const ordinal = mountEls.indexOf(el);
      const ok = await hydrateSingleMountElement(el, gen, emptySaved, ordinal >= 0 ? ordinal : idx);
      if (!ok) hadError = true;
    }
    if (!hadError && gen === mountHydrateGen) {
      clearError();
    }
  };

  // --- Exhaustive CanvasBridge Studio -> Surface Dispatcher ---
  const applyMode = (nextMode: 'design' | 'preview', nextPaused?: boolean) => {
    mode = nextMode;
    paused = nextPaused !== undefined ? nextPaused : mode !== 'preview';
    syncStandaloneHud();
    if (boot.targetId === 'html') {
      for (const child of mountedChildHosts) {
        child.host.send({ kind: 'setMode', mode });
        child.host.send({ kind: 'setPlaying', playing: !paused });
      }
      void syncHtmlControllers();
    } else if (activeHost) {
      activeHost.send({ kind: 'setMode', mode });
      activeHost.send({ kind: 'setPlaying', playing: !paused });
    }
  };

  const handleStudioMessage = async (msg: StudioToSurfaceMessage): Promise<void> => {
    switch (msg.type) {
      case 'handshake': {
        applyMode(msg.mode, msg.paused);
        return;
      }
      case 'setMode': {
        applyMode(msg.mode);
        return;
      }
      case 'setPaused': {
        paused = msg.paused;
        if (activeHost) {
          activeHost.send({ kind: 'setPlaying', playing: !paused });
        }
        for (const child of mountedChildHosts) {
          child.host.send({ kind: 'setPlaying', playing: !paused });
        }
        return;
      }
      case 'patchVars': {
        if (typeof document !== 'undefined') {
          for (const [k, v] of Object.entries(msg.vars)) {
            document.documentElement.style.setProperty(k.startsWith('--') ? k : `--${k}`, String(v));
          }
          emitHtmlRects();
        }
        return;
      }
      case 'applyPayload': {
        revision = msg.revision;
        lastPayload = msg.payload;
        try {
          if (boot.targetId === 'html') {
            const p = msg.payload as HtmlCssOutputJson | null;
            if (p && typeof p.css === 'string') {
              const styleTag = document.getElementById('dw-surface-pc-css');
              if (styleTag) styleTag.textContent = p.css;
            }
            if (p && rootEl && typeof document !== 'undefined') {
              const frag = buildHtmlOutputFragment(document, p);
              if (frag) {
                const nextHostDiv = document.createElement('div');
                nextHostDiv.appendChild(frag);
                initialHtmlMarkup = nextHostDiv.innerHTML;
                morphHtmlContainer(rootEl, nextHostDiv, pcAttrTracker);
                clearError();
                await reconcileMountedTargets();
                if (mode === 'preview' && mountedHtmlControllers.length === 0) {
                  await syncHtmlControllers();
                }
              } else {
                clearError();
              }
            }
            emitHtmlRects();
          } else if (activeHost) {
            clearError();
            activeHost.send({ kind: 'applyPayload', payload: msg.payload });
          }
          postToParent({ type: 'updated', revision, outcome: 'hot' });
        } catch (err) {
          showError({ message: err instanceof Error ? err.message : String(err) }, false);
          postToParent({ type: 'updated', revision, outcome: 'failed' });
        }
        return;
      }
      case 'setVariants': {
        currentVariants = { ...msg.variants };
        if (rootEl) {
          for (const [k, v] of Object.entries(msg.variants)) {
            if (v) rootEl.setAttribute(`data-pc-variant-${k}`, 'true');
            else rootEl.removeAttribute(`data-pc-variant-${k}`);
          }
        }
        if (activeHost) {
          activeHost.send({ kind: 'setVariants', variants: currentVariants });
        }
        for (const child of mountedChildHosts) {
          child.host.send({ kind: 'setVariants', variants: currentVariants });
        }
        for (const inst of mountedHtmlControllers) {
          try {
            inst.update?.({}, currentVariants, mode === 'preview' ? 'preview' : 'canvas');
          } catch {
            // Ignore
          }
        }
        emitHtmlRects();
        return;
      }
      case 'reset': {
        if (boot.targetId === 'html') {
          unmountHtmlControllers(true);
          void hydrateMountedTargets(false).then(() => {
            if (mode === 'preview') void syncHtmlControllers();
          });
          emitHtmlRects();
        } else if (activeHost) {
          activeHost.send({ kind: 'resetSim' });
        }
        return;
      }
      case 'patchNodeOverrides': {
        if (typeof window !== 'undefined' && typeof CustomEvent === 'function') {
          window.dispatchEvent(
            new CustomEvent('dotwork:node-overrides', {
              detail: { nodeId: msg.nodeId, overrides: msg.overrides },
            }),
          );
        }
        if (boot.targetId === 'html') scheduleHtmlRects();
        return;
      }
      case 'selectNode': {
        if (typeof window !== 'undefined' && typeof CustomEvent === 'function') {
          window.dispatchEvent(
            new CustomEvent('dotwork:select-node', { detail: { nodeId: msg.nodeId } }),
          );
        }
        if (boot.targetId === 'html') scheduleHtmlRects();
        return;
      }
      case 'hitTest': {
        if (boot.targetId === 'html') {
          hitTestHtml(msg.requestId, msg.surfaceId, msg.x, msg.y, msg.intent);
        } else if (activeHost?.interaction) {
          const res = await activeHost.interaction.hitTest({
            requestId: msg.requestId,
            surfaceId: msg.surfaceId,
            point: { x: msg.x, y: msg.y },
            intent: msg.intent,
            ...(msg.deep ? { deep: true } : {}),
          });
          postToParent({
            type: 'hitTestResult',
            requestId: res.requestId,
            revision: res.revision,
            target: res.target,
            path: res.path,
          });
        } else {
          postToParent({
            type: 'hitTestResult',
            requestId: msg.requestId,
            revision,
            target: null,
            path: [],
          });
        }
        return;
      }
      default: {
        const _exhaustive: never = msg;
        return _exhaustive;
      }
    }
  };

  // --- Console, Error, Keyboard, Resize & Bridge Wiring ---
  const origConsole: Partial<Record<CanvasLogLevel, (...args: unknown[]) => void>> = {};
  if (embedded) {
    for (const level of ['log', 'warn', 'error'] as const) {
      origConsole[level] = console[level].bind(console);
      console[level] = (...args: unknown[]) => {
        origConsole[level]?.(...args);
        postToParent({ type: 'log', level, text: args.map(safeToString).join(' ') });
      };
    }
  }

  const onWindowError = (e: ErrorEvent) => {
    showError(
      {
        message: e.message || 'Unhandled surface error',
        file: e.filename || undefined,
        line: e.lineno || undefined,
        column: e.colno || undefined,
      },
      false,
    );
  };
  const onUnhandledRejection = (e: PromiseRejectionEvent) => {
    const reason = e.reason;
    showError(
      {
        message: reason instanceof Error ? reason.message : String(reason ?? 'Unhandled rejection'),
        stack: reason instanceof Error ? reason.stack : undefined,
      },
      false,
    );
  };
  const onKeyDown = (e: KeyboardEvent) => {
    if (e.key === 'Escape' && embedded && mode === 'preview' && !e.defaultPrevented && !isEditableTarget(e.target)) {
      postToParent({ type: 'requestExit' });
    }
  };
  const onResize = () => {
    if (boot.targetId === 'html') {
      for (const child of mountedChildHosts) {
        const r = child.el.getBoundingClientRect();
        if (r.width > 0 && r.height > 0) {
          child.host.send({
            kind: 'resize',
            width: Math.round(r.width),
            height: Math.round(r.height),
            dpr: window.devicePixelRatio || 1,
          });
        }
      }
      emitHtmlRects();
    } else if (activeHost && typeof window !== 'undefined') {
      activeHost.send({
        kind: 'resize',
        width: window.innerWidth,
        height: window.innerHeight,
        dpr: window.devicePixelRatio || 1,
      });
    }
  };
  const onMessage = (ev: MessageEvent) => {
    if (disposed || !embedded || !pinnedParentOrigin) return;
    if (ev.source !== window.parent) return;
    if (ev.origin !== pinnedParentOrigin) return;
    if (!isCanvasBridgeEnvelope(ev.data, boot.sessionId, bridgeToken)) return;
    if (!isStudioToSurfaceMessage(ev.data.message)) return;
    void handleStudioMessage(ev.data.message);
  };

  if (typeof window !== 'undefined') {
    window.addEventListener('error', onWindowError);
    window.addEventListener('unhandledrejection', onUnhandledRejection);
    window.addEventListener('keydown', onKeyDown);
    window.addEventListener('resize', onResize);
    window.addEventListener('message', onMessage);
  }

  let ro: ResizeObserver | null = null;
  let mo: MutationObserver | null = null;
  if (boot.targetId === 'html' && rootEl && typeof ResizeObserver !== 'undefined') {
    ro = new ResizeObserver(() => scheduleHtmlRects());
    ro.observe(rootEl);
  }
  if (boot.targetId === 'html' && rootEl && typeof MutationObserver !== 'undefined') {
    mo = new MutationObserver(() => scheduleHtmlRects());
    mo.observe(rootEl, { childList: true, subtree: true, attributes: true });
  }
  if (boot.targetId === 'html' && typeof document !== 'undefined' && document.fonts?.ready) {
    void document.fonts.ready.then(() => emitHtmlRects());
  }

  // Standalone HUD controls & real SessionEvent SSE live reload
  const onHudModeClick = () => {
    applyMode(mode === 'preview' ? 'design' : 'preview');
  };
  const onHudResetClick = () => {
    void handleStudioMessage({ type: 'reset' });
  };
  if (!embedded) {
    syncStandaloneHud();
    hudModeBtn?.addEventListener('click', onHudModeClick);
    hudResetBtn?.addEventListener('click', onHudResetClick);
  }

  let eventSource: EventSource | null = null;
  if (!embedded && typeof EventSource !== 'undefined') {
    try {
      const es = new EventSource(
        `/api/dotwork/sessions/${encodeURIComponent(boot.sessionId)}/events`,
      );
      es.onmessage = (ev) => {
        try {
          const parsed = JSON.parse(ev.data) as { eventType?: string; rev?: number };
          const kind = parsed.eventType;
          if (kind === 'pc_updated') {
            const gen = ++pcFetchGen;
            const encodedPc = encodePathSegments(boot.entryPath);
            void fetch(
              `/api/dotwork/sessions/${encodeURIComponent(boot.sessionId)}/pc-compile/${encodedPc}`,
            )
              .then(async (r) => {
                if (r.ok) return r.json();
                const text = await r.text().catch(() => '');
                try {
                  const parsedErr = JSON.parse(text) as { error?: string };
                  if (typeof parsedErr.error === 'string' && parsedErr.error.trim().length > 0) {
                    throw new Error(parsedErr.error);
                  }
                } catch (inner) {
                  if (inner instanceof Error && inner.message && !inner.message.startsWith('Unexpected')) {
                    throw inner;
                  }
                }
                throw new Error(text.trim() || `HTTP ${r.status}`);
              })
              .then((json: { ok?: boolean; compiled?: { payload?: unknown; mountedArtifacts?: Record<string, MountedArtifactBootstrap> } }) => {
                if (disposed || gen !== pcFetchGen) return;
                if (json?.ok && json.compiled) {
                  if (json.compiled.mountedArtifacts && typeof json.compiled.mountedArtifacts === 'object') {
                    mountedArtifactsMap = { ...json.compiled.mountedArtifacts };
                  }
                  void handleStudioMessage({
                    type: 'applyPayload',
                    payload: json.compiled.payload,
                    revision: parsed.rev ?? revision + 1,
                  });
                }
              })
              .catch((err) => {
                if (disposed || gen !== pcFetchGen) return;
                showError({ message: err instanceof Error ? err.message : String(err), file: boot.entryPath }, false);
              });
          } else if (kind === 'engine_updated') {
            if (boot.targetId !== 'html') {
              void bootCustomEngine(lastPayload, true);
            } else {
              void hydrateMountedTargets(true);
            }
          } else if (kind === 'code_updated' && boot.targetId === 'html' && mode === 'preview') {
            unmountHtmlControllers(true);
            void hydrateMountedTargets(true).then(() => void syncHtmlControllers());
          }
        } catch {
          // Ignore malformed SSE frames
        }
      };
      eventSource = es;
    } catch {
      // EventSource unavailable
    }
  }

  // Initial boot: announce bridge ready immediately so Studio can recover even a failed first boot
  postToParent({ type: 'ready', capabilities: { supportsHotPatch: true } });
  if (boot.targetId === 'html') {
    void hydrateMountedTargets(false).then(() => {
      void syncHtmlControllers();
      emitHtmlRects();
    });
  } else {
    void bootCustomEngine(lastPayload, false);
  }

  return {
    dispose() {
      if (disposed) return;
      disposed = true;
      if (htmlRectsRafId && typeof cancelAnimationFrame === 'function') {
        cancelAnimationFrame(htmlRectsRafId);
        htmlRectsRafId = 0;
      }
      ro?.disconnect();
      mo?.disconnect();
      eventSource?.close();
      hudModeBtn?.removeEventListener('click', onHudModeClick);
      hudResetBtn?.removeEventListener('click', onHudResetClick);
      if (typeof window !== 'undefined') {
        window.removeEventListener('error', onWindowError);
        window.removeEventListener('unhandledrejection', onUnhandledRejection);
        window.removeEventListener('keydown', onKeyDown);
        window.removeEventListener('resize', onResize);
        window.removeEventListener('message', onMessage);
      }
      for (const level of ['log', 'warn', 'error'] as const) {
        if (origConsole[level]) console[level] = origConsole[level]!;
      }
      unmountHtmlControllers(false);
      disposeMountedChildHosts();
      activeHost?.dispose();
      activeHost = null;
    },
  };
}

// Auto-boot when loaded as `<script type="module" src="/api/dotwork/surface-runtime.js">`
if (typeof document !== 'undefined') {
  const bootEl = document.getElementById('dw-surface-boot');
  if (bootEl && bootEl.textContent) {
    try {
      const cfg = JSON.parse(bootEl.textContent) as DotworkSurfaceBootConfig;
      if (cfg && typeof cfg.sessionId === 'string') {
        bootDotworkSurface(cfg);
      }
    } catch {
      // Invalid bootstrap JSON
    }
  }
  const matrixEl = document.getElementById('dw-matrix-engines');
  if (matrixEl && matrixEl.textContent) {
    try {
      const cfg = JSON.parse(matrixEl.textContent) as MatrixEngineMountConfig;
      if (cfg && cfg.engines && typeof cfg.engines === 'object') {
        void bootMatrixMounts(cfg);
      }
    } catch {
      // Invalid matrix engine bootstrap JSON
    }
  }
}
