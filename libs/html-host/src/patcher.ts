// Shadow DOM + CSSStyleSheet live VDOM/CSSOM patcher for Paperclip `target html`.
// Zero React dependencies — mutates live DOM nodes and `CSSStyleSheet` rules in-place
// without `innerHTML` teardown, preserving focus, scroll position, CSS transitions,
// and mounted cross-target child engines (`UpdateMount`).

import type {
  BackingComponentModule,
  CodeRuntimeError,
  GuardedBackingHandle,
  RenderMode,
} from '@dotwork/code-runtime';
import { mountGuardedBackingComponent, renderCodeErrorCard } from '@dotwork/code-runtime';
import {
  isLoopbackHost,
  type Box,
  type CompiledMountArtifact,
  type ComputedNodeState,
  type GpuBudgetManager,
  type InspectorControlValue,
  type InspectorSection,
  type InstanceRect,
  type NodeRect,
  type RenderEngineRegistry,
} from '@dotwork/stage-protocol';
import { buildHtmlLiveCssPreview, isHtmlStyleControlId } from './htmlStyleSchema.ts';
import { HtmlMountManager, type LiveChildMount } from './mountManager.ts';
import type {
  HtmlCompiledFont,
  HtmlCssOutput,
  HtmlCssRule,
  HtmlFrameBounds,
  HtmlNode,
  HtmlPatch,
  HtmlSlotState,
} from './types.ts';

const DANGEROUS_HTML_TAGS = new Set([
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

const URL_ATTR_NAMES = new Set([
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

const TRUSTED_FONT_STYLESHEET_HOSTS = new Set([
  'fonts.googleapis.com',
  'fonts.gstatic.com',
  'use.typekit.net',
  'rsms.me',
  'cdn.jsdelivr.net',
]);

function isUnsafeAttributeUrl(url: string, blockSvgData: boolean): boolean {
  const cleaned = url.replace(/[\u0000-\u0020]+/g, '').toLowerCase();
  if (
    cleaned.startsWith('javascript:') ||
    cleaned.startsWith('vbscript:') ||
    cleaned.startsWith('data:text/html')
  ) {
    return true;
  }
  if (blockSvgData && cleaned.startsWith('data:image/svg')) {
    return true;
  }
  return false;
}

function isSafeHtmlAttribute(name: string, value: string): boolean {
  const lower = name.trim().toLowerCase();
  if (!lower || lower.startsWith('on') || lower === 'srcdoc') return false;
  if (URL_ATTR_NAMES.has(lower)) {
    const blockSvgData = ACTIVE_SVG_BLOCKED_URL_ATTRS.has(lower);
    if (lower === 'srcset') {
      for (const candidate of value.split(',')) {
        const urlTok = candidate.trim().split(/\s+/)[0] ?? '';
        if (urlTok && isUnsafeAttributeUrl(urlTok, false)) return false;
      }
      return true;
    }
    if (isUnsafeAttributeUrl(value, blockSvgData)) {
      return false;
    }
  }
  return true;
}

export function isSafeHeadStylesheetUrl(href: string, currentOrigin?: string | null): boolean {
  const cleaned = href.replace(/[\u0000-\u0020]+/g, '');
  const lower = cleaned.toLowerCase();
  if (!lower) return false;
  if (
    lower.startsWith('javascript:') ||
    lower.startsWith('vbscript:') ||
    lower.startsWith('data:text/html') ||
    lower.startsWith('data:image/svg')
  ) {
    return false;
  }
  if (
    (cleaned.startsWith('/') && !cleaned.startsWith('//')) ||
    lower.startsWith('data:text/css') ||
    lower.startsWith('data:font/') ||
    lower.startsWith('data:application/font')
  ) {
    return true;
  }
  try {
    const parsed = new URL(cleaned);
    if (parsed.protocol !== 'https:' && parsed.protocol !== 'http:') return false;
    if (parsed.username || parsed.password) return false;
    const host = parsed.hostname.toLowerCase();
    if (isLoopbackHost(host)) return true;
    const origin =
      currentOrigin ??
      (typeof globalThis !== 'undefined' &&
      typeof (globalThis as { location?: { origin?: string } }).location?.origin === 'string'
        ? (globalThis as { location?: { origin?: string } }).location!.origin!
        : null);
    if (origin && parsed.origin === origin) return true;
    return parsed.protocol === 'https:' && TRUSTED_FONT_STYLESHEET_HOSTS.has(host);
  } catch {
    return false;
  }
}

function cssEscapeAttr(val: string): string {
  if (typeof CSS !== 'undefined' && typeof CSS.escape === 'function') {
    return CSS.escape(val);
  }
  return val.replace(/\\/g, '\\\\').replace(/"/g, '\\"');
}

const DRAG_INFLATION_BASE_CSS =
  ':host { display: block; box-sizing: border-box; } *, *::before, *::after { box-sizing: border-box; } ' +
  '[data-pc-drag-active="true"] [data-pc-virt-id]:empty:not(img):not(input):not(hr):not(br):not(svg):not(canvas), ' +
  '[data-pc-drag-active="true"] [data-pc-slot]:empty { ' +
  'min-width: 36px !important; min-height: 28px !important; padding: 8px !important; ' +
  'outline: 1.5px dashed rgba(129, 140, 248, 0.72) !important; outline-offset: -2px !important; ' +
  'background-color: rgba(129, 140, 248, 0.08) !important; border-radius: 4px; } ' +
  '[data-pc-workshop-mode="dim"] > [data-pc-frame-index]:not([data-pc-workshop-target="true"]) { ' +
  'opacity: 0.22 !important; transition: opacity 160ms ease; } ' +
  '[data-pc-workshop-mode="isolate"] > [data-pc-frame-index]:not([data-pc-workshop-target="true"]) { ' +
  'opacity: 0 !important; pointer-events: none !important; transition: opacity 140ms ease; } ' +
  '[data-pc-pixel-zoom="true"] img, [data-pc-pixel-zoom="true"] canvas { image-rendering: pixelated; }';

export interface SlotAnchorInfo {
  virtId: string;
  sourceId?: string;
  name: string;
  ownerVirtId?: string;
  state: HtmlSlotState;
  parentElement: HTMLElement;
  startNode: Node;
  endNode: Node;
  /** Direct sibling nodes enclosed between `startNode` and `endNode` (may include bare Text or nested anchors). */
  nodesBetween: Node[];
  /** Parent element DOM depth relative to stage root. */
  parentDepth: number;
  /** Nesting depth within enclosing slot anchors inside the same parent (0 = outermost). */
  nestDepth: number;
}

type SlotStartMeta = {
  virtId: string;
  sourceId?: string;
  name: string;
  ownerVirtId?: string;
  state: HtmlSlotState;
};

type SlotEndMeta = {
  virtId: string;
  name: string;
};

/**
 * Single canonical slot bounding-box resolver shared by `measureNodeRects`, `hitTest`,
 * and `resolveDropTargets`.
 *
 * Uses a live DOM `Range` between `startNode` and `endNode` (handles bare DOM `Text` nodes,
 * multi-child slots, `<option>` inside `<select>`, and `<svg>` shapes with zero wrapper divs),
 * falling back to element-child rect union and finally the parent element's content box when empty.
 */
export function computeSlotAnchorBox(
  anchor: SlotAnchorInfo,
  doc: Document,
  rootRect: { left: number; top: number; width: number; height: number },
  scaleX: number,
  scaleY: number,
): Box {
  const hasRealContent = anchor.nodesBetween.some((n) => n.nodeType !== 8);

  // 1. Live DOM Range between comment anchors (works for bare DOM Text nodes & multi-node slots!)
  if (hasRealContent && typeof doc.createRange === 'function') {
    try {
      const range = doc.createRange();
      range.setStartAfter(anchor.startNode);
      range.setEndBefore(anchor.endNode);
      const r = range.getBoundingClientRect();
      if (r && (r.width > 0 || r.height > 0)) {
        return {
          x: (r.left - rootRect.left) / scaleX,
          y: (r.top - rootRect.top) / scaleY,
          width: r.width / scaleX,
          height: r.height / scaleY,
        };
      }
    } catch {
      // Fallback below for non-browser / mock DOMs
    }
  }

  // 2. Fallback: union getBoundingClientRect() of any element nodes between anchors
  if (hasRealContent) {
    let minX = Number.POSITIVE_INFINITY;
    let minY = Number.POSITIVE_INFINITY;
    let maxX = Number.NEGATIVE_INFINITY;
    let maxY = Number.NEGATIVE_INFINITY;
    for (const node of anchor.nodesBetween) {
      if (node.nodeType !== 1) continue;
      const el = node as HTMLElement;
      const cr = typeof el.getBoundingClientRect === 'function' ? el.getBoundingClientRect() : null;
      if (!cr || (cr.width === 0 && cr.height === 0)) continue;
      minX = Math.min(minX, (cr.left - rootRect.left) / scaleX);
      minY = Math.min(minY, (cr.top - rootRect.top) / scaleY);
      maxX = Math.max(maxX, (cr.right - rootRect.left) / scaleX);
      maxY = Math.max(maxY, (cr.bottom - rootRect.top) / scaleY);
    }
    if (Number.isFinite(minX) && maxX > minX && maxY > minY) {
      return { x: minX, y: minY, width: maxX - minX, height: maxY - minY };
    }
  }

  // 3. Empty slot fallback: parent element's content box (with small inset for visual clarity)
  const parent = anchor.parentElement;
  if (parent && typeof parent.getBoundingClientRect === 'function') {
    const pr = parent.getBoundingClientRect();
    const px = (pr.left - rootRect.left) / scaleX;
    const py = (pr.top - rootRect.top) / scaleY;
    const pw = pr.width / scaleX;
    const ph = pr.height / scaleY;
    const inset = Math.min(6, pw * 0.1, ph * 0.1);
    return {
      x: px + inset,
      y: py + inset,
      width: Math.max(24, pw - inset * 2),
      height: Math.max(20, ph - inset * 2),
    };
  }

  return { x: 0, y: 0, width: 0, height: 0 };
}

const SVG_NS = 'http://www.w3.org/2000/svg';

function isSvgParent(node: Node | null): boolean {
  if (!node || node.nodeType !== 1) return false;
  const el = node as Element;
  return el.namespaceURI === SVG_NS && el.localName?.toLowerCase() !== 'foreignobject';
}

export type { LiveChildMount };

export interface HtmlPatchSurfaceOptions {
  registry: RenderEngineRegistry;
  /** Optional custom document (for testing or iframes). Defaults to `container.ownerDocument`. */
  doc?: Document;
  /** Disable Shadow DOM (e.g. for lightweight unit test DOM mocks). */
  useShadowDom?: boolean;
  /** Active render mode (`'canvas'` edit mode vs `'preview'` / `'export'`). Defaults to `'canvas'`. */
  renderMode?: RenderMode;
  /** Optional GPU budget manager override (defaults to page-global `globalGpuBudget`). */
  gpuBudget?: GpuBudgetManager;
  /** Optional precompiled cross-target child artifacts. */
  initialMountedArtifacts?: Record<string, CompiledMountArtifact>;
  /** Optional resolver for `script(target: "web")` backing modules attached to HTML components. */
  resolveBackingModule?: (
    src: string,
    target: string,
    opts?: { beatId?: string; scriptHash?: string },
  ) => Promise<BackingComponentModule | null> | BackingComponentModule | null;
  /** Optional resolver mapping relative asset paths to live or historical `TreeView` URLs. */
  resolveAssetUrl?: (relPath: string, beatId?: string) => string;
  onCodeError?: (err: CodeRuntimeError) => void;
  onRequestAiFix?: (err: CodeRuntimeError) => void;
  /** Called when backing component logic toggles a variant via `ctx.setVariant(...)`. */
  onVariantsChanged?: (variants: Record<string, boolean>) => void;
  /** Called when a `content-visibility: auto` artboard enters the viewport so rects refresh cleanly. */
  onFrameVisibilityChanged?: () => void;
}

/**
 * Rewrite viewport `@media (min-width / max-width / width < ...)` rules to `@container (...)`
 * when rendering inside a Shadow DOM artboard frame (`container-type: inline-size`) so responsive
 * breakpoints react to the artboard's width rather than the outer Designer window width.
 */
export function rewriteArtboardMediaRule(cssText: string): string {
  return cssText.replace(
    /@media\s*\(((?:(?:min|max)-width\s*:[^)]+)|(?:[^)]*\bwidth\s*(?:<=|>=|<|>|=)[^)]+)|(?:[^)]*(?:<=|>=|<|>)\s*width[^)]*))\)/gi,
    '@container ($1)',
  );
}

/**
 * Derive a live Studio preview override rule for portable OS accessibility `@media` queries
 * (`prefers-contrast: more`, `prefers-reduced-transparency: reduce`, `prefers-reduced-motion: reduce`)
 * so toggling `highContrast` / `reducedTransparency` / `reducedMotion` in Studio's Preview Bar
 * activates them immediately without changing OS System Settings.
 */
export function buildPreviewA11yMirrorRule(cssText: string): string | null {
  const m =
    /^@media\s*\(\s*prefers-(contrast:\s*more|reduced-transparency:\s*reduce|reduced-motion:\s*reduce)\s*\)\s*\{([\s\S]*)\}\s*$/i.exec(
      cssText.trim(),
    );
  if (!m) return null;
  const cond = m[1]!.toLowerCase();
  const variant = cond.startsWith('contrast')
    ? 'highContrast'
    : cond.startsWith('reduced-transparency')
      ? 'reducedTransparency'
      : 'reducedMotion';
  const inner = m[2]!.trim();
  const braceIdx = inner.indexOf('{');
  if (braceIdx <= 0) return null;
  const selectorList = inner.slice(0, braceIdx).trim();
  const body = inner.slice(braceIdx);
  const prefixed = selectorList
    .split(',')
    .map((s) => s.trim())
    .filter(Boolean)
    .map((s) => `[data-pc-variant~="${variant}"] ${s}`)
    .join(', ');
  return prefixed ? `${prefixed} ${body}` : null;
}

export function formatCssRuleText(rule: HtmlCssRule, artboardScoped = true): string {
  const decls = rule.declarations.map(([k, v]) => `${k}: ${v};`).join(' ');
  if (rule.positionTry) {
    return `@position-try ${rule.positionTry} { ${decls} }`;
  }
  let inner = `${rule.selector} { ${decls} }`;
  if (rule.startingStyle) {
    inner = `@starting-style { ${inner} }`;
  }
  if (rule.supports) {
    const s = rule.supports.trim();
    inner = s.startsWith('@supports') ? `${s} { ${inner} }` : `@supports ${s} { ${inner} }`;
  }
  if (rule.container) {
    const c = rule.container.trim();
    inner = c.startsWith('@container') ? `${c} { ${inner} }` : `@container ${c} { ${inner} }`;
  }
  if (rule.media) {
    const m = rule.media.trim();
    inner = m.startsWith('@media') ? `${m} { ${inner} }` : `@media ${m} { ${inner} }`;
  }
  if (rule.layer) {
    inner = `@layer ${rule.layer} { ${inner} }`;
  }
  return artboardScoped ? rewriteArtboardMediaRule(inner) : inner;
}

function effectiveFrames(output: HtmlCssOutput): Array<[HtmlFrameBounds | null, HtmlNode]> {
  const fromComponents: Array<[HtmlFrameBounds | null, HtmlNode]> = (output.components ?? []).map(
    (c) => [c.frame ?? null, c.root],
  );
  const fromRootFrames: Array<[HtmlFrameBounds | null, HtmlNode]> = output.frames ?? [];
  return [...fromComponents, ...fromRootFrames];
}

function makeNodeId(frameIndex: number, path: number[]): string {
  return path.length === 0 ? `frame:${frameIndex}` : `frame:${frameIndex}/${path.join('.')}`;
}

export class HtmlPatchSurface {
  private readonly container: HTMLElement;
  private readonly doc: Document;
  private readonly registry: RenderEngineRegistry;
  private readonly mountRoot: ShadowRoot | HTMLElement;
  private readonly rootEl: HTMLElement;
  private baseStyleEl: HTMLStyleElement | null = null;
  private readonly tokenStyleEl: HTMLStyleElement;
  private readonly rulesStyleEl: HTMLStyleElement;
  private readonly previewA11yStyleEl: HTMLStyleElement;
  private readonly adoptedTokenSheet: CSSStyleSheet | null = null;
  private readonly adoptedRulesSheet: CSSStyleSheet | null = null;
  private readonly adoptedPreviewA11ySheet: CSSStyleSheet | null = null;
  private frameEls: HTMLElement[] = [];
  private frameBounds: Array<HtmlFrameBounds | null> = [];
  private previewViewportWidth: number | null = null;
  private readonly mountManager: HtmlMountManager;
  private readonly livePreviewStyles = new Map<HTMLElement, Set<string>>();
  private backingMounts: Array<{
    handle: GuardedBackingHandle;
    props: Record<string, unknown>;
    frameIndex: number;
    src: string;
    scriptHash?: string;
    mountContainer: HTMLElement;
  }> = [];
  private activeBeatId: string | undefined = undefined;
  private activeScriptHashes: Record<string, string> = {};
  private renderMode: RenderMode;
  private readonly resolveBackingModule?: HtmlPatchSurfaceOptions['resolveBackingModule'];
  private readonly resolveAssetUrl?: HtmlPatchSurfaceOptions['resolveAssetUrl'];
  private readonly onCodeError?: HtmlPatchSurfaceOptions['onCodeError'];
  private readonly onRequestAiFix?: HtmlPatchSurfaceOptions['onRequestAiFix'];
  private readonly onVariantsChanged?: HtmlPatchSurfaceOptions['onVariantsChanged'];
  private readonly onFrameVisibilityChanged?: HtmlPatchSurfaceOptions['onFrameVisibilityChanged'];
  private mountGeneration = 0;
  private forcedVariants: Record<string, boolean> = {};
  private scopedVariants = new Map<string, Record<string, boolean>>();
  private highlightTargetIds: string[] | null = null;
  private highlightMode: 'dim' | 'isolate' = 'dim';
  private docVariants: string[] = [];
  private currentRulesText: string[] = [];
  private currentRootTokens: Record<string, string> = {};
  private lastOutput: HtmlCssOutput | null = null;
  private mountedHeadNodes: HTMLElement[] = [];
  private lastHeadSignature = '';
  private slotStartMeta = new WeakMap<Node, SlotStartMeta>();
  private slotEndMeta = new WeakMap<Node, SlotEndMeta>();
  private hasSlotAnchors = false;
  private cachedSlotAnchors: SlotAnchorInfo[] | null = null;
  private deferCssA11ySync = false;
  private deferRulesFlush = false;
  private rulesFlushDirty = false;
  private skippedFrames = new WeakSet<HTMLElement>();
  private skippedFrameCount = 0;
  private unframedResizeObserver: ResizeObserver | null = null;
  private unframedRelayoutPending = false;
  private lastFrameRectsByWrapper = new WeakMap<
    HTMLElement,
    {
      nodeRects: Record<string, NodeRect>;
      boxes: Record<string, Box>;
      instanceRects: Record<string, InstanceRect[]>;
    }
  >();
  private readonly handleWindowBlur = () => {
    this.clearPreviewStyles();
  };

  constructor(container: HTMLElement, options: HtmlPatchSurfaceOptions) {
    this.container = container;
    this.doc = options.doc ?? container.ownerDocument;
    if (typeof window !== 'undefined' && typeof window.addEventListener === 'function') {
      window.addEventListener('blur', this.handleWindowBlur);
    }
    this.registry = options.registry;
    this.mountManager = new HtmlMountManager({
      doc: this.doc,
      registry: this.registry,
      budget: options.gpuBudget,
      initialArtifacts: options.initialMountedArtifacts,
    });
    this.renderMode = options.renderMode ?? 'canvas';
    this.resolveBackingModule = options.resolveBackingModule;
    this.resolveAssetUrl = options.resolveAssetUrl;
    this.onCodeError = options.onCodeError;
    this.onRequestAiFix = options.onRequestAiFix;
    this.onVariantsChanged = options.onVariantsChanged;
    this.onFrameVisibilityChanged = options.onFrameVisibilityChanged;

    const useShadow =
      options.useShadowDom !== false && typeof container.attachShadow === 'function';
    const mountParent: ShadowRoot | HTMLElement = useShadow
      ? (container.shadowRoot ?? container.attachShadow({ mode: 'open' }))
      : container;
    this.mountRoot = mountParent;

    this.tokenStyleEl = this.doc.createElement('style');
    this.tokenStyleEl.setAttribute('data-pc-sheet', 'tokens');
    this.rulesStyleEl = this.doc.createElement('style');
    this.rulesStyleEl.setAttribute('data-pc-sheet', 'rules');
    this.previewA11yStyleEl = this.doc.createElement('style');
    this.previewA11yStyleEl.setAttribute('data-pc-sheet', 'preview-a11y');

    this.rootEl = this.doc.createElement('div');
    this.rootEl.setAttribute('data-pc-stage-root', 'true');
    this.rootEl.setAttribute('data-pc-render-mode', options.renderMode ?? 'canvas');
    this.rootEl.style.position = 'relative';
    this.rootEl.style.width = '100%';
    this.rootEl.style.height = '100%';
    this.rootEl.style.boxSizing = 'border-box';

    // Prefer Constructable Stylesheets inside ShadowRoot when available
    if (
      useShadow &&
      'adoptedStyleSheets' in mountParent &&
      typeof CSSStyleSheet !== 'undefined' &&
      typeof CSSStyleSheet.prototype.replaceSync === 'function'
    ) {
      const baseSheet = new CSSStyleSheet();
      baseSheet.replaceSync(DRAG_INFLATION_BASE_CSS);
      this.adoptedTokenSheet = new CSSStyleSheet();
      this.adoptedRulesSheet = new CSSStyleSheet();
      this.adoptedPreviewA11ySheet = new CSSStyleSheet();
      (mountParent as ShadowRoot).adoptedStyleSheets = [
        baseSheet,
        this.adoptedTokenSheet,
        this.adoptedRulesSheet,
        this.adoptedPreviewA11ySheet,
      ];
      mountParent.appendChild(this.rootEl);
    } else {
      const baseStyleEl = this.doc.createElement('style');
      baseStyleEl.setAttribute('data-pc-sheet', 'base');
      baseStyleEl.textContent = DRAG_INFLATION_BASE_CSS;
      this.baseStyleEl = baseStyleEl;
      mountParent.appendChild(baseStyleEl);
      mountParent.appendChild(this.tokenStyleEl);
      mountParent.appendChild(this.rulesStyleEl);
      mountParent.appendChild(this.previewA11yStyleEl);
      mountParent.appendChild(this.rootEl);
    }
  }

  renderInitial(output: HtmlCssOutput): void {
    const prevSnapshots = new Map<string, unknown>();
    for (const bm of this.backingMounts) {
      const snap = bm.handle.snapshot();
      if (snap !== undefined) {
        prevSnapshots.set(`${bm.frameIndex}:${bm.src}`, snap);
      }
    }
    this.lastOutput = output;
    this.mountGeneration += 1;
    this.disposeBackingMounts();
    this.disposeChildMounts();
    while (this.rootEl.firstChild) {
      this.rootEl.removeChild(this.rootEl.firstChild);
    }
    this.frameEls = [];
    this.frameBounds = [];
    this.skippedFrameCount = 0;
    this.hasSlotAnchors = false;
    this.cachedSlotAnchors = null;

    // 0. Mount declared web fonts & `@font-face` rules into `document.head` (browsers ignore
    // `@font-face` declared solely inside a ShadowRoot).
    this.syncHeadFontsAndStyles(output.fonts ?? [], output.globalStyles ?? []);

    // 1. Extract `:root` custom properties
    const tokens: Record<string, string> = {};
    const nonRootRules: string[] = [];
    for (const rule of output.rules) {
      if (rule.selector === ':root' && !rule.media && !rule.container && !rule.supports) {
        for (const [k, v] of rule.declarations) {
          if (k.startsWith('--')) tokens[k] = v;
        }
      } else {
        nonRootRules.push(formatCssRuleText(rule));
      }
    }
    for (const kf of output.keyframes ?? []) {
      nonRootRules.push(kf);
    }
    this.applyRootTokens(tokens);
    this.replaceAllRules(nonRootRules);

    // 2. Render frames (1 artboard per component or top-level root node, matching original Paperclip)
    const frames = effectiveFrames(output);
    frames.forEach(([bounds, node], idx) => {
      const frameEl = this.createFrameElement(idx, bounds, node);
      this.frameEls.push(frameEl);
      this.frameBounds.push(bounds);
      this.rootEl.appendChild(frameEl);
    });
    this.relayoutFrames();
    this.syncDocVariants();
    this.syncForcedVariants();
    this.syncHighlight();
    this.mountComponentBackingScripts(output, prevSnapshots);
  }

  /**
   * Update active History Mode / live `TreeView` script context without tearing down DOM frames:
   * only backing controllers whose content hash actually changed are swapped (preserving open
   * dropdowns and other ephemeral state via guarded `snapshot()/restore()`!).
   */
  setScriptContext(opts: { beatId?: string; scriptHashes?: Record<string, string> }): void {
    const nextBeatId = opts.beatId;
    const nextHashes = opts.scriptHashes ?? {};
    this.activeBeatId = nextBeatId;
    this.activeScriptHashes = { ...nextHashes };
    if (!this.lastOutput || !this.resolveBackingModule) return;

    const output = this.lastOutput;
    const changedSnapshots = new Map<string, unknown>();
    let anyChanged = false;
    const retained: typeof this.backingMounts = [];

    for (const bm of this.backingMounts) {
      const normKey = bm.src
        .replace(/^\.\.\//, '')
        .replace(/^\.\//, '')
        .replace(/^\/+/, '')
        .replace(/^code\//, '');
      const nextHash = nextHashes[normKey];
      if (bm.scriptHash === nextHash) {
        retained.push(bm);
      } else {
        anyChanged = true;
        const snap = bm.handle.snapshot();
        if (snap !== undefined) {
          changedSnapshots.set(`${bm.frameIndex}:${bm.src}`, snap);
        }
        bm.handle.unmount();
      }
    }
    if (!anyChanged && this.backingMounts.length > 0) return;

    this.backingMounts = retained;
    const mountedKeys = new Set(retained.map((bm) => `${bm.frameIndex}:${bm.src}`));
    this.mountComponentBackingScripts(output, changedSnapshots, mountedKeys);
  }

  /** Activate or clear document-level global theme/mode variants (`data-pc-variant="light compact"`). */
  setDocVariants(variants: string[]): void {
    const clean = Array.from(
      new Set(
        variants
          .map((v) => v.trim())
          .filter((v) => v.length > 0),
      ),
    );
    this.docVariants = clean;
    this.syncDocVariants();
    this.mountManager.setDocVariants(this.docVariants);
  }

  /** Set an ephemeral Studio device-breakpoint preview width (e.g. `390`, `507`, `1024`, `1440`, or `null` for auto). */
  setPreviewViewportWidth(widthPx: number | null): void {
    const next = typeof widthPx === 'number' && Number.isFinite(widthPx) && widthPx > 0 ? Math.round(widthPx) : null;
    if (this.previewViewportWidth === next) return;
    this.previewViewportWidth = next;
    this.relayoutFrames();
  }

  /** Store / update precompiled cross-target child artifacts in-place without tearing down WebGL. */
  updateMountedArtifacts(artifacts: Record<string, CompiledMountArtifact>): void {
    this.mountManager.updateMountedArtifacts(artifacts);
  }

  /** Set the currently drilled-in mount instance so it gets top GPU budget priority. */
  setActiveMountScope(virtId: string | null): void {
    this.mountManager.setActiveScope(virtId);
  }

  getMountManager(): HtmlMountManager {
    return this.mountManager;
  }

  /**
   * Scrub or resume real CSS `@keyframes` animations inside this surface via the browser's
   * built-in Web Animations API (WAAPI) — zero JS animation runtime required.
   *
   * - `timeSeconds !== null`: pause matching `CSSAnimation`s and seek to `timeSeconds * 1000`ms.
   * - `timeSeconds === null`: resume matching `CSSAnimation`s (autonomous native CSS playback).
   */
  seekAnimations(timeSeconds: number | null, keyframeNames?: ReadonlySet<string>): number {
    const collect = (): Animation[] => {
      if (
        'getAnimations' in this.mountRoot &&
        typeof (this.mountRoot as ShadowRoot).getAnimations === 'function'
      ) {
        return (this.mountRoot as ShadowRoot).getAnimations();
      }
      if (typeof this.rootEl.getAnimations === 'function') {
        return this.rootEl.getAnimations({ subtree: true });
      }
      return [];
    };

    // Ensure style resolution has created CSSAnimation instances after an initial mount/patch.
    if (typeof this.rootEl.getBoundingClientRect === 'function') {
      void this.rootEl.getBoundingClientRect();
    }

    let touched = 0;
    for (const anim of collect()) {
      const animName =
        typeof (anim as CSSAnimation).animationName === 'string'
          ? (anim as CSSAnimation).animationName
          : '';
      if (!animName) continue;
      if (keyframeNames && keyframeNames.size > 0 && !keyframeNames.has(animName)) {
        continue;
      }
      try {
        if (timeSeconds === null) {
          anim.play();
        } else {
          anim.pause();
          anim.currentTime = Math.max(0, timeSeconds * 1000);
        }
        touched += 1;
      } catch {
        // Ignore animations whose timeline is not yet active in JSDOM/synthetic environments.
      }
    }
    return touched;
  }

  /**
   * 0ms synchronous live preview of Paperclip props, mounted child args, and HTML CSS style
   * controls directly on the live DOM / mounted child GPU surfaces.
   */
  previewControl(
    controlId: string,
    value: InspectorControlValue,
    targetId?: string | null,
  ): boolean {
    if (controlId.startsWith('pc.arg:')) {
      const argName = controlId.slice('pc.arg:'.length);
      if (this.mountManager.previewMountParam(targetId, argName, value)) {
        return true;
      }
    }
    if (controlId.startsWith('pc.prop:')) {
      const propName = controlId.slice('pc.prop:'.length);
      if (this.mountManager.previewHostProp(propName, value)) {
        return true;
      }
    }
    if (isHtmlStyleControlId(controlId) && targetId) {
      const escId = cssEscapeAttr(targetId);
      const el =
        (this.rootEl.querySelector(`[data-pc-virt-id="${escId}"]`) as HTMLElement | null) ??
        (this.rootEl.querySelector(`[data-pc-node-id="${escId}"]`) as HTMLElement | null) ??
        (this.rootEl.querySelector(`[data-pc-source-id="${escId}"]`) as HTMLElement | null);
      if (el) {
        const decls = buildHtmlLiveCssPreview(controlId, value);
        if (decls.length > 0) {
          let props = this.livePreviewStyles.get(el);
          if (!props) {
            props = new Set<string>();
            this.livePreviewStyles.set(el, props);
          }
          for (const d of decls) {
            const scrubVar = `--dw-scrub-${d.property.replace(/[^a-zA-Z0-9_-]/g, '-')}`;
            props.add(d.property);
            props.add(scrubVar);
            if (d.value === null) {
              el.style.removeProperty(d.property);
              el.style.removeProperty(scrubVar);
            } else {
              el.style.setProperty(scrubVar, d.value);
              el.style.setProperty(d.property, `var(${scrubVar})`);
            }
          }
          return true;
        }
      }
    }
    return false;
  }

  /**
   * Toggle temporary empty-container / empty-slot drop-zone inflation while dragging a component
   * or layer onto the canvas so zero-size empty boxes become visible, hit-testable drop targets.
   */
  setDragInflation(active: boolean): void {
    if (active) {
      this.rootEl.setAttribute('data-pc-drag-active', 'true');
    } else {
      this.rootEl.removeAttribute('data-pc-drag-active');
    }
    this.relayoutFrames();
  }

  /** Clear transient inline live-preview CSS properties after authoritative CSSOM patches arrive. */
  clearPreviewStyles(): void {
    if (this.livePreviewStyles.size === 0) return;
    for (const [el, props] of this.livePreviewStyles.entries()) {
      for (const prop of props) {
        el.style.removeProperty(prop);
      }
    }
    this.livePreviewStyles.clear();
  }

  private syncDocVariants(): void {
    const attrVal = this.docVariants.join(' ');
    if (attrVal.length > 0) {
      this.container.setAttribute('data-pc-variant', attrVal);
      this.rootEl.setAttribute('data-pc-variant', attrVal);
    } else {
      this.container.removeAttribute('data-pc-variant');
      this.rootEl.removeAttribute('data-pc-variant');
    }
    if (this.docVariants.includes('rtl')) {
      this.rootEl.setAttribute('dir', 'rtl');
    } else {
      this.rootEl.removeAttribute('dir');
    }
  }

  private currentZoom = 1;

  /** Update target-owned pixel-zoom crispness inside Shadow DOM and forward zoom to mounted child targets. */
  setZoom(zoom: number): void {
    const safeZoom = Number.isFinite(zoom) && zoom > 0 ? zoom : 1;
    this.currentZoom = safeZoom;
    const pixelZoom = this.renderMode === 'canvas' && safeZoom >= 1.5;
    if (pixelZoom) {
      if (this.rootEl.getAttribute('data-pc-pixel-zoom') !== 'true') {
        this.rootEl.setAttribute('data-pc-pixel-zoom', 'true');
      }
    } else if (this.rootEl.getAttribute('data-pc-pixel-zoom') !== null) {
      this.rootEl.removeAttribute('data-pc-pixel-zoom');
    }
    this.mountManager.setZoom(safeZoom);
  }

  /** Switch between Edit (`'canvas'`) and Play (`'preview'` / `'export'`) modes in-place. */
  setRenderMode(mode: RenderMode): void {
    if (this.renderMode === mode) return;
    this.renderMode = mode;
    this.rootEl.setAttribute('data-pc-render-mode', mode);
    this.setZoom(this.currentZoom);
    this.relayoutFrames();
    this.mountManager.setMode(mode === 'preview' ? 'preview' : 'design');
    for (const bm of this.backingMounts) {
      bm.handle.update(bm.props, this.forcedVariants, this.renderMode);
    }
  }

  private markFrameVisible(wrapper: HTMLElement): void {
    if (this.skippedFrames.has(wrapper)) {
      this.skippedFrames.delete(wrapper);
      this.skippedFrameCount = Math.max(0, this.skippedFrameCount - 1);
    }
  }

  applyPatches(patches: HtmlPatch[]): void {
    if (patches.length === 0) return;
    let cssRulesDirty = false;
    let tokensDirty = false;
    let framesReindexDirty = false;
    let framesRelayoutDirty = false;
    let variantsDirty = false;
    const dirtySubtrees = new Map<Node, { frame: number; path: number[] }>();

    this.deferCssA11ySync = true;
    this.deferRulesFlush = true;
    this.rulesFlushDirty = false;
    try {
      for (const patch of patches) {
        switch (patch.op) {
          case 'setRootTokens':
            this.applyRootTokens(patch.tokens);
            tokensDirty = true;
            break;
          case 'insertCssRule':
            this.insertCssRule(patch.index, rewriteArtboardMediaRule(patch.cssText));
            cssRulesDirty = true;
            break;
          case 'deleteCssRule':
            this.deleteCssRule(patch.index);
            cssRulesDirty = true;
            break;
          case 'replaceCssRule':
            this.replaceCssRule(patch.index, rewriteArtboardMediaRule(patch.cssText));
            cssRulesDirty = true;
            break;
          case 'addFrame': {
            const bounds = patch.bounds ?? null;
            const el = this.createFrameElement(patch.index, bounds, patch.node);
            this.frameEls.splice(patch.index, 0, el);
            this.frameBounds.splice(patch.index, 0, bounds);
            const before = this.rootEl.childNodes[patch.index] ?? null;
            this.rootEl.insertBefore(el, before);
            framesReindexDirty = true;
            framesRelayoutDirty = true;
            variantsDirty = true;
            break;
          }
          case 'removeFrame': {
            const removed = this.frameEls.splice(patch.index, 1)[0];
            this.frameBounds.splice(patch.index, 1);
            if (removed) {
              this.markFrameVisible(removed);
              this.lastFrameRectsByWrapper.delete(removed);
              this.disposeMountsInSubtree(removed);
              removed.remove();
              framesReindexDirty = true;
              framesRelayoutDirty = true;
            }
            break;
          }
          case 'updateFrameBounds': {
            if (patch.index >= 0 && patch.index < this.frameEls.length) {
              this.frameBounds[patch.index] = patch.bounds ?? null;
              const frameEl = this.frameEls[patch.index];
              if (frameEl) {
                this.lastFrameRectsByWrapper.delete(frameEl);
              }
              framesRelayoutDirty = true;
            }
            break;
          }
          case 'setAttr': {
            const target = this.resolveNode(patch.frame, patch.path);
            if (target && target.nodeType === 1) {
              const el = target as HTMLElement;
              if (patch.value == null) {
                el.removeAttribute(patch.name);
              } else if (isSafeHtmlAttribute(patch.name, patch.value)) {
                el.setAttribute(patch.name, patch.value);
              }
            }
            break;
          }
          case 'setClass': {
            const target = this.resolveNode(patch.frame, patch.path);
            if (target && target.nodeType === 1) {
              const el = target as HTMLElement;
              el.setAttribute('data-pc-base-class', patch.className);
              el.setAttribute('class', patch.className);
              if (patch.path.length === 0) {
                this.applyVariantsToElement(
                  el,
                  this.variantsForFrame(this.frameEls[patch.frame], patch.frame),
                );
              }
            }
            break;
          }
          case 'setText': {
            const target = this.resolveNode(patch.frame, patch.path);
            if (target) {
              target.textContent = patch.value;
            }
            break;
          }
          case 'insertChild': {
            const parent = this.resolveNode(patch.frame, patch.parentPath);
            if (parent && parent.nodeType === 1) {
              const container = this.childContainerOf(parent);
              const childPath = [...patch.parentPath, patch.index];
              const dom = this.buildDomNode(patch.frame, childPath, patch.node, isSvgParent(container));
              const ref = container.childNodes[patch.index] ?? null;
              container.insertBefore(dom, ref);
              if (!framesReindexDirty) {
                dirtySubtrees.set(container, { frame: patch.frame, path: patch.parentPath });
              }
            }
            break;
          }
          case 'removeChild': {
            const parent = this.resolveNode(patch.frame, patch.parentPath);
            const container = parent ? this.childContainerOf(parent) : null;
            const child = container?.childNodes[patch.index];
            if (child && container) {
              if (child.nodeType === 1) this.disposeMountsInSubtree(child as HTMLElement);
              container.removeChild(child);
              if (!framesReindexDirty) {
                dirtySubtrees.set(container, { frame: patch.frame, path: patch.parentPath });
              }
            }
            break;
          }
          case 'replaceNode': {
            const existing = this.resolveNode(patch.frame, patch.path);
            const parent = existing?.parentNode;
            if (existing && parent) {
              if (existing.nodeType === 1) this.disposeMountsInSubtree(existing as HTMLElement);
              const replacement = this.buildDomNode(patch.frame, patch.path, patch.node, isSvgParent(parent));
              parent.replaceChild(replacement, existing);
              if (patch.path.length === 0 && replacement.nodeType === 1) {
                this.applyVariantsToElement(
                  replacement as HTMLElement,
                  this.variantsForFrame(this.frameEls[patch.frame], patch.frame),
                );
              }
            }
            break;
          }
          case 'updateMount': {
            const target = this.resolveNode(patch.frame, patch.path);
            if (target && target.nodeType === 1) {
              const el = target as HTMLElement;
              this.mountManager.updateMount(el, {
                params: patch.params,
                variants: patch.variants,
                bindings: patch.bindings,
                pins: patch.pins,
              });
              el.setAttribute('data-pc-mount-params', JSON.stringify(patch.params));
              el.setAttribute('data-pc-mount-variants', JSON.stringify(patch.variants));
            }
            break;
          }
        }
      }
    } finally {
      this.deferCssA11ySync = false;
      this.deferRulesFlush = false;
      if (patches.length > 0) {
        this.cachedSlotAnchors = null;
      }
    }

    // Flush batched post-patch invariants ONCE per `applyPatches` call instead of per-patch!
    if (this.rulesFlushDirty) {
      this.rulesFlushDirty = false;
      this.replaceAllRules(this.currentRulesText);
    } else if (cssRulesDirty) {
      this.syncPreviewA11yRules();
    }
    if (framesReindexDirty) {
      // Frame indices shifted — invalidate cached per-frame `frame:N` rect snapshots.
      this.lastFrameRectsByWrapper = new WeakMap();
      this.reindexFrames();
    } else if (dirtySubtrees.size > 0) {
      for (const [container, info] of dirtySubtrees) {
        if (container.isConnected !== false) {
          this.reindexSubtree(info.frame, info.path, container);
        }
      }
    }
    if (framesRelayoutDirty) {
      this.relayoutFrames();
    }
    if (variantsDirty) {
      this.syncForcedVariants();
    }
    if (tokensDirty) {
      this.mountManager.resampleAllTokens();
    }
  }

  setForcedVariants(variants: Record<string, boolean>): void {
    this.forcedVariants = { ...variants };
    this.syncForcedVariants();
  }

  getActiveMountCount(): number {
    return this.mountManager.size;
  }

  getCssRulesSnapshot(): string[] {
    return [...this.currentRulesText];
  }

  getRootTokensSnapshot(): Record<string, string> {
    return { ...this.currentRootTokens };
  }

  /**
   * Render the live mounted Shadow DOM + scoped CSS rules + live child engine canvases offscreen
   * into a crisp z-order-true PNG (or SVG fallback) data URL.
   *
   * Replaces each mounted `<canvas>` inside a cloned DOM tree with an `<img src={frameDataUrl}>`
   * captured at one shared deterministic clock `time` BEFORE SVG `<foreignObject>` serialization,
   * so HTML glass overlays, `backdrop-filter`, `mix-blend-mode`, `border-radius`, and opacity
   * composite in exact DOM paint order!
   */
  async capturePng(opts?: {
    width?: number;
    height?: number;
    time?: number;
    dpr?: number;
  }): Promise<{ dataUrl: string; width: number; height: number; format: 'png' | 'svg' } | null> {
    if (!this.lastOutput || this.frameEls.length === 0) return null;

    const captureTime = typeof opts?.time === 'number' && Number.isFinite(opts.time) ? opts.time : 1.5;
    const mountFrames = await this.mountManager.captureAllMountFrames({ time: captureTime });

    const rootRect =
      typeof this.rootEl.getBoundingClientRect === 'function'
        ? this.rootEl.getBoundingClientRect()
        : { left: 0, top: 0, width: 960, height: 680 };
    const rootOffW =
      typeof this.rootEl.offsetWidth === 'number' && this.rootEl.offsetWidth > 0
        ? this.rootEl.offsetWidth
        : 0;
    const rootOffH =
      typeof this.rootEl.offsetHeight === 'number' && this.rootEl.offsetHeight > 0
        ? this.rootEl.offsetHeight
        : 0;
    const capScaleX = rootOffW > 0 && rootRect.width > 0 ? rootRect.width / rootOffW : 1;
    const capScaleY = rootOffH > 0 && rootRect.height > 0 ? rootRect.height / rootOffH : capScaleX;

    let minLeft = Number.POSITIVE_INFINITY;
    let minTop = Number.POSITIVE_INFINITY;
    let maxRight = 0;
    let maxBottom = 0;
    for (const frameEl of this.frameEls) {
      const styleLeft = Number.parseFloat(frameEl.style?.left ?? '');
      const styleTop = Number.parseFloat(frameEl.style?.top ?? '');
      const hasCssOrigin = Number.isFinite(styleLeft) && Number.isFinite(styleTop);
      const offW = typeof frameEl.offsetWidth === 'number' ? frameEl.offsetWidth : 0;
      const offH = typeof frameEl.offsetHeight === 'number' ? frameEl.offsetHeight : 0;
      if (hasCssOrigin && offW > 0 && offH > 0) {
        minLeft = Math.min(minLeft, styleLeft);
        minTop = Math.min(minTop, styleTop);
        maxRight = Math.max(maxRight, styleLeft + offW);
        maxBottom = Math.max(maxBottom, styleTop + offH);
      } else if (typeof frameEl.getBoundingClientRect === 'function') {
        const r = frameEl.getBoundingClientRect();
        minLeft = Math.min(minLeft, (r.left - rootRect.left) / capScaleX);
        minTop = Math.min(minTop, (r.top - rootRect.top) / capScaleY);
        maxRight = Math.max(maxRight, (r.right - rootRect.left) / capScaleX);
        maxBottom = Math.max(maxBottom, (r.bottom - rootRect.top) / capScaleY);
      }
    }
    if (!Number.isFinite(minLeft)) minLeft = 0;
    if (!Number.isFinite(minTop)) minTop = 0;
    const spanW = maxRight - minLeft;
    const spanH = maxBottom - minTop;

    const width = Math.max(
      320,
      Math.min(1600, Math.ceil(opts?.width ?? (spanW > 32 ? spanW : 1024))),
    );
    const height = Math.max(
      240,
      Math.min(1200, Math.ceil(opts?.height ?? (spanH > 32 ? spanH : 760))),
    );
    const dpr = Math.max(
      1,
      Math.min(
        3,
        opts?.dpr ??
          (typeof this.doc.defaultView?.devicePixelRatio === 'number'
            ? this.doc.defaultView.devicePixelRatio
            : 1),
      ),
    );

    const tokenDecls = Object.entries(this.currentRootTokens)
      .map(([k, v]) => `${k}: ${v};`)
      .join(' ');
    const cssText = [
      ':root { ' + tokenDecls + ' }',
      '*, *::before, *::after { box-sizing: border-box; }',
      ...this.currentRulesText,
    ]
      .join('\n')
      .replace(/<\/style/gi, '<\\/style');

    // Clone the DOM tree and substitute every live mounted `<canvas>` with an `<img src={frameDataUrl}>`
    // in exact DOM z-order before serializing to XHTML!
    const serializeTarget =
      typeof this.rootEl.cloneNode === 'function'
        ? (this.rootEl.cloneNode(true) as HTMLElement)
        : this.rootEl;
    if (mountFrames.size > 0 && serializeTarget !== this.rootEl && typeof serializeTarget.querySelectorAll === 'function') {
      const clonedMounts = Array.from(serializeTarget.querySelectorAll('[data-pc-mount-target]'));
      for (const rawMount of clonedMounts) {
        const mEl = rawMount as HTMLElement;
        const vid = mEl.getAttribute('data-pc-virt-id') ?? mEl.getAttribute('data-pc-node-id') ?? '';
        const frameUrl = mountFrames.get(vid);
        if (!frameUrl) continue;
        const img = this.doc.createElement('img');
        img.setAttribute('src', frameUrl);
        img.setAttribute('data-pc-captured-mount', vid);
        img.style.display = 'block';
        img.style.width = '100%';
        img.style.height = '100%';
        img.style.objectFit = 'cover';
        img.style.borderRadius = 'inherit';
        const existingCanvas = mEl.querySelector?.('canvas');
        if (existingCanvas && existingCanvas.parentNode) {
          existingCanvas.parentNode.replaceChild(img, existingCanvas);
        } else {
          mEl.appendChild(img);
        }
      }
    }

    let xhtml = '';
    if (typeof XMLSerializer === 'function') {
      try {
        xhtml = new XMLSerializer()
          .serializeToString(serializeTarget)
          // External stylesheet <link> inside data:image/svg+xml blocks or taints canvas rendering.
          .replace(/<link\b[^>]*\/?>/gi, '');
      } catch {
        xhtml = '';
      }
    }
    if (!xhtml) {
      xhtml = `<div xmlns="http://www.w3.org/1999/xhtml">${this.lastOutput.components.map((c) => c.name).join(', ')}</div>`;
    }

    const variantAttr =
      this.docVariants.length > 0
        ? ` data-pc-variant="${this.docVariants.join(' ').replace(/"/g, '&quot;')}"`
        : '';
    const offsetStyle =
      minLeft !== 0 || minTop !== 0
        ? `position:absolute;left:${-minLeft}px;top:${-minTop}px;`
        : '';
    const safeCssText = cssText.replaceAll(']]>', ']]]]><![CDATA[>');
    const svg = `<svg xmlns="http://www.w3.org/2000/svg" width="${width}" height="${height}"><foreignObject x="0" y="0" width="100%" height="100%"><div xmlns="http://www.w3.org/1999/xhtml"${variantAttr} style="width:${width}px;height:${height}px;background:var(--bg, transparent);color:var(--ink, #f3f2ed);font-family:Inter,-apple-system,BlinkMacSystemFont,sans-serif;overflow:hidden;position:relative;"><style><![CDATA[\n${safeCssText}\n]]></style><div style="${offsetStyle}">${xhtml}</div></div></foreignObject></svg>`;
    const svgDataUrl = `data:image/svg+xml;charset=utf-8,${encodeURIComponent(svg)}`;

    const win = this.doc.defaultView;
    const ImageCtor = win?.Image ?? (typeof Image === 'function' ? Image : null);
    if (!ImageCtor || typeof this.doc.createElement !== 'function') {
      return { dataUrl: svgDataUrl, width, height, format: 'svg' };
    }

    const canvas = this.doc.createElement('canvas');
    if (!canvas || typeof canvas.getContext !== 'function') {
      return { dataUrl: svgDataUrl, width, height, format: 'svg' };
    }
    canvas.width = Math.round(width * dpr);
    canvas.height = Math.round(height * dpr);
    const ctx = canvas.getContext('2d');
    if (!ctx) {
      return { dataUrl: svgDataUrl, width, height, format: 'svg' };
    }

    const pngUrl = await new Promise<string | null>((resolve) => {
      const img = new ImageCtor();
      img.onload = () => {
        try {
          ctx.clearRect(0, 0, canvas.width, canvas.height);
          ctx.save();
          if (dpr !== 1 && typeof ctx.scale === 'function') {
            ctx.scale(dpr, dpr);
          }
          ctx.drawImage(img, 0, 0, width, height);
          ctx.restore();
          resolve(canvas.toDataURL('image/png'));
        } catch {
          resolve(null);
        }
      };
      img.onerror = () => resolve(null);
      img.src = svgDataUrl;
    });

    if (pngUrl) {
      return { dataUrl: pngUrl, width: canvas.width, height: canvas.height, format: 'png' };
    }
    return { dataUrl: svgDataUrl, width, height, format: 'svg' };
  }

  /** Return only `[data-pc-node-id]` elements belonging to non-skipped (visible) artboard frames. */
  getVisibleNodeElements(): HTMLElement[] {
    if (typeof this.rootEl.querySelectorAll !== 'function') return [];
    if (this.frameEls.length === 0 || this.skippedFrameCount === 0) {
      return Array.from(this.rootEl.querySelectorAll('[data-pc-node-id]')) as HTMLElement[];
    }
    const out: HTMLElement[] = [];
    for (const wrapper of this.frameEls) {
      if (this.skippedFrames.has(wrapper)) continue;
      if (typeof wrapper.querySelectorAll === 'function') {
        const els = wrapper.querySelectorAll('[data-pc-node-id]');
        for (let i = 0; i < els.length; i += 1) {
          out.push(els[i] as HTMLElement);
        }
      }
    }
    return out;
  }

  measureNodeRects(): {
    nodeRects: Record<string, NodeRect>;
    boxes: Record<string, Box>;
    instanceRects: Record<string, InstanceRect[]>;
  } {
    const nodeRects: Record<string, NodeRect> = {};
    const boxes: Record<string, Box> = {};
    const instanceRects: Record<string, InstanceRect[]> = {};
    const pushInstanceInto = (
      target: Record<string, InstanceRect[]>,
      key: string | null | undefined,
      entry: InstanceRect,
    ) => {
      const k = key?.trim();
      if (!k) return;
      if (entry.bounds.width <= 0 || entry.bounds.height <= 0) return;
      const list = target[k] ?? (target[k] = []);
      if (!list.some((existing) => existing.nodeId === entry.nodeId)) {
        list.push(entry);
      }
    };
    const rootRect =
      typeof this.rootEl.getBoundingClientRect === 'function'
        ? this.rootEl.getBoundingClientRect()
        : { left: 0, top: 0, width: 0, height: 0 };
    const offsetW =
      typeof this.rootEl.offsetWidth === 'number' && this.rootEl.offsetWidth > 0
        ? this.rootEl.offsetWidth
        : 0;
    const offsetH =
      typeof this.rootEl.offsetHeight === 'number' && this.rootEl.offsetHeight > 0
        ? this.rootEl.offsetHeight
        : 0;
    const scaleX = offsetW > 0 && rootRect.width > 0 ? rootRect.width / offsetW : 1;
    const scaleY = offsetH > 0 && rootRect.height > 0 ? rootRect.height / offsetH : scaleX;

    const win = this.doc.defaultView;
    let zOrder = 0;

    const measureElement = (
      el: HTMLElement,
      frameNodeRects: Record<string, NodeRect>,
      frameBoxes: Record<string, Box>,
      frameInstanceRects: Record<string, InstanceRect[]>,
    ) => {
      const nodeId = el.getAttribute('data-pc-node-id');
      if (!nodeId) return;
      const sourceId = el.getAttribute('data-pc-source-id') ?? nodeId;
      const r =
        typeof el.getBoundingClientRect === 'function'
          ? el.getBoundingClientRect()
          : { left: 0, top: 0, width: 0, height: 0 };
      let bounds: Box = {
        x: (r.left - rootRect.left) / scaleX,
        y: (r.top - rootRect.top) / scaleY,
        width: r.width / scaleX,
        height: r.height / scaleY,
      };
      // Geometric fast-path: skip `getComputedStyle(el)` (~10-50x faster on large pages) unless
      // the visual AABB differs from unrotated offset dimensions (e.g. CSS `transform: rotate(...)`).
      if (
        win &&
        typeof win.getComputedStyle === 'function' &&
        el.offsetWidth > 0 &&
        el.offsetHeight > 0 &&
        (Math.abs(bounds.width - el.offsetWidth) > 1.5 ||
          Math.abs(bounds.height - el.offsetHeight) > 1.5)
      ) {
        const rawT = win.getComputedStyle(el).transform;
        if (rawT && rawT.startsWith('matrix(')) {
          const parts = rawT.slice(7, -1).split(',').map((n) => Number.parseFloat(n.trim()));
          if (parts.length === 6 && parts.every((n) => Number.isFinite(n))) {
            const [a, b, c, d] = parts as [number, number, number, number, number, number];
            if (Math.abs(b) > 1e-4 || Math.abs(c) > 1e-4) {
              const sx = Math.hypot(a, b);
              const sy = Math.hypot(c, d);
              // Only un-rotate pure rotation+scale transforms (skip skewed matrices).
              if (sx > 1e-4 && sy > 1e-4 && Math.abs(a * c + b * d) < 1e-2 * sx * sy) {
                const unrotW = el.offsetWidth * sx;
                const unrotH = el.offsetHeight * sy;
                const cx = bounds.x + bounds.width / 2;
                const cy = bounds.y + bounds.height / 2;
                bounds = {
                  x: cx - unrotW / 2,
                  y: cy - unrotH / 2,
                  width: unrotW,
                  height: unrotH,
                };
              }
            }
          }
        }
      }
      const instPath = el.getAttribute('data-pc-instance-path');
      const compRefName = el.getAttribute('data-pc-component-ref-name') ?? undefined;
      const nodeName = el.getAttribute('data-pc-name') ?? undefined;
      const label = nodeName || compRefName || el.tagName?.toLowerCase() || undefined;
      const rectEntry: NodeRect = { nodeId, sourceId, bounds, label, zOrder: zOrder++ };
      frameNodeRects[nodeId] = rectEntry;
      frameBoxes[nodeId] = bounds;
      nodeRects[nodeId] = rectEntry;
      boxes[nodeId] = bounds;
      const virtId = el.getAttribute('data-pc-virt-id');
      if (virtId && !(virtId in boxes)) {
        frameBoxes[virtId] = bounds;
        frameNodeRects[virtId] = rectEntry;
        boxes[virtId] = bounds;
        nodeRects[virtId] = rectEntry;
      }
      // Index direct entry-file AST sourceIds (non-shadow) for O(1) AST -> canvas rect lookup
      if (sourceId && !instPath && !(sourceId in boxes)) {
        frameBoxes[sourceId] = bounds;
        frameNodeRects[sourceId] = rectEntry;
        boxes[sourceId] = bounds;
        nodeRects[sourceId] = rectEntry;
      }
      // Index imported component instances & named nested elements into `instanceRects` so
      // spatial pointers resolve exact sub-element bounds and multi-instance counts (`E9`).
      if (instPath || compRefName || nodeName) {
        const instEntry: InstanceRect = {
          nodeId,
          sourceId,
          ...(compRefName ? { componentName: compRefName } : {}),
          instancePath: instPath ?? nodeId,
          bounds,
        };
        if (compRefName) {
          pushInstanceInto(frameInstanceRects, compRefName, instEntry);
          pushInstanceInto(instanceRects, compRefName, instEntry);
        }
        if (nodeName) {
          pushInstanceInto(frameInstanceRects, nodeName, instEntry);
          pushInstanceInto(instanceRects, nodeName, instEntry);
        }
        if (instPath && sourceId) {
          pushInstanceInto(frameInstanceRects, sourceId, instEntry);
          pushInstanceInto(instanceRects, sourceId, instEntry);
        }
      }
    };

    if (this.frameEls.length > 0 && typeof this.rootEl.querySelectorAll === 'function') {
      for (let frameIdx = 0; frameIdx < this.frameEls.length; frameIdx += 1) {
        const wrapper = this.frameEls[frameIdx]!;
        if (this.skippedFrames.has(wrapper)) {
          // Off-screen `content-visibility: auto` artboard: replay cached bounds (or explicit
          // `@frame` bounds) WITHOUT calling `getBoundingClientRect()` on descendants, so
          // Chromium keeps the off-screen artboard skipped!
          const cached = this.lastFrameRectsByWrapper.get(wrapper);
          if (cached) {
            Object.assign(nodeRects, cached.nodeRects);
            Object.assign(boxes, cached.boxes);
            for (const [k, list] of Object.entries(cached.instanceRects)) {
              for (const entry of list) pushInstanceInto(instanceRects, k, entry);
            }
          } else {
            const fb = this.frameBounds[frameIdx];
            if (fb) {
              const fid = `frame:${frameIdx}`;
              const bounds: Box = { x: fb.x, y: fb.y, width: fb.width, height: fb.height };
              const firstChild = wrapper.firstElementChild as HTMLElement | null;
              const sourceId = firstChild?.getAttribute('data-pc-source-id') ?? fid;
              const virtId = firstChild?.getAttribute('data-pc-virt-id');
              const nodeName = firstChild?.getAttribute('data-pc-name') ?? undefined;
              const rectEntry: NodeRect = {
                nodeId: fid,
                sourceId,
                bounds,
                label: nodeName,
                zOrder: zOrder++,
              };
              nodeRects[fid] = rectEntry;
              boxes[fid] = bounds;
              if (virtId && !(virtId in boxes)) {
                boxes[virtId] = bounds;
                nodeRects[virtId] = rectEntry;
              }
              if (sourceId && !(sourceId in boxes)) {
                boxes[sourceId] = bounds;
                nodeRects[sourceId] = rectEntry;
              }
            }
          }
          continue;
        }
        const frameNodeRects: Record<string, NodeRect> = {};
        const frameBoxes: Record<string, Box> = {};
        const frameInstanceRects: Record<string, InstanceRect[]> = {};
        const els =
          typeof wrapper.querySelectorAll === 'function'
            ? Array.from(wrapper.querySelectorAll('[data-pc-node-id]'))
            : [];
        for (const raw of els) {
          measureElement(raw as HTMLElement, frameNodeRects, frameBoxes, frameInstanceRects);
        }
        this.lastFrameRectsByWrapper.set(wrapper, {
          nodeRects: frameNodeRects,
          boxes: frameBoxes,
          instanceRects: frameInstanceRects,
        });
      }
    } else if (typeof this.rootEl.querySelectorAll === 'function') {
      const elements = Array.from(this.rootEl.querySelectorAll('[data-pc-node-id]'));
      const scratchNodeRects: Record<string, NodeRect> = {};
      const scratchBoxes: Record<string, Box> = {};
      const scratchInst: Record<string, InstanceRect[]> = {};
      for (const raw of elements) {
        measureElement(raw as HTMLElement, scratchNodeRects, scratchBoxes, scratchInst);
      }
    }

    // Also measure every live `SlotStart..SlotEnd` comment-anchor slot using the unified Range helper
    const slotAnchors = this.listSlotAnchors();
    slotAnchors.forEach((anchor, idx) => {
      const bounds = computeSlotAnchorBox(anchor, this.doc, rootRect, scaleX, scaleY);
      if (bounds.width <= 0 && bounds.height <= 0) return;
      const hasRealContent = anchor.nodesBetween.some((n) => n.nodeType !== 8);
      const slotState =
        anchor.state === 'filled' || anchor.state === 'fallback' || anchor.state === 'empty'
          ? anchor.state
          : hasRealContent
            ? 'filled'
            : 'empty';
      const rectEntry: NodeRect = {
        nodeId: anchor.virtId,
        sourceId: anchor.sourceId ?? anchor.virtId,
        bounds,
        label: anchor.name,
        role: 'slot',
        slotState,
        isEmptySlotAnchor: !hasRealContent,
        zOrder: zOrder + idx,
      };
      nodeRects[anchor.virtId] = rectEntry;
      boxes[anchor.virtId] = bounds;
    });

    return { nodeRects, boxes, instanceRects };
  }

  /** Lazily measure CSS `padding` and `margin` insets for a single node (Option-hover measure). */
  measureNodeBoxInsets(nodeId: string): {
    padding?: { top: number; right: number; bottom: number; left: number };
    margin?: { top: number; right: number; bottom: number; left: number };
  } {
    const win = this.doc.defaultView;
    if (!nodeId || !win || typeof win.getComputedStyle !== 'function' || typeof this.rootEl.querySelector !== 'function') {
      return {};
    }
    const escId = cssEscapeAttr(nodeId);
    const el =
      (this.rootEl.querySelector(`[data-pc-virt-id="${escId}"]`) as HTMLElement | null) ??
      (this.rootEl.querySelector(`[data-pc-node-id="${escId}"]`) as HTMLElement | null);
    if (!el) return {};
    const cs = win.getComputedStyle(el);
    return {
      padding: {
        top: parseFloat(cs.paddingTop) || 0,
        right: parseFloat(cs.paddingRight) || 0,
        bottom: parseFloat(cs.paddingBottom) || 0,
        left: parseFloat(cs.paddingLeft) || 0,
      },
      margin: {
        top: parseFloat(cs.marginTop) || 0,
        right: parseFloat(cs.marginRight) || 0,
        bottom: parseFloat(cs.marginBottom) || 0,
        left: parseFloat(cs.marginLeft) || 0,
      },
    };
  }

  /** Walk live DOM `childNodes` to collect all paired `SlotStart`/`SlotEnd` comment anchors. */
  listSlotAnchors(): SlotAnchorInfo[] {
    if (!this.hasSlotAnchors) return [];
    if (this.cachedSlotAnchors) return this.cachedSlotAnchors;
    const out: SlotAnchorInfo[] = [];
    const walk = (el: HTMLElement, depth: number) => {
      // Do not walk into a mounted child engine's own DOM subtree
      if (el.getAttribute?.('data-pc-mount-target') !== null && el !== this.rootEl) return;

      const openStack: Array<{ meta: SlotStartMeta; startNode: Node; startIdx: number }> = [];
      const kids = el.childNodes;
      for (let i = 0; i < kids.length; i++) {
        const ch = kids[i]!;
        const startMeta = this.slotStartMeta.get(ch);
        if (startMeta) {
          openStack.push({ meta: startMeta, startNode: ch, startIdx: i });
          continue;
        }
        const endMeta = this.slotEndMeta.get(ch);
        if (endMeta) {
          // Match innermost open start with matching virtId
          for (let s = openStack.length - 1; s >= 0; s--) {
            if (openStack[s]!.meta.virtId === endMeta.virtId) {
              const entry = openStack.splice(s, 1)[0]!;
              const nodesBetween: Node[] = [];
              for (let k = entry.startIdx + 1; k < i; k++) {
                nodesBetween.push(kids[k]!);
              }
              out.push({
                virtId: entry.meta.virtId,
                sourceId: entry.meta.sourceId,
                name: entry.meta.name,
                ownerVirtId: entry.meta.ownerVirtId,
                state: entry.meta.state,
                parentElement: el,
                startNode: entry.startNode,
                endNode: ch,
                nodesBetween,
                parentDepth: depth,
                nestDepth: s,
              });
              break;
            }
          }
          continue;
        }
        if (ch.nodeType === 1) {
          walk(ch as HTMLElement, depth + 1);
        }
      }
    };
    walk(this.rootEl, 0);
    this.cachedSlotAnchors = out;
    return out;
  }

  getDocument(): Document {
    return this.doc;
  }

  /** Resolve live virtual-to-source provenance metadata for a DOM element or comment-anchor slot. */
  resolveNodeMeta(nodeId: string): {
    virtId: string;
    sourceId: string;
    componentRefName: string | null;
    isSlot: boolean;
  } | null {
    if (!nodeId) return null;
    const escId = cssEscapeAttr(nodeId);
    const el =
      typeof this.rootEl.querySelector === 'function'
        ? ((this.rootEl.querySelector(`[data-pc-virt-id="${escId}"]`) ??
            this.rootEl.querySelector(`[data-pc-node-id="${escId}"]`)) as HTMLElement | null)
        : null;
    if (el) {
      const virtId = el.getAttribute('data-pc-virt-id') ?? nodeId;
      const sourceId = el.getAttribute('data-pc-source-id') ?? virtId;
      let componentRefName = el.getAttribute('data-pc-component-ref-name') ?? null;
      if (!componentRefName && typeof el.closest === 'function') {
        const anc = el.closest('[data-pc-component-ref-name]') as HTMLElement | null;
        componentRefName = anc?.getAttribute('data-pc-component-ref-name') ?? null;
      }
      return { virtId, sourceId, componentRefName, isSlot: false };
    }
    const slotAnchor = this.listSlotAnchors().find((a) => a.virtId === nodeId);
    if (slotAnchor) {
      const ownerEl = slotAnchor.parentElement;
      const componentRefName =
        (typeof ownerEl?.closest === 'function'
          ? (ownerEl.closest('[data-pc-component-ref-name]') as HTMLElement | null)?.getAttribute(
              'data-pc-component-ref-name',
            )
          : null) ?? null;
      return {
        virtId: slotAnchor.virtId,
        sourceId: slotAnchor.sourceId ?? slotAnchor.virtId,
        componentRefName,
        isSlot: true,
      };
    }
    return null;
  }

  inspectNode(nodeId: string): {
    computed: ComputedNodeState | null;
    sections: InspectorSection[];
  } {
    const escId = cssEscapeAttr(nodeId);
    const el =
      typeof this.rootEl.querySelector === 'function'
        ? ((this.rootEl.querySelector(`[data-pc-virt-id="${escId}"]`) ??
            this.rootEl.querySelector(`[data-pc-node-id="${escId}"]`)) as HTMLElement | null)
        : null;
    if (!el) {
      const slotAnchor = this.listSlotAnchors().find((a) => a.virtId === nodeId);
      if (!slotAnchor) return { computed: null, sections: [] };
      // Ephemeral slots must NEVER borrow `parentElement`'s CSS styles — report only slot bounds & state.
      const rootRect =
        typeof this.rootEl.getBoundingClientRect === 'function'
          ? this.rootEl.getBoundingClientRect()
          : { left: 0, top: 0, width: 1, height: 1 };
      const scaleX = this.rootEl.offsetWidth > 0 ? rootRect.width / this.rootEl.offsetWidth : 1;
      const scaleY = this.rootEl.offsetHeight > 0 ? rootRect.height / this.rootEl.offsetHeight : 1;
      const box = computeSlotAnchorBox(
        slotAnchor,
        this.doc,
        rootRect,
        Number.isFinite(scaleX) && scaleX > 0 ? scaleX : 1,
        Number.isFinite(scaleY) && scaleY > 0 ? scaleY : 1,
      );
      const hasRealContent = slotAnchor.nodesBetween.some((n) => n.nodeType !== 8);
      const slotState =
        slotAnchor.state === 'filled' || slotAnchor.state === 'fallback' || slotAnchor.state === 'empty'
          ? slotAnchor.state
          : hasRealContent
            ? 'filled'
            : 'empty';
      return {
        computed: {
          nodeId,
          sourceId: slotAnchor.sourceId ?? nodeId,
          kind: 'slot',
          slotState,
          properties: {
            width: `${roundCssPx(box.width)}px`,
            height: `${roundCssPx(box.height)}px`,
          },
          activeVariants: Object.entries(this.forcedVariants)
            .filter(([, on]) => on)
            .map(([name]) => name),
          resolvedTokens: { ...this.currentRootTokens },
        },
        sections: [],
      };
    }

    const sourceId = el.getAttribute('data-pc-source-id') ?? nodeId;
    const properties: Record<string, unknown> = {};
    const win = this.doc.defaultView;
    const cssPropPairs: ReadonlyArray<readonly [string, string]> = [
      ['display', 'display'],
      ['position', 'position'],
      ['flex-direction', 'flexDirection'],
      ['justify-content', 'justifyContent'],
      ['align-items', 'alignItems'],
      ['gap', 'gap'],
      ['width', 'width'],
      ['height', 'height'],
      ['min-width', 'minWidth'],
      ['max-width', 'maxWidth'],
      ['min-height', 'minHeight'],
      ['max-height', 'maxHeight'],
      ['top', 'top'],
      ['right', 'right'],
      ['bottom', 'bottom'],
      ['left', 'left'],
      ['z-index', 'zIndex'],
      ['padding', 'padding'],
      ['padding-top', 'paddingTop'],
      ['padding-right', 'paddingRight'],
      ['padding-bottom', 'paddingBottom'],
      ['padding-left', 'paddingLeft'],
      ['margin', 'margin'],
      ['margin-top', 'marginTop'],
      ['margin-right', 'marginRight'],
      ['margin-bottom', 'marginBottom'],
      ['margin-left', 'marginLeft'],
      ['color', 'color'],
      ['background-color', 'backgroundColor'],
      ['background-image', 'backgroundImage'],
      ['font-size', 'fontSize'],
      ['font-family', 'fontFamily'],
      ['font-weight', 'fontWeight'],
      ['font-style', 'fontStyle'],
      ['line-height', 'lineHeight'],
      ['letter-spacing', 'letterSpacing'],
      ['text-align', 'textAlign'],
      ['text-decoration', 'textDecorationLine'],
      ['text-transform', 'textTransform'],
      ['border-radius', 'borderRadius'],
      ['border-color', 'borderColor'],
      ['border-width', 'borderWidth'],
      ['border-style', 'borderStyle'],
      ['box-shadow', 'boxShadow'],
      ['overflow', 'overflow'],
      ['opacity', 'opacity'],
      ['cursor', 'cursor'],
      ['visibility', 'visibility'],
      ['transform', 'transform'],
    ];

    let layoutHidden = false;
    let transform2d: ComputedNodeState['transform2d'];

    if (win && typeof win.getComputedStyle === 'function') {
      const cs = win.getComputedStyle(el) as unknown as Record<string, string>;
      layoutHidden = cs['display'] === 'none';
      for (const [kebab, camel] of cssPropPairs) {
        const raw = cs[camel] ?? cs[kebab];
        if (raw === undefined || raw === '') continue;
        if (kebab === 'background-image' && raw === 'none') continue;
        if (kebab === 'box-shadow' && raw === 'none') continue;
        if (kebab === 'transform') {
          if (raw === 'none') continue;
          const decomposed = decomposeCssMatrix2d(raw);
          if (decomposed) transform2d = decomposed;
          properties[kebab] = raw;
          continue;
        }
        properties[kebab] = normalizeComputedCssValue(raw);
      }
      // Surface background shorthand cleanly when a gradient (`background-image`) is active
      if (typeof properties['background-image'] === 'string' && properties['background-image'] !== 'none') {
        properties['background'] = properties['background-image'];
      } else if (typeof properties['background-color'] === 'string') {
        properties['background'] = properties['background-color'];
      }
    }

    const activeVariants = Object.entries(this.forcedVariants)
      .filter(([, on]) => on)
      .map(([name]) => name);

    const computed: ComputedNodeState = {
      nodeId,
      sourceId,
      kind: el.getAttribute('data-pc-component-ref-name') ? 'instance' : 'element',
      ...(layoutHidden ? { layoutHidden: true } : {}),
      ...(transform2d ? { transform2d } : {}),
      properties,
      activeVariants,
      resolvedTokens: { ...this.currentRootTokens },
      fidelity: 'live-dom',
    };

    const sections: InspectorSection[] = [];
    // HTML component & document variants are canonically surfaced in StatesSection (`playtest.variants`
    // + `pcInterface.docVariants`), so we do NOT emit a duplicate `role: 'state'` section here
    // (which would surface a spurious "Triggers & Playback" section on static HTML pages).
    if (Object.keys(properties).length > 0) {
      sections.push({
        id: 'html-computed',
        title: `Computed (${el.tagName.toLowerCase()})`,
        scope: 'entity',
        role: 'dials',
        targetId: nodeId,
        controls: Object.entries(properties)
          .slice(0, 8)
          .map(([k, v]) => ({
            kind: 'text',
            id: `computed:${k}`,
            label: k,
            value: String(v),
          })),
      });
    }

    return { computed, sections };
  }

  getRootElement(): HTMLElement {
    return this.rootEl;
  }

  getCurrentTokens(): Record<string, string> {
    return this.currentRootTokens;
  }

  getLastOutput(): HtmlCssOutput | null {
    return this.lastOutput;
  }

  getChildMounts(): Map<HTMLElement, LiveChildMount> {
    return this.mountManager.getMountsByElementMap();
  }

  /** Wait for declared document fonts to settle before visual verification screenshots. */
  async waitForFontsReady(timeoutMs = 1500): Promise<void> {
    const fontsApi = (this.doc as unknown as { fonts?: { ready?: Promise<unknown> } }).fonts;
    if (!fontsApi || !fontsApi.ready || typeof fontsApi.ready.then !== 'function') return;
    await Promise.race([
      fontsApi.ready.then(() => undefined).catch(() => undefined),
      new Promise<void>((resolve) => setTimeout(resolve, timeoutMs)),
    ]);
  }

  private syncHeadFontsAndStyles(fonts: HtmlCompiledFont[], globalStyles: string[]): void {
    const head = this.doc.head;
    if (!head || typeof head.appendChild !== 'function') return;
    const sig = JSON.stringify({ fonts, globalStyles });
    if (sig === this.lastHeadSignature) return;
    this.disposeHeadNodes();
    this.lastHeadSignature = sig;

    const seenLinks = new Set<string>();
    const faceCss: string[] = [];

    const mountLink = (href: string) => {
      if (!href || seenLinks.has(href) || !isSafeHeadStylesheetUrl(href)) return;
      seenLinks.add(href);
      const link = this.doc.createElement('link') as HTMLLinkElement;
      link.rel = 'stylesheet';
      link.href = href;
      link.setAttribute('data-pc-head-asset', 'true');
      head.appendChild(link);
      this.mountedHeadNodes.push(link);
    };

    for (const font of fonts) {
      if (font.stylesheet) mountLink(font.stylesheet);
      if (font.cssRule) faceCss.push(font.cssRule);
    }
    for (const gs of globalStyles) {
      const trimmed = gs.trim();
      if (!trimmed) continue;
      if (/^(https?:|\/\/|data:|\/)/i.test(trimmed)) {
        mountLink(trimmed);
      } else {
        faceCss.push(trimmed);
      }
    }
    if (faceCss.length > 0) {
      const styleEl = this.doc.createElement('style');
      styleEl.setAttribute('data-pc-head-fonts', 'true');
      styleEl.textContent = faceCss.join('\n\n');
      head.appendChild(styleEl);
      this.mountedHeadNodes.push(styleEl);
    }
  }

  private disposeHeadNodes(): void {
    for (const node of this.mountedHeadNodes) {
      node.remove();
    }
    this.mountedHeadNodes = [];
    this.lastHeadSignature = '';
  }

  dispose(): void {
    if (typeof window !== 'undefined' && typeof window.removeEventListener === 'function') {
      window.removeEventListener('blur', this.handleWindowBlur);
    }
    this.clearPreviewStyles();
    this.disconnectUnframedObserver();
    this.mountGeneration += 1;
    this.disposeHeadNodes();
    this.disposeBackingMounts();
    this.disposeChildMounts();
    this.frameEls = [];
    this.skippedFrameCount = 0;
    this.rootEl.remove();
    this.baseStyleEl?.remove();
    this.baseStyleEl = null;
    this.tokenStyleEl.remove();
    this.rulesStyleEl.remove();
    this.previewA11yStyleEl.remove();
  }

  private mountComponentBackingScripts(
    output: HtmlCssOutput,
    restoreSnapshots?: Map<string, unknown>,
    skipMountedKeys?: Set<string>,
  ): void {
    const resolver = this.resolveBackingModule;
    if (!resolver) return;
    const gen = this.mountGeneration;
    const beatId = this.activeBeatId;
    const scriptHashes = this.activeScriptHashes;
    output.components.forEach((comp, idx) => {
      const webScript = (comp.scripts ?? []).find((s) => s.target === 'web');
      if (!webScript) return;
      const mountKey = `${idx}:${webScript.src}`;
      if (skipMountedKeys?.has(mountKey)) return;
      const normKey = webScript.src
        .replace(/^\.\.\//, '')
        .replace(/^\.\//, '')
        .replace(/^\/+/, '')
        .replace(/^code\//, '');
      const scriptHash = scriptHashes[normKey];
      const frameEl = this.frameEls[idx];
      const rootNode = frameEl?.firstChild;
      if (!rootNode || rootNode.nodeType !== 1) return;
      const rootEl = rootNode as HTMLElement;

      // Capture Paperclip-rendered slot elements before the backing component claims the outlet
      const slotElements = new Map<string, HTMLElement>();
      const queryable = rootEl as unknown as {
        querySelectorAll?: (sel: string) => Iterable<HTMLElement>;
      };
      if (typeof queryable.querySelectorAll === 'function') {
        for (const slotEl of queryable.querySelectorAll('[data-pc-slot]')) {
          const sname = slotEl.getAttribute('data-pc-slot');
          if (sname) slotElements.set(sname, slotEl);
        }
      }

      // Mount into the first named outlet child if present, otherwise into rootEl
      let mountContainer: HTMLElement = rootEl;
      if (typeof queryable.querySelectorAll === 'function') {
        for (const candidate of queryable.querySelectorAll('[data-pc-name]')) {
          const cname = candidate.getAttribute('data-pc-name') ?? '';
          if (cname.toLowerCase().includes('outlet') || cname.toLowerCase().includes('map')) {
            mountContainer = candidate;
            break;
          }
        }
      }

      const mountWithModule = (mod: BackingComponentModule | null) => {
        if (!mod || gen !== this.mountGeneration) return;
        const handle = mountGuardedBackingComponent({
          moduleName: webScript.src,
          module: mod,
          ctx: {
            el: mountContainer,
            renderMode: this.renderMode,
            mountSlot: (slotName, outletEl) => {
              const slotEl = slotElements.get(slotName);
              if (!slotEl) return () => {};
              outletEl.appendChild(slotEl);
              this.cachedSlotAnchors = null;
              return () => {
                if (slotEl.parentNode === outletEl) {
                  outletEl.removeChild(slotEl);
                  this.cachedSlotAnchors = null;
                }
              };
            },
            emit: () => {},
            setVariant: (vname, on) => {
              const next = { ...this.forcedVariants, [vname]: on };
              this.setForcedVariants(next);
              this.onVariantsChanged?.(next);
            },
            getSiblingRects: () =>
              Object.values(this.measureNodeRects().nodeRects).map((r) => ({
                id: r.nodeId,
                rect: {
                  x: r.bounds.x,
                  y: r.bounds.y,
                  width: r.bounds.width,
                  height: r.bounds.height,
                },
              })),
            assetUrl: this.resolveAssetUrl
              ? (relPath: string) => this.resolveAssetUrl!(relPath, beatId)
              : undefined,
            controlMount: (target, control) => {
              let live =
                typeof target !== 'string'
                  ? this.mountManager.getByElement(target)
                  : this.mountManager.getByVirtId(target);
              if (!live && typeof target === 'string') {
                for (const candidate of this.mountManager.values()) {
                  if (
                    target === '*' ||
                    candidate.virtId === target ||
                    candidate.nodeId === target ||
                    candidate.componentName === target ||
                    candidate.container.getAttribute('data-pc-name') === target ||
                    candidate.container.getAttribute('data-pc-source-id') === target ||
                    candidate.container.getAttribute('id') === target
                  ) {
                    live = candidate;
                    break;
                  }
                }
              }
              if (!live?.host) return false;
              live.host.send({ kind: 'applyControl', control });
              return true;
            },
          },
          initialProps: {},
          initialVariants: this.variantsForFrame(frameEl!, idx),
          onError: this.onCodeError,
          onRequestAiFix: this.onRequestAiFix,
        });
        const prevSnap = restoreSnapshots?.get(mountKey);
        if (prevSnap !== undefined) {
          handle.restore(prevSnap);
        }
        this.backingMounts.push({
          handle,
          props: {},
          frameIndex: idx,
          src: webScript.src,
          scriptHash,
          mountContainer,
        });
      };

      try {
        const resolved = resolver(webScript.src, webScript.target, { beatId, scriptHash });
        if (resolved && typeof (resolved as Promise<BackingComponentModule | null>).then === 'function') {
          void (resolved as Promise<BackingComponentModule | null>)
            .then(mountWithModule)
            .catch((err) => {
              if (gen !== this.mountGeneration) return;
              const codeErr: CodeRuntimeError = {
                moduleName: webScript.src,
                phase: 'load',
                message: err instanceof Error ? err.message : String(err),
              };
              renderCodeErrorCard(mountContainer, codeErr, this.onRequestAiFix);
              this.onCodeError?.(codeErr);
            });
        } else {
          mountWithModule(resolved as BackingComponentModule | null);
        }
      } catch (err) {
        const codeErr: CodeRuntimeError = {
          moduleName: webScript.src,
          phase: 'load',
          message: err instanceof Error ? err.message : String(err),
        };
        renderCodeErrorCard(mountContainer, codeErr, this.onRequestAiFix);
        this.onCodeError?.(codeErr);
      }
    });
  }

  private disposeBackingMounts(): void {
    for (const bm of this.backingMounts) {
      bm.handle.unmount();
    }
    this.backingMounts = [];
  }

  // ── Internal helpers ─────────────────────────────────────────────────────

  private applyRootTokens(tokens: Record<string, string>): void {
    this.currentRootTokens = { ...tokens };
    const decls = Object.entries(tokens)
      .map(([k, v]) => `${k}: ${v};`)
      .join(' ');
    const cssText = decls ? `:host, :root { ${decls} }` : '';
    if (this.adoptedTokenSheet) {
      this.adoptedTokenSheet.replaceSync(cssText);
    } else {
      this.tokenStyleEl.textContent = cssText;
    }
  }

  private replaceAllRules(rules: string[]): void {
    this.currentRulesText = [...rules];
    if (this.deferRulesFlush) {
      this.rulesFlushDirty = true;
      return;
    }
    if (this.adoptedRulesSheet) {
      this.adoptedRulesSheet.replaceSync(rules.join('\n'));
    } else {
      this.rulesStyleEl.textContent = rules.join('\n');
    }
    this.syncPreviewA11yRules();
  }

  private syncPreviewA11yRules(): void {
    if (this.deferCssA11ySync) return;
    const mirrored: string[] = [];
    for (const rule of this.currentRulesText) {
      const m = buildPreviewA11yMirrorRule(rule);
      if (m) mirrored.push(m);
    }
    const text = mirrored.join('\n');
    if (this.adoptedPreviewA11ySheet) {
      this.adoptedPreviewA11ySheet.replaceSync(text);
    } else {
      this.previewA11yStyleEl.textContent = text;
    }
  }

  private insertCssRule(index: number, cssText: string): void {
    const expectedPrevLen = this.currentRulesText.length;
    const safeIdx = Math.max(0, Math.min(index, expectedPrevLen));
    this.currentRulesText.splice(safeIdx, 0, cssText);
    const sheet = this.adoptedRulesSheet ?? this.rulesStyleEl.sheet;
    if (
      sheet &&
      typeof sheet.insertRule === 'function' &&
      sheet.cssRules.length === expectedPrevLen
    ) {
      try {
        sheet.insertRule(cssText, safeIdx);
        this.syncPreviewA11yRules();
        return;
      } catch {
        // Fallback to full sheet sync if browser rejects an experimental at-rule
      }
    }
    this.replaceAllRules(this.currentRulesText);
  }

  private deleteCssRule(index: number): void {
    const expectedPrevLen = this.currentRulesText.length;
    if (index < 0 || index >= expectedPrevLen) return;
    this.currentRulesText.splice(index, 1);
    const sheet = this.adoptedRulesSheet ?? this.rulesStyleEl.sheet;
    if (
      sheet &&
      typeof sheet.deleteRule === 'function' &&
      sheet.cssRules.length === expectedPrevLen
    ) {
      try {
        sheet.deleteRule(index);
        this.syncPreviewA11yRules();
        return;
      } catch {
        // Fallback
      }
    }
    this.replaceAllRules(this.currentRulesText);
  }

  private replaceCssRule(index: number, cssText: string): void {
    const expectedPrevLen = this.currentRulesText.length;
    if (index < 0 || index >= expectedPrevLen) {
      this.insertCssRule(index, cssText);
      return;
    }
    this.currentRulesText[index] = cssText;
    const sheet = this.adoptedRulesSheet ?? this.rulesStyleEl.sheet;
    if (
      sheet &&
      typeof sheet.deleteRule === 'function' &&
      typeof sheet.insertRule === 'function' &&
      sheet.cssRules.length === expectedPrevLen
    ) {
      try {
        sheet.deleteRule(index);
        sheet.insertRule(cssText, index);
        this.syncPreviewA11yRules();
        return;
      } catch {
        // Fallback
      }
    }
    this.replaceAllRules(this.currentRulesText);
  }

  private createFrameElement(
    frameIndex: number,
    bounds: HtmlFrameBounds | null,
    rootNode: HtmlNode,
  ): HTMLElement {
    const wrapper = this.doc.createElement('div');
    wrapper.setAttribute('data-pc-frame-index', String(frameIndex));
    // Only apply CSS inline-size containment when the wrapper has an explicit width;
    // setting `container-type: inline-size` on a `width: fit-content` wrapper enforces
    // `contain: inline-size` and collapses intrinsic widths (e.g. 1120px screens -> 220px overlap).
    wrapper.style.containerType = bounds ? 'inline-size' : '';
    wrapper.style.contain = 'layout style';
    if (typeof wrapper.addEventListener === 'function') {
      wrapper.addEventListener('contentvisibilityautostatechange', (ev: Event) => {
        const skipped = Boolean((ev as Event & { skipped?: boolean }).skipped);
        if (skipped) {
          if (!this.skippedFrames.has(wrapper)) {
            this.skippedFrames.add(wrapper);
            this.skippedFrameCount += 1;
          }
        } else {
          if (this.skippedFrames.has(wrapper)) {
            this.skippedFrames.delete(wrapper);
            this.skippedFrameCount = Math.max(0, this.skippedFrameCount - 1);
          }
          this.onFrameVisibilityChanged?.();
        }
      });
    }
    const dom = this.buildDomNode(frameIndex, [], rootNode);
    wrapper.appendChild(dom);
    return wrapper;
  }

  /**
   * Lay out all artboard frames on the infinite canvas:
   * - If no artboards carry explicit `@frame(x, y, width, height)` bounds yet, arrange them
   *   automatically side-by-side (flex wrap gallery) with zero overlap.
   * - Once any artboard has `@frame` bounds, place framed artboards at exact `(x, y, width, height)`
   *   and auto-place any remaining unframed artboards cleanly to the right of `maxRight + 48px`
   *   so newly added components/root nodes never collide with positioned artboards.
   */
  private disconnectUnframedObserver(): void {
    if (this.unframedResizeObserver) {
      this.unframedResizeObserver.disconnect();
      this.unframedResizeObserver = null;
    }
    this.unframedRelayoutPending = false;
  }

  private measureUnframedWidth(wrapper: HTMLElement, fallback: number): number {
    const rawOffset = typeof wrapper.offsetWidth === 'number' ? wrapper.offsetWidth : 0;
    if (rawOffset > 0) return Math.max(220, Math.ceil(rawOffset));
    const rectW =
      typeof wrapper.getBoundingClientRect === 'function'
        ? wrapper.getBoundingClientRect().width
        : 0;
    if (rectW > 0) return Math.max(220, Math.ceil(rectW));
    const child = wrapper.firstElementChild as HTMLElement | null;
    const childOffset = child && typeof child.offsetWidth === 'number' ? child.offsetWidth : 0;
    if (childOffset > 0) return Math.max(220, Math.ceil(childOffset));
    return Math.max(220, fallback);
  }

  private repackUnframedFrames(baseLeft: number, baseTop: number, defaultWidth: number): void {
    // Phase 1 (READ): measure all unframed frame widths before mutating any inline style
    // so we trigger at most one layout pass instead of N interleaved read-after-write reflows.
    const unframed: Array<{ wrapper: HTMLElement; width: number }> = [];
    for (let idx = 0; idx < this.frameEls.length; idx += 1) {
      if (this.frameBounds[idx] !== null) continue;
      const wrapper = this.frameEls[idx]!;
      unframed.push({ wrapper, width: this.measureUnframedWidth(wrapper, defaultWidth) });
    }
    // Phase 2 (WRITE): apply positions without interleaving layout reads.
    let cursorX = baseLeft;
    for (const { wrapper, width } of unframed) {
      const curLeft = Number.parseFloat(wrapper.style.left);
      if (!Number.isFinite(curLeft) || Math.abs(curLeft - cursorX) >= 1) {
        wrapper.style.left = `${cursorX}px`;
      }
      const curTop = Number.parseFloat(wrapper.style.top);
      if (!Number.isFinite(curTop) || Math.abs(curTop - baseTop) >= 1) {
        wrapper.style.top = `${baseTop}px`;
      }
      cursorX += width + 48;
    }
  }

  private relayoutFrames(): void {
    this.disconnectUnframedObserver();
    // In interactive Preview/Export mode with a single page frame, fill the viewport edge-to-edge
    // so websites and scrollytelling stages present cleanly across Fill, 16:9, and Mobile frames.
    if (this.renderMode !== 'canvas' && this.frameEls.length === 1) {
      const wrapper = this.frameEls[0]!;
      this.rootEl.style.position = 'relative';
      this.rootEl.style.display = 'block';
      this.rootEl.style.flexWrap = '';
      this.rootEl.style.alignItems = '';
      this.rootEl.style.gap = '';
      this.rootEl.style.padding = '0';
      this.rootEl.style.width = '';
      this.rootEl.style.maxWidth = '';
      wrapper.style.position = 'relative';
      wrapper.style.left = '';
      wrapper.style.top = '';
      wrapper.style.width = '100%';
      wrapper.style.height = '100%';
      wrapper.style.minWidth = '';
      wrapper.style.minHeight = '';
      wrapper.style.flexShrink = '';
      wrapper.style.containerType = 'inline-size';
      wrapper.style.contain = 'layout style';
      wrapper.style.contentVisibility = '';
      wrapper.style.containIntrinsicSize = '';
      this.markFrameVisible(wrapper);
      return;
    }

    const hasExplicitCoords = this.frameBounds.some((b) => b !== null);
    this.rootEl.style.position = 'relative';
    this.rootEl.style.display = hasExplicitCoords ? 'block' : 'flex';
    this.rootEl.style.flexWrap = hasExplicitCoords ? '' : 'wrap';
    this.rootEl.style.alignItems = hasExplicitCoords ? '' : 'flex-start';
    this.rootEl.style.gap = hasExplicitCoords ? '' : '36px';
    this.rootEl.style.padding = hasExplicitCoords ? '' : '48px';
    this.rootEl.style.width =
      !hasExplicitCoords && this.frameEls.length > 1 && !this.previewViewportWidth
        ? 'max-content'
        : '';
    this.rootEl.style.maxWidth =
      !hasExplicitCoords && this.frameEls.length > 4 && !this.previewViewportWidth
        ? '3840px'
        : '';

    if (!hasExplicitCoords) {
      for (const wrapper of this.frameEls) {
        wrapper.style.position = 'relative';
        wrapper.style.left = '';
        wrapper.style.top = '';
        wrapper.style.width = this.previewViewportWidth ? `${this.previewViewportWidth}px` : 'fit-content';
        wrapper.style.height = '';
        wrapper.style.minWidth = this.previewViewportWidth ? `${this.previewViewportWidth}px` : '220px';
        wrapper.style.minHeight = '';
        wrapper.style.flexShrink = '0';
        wrapper.style.containerType = this.previewViewportWidth ? 'inline-size' : '';
        wrapper.style.contain = 'layout style';
        wrapper.style.contentVisibility = '';
        wrapper.style.containIntrinsicSize = '';
        this.markFrameVisible(wrapper);
      }
      return;
    }

    let maxRight = 32;
    let minTop = Number.POSITIVE_INFINITY;
    for (const b of this.frameBounds) {
      if (!b) continue;
      maxRight = Math.max(maxRight, b.x + b.width);
      minTop = Math.min(minTop, b.y);
    }
    const baseTop = Number.isFinite(minTop) ? minTop : 32;
    const unframedBaseLeft = maxRight + 48;
    let unframedCursorX = unframedBaseLeft;
    const defaultUnframedWidth = 360;
    const enableVisibilityCulling = this.renderMode === 'canvas' && this.frameEls.length > 1;
    const unframedWrappers: HTMLElement[] = [];

    this.frameEls.forEach((wrapper, idx) => {
      const bounds = this.frameBounds[idx] ?? null;
      wrapper.style.position = 'absolute';
      if (bounds) {
        wrapper.style.left = `${bounds.x}px`;
        wrapper.style.top = `${bounds.y}px`;
        wrapper.style.width = `${bounds.width}px`;
        wrapper.style.height = `${bounds.height}px`;
        wrapper.style.minWidth = '';
        wrapper.style.minHeight = `${bounds.height}px`;
        wrapper.style.flexShrink = '';
        wrapper.style.containerType = 'inline-size';
        if (enableVisibilityCulling) {
          wrapper.style.contain = 'layout style paint';
          wrapper.style.contentVisibility = 'auto';
          wrapper.style.containIntrinsicSize = `${bounds.width}px ${bounds.height}px`;
        } else {
          wrapper.style.contain = 'layout style';
          wrapper.style.contentVisibility = '';
          wrapper.style.containIntrinsicSize = '';
          this.markFrameVisible(wrapper);
        }
      } else {
        wrapper.style.width = 'fit-content';
        wrapper.style.height = '';
        wrapper.style.minWidth = '220px';
        wrapper.style.minHeight = '';
        wrapper.style.flexShrink = '';
        wrapper.style.containerType = '';
        wrapper.style.contain = 'layout style';
        wrapper.style.contentVisibility = '';
        wrapper.style.containIntrinsicSize = '';
        this.markFrameVisible(wrapper);
        unframedWrappers.push(wrapper);
      }
    });

    // Split read/write phases for unframed artboards: measure all widths first, then write positions.
    if (unframedWrappers.length > 0) {
      const widths = unframedWrappers.map((wrapper) =>
        this.measureUnframedWidth(wrapper, defaultUnframedWidth),
      );
      for (let i = 0; i < unframedWrappers.length; i += 1) {
        const wrapper = unframedWrappers[i]!;
        wrapper.style.left = `${unframedCursorX}px`;
        wrapper.style.top = `${baseTop}px`;
        unframedCursorX += widths[i]! + 48;
      }
    }

    if (unframedWrappers.length > 1 && typeof ResizeObserver === 'function') {
      const ro = new ResizeObserver(() => {
        if (this.unframedRelayoutPending) return;
        this.unframedRelayoutPending = true;
        queueMicrotask(() => {
          this.unframedRelayoutPending = false;
          if (this.unframedResizeObserver !== ro) return;
          this.repackUnframedFrames(unframedBaseLeft, baseTop, defaultUnframedWidth);
        });
      });
      for (const el of unframedWrappers) {
        ro.observe(el);
      }
      this.unframedResizeObserver = ro;
    }
  }

  private reindexFrames(): void {
    this.frameEls.forEach((frameEl, idx) => {
      frameEl.setAttribute('data-pc-frame-index', String(idx));
      if (frameEl.firstChild) {
        this.reindexSubtree(idx, [], frameEl.firstChild);
      }
    });
  }

  private reindexSubtree(frameIndex: number, path: number[], node: Node): void {
    if (node.nodeType === 1) {
      const el = node as HTMLElement;
      if (el.getAttribute('data-pc-node-id') !== null) {
        el.setAttribute('data-pc-node-id', makeNodeId(frameIndex, path));
      }
      // Do not walk inside a mounted child engine's own DOM subtree
      if (el.getAttribute('data-pc-mount-target') !== null) return;
      for (let i = 0; i < el.childNodes.length; i++) {
        this.reindexSubtree(frameIndex, [...path, i], el.childNodes[i]);
      }
    }
  }

  private buildDomNode(
    frameIndex: number,
    path: number[],
    node: HtmlNode,
    inSvg = false,
  ): Node {
    const nodeId = makeNodeId(frameIndex, path);
    switch (node.kind) {
      case 'element': {
        const tagLower = node.tag.toLowerCase();
        const safeTag = DANGEROUS_HTML_TAGS.has(tagLower) ? 'div' : node.tag;
        const safeTagLower = safeTag.toLowerCase();
        const nextInSvg = inSvg || safeTagLower === 'svg';
        const el =
          nextInSvg && typeof this.doc.createElementNS === 'function'
            ? this.doc.createElementNS(SVG_NS, safeTag)
            : this.doc.createElement(safeTag);
        if (DANGEROUS_HTML_TAGS.has(tagLower)) {
          el.setAttribute('data-pc-blocked-tag', tagLower);
        }
        el.setAttribute('data-pc-node-id', nodeId);
        el.setAttribute('data-pc-source-id', node.sourceId);
        if (node.virtId) el.setAttribute('data-pc-virt-id', node.virtId);
        if (node.sourceFile) el.setAttribute('data-pc-source-file', node.sourceFile);
        if (node.instancePath && node.instancePath.length > 0) {
          el.setAttribute('data-pc-instance-path', node.instancePath.join('.'));
        }
        if (node.componentRef) {
          el.setAttribute('data-pc-component-ref-file', node.componentRef.file);
          el.setAttribute('data-pc-component-ref-name', node.componentRef.name);
        }
        if (node.name) el.setAttribute('data-pc-name', node.name);
        if (node.className) {
          el.setAttribute('data-pc-base-class', node.className);
          el.setAttribute('class', node.className);
        }
        if (node.attrs) {
          for (const [k, v] of Object.entries(node.attrs)) {
            if (isSafeHtmlAttribute(k, v)) {
              el.setAttribute(k, v);
            }
          }
        }
        const childInSvg = nextInSvg && safeTagLower !== 'foreignobject';
        (node.children ?? []).forEach((ch, idx) => {
          el.appendChild(this.buildDomNode(frameIndex, [...path, idx], ch, childInSvg));
        });
        return el;
      }
      case 'text': {
        if (node.className) {
          const span = this.doc.createElement('span');
          span.setAttribute('data-pc-node-id', nodeId);
          span.setAttribute('data-pc-source-id', node.sourceId);
          if (node.virtId) span.setAttribute('data-pc-virt-id', node.virtId);
          if (node.sourceFile) span.setAttribute('data-pc-source-file', node.sourceFile);
          if (node.instancePath && node.instancePath.length > 0) {
            span.setAttribute('data-pc-instance-path', node.instancePath.join('.'));
          }
          span.setAttribute('data-pc-base-class', node.className);
          span.className = node.className;
          span.textContent = node.value;
          return span;
        }
        return this.doc.createTextNode(node.value);
      }
      case 'slotStart': {
        const comment =
          typeof this.doc.createComment === 'function'
            ? this.doc.createComment(`pc-slot-start:${node.virtId}`)
            : this.doc.createTextNode('');
        this.hasSlotAnchors = true;
        this.cachedSlotAnchors = null;
        this.slotStartMeta.set(comment, {
          virtId: node.virtId,
          sourceId: node.sourceId,
          name: node.name,
          ownerVirtId: node.ownerVirtId,
          state: node.state,
        });
        return comment;
      }
      case 'slotEnd': {
        const comment =
          typeof this.doc.createComment === 'function'
            ? this.doc.createComment(`pc-slot-end:${node.virtId}`)
            : this.doc.createTextNode('');
        this.slotEndMeta.set(comment, {
          virtId: node.virtId,
          name: node.name,
        });
        return comment;
      }
      case 'mountedTarget': {
        const mountEl = this.doc.createElement('div');
        const virtId = node.virtId || nodeId;
        mountEl.setAttribute('data-pc-node-id', nodeId);
        mountEl.setAttribute('data-pc-virt-id', virtId);
        mountEl.setAttribute('data-pc-source-id', node.sourceId);
        mountEl.setAttribute('data-pc-mount-target', node.target);
        mountEl.setAttribute('data-pc-mount-component', node.componentName);
        mountEl.setAttribute('data-pc-mount-source-file', node.sourceFile);
        mountEl.setAttribute('data-pc-mount-params', JSON.stringify(node.params ?? {}));
        mountEl.setAttribute('data-pc-mount-variants', JSON.stringify(node.variants ?? {}));
        if (node.className) {
          mountEl.setAttribute('data-pc-base-class', node.className);
          mountEl.className = node.className;
        }
        const wrappedChildren = node.children ?? [];
        if (wrappedChildren.length > 0) {
          mountEl.setAttribute('data-dw-wrapper', 'true');
          mountEl.style.position = mountEl.style.position || 'relative';
          const contentEl = this.doc.createElement('div');
          contentEl.setAttribute('data-dw-layer', 'content');
          contentEl.style.position = 'relative';
          contentEl.style.zIndex = '1';
          wrappedChildren.forEach((child, idx) => {
            contentEl.appendChild(
              this.buildDomNode(frameIndex, [...path, idx], child, false),
            );
          });
          mountEl.appendChild(contentEl);
        }
        this.mountManager.mount(mountEl, {
          virtId,
          nodeId,
          target: node.target,
          componentName: node.componentName,
          sourceFile: node.sourceFile,
          params: node.params ?? {},
          variants: node.variants ?? {},
          bindings: node.bindings,
          pins: node.pins,
        });
        return mountEl;
      }
    }
  }

  private childContainerOf(node: Node): Node {
    if (node.nodeType === 1) {
      const el = node as HTMLElement;
      if (el.getAttribute?.('data-dw-wrapper') === 'true') {
        for (const ch of Array.from(el.childNodes)) {
          if (ch.nodeType === 1 && (ch as HTMLElement).getAttribute?.('data-dw-layer') === 'content') {
            return ch;
          }
        }
      }
    }
    return node;
  }

  private resolveNode(frameIndex: number, path: number[]): Node | null {
    const frameEl = this.frameEls[frameIndex];
    if (!frameEl || !frameEl.firstChild) return null;
    let cur: Node = frameEl.firstChild;
    for (const idx of path) {
      const container = this.childContainerOf(cur);
      const next = container.childNodes[idx];
      if (!next) return null;
      cur = next;
    }
    return cur;
  }

  setScopedVariants(targetId: string, variants: Record<string, boolean>): void {
    const activeEntries = Object.entries(variants).filter(([, on]) => Boolean(on));
    if (activeEntries.length === 0) {
      this.scopedVariants.delete(targetId);
    } else {
      this.scopedVariants.set(targetId, { ...variants });
    }
    this.syncForcedVariants();
  }

  clearScopedVariants(): void {
    if (this.scopedVariants.size === 0) return;
    this.scopedVariants.clear();
    this.syncForcedVariants();
  }

  setHighlight(entityIds: string[] | null, mode: 'dim' | 'isolate' = 'dim'): void {
    this.highlightTargetIds = entityIds && entityIds.length > 0 ? [...entityIds] : null;
    this.highlightMode = mode;
    this.syncHighlight();
  }

  private frameMatchesTarget(frameEl: HTMLElement, idx: number, targetId: string): boolean {
    if (targetId === `frame:${idx}`) return true;
    const root = frameEl.firstChild as HTMLElement | null;
    if (!root || root.nodeType !== 1) return false;
    if (
      root.getAttribute('data-pc-virt-id') === targetId ||
      root.getAttribute('data-pc-source-id') === targetId ||
      root.getAttribute('data-pc-node-id') === targetId ||
      root.getAttribute('data-pc-name') === targetId
    ) {
      return true;
    }
    if (typeof root.querySelector === 'function') {
      const escaped = targetId.replace(/\\/g, '\\\\').replace(/"/g, '\\"');
      if (
        root.querySelector(`[data-pc-virt-id="${escaped}"]`) ||
        root.querySelector(`[data-pc-source-id="${escaped}"]`)
      ) {
        return true;
      }
    }
    return false;
  }

  private syncHighlight(): void {
    const ids = this.highlightTargetIds;
    if (!ids || ids.length === 0) {
      this.rootEl.removeAttribute('data-pc-workshop-mode');
      for (const frameEl of this.frameEls) {
        frameEl.removeAttribute('data-pc-workshop-target');
      }
      return;
    }
    let matchedAny = false;
    for (let i = 0; i < this.frameEls.length; i++) {
      const frameEl = this.frameEls[i]!;
      const hit = ids.some((id) => this.frameMatchesTarget(frameEl, i, id));
      if (hit) {
        frameEl.setAttribute('data-pc-workshop-target', 'true');
        matchedAny = true;
      } else {
        frameEl.removeAttribute('data-pc-workshop-target');
      }
    }
    if (matchedAny) {
      this.rootEl.setAttribute('data-pc-workshop-mode', this.highlightMode);
    } else {
      this.rootEl.removeAttribute('data-pc-workshop-mode');
    }
  }

  private variantsForFrame(frameEl: HTMLElement | undefined, idx: number): Record<string, boolean> {
    let merged: Record<string, boolean> = this.forcedVariants;
    if (frameEl && this.scopedVariants.size > 0) {
      for (const [targetId, scoped] of this.scopedVariants.entries()) {
        if (this.frameMatchesTarget(frameEl, idx, targetId)) {
          merged = { ...merged, ...scoped };
        }
      }
    }
    return merged;
  }

  private syncForcedVariants(): void {
    for (let i = 0; i < this.frameEls.length; i++) {
      const frameEl = this.frameEls[i]!;
      const root = frameEl.firstChild;
      if (root && root.nodeType === 1) {
        this.applyVariantsToElement(root as HTMLElement, this.variantsForFrame(frameEl, i));
      }
    }
    // Cascade active (including frame-scoped) variants to live backing JS/React components and mounted child engines
    for (const bm of this.backingMounts) {
      const frameVariants = this.variantsForFrame(this.frameEls[bm.frameIndex], bm.frameIndex);
      bm.handle.update(bm.props, frameVariants, this.renderMode);
    }
    if (Object.keys(this.forcedVariants).length > 0) {
      for (const mount of this.mountManager.values()) {
        mount.host?.send({ kind: 'setVariants', variants: this.forcedVariants });
      }
    }
  }

  private applyVariantsToElement(
    el: HTMLElement,
    variants: Record<string, boolean> = this.forcedVariants,
  ): void {
    const baseClasses = (el.getAttribute('data-pc-base-class') ?? '')
      .split(/\s+/)
      .filter(Boolean);
    const seen = new Set(baseClasses);
    for (const [name, on] of Object.entries(variants)) {
      if (on) seen.add(`v-${name}`);
    }
    el.setAttribute('class', Array.from(seen).join(' '));
  }

  private disposeMountsInSubtree(root: HTMLElement): void {
    this.mountManager.disposeInSubtree(root);
  }

  private disposeChildMounts(): void {
    this.mountManager.disposeAll();
  }
}

function roundCssPx(n: number): number {
  if (!Number.isFinite(n)) return 0;
  return Math.round(n * 100) / 100;
}

function normalizeComputedCssValue(raw: string): string {
  const trimmed = raw.trim();
  // Round noisy subpixel px values (`142.3333282470703px` -> `142.33px`, `320.00px` -> `320px`)
  return trimmed.replace(/(-?\d+\.\d{3,})px\b/g, (_match, numStr: string) => {
    const num = Number(numStr);
    return Number.isFinite(num) ? `${roundCssPx(num)}px` : _match;
  });
}

function decomposeCssMatrix2d(
  raw: string,
): ComputedNodeState['transform2d'] | null {
  const m = /^matrix\(\s*([^,]+),\s*([^,]+),\s*([^,]+),\s*([^,]+),\s*([^,]+),\s*([^)]+)\s*\)$/.exec(
    raw.trim(),
  );
  if (!m) return null;
  const a = Number(m[1]);
  const b = Number(m[2]);
  const c = Number(m[3]);
  const d = Number(m[4]);
  const tx = Number(m[5]);
  const ty = Number(m[6]);
  if (![a, b, c, d, tx, ty].every(Number.isFinite)) return null;
  const scaleX = Math.hypot(a, b);
  const det = a * d - b * c;
  const scaleY = (det < 0 ? -1 : 1) * Math.hypot(c, d);
  const rotateDeg = (Math.atan2(b, a) * 180) / Math.PI;
  return {
    x: roundCssPx(tx),
    y: roundCssPx(ty),
    rotateDeg: roundCssPx(rotateDeg),
    scaleX: roundCssPx(scaleX),
    scaleY: roundCssPx(scaleY),
  };
}
