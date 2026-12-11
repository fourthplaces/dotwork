// Engine-owned `StageInteractionHost` for Paperclip `target html`.
// Computes Shadow DOM hit-testing, Paperclip-style shallow/deep/drill-in selection,
// Option-hover CSS box-model & token-matched distance measurements, and live slot /
// flex-beam drop targets in surface-local logical CSS pixels.

import {
  evaluateDropCompatibility,
  type Box,
  type DropTarget,
  type DropZoneSpec,
  type HitCandidate,
  type HitCandidateRole,
  type HitTestBoxRequest,
  type HitTestBoxResult,
  type HitTestRequest,
  type HitTestResult,
  type NodeRef,
  type OverlayPrimitive,
  type OverlayShape,
  type OverlayTone,
  type Point,
  type RenderEngineRegistry,
  type StageInteractionHost,
  type SurfaceId,
} from '@dotwork/stage-protocol';
import {
  computeSlotAnchorBox,
  type HtmlPatchSurface,
  type SlotAnchorInfo,
} from './patcher.ts';

function pointInBox(pt: Point, box: Box): boolean {
  return (
    pt.x >= box.x &&
    pt.x <= box.x + box.width &&
    pt.y >= box.y &&
    pt.y <= box.y + box.height
  );
}

function boxArea(box: Box): number {
  return Math.max(0, box.width) * Math.max(0, box.height);
}

function matchSpacingToken(px: number, tokens: Record<string, string>): string | null {
  const rounded = Math.round(px);
  if (rounded <= 0) return null;
  for (const [k, raw] of Object.entries(tokens)) {
    const m = /^([0-9.]+)px$/i.exec(raw.trim());
    if (!m) continue;
    if (Math.round(Number(m[1])) === rounded) {
      return k.replace(/^--/, '');
    }
  }
  return null;
}

function formatDistanceLabel(px: number, tokens: Record<string, string>): string {
  const rounded = Math.round(px);
  const tok = matchSpacingToken(rounded, tokens);
  return tok ? `${rounded}px · ${tok}` : `${rounded}px`;
}

function elementToSurfaceBox(
  el: HTMLElement,
  rootRect: { left: number; top: number; width: number; height: number },
  scaleX: number,
  scaleY: number,
): Box {
  const r =
    typeof el.getBoundingClientRect === 'function'
      ? el.getBoundingClientRect()
      : { left: 0, top: 0, width: 0, height: 0 };

  return {
    x: (r.left - rootRect.left) / scaleX,
    y: (r.top - rootRect.top) / scaleY,
    width: r.width / scaleX,
    height: r.height / scaleY,
  };
}

function getSurfaceScale(rootEl: HTMLElement): {
  rootRect: { left: number; top: number; width: number; height: number };
  scaleX: number;
  scaleY: number;
} {
  const rootRect =
    typeof rootEl.getBoundingClientRect === 'function'
      ? rootEl.getBoundingClientRect()
      : { left: 0, top: 0, width: 0, height: 0 };
  const offsetW =
    typeof rootEl.offsetWidth === 'number' && rootEl.offsetWidth > 0 ? rootEl.offsetWidth : 0;
  const offsetH =
    typeof rootEl.offsetHeight === 'number' && rootEl.offsetHeight > 0 ? rootEl.offsetHeight : 0;
  let scaleX = offsetW > 0 && rootRect.width > 0 ? rootRect.width / offsetW : 0;
  let scaleY = offsetH > 0 && rootRect.height > 0 ? rootRect.height / offsetH : 0;

  // When `rootEl` wraps `position: absolute` artboard frames (`offsetWidth === 0`),
  // derive the true canvas zoom scale from a transformed ancestor (e.g. `.dw-canvas-world`)
  // or from the first non-zero-sized child frame so zoomed overlays & hit-testing never double-scale.
  if (scaleX <= 0 || scaleY <= 0) {
    const win = rootEl.ownerDocument?.defaultView;
    let anc: HTMLElement | null = rootEl;
    let parsedScaleX = 0;
    let parsedScaleY = 0;
    while (anc && anc !== rootEl.ownerDocument?.body) {
      const raw =
        (win && typeof win.getComputedStyle === 'function'
          ? win.getComputedStyle(anc).transform
          : anc.style?.transform) ?? '';
      const mat = parseCssMatrix(raw);
      if (mat) {
        const sx = Math.hypot(mat.a, mat.b);
        const sy = Math.hypot(mat.c, mat.d);
        if (sx > 0 && sy > 0 && (Math.abs(sx - 1) > 1e-4 || Math.abs(sy - 1) > 1e-4)) {
          parsedScaleX = parsedScaleX > 0 ? parsedScaleX * sx : sx;
          parsedScaleY = parsedScaleY > 0 ? parsedScaleY * sy : sy;
        }
      }
      anc = anc.parentElement;
    }
    if (scaleX <= 0 && parsedScaleX > 0) scaleX = parsedScaleX;
    if (scaleY <= 0 && parsedScaleY > 0) scaleY = parsedScaleY;
  }

  if (scaleX <= 0) scaleX = 1;
  if (scaleY <= 0) scaleY = scaleX;
  return { rootRect, scaleX, scaleY };
}

function classifyElement(
  el: HTMLElement,
  nodeId: string,
  surface: HtmlPatchSurface,
): { role: HitCandidateRole; label: string; tone: OverlayTone } {
  const slotName = el.getAttribute('data-pc-slot');
  if (slotName) {
    return { role: 'slot', label: `slot:${slotName}`, tone: 'slot' };
  }
  const mountTarget = el.getAttribute('data-pc-mount-target');
  if (mountTarget) {
    const comp = el.getAttribute('data-pc-mount-component') ?? 'Mount';
    return { role: 'mount', label: `${comp} · ${mountTarget}`, tone: 'component' };
  }
  const compRefName = el.getAttribute('data-pc-component-ref-name');
  if (compRefName) {
    const explicit = el.getAttribute('data-pc-name');
    return {
      role: 'instance',
      label: explicit ? `${explicit} · ${compRefName}` : compRefName,
      tone: 'component',
    };
  }
  const frameMatch = /^frame:(\d+)$/.exec(nodeId);
  if (frameMatch) {
    const idx = Number(frameMatch[1]);
    const compName = surface.getLastOutput()?.components?.[idx]?.name;
    const explicit = el.getAttribute('data-pc-name');
    return {
      role: 'frame',
      label: compName || explicit || `Frame ${idx + 1}`,
      tone: 'component',
    };
  }
  const explicitName = el.getAttribute('data-pc-name');
  const tag = (el.tagName || 'div').toLowerCase();
  const hasChildren = el.children.length > 0;
  return {
    role: hasChildren ? 'container' : 'content',
    label: explicitName ? `${explicitName} <${tag}>` : `<${tag}>`,
    tone: 'hover',
  };
}

/** 2D affine matrix `[a, b, c, d, e, f]` mapping local `(x, y)` → surface `(a*x + c*y + e, b*x + d*y + f)`. */
export interface Affine2D {
  a: number;
  b: number;
  c: number;
  d: number;
  e: number;
  f: number;
}

const IDENTITY_AFFINE: Affine2D = { a: 1, b: 0, c: 0, d: 1, e: 0, f: 0 };

function mulAffine(p: Affine2D, q: Affine2D): Affine2D {
  return {
    a: p.a * q.a + p.c * q.b,
    b: p.b * q.a + p.d * q.b,
    c: p.a * q.c + p.c * q.d,
    d: p.b * q.c + p.d * q.d,
    e: p.a * q.e + p.c * q.f + p.e,
    f: p.b * q.e + p.d * q.f + p.f,
  };
}

export function transformPoint2D(m: Affine2D, pt: Point): Point {
  return {
    x: m.a * pt.x + m.c * pt.y + m.e,
    y: m.b * pt.x + m.d * pt.y + m.f,
  };
}

export function invertPoint2D(m: Affine2D, pt: Point): Point | null {
  const det = m.a * m.d - m.b * m.c;
  if (!Number.isFinite(det) || Math.abs(det) < 1e-9) return null;
  const dx = pt.x - m.e;
  const dy = pt.y - m.f;
  return {
    x: (m.d * dx - m.c * dy) / det,
    y: (-m.b * dx + m.a * dy) / det,
  };
}

function parseCssMatrix(raw: string | null | undefined): Affine2D | null {
  if (!raw || raw === 'none') return null;
  if (typeof DOMMatrix === 'function') {
    try {
      const dm = new DOMMatrix(raw);
      return { a: dm.a, b: dm.b, c: dm.c, d: dm.d, e: dm.e, f: dm.f };
    } catch {
      // Fall through to regex parser
    }
  }
  const m2d = /^matrix\(\s*([^)]+)\)$/.exec(raw.trim());
  if (m2d) {
    const nums = m2d[1]!.split(',').map((s) => Number.parseFloat(s.trim()));
    if (nums.length === 6 && nums.every(Number.isFinite)) {
      return {
        a: nums[0]!,
        b: nums[1]!,
        c: nums[2]!,
        d: nums[3]!,
        e: nums[4]!,
        f: nums[5]!,
      };
    }
  }
  const rot = /^rotate\(\s*([+-]?[\d.]+)(deg|rad)?\s*\)$/i.exec(raw.trim());
  if (rot) {
    const angle = Number.parseFloat(rot[1]!);
    const rad = rot[2]?.toLowerCase() === 'rad' ? angle : (angle * Math.PI) / 180;
    const cos = Math.cos(rad);
    const sin = Math.sin(rad);
    return { a: cos, b: sin, c: -sin, d: cos, e: 0, f: 0 };
  }
  return null;
}

/**
 * Compute the full 2D affine matrix mapping an element's local CSS pixel coordinate space
 * `(0..w, 0..h)` into `rootEl`'s logical surface space, honoring CSS transforms (`rotate`,
 * `scale`, `skew`, `translate`, `transform-origin`) across the ancestor chain!
 */
export function computeElementMatrixToRoot(el: HTMLElement, rootEl: HTMLElement): Affine2D {
  const { rootRect, scaleX, scaleY } = getSurfaceScale(rootEl);
  const win = el.ownerDocument?.defaultView;

  // Walk ancestor chain from `el` up to `rootEl` to detect CSS transforms.
  const chain: HTMLElement[] = [];
  let cur: HTMLElement | null = el;
  let hasTransform = false;
  while (cur && cur !== rootEl) {
    chain.push(cur);
    const rawTransform =
      (win && typeof win.getComputedStyle === 'function'
        ? win.getComputedStyle(cur).transform
        : cur.style?.transform) ?? '';
    if (rawTransform && rawTransform !== 'none') {
      hasTransform = true;
    }
    cur = cur.parentElement;
  }

  if (!hasTransform) {
    const box = elementToSurfaceBox(el, rootRect, scaleX, scaleY);
    const localW = typeof el.offsetWidth === 'number' && el.offsetWidth > 0 ? el.offsetWidth : box.width;
    const localH = typeof el.offsetHeight === 'number' && el.offsetHeight > 0 ? el.offsetHeight : box.height;
    return {
      a: localW > 0 ? box.width / localW : 1,
      b: 0,
      c: 0,
      d: localH > 0 ? box.height / localH : 1,
      e: box.x,
      f: box.y,
    };
  }

  // Compose ancestor chain from root-most child down to `el`.
  let mat: Affine2D = { ...IDENTITY_AFFINE };
  for (let i = chain.length - 1; i >= 0; i--) {
    const node = chain[i]!;
    const ox = typeof node.offsetLeft === 'number' ? node.offsetLeft : 0;
    const oy = typeof node.offsetTop === 'number' ? node.offsetTop : 0;
    mat = mulAffine(mat, { a: 1, b: 0, c: 0, d: 1, e: ox, f: oy });

    const cs = win && typeof win.getComputedStyle === 'function' ? win.getComputedStyle(node) : null;
    const rawTransform = cs?.transform || node.style?.transform;
    const parsed = parseCssMatrix(rawTransform);
    if (parsed) {
      let originX = (typeof node.offsetWidth === 'number' ? node.offsetWidth : 0) / 2;
      let originY = (typeof node.offsetHeight === 'number' ? node.offsetHeight : 0) / 2;
      const rawOrigin = cs?.transformOrigin || node.style?.transformOrigin;
      if (rawOrigin) {
        const parts = rawOrigin.split(/\s+/).map((p) => Number.parseFloat(p));
        if (Number.isFinite(parts[0])) originX = parts[0]!;
        if (Number.isFinite(parts[1])) originY = parts[1]!;
      }
      mat = mulAffine(mat, { a: 1, b: 0, c: 0, d: 1, e: originX, f: originY });
      mat = mulAffine(mat, parsed);
      mat = mulAffine(mat, { a: 1, b: 0, c: 0, d: 1, e: -originX, f: -originY });
    }
  }
  return mat;
}

/**
 * Transform ANY `OverlayShape` (`rect`, `quad`, `polyline`, `point`, `fullSurface`) from a child
 * mount's local coordinate space into parent surface space using a full 2D affine matrix!
 */
export function transformOverlayShape(
  shape: OverlayShape,
  matrix: Affine2D,
  childSize: { width: number; height: number },
): OverlayShape {
  const isAxisAligned = Math.abs(matrix.b) < 1e-6 && Math.abs(matrix.c) < 1e-6;
  const avgScale =
    (Math.hypot(matrix.a, matrix.b) + Math.hypot(matrix.c, matrix.d)) * 0.5 || 1;

  const transformBox = (box: Box): OverlayShape => {
    const p0 = transformPoint2D(matrix, { x: box.x, y: box.y });
    const p1 = transformPoint2D(matrix, { x: box.x + box.width, y: box.y });
    const p2 = transformPoint2D(matrix, { x: box.x + box.width, y: box.y + box.height });
    const p3 = transformPoint2D(matrix, { x: box.x, y: box.y + box.height });
    if (isAxisAligned && matrix.a >= 0 && matrix.d >= 0) {
      return {
        kind: 'rect',
        box: {
          x: p0.x,
          y: p0.y,
          width: p2.x - p0.x,
          height: p2.y - p0.y,
        },
      };
    }
    return { kind: 'quad', points: [p0, p1, p2, p3] };
  };

  switch (shape.kind) {
    case 'rect':
      return transformBox(shape.box);
    case 'fullSurface':
      return transformBox({ x: 0, y: 0, width: childSize.width, height: childSize.height });
    case 'quad':
      return {
        kind: 'quad',
        points: [
          transformPoint2D(matrix, shape.points[0]),
          transformPoint2D(matrix, shape.points[1]),
          transformPoint2D(matrix, shape.points[2]),
          transformPoint2D(matrix, shape.points[3]),
        ],
      };
    case 'polyline':
      return {
        kind: 'polyline',
        points: shape.points.map((pt) => transformPoint2D(matrix, pt)),
      };
    case 'point': {
      const p = transformPoint2D(matrix, { x: shape.x, y: shape.y });
      return {
        kind: 'point',
        x: p.x,
        y: p.y,
        radius: shape.radius !== undefined ? shape.radius * avgScale : undefined,
      };
    }
  }
}

type CachedHitElement = {
  kind: 'el';
  el: HTMLElement;
  box: Box;
  depth: number;
  /** Lazily computed CSS stacking z-index ONLY for point-matched hit elements (zero eager `getComputedStyle` storm). */
  stackZ?: number;
  order: number;
  nonBlockingOverlay?: boolean;
};

type CachedHitSlot = {
  kind: 'slot';
  anchor: SlotAnchorInfo;
  box: Box;
  depth: number;
  stackZ: number;
  order: number;
};

type CachedSurfaceHitIndex = {
  rootEl: HTMLElement;
  epoch: number;
  frameStrips: Array<{ el: HTMLElement; box: Box; stripBox: Box }>;
  elements: CachedHitElement[];
  slots: CachedHitSlot[];
};

function isTransparentColor(raw: string | undefined | null): boolean {
  if (!raw) return true;
  const c = raw.trim().toLowerCase();
  if (c === '' || c === 'transparent' || c === 'rgba(0, 0, 0, 0)') return true;
  const m = /^(?:rgba|hsla)\([^,]+,[^,]+,[^,]+,\s*([0-9.]+)\s*\)$/.exec(c);
  return Boolean(m && Number.parseFloat(m[1]!) === 0);
}

function computeIsNonBlockingOverlay(el: HTMLElement, win: Window | null | undefined): boolean {
  if (el.getAttribute('data-pc-mount-target') !== null) return false;
  const tag = (el.tagName || '').toLowerCase();
  if (
    tag === 'img' ||
    tag === 'svg' ||
    tag === 'canvas' ||
    tag === 'video' ||
    tag === 'button' ||
    tag === 'a' ||
    tag === 'input' ||
    tag === 'textarea' ||
    tag === 'select' ||
    tag === 'label' ||
    tag === 'p' ||
    tag === 'span' ||
    tag === 'h1' ||
    tag === 'h2' ||
    tag === 'h3' ||
    tag === 'h4' ||
    tag === 'h5' ||
    tag === 'h6'
  ) {
    return false;
  }
  const cs = win?.getComputedStyle?.(el);
  if (!cs) return false;
  if (cs.pointerEvents === 'none') return true;
  for (const ch of Array.from(el.childNodes ?? [])) {
    if (ch.nodeType === 3 && (ch.textContent ?? '').trim().length > 0) {
      return false;
    }
  }
  if (!isTransparentColor(cs.backgroundColor)) return false;
  if (cs.backgroundImage && cs.backgroundImage !== 'none') return false;
  if (cs.boxShadow && cs.boxShadow !== 'none') return false;
  const bf = (cs as CSSStyleDeclaration & { backdropFilter?: string }).backdropFilter;
  if (bf && bf !== 'none') return false;
  const bw = [cs.borderTopWidth, cs.borderRightWidth, cs.borderBottomWidth, cs.borderLeftWidth];
  if (bw.some((w) => w && w !== '0px')) return false;
  return true;
}

export function createHtmlInteractionHost(opts: {
  surfaces: Map<SurfaceId, HtmlPatchSurface>;
  registry: RenderEngineRegistry;
  getRevision: () => number;
  /** Optional monotonic layout epoch bumped on DOM patch / resize / variant / seek so hit-testing reuses cached surface-space rects with zero DOM thrashing. */
  getLayoutEpoch?: () => number;
  getActiveMountScope?: () => string | null;
}): StageInteractionHost {
  const resolveSurface = (surfaceId: SurfaceId): HtmlPatchSurface | null =>
    opts.surfaces.get(surfaceId) ?? opts.surfaces.values().next().value ?? null;

  const hitIndexCache = new WeakMap<HtmlPatchSurface, CachedSurfaceHitIndex>();

  const getHitIndex = (surface: HtmlPatchSurface, rootEl: HTMLElement): CachedSurfaceHitIndex => {
    const epoch = opts.getLayoutEpoch?.();
    if (epoch !== undefined) {
      const cached = hitIndexCache.get(surface);
      if (cached && cached.epoch === epoch && cached.rootEl === rootEl) {
        return cached;
      }
    }

    const { rootRect, scaleX, scaleY } = getSurfaceScale(rootEl);
    const allEls =
      typeof surface.getVisibleNodeElements === 'function'
        ? surface.getVisibleNodeElements()
        : (Array.from(rootEl.querySelectorAll('[data-pc-node-id]')) as HTMLElement[]);
    const doc = surface.getDocument();

    const depthMemo = new Map<HTMLElement, number>();
    const computeDepth = (el: HTMLElement): number => {
      const cached = depthMemo.get(el);
      if (cached !== undefined) return cached;
      if (el === rootEl) return 0;
      const parent = el.parentElement;
      const d = parent && parent !== rootEl ? computeDepth(parent) + 1 : 1;
      depthMemo.set(el, d);
      return d;
    };

    const frameStrips: Array<{ el: HTMLElement; box: Box; stripBox: Box }> = [];
    const elements: CachedHitElement[] = [];

    allEls.forEach((el, order) => {
      const box = elementToSurfaceBox(el, rootRect, scaleX, scaleY);
      const nodeId = el.getAttribute('data-pc-node-id') ?? '';
      if (/^frame:\d+$/.test(nodeId)) {
        frameStrips.push({
          el,
          box,
          stripBox: { x: box.x, y: box.y - 24, width: Math.max(96, box.width), height: 24 },
        });
      }
      if (box.width <= 0 && box.height <= 0) return;
      elements.push({
        kind: 'el',
        el,
        box,
        depth: computeDepth(el),
        order,
      });
    });

    const slots: CachedHitSlot[] = [];
    const slotAnchors = surface.listSlotAnchors();
    slotAnchors.forEach((anchor, order) => {
      const box = computeSlotAnchorBox(anchor, doc, rootRect, scaleX, scaleY);
      if (box.width <= 0 && box.height <= 0) return;
      slots.push({
        kind: 'slot',
        anchor,
        box,
        // Place slot anchor logically between its parent element and enclosed children
        depth: anchor.parentDepth + 0.5 + anchor.nestDepth * 0.01,
        stackZ: 0,
        order: allEls.length + order,
      });
    });

    const index: CachedSurfaceHitIndex = {
      rootEl,
      epoch: epoch ?? -1,
      frameStrips,
      elements,
      slots,
    };
    if (epoch !== undefined && (elements.length > 0 || slots.length > 0 || frameStrips.length > 0)) {
      hitIndexCache.set(surface, index);
    }
    return index;
  };

  const buildCandidate = (
    el: HTMLElement,
    surfaceId: SurfaceId,
    surface: HtmlPatchSurface,
    box: Box,
    intentTone?: OverlayTone,
  ): HitCandidate => {
    const runtimeId = el.getAttribute('data-pc-node-id') ?? '';
    const virtId = el.getAttribute('data-pc-virt-id') ?? undefined;
    const sourceId = el.getAttribute('data-pc-source-id') ?? undefined;
    const sourceFile = el.getAttribute('data-pc-source-file') ?? undefined;
    const rawInstPath = el.getAttribute('data-pc-instance-path');
    const instancePath = rawInstPath ? rawInstPath.split('.').filter(Boolean) : undefined;
    const compRefFile = el.getAttribute('data-pc-component-ref-file');
    const compRefName = el.getAttribute('data-pc-component-ref-name');
    const componentRef =
      compRefFile && compRefName ? { file: compRefFile, name: compRefName } : undefined;
    const { role, label, tone } = classifyElement(el, runtimeId, surface);
    const ref: NodeRef = {
      targetId: 'html',
      surfaceId,
      mountPath: [],
      runtimeId,
      virtId,
      sourceId,
      sourceFile,
      instancePath,
      componentRef,
    };
    const resolvedTone = intentTone ?? tone;
    return {
      ref,
      label,
      role,
      selectable: true,
      drillable:
        role === 'frame' ||
        role === 'container' ||
        role === 'instance' ||
        role === 'mount' ||
        role === 'slot',
      overlays: [
        {
          id: `html-hit-${virtId ?? runtimeId}`,
          shape: { kind: 'rect', box },
          tone: resolvedTone,
          label,
          dashed: role === 'slot',
        },
      ],
    };
  };

  const buildSlotCandidate = (
    anchor: SlotAnchorInfo,
    surfaceId: SurfaceId,
    box: Box,
  ): HitCandidate => {
    const label =
      anchor.state === 'fallback'
        ? `slot ${anchor.name} (default)`
        : anchor.state === 'empty'
          ? `slot ${anchor.name} (empty)`
          : `slot ${anchor.name}`;
    const ref: NodeRef = {
      targetId: 'html',
      surfaceId,
      mountPath: [],
      runtimeId: anchor.virtId,
      virtId: anchor.virtId,
      sourceId: anchor.sourceId,
      ownerVirtId: anchor.ownerVirtId,
      slotName: anchor.name,
      slotState: anchor.state,
    };
    return {
      ref,
      label,
      role: 'slot',
      selectable: true,
      drillable: true,
      overlays: [
        {
          id: `html-slot-${anchor.virtId}`,
          shape: { kind: 'rect', box },
          tone: 'slot',
          label,
          dashed: true,
        },
      ],
    };
  };

  return {
    async hitTest(request: HitTestRequest): Promise<HitTestResult> {
      const revision = opts.getRevision();
      const surface = resolveSurface(request.surfaceId);
      if (!surface) {
        return { requestId: request.requestId, revision, target: null, path: [] };
      }

      const rootEl = surface.getRootElement();
      if (!rootEl || typeof rootEl.querySelectorAll !== 'function') {
        return { requestId: request.requestId, revision, target: null, path: [] };
      }

      // Helper to tunnel a hitTest into a live child mount using full 2D affine matrix transforms.
      const tunnelIntoMount = async (
        mountEl: HTMLElement,
        mountId: string,
        prefixPath: HitCandidate[],
      ): Promise<HitTestResult | null> => {
        const liveMount = surface.getChildMounts().get(mountEl);
        if (!liveMount?.host?.interaction?.hitTest) return null;
        const mat = computeElementMatrixToRoot(mountEl, rootEl);
        const localPt = invertPoint2D(mat, request.point);
        if (!localPt) return null;
        const childW =
          typeof mountEl.offsetWidth === 'number' && mountEl.offsetWidth > 0
            ? mountEl.offsetWidth
            : (mountEl.getBoundingClientRect?.().width ?? 0);
        const childH =
          typeof mountEl.offsetHeight === 'number' && mountEl.offsetHeight > 0
            ? mountEl.offsetHeight
            : (mountEl.getBoundingClientRect?.().height ?? 0);
        const childRes = await liveMount.host.interaction.hitTest({
          ...request,
          surfaceId: liveMount.virtId,
          point: localPt,
        });
        if (!childRes.target) return null;
        const translatedOverlays = childRes.target.overlays.map((ov) => ({
          ...ov,
          shape: transformOverlayShape(ov.shape, mat, { width: childW, height: childH }),
        }));
        const nestedTarget: HitCandidate = {
          ...childRes.target,
          ref: {
            ...childRes.target.ref,
            mountPath: [mountId, ...childRes.target.ref.mountPath],
          },
          overlays: translatedOverlays,
        };
        return {
          requestId: request.requestId,
          revision,
          target: nestedTarget,
          path: [...prefixPath, nestedTarget],
        };
      };

      // 0. Active drilled-in scope pointer routing: when Studio is drilled into a mounted child
      //    engine, route pointer hit-testing directly to that mount FIRST so HTML glass overlays
      //    positioned above the mount never hijack clicks!
      const activeScopeId =
        opts.getActiveMountScope?.() ??
        (request.currentSelection && request.currentSelection.mountPath.length > 0
          ? request.currentSelection.mountPath[0]
          : null);
      if (activeScopeId) {
        const scopedMount =
          surface.getMountManager().getByVirtId(activeScopeId) ??
          Array.from(surface.getChildMounts().values()).find(
            (m) =>
              m.virtId === activeScopeId ||
              m.nodeId === activeScopeId ||
              m.container.getAttribute('data-pc-source-id') === activeScopeId,
          );
        if (scopedMount) {
          const { rootRect: rr, scaleX: sx, scaleY: sy } = getSurfaceScale(rootEl);
          const mountBox = elementToSurfaceBox(scopedMount.container, rr, sx, sy);
          const mountCand = buildCandidate(
            scopedMount.container,
            request.surfaceId,
            surface,
            mountBox,
            'selection',
          );
          const tunneled = await tunnelIntoMount(scopedMount.container, scopedMount.virtId, [
            mountCand,
          ]);
          if (tunneled) return tunneled;
          if (pointInBox(request.point, mountBox)) {
            return { requestId: request.requestId, revision, target: null, path: [mountCand] };
          }
        }
      }

      const index = getHitIndex(surface, rootEl);

      // 1. Check artboard header title strip (24px above each top-level frame) first.
      for (const { el, box, stripBox } of index.frameStrips) {
        if (pointInBox(request.point, stripBox)) {
          const cand = buildCandidate(
            el,
            request.surfaceId,
            surface,
            box,
            request.intent === 'hover' ? 'hover' : 'selection',
          );
          return {
            requestId: request.requestId,
            revision,
            target: cand,
            path: [cand],
          };
        }
      }

      // 2. Collect all hitting elements AND comment-anchor slots from the cached surface rect index.
      const doc = surface.getDocument();
      const win = doc.defaultView;
      const matched: CachedHitElement[] = [];
      for (const entry of index.elements) {
        if (pointInBox(request.point, entry.box)) {
          matched.push(entry);
        }
      }

      const matchedSlots: CachedHitSlot[] = [];
      for (const entry of index.slots) {
        if (pointInBox(request.point, entry.box)) {
          matchedSlots.push(entry);
        }
      }

      if (matched.length === 0 && matchedSlots.length === 0) {
        return { requestId: request.requestId, revision, target: null, path: [] };
      }

      const isAncestor = (ancestor: HTMLElement, descendant: HTMLElement): boolean => {
        if (ancestor === descendant) return true;
        if (typeof ancestor.contains === 'function') return ancestor.contains(descendant);
        let cur: HTMLElement | null = descendant.parentElement;
        while (cur) {
          if (cur === ancestor) return true;
          cur = cur.parentElement;
        }
        return false;
      };

      const getEntryStackZ = (entry: CachedHitElement | CachedHitSlot): number => {
        if (entry.kind === 'slot') return entry.stackZ;
        if (entry.stackZ !== undefined) return entry.stackZ;
        if (!win?.getComputedStyle) {
          entry.stackZ = 0;
          return 0;
        }
        let cur: HTMLElement | null = entry.el;
        let best = 0;
        while (cur && cur !== rootEl) {
          const zRaw = win.getComputedStyle(cur).zIndex;
          const z = Number.parseInt(zRaw, 10);
          if (Number.isFinite(z) && z !== 0) {
            best = z;
          }
          cur = cur.parentElement;
        }
        entry.stackZ = best;
        return best;
      };

      // Sort root -> deepest respecting DOM containment & CSS z-index stacking order first,
      // then depth, smaller area, and later paint order.
      const combined: Array<CachedHitElement | CachedHitSlot> = [...matched, ...matchedSlots].sort(
        (a, b) => {
          if (a.kind === 'el' && b.kind === 'el' && a.el !== b.el) {
            if (isAncestor(a.el, b.el)) return -1;
            if (isAncestor(b.el, a.el)) return 1;
          }
          const az = getEntryStackZ(a);
          const bz = getEntryStackZ(b);
          if (az !== bz) return az - bz;
          if (a.depth !== b.depth) return a.depth - b.depth;
          const areaDiff = boxArea(b.box) - boxArea(a.box);
          if (Math.abs(areaDiff) > 1) return areaDiff;
          return a.order - b.order;
        },
      );

      const path: HitCandidate[] = combined.map((entry) =>
        entry.kind === 'slot'
          ? buildSlotCandidate(entry.anchor, request.surfaceId, entry.box)
          : buildCandidate(
              entry.el,
              request.surfaceId,
              surface,
              entry.box,
              request.intent === 'hover' ? undefined : 'selection',
            ),
      );

      // 3. Check if the TOPMOST hit candidate IS a `<Mount>` (or inside a `<Mount>`'s DOM subtree),
      //    OR sits solely beneath non-blocking pass-through overlays (`pointer-events: none` scrims
      //    or visually transparent empty layout wrappers like full-bleed scroll sections).
      //    Visually painted foreground chrome (cards, headers, buttons, text) ALWAYS wins!
      const isNonBlockingEntry = (entry: CachedHitElement): boolean => {
        if (entry.nonBlockingOverlay === undefined) {
          entry.nonBlockingOverlay = computeIsNonBlockingOverlay(entry.el, win);
        }
        return entry.nonBlockingOverlay;
      };

      const deep = request.intent === 'deep-select' || Boolean(request.deep);
      const topEntry = combined[combined.length - 1]!;
      let mountIdx = -1;
      for (let i = combined.length - 1; i >= 0; i--) {
        if (path[i]!.role !== 'mount') continue;
        const candidateEntry = combined[i]!;
        if (candidateEntry.kind !== 'el') continue;
        if (topEntry.kind === 'el' && isAncestor(candidateEntry.el, topEntry.el)) {
          mountIdx = i;
          break;
        }
        if (!deep) {
          let blockedByForeground = false;
          for (let j = i + 1; j < combined.length; j++) {
            const above = combined[j]!;
            if (above.kind !== 'el') {
              blockedByForeground = true;
              break;
            }
            if (isAncestor(above.el, candidateEntry.el) || isAncestor(candidateEntry.el, above.el)) {
              continue;
            }
            if (!isNonBlockingEntry(above)) {
              blockedByForeground = true;
              break;
            }
          }
          if (!blockedByForeground) {
            mountIdx = i;
            break;
          }
        }
      }
      if (mountIdx >= 0) {
        const mountEntry = combined[mountIdx]!;
        const mountCand = path[mountIdx]!;
        if (mountEntry.kind === 'el') {
          const liveMount = surface.getChildMounts().get(mountEntry.el);
          const alreadyInMount =
            request.currentSelection?.mountPath.includes(
              mountCand.ref.virtId ?? mountCand.ref.sourceId ?? mountCand.ref.runtimeId,
            ) ||
            request.currentSelection?.mountPath.includes(
              mountCand.ref.sourceId ?? mountCand.ref.runtimeId,
            ) ||
            request.currentSelection?.runtimeId === mountCand.ref.runtimeId ||
            (mountCand.ref.virtId &&
              request.currentSelection?.virtId === mountCand.ref.virtId);

          if (
            liveMount?.host?.interaction?.hitTest &&
            (deep || (request.intent === 'drill-in' && alreadyInMount))
          ) {
            const mountId =
              liveMount.virtId || mountCand.ref.virtId || mountCand.ref.sourceId || mountCand.ref.runtimeId;
            const tunneled = await tunnelIntoMount(
              mountEntry.el,
              mountId,
              path.slice(0, mountIdx + 1),
            );
            if (tunneled) return tunneled;
          }
          // Shallow selection stops cleanly at the `<Mount>` boundary.
          if (!deep) {
            return {
              requestId: request.requestId,
              revision,
              target: mountCand,
              path: path.slice(0, mountIdx + 1),
            };
          }
        }
      }

      // 4. 4-Tier Figma / Paperclip selection priority:
      //    - `deep-select` (Cmd-click) or `deep: true` (e.g., AI comment mode): always pick deepest leaf candidate.
      //    - `drill-in` (double-click): step one level deeper from currentSelection in merged path
      //      (allowing drill-in from Instance -> InstanceSlot even when filled!).
      //    - `hover` / `select`:
      //      Tier 1: Caller-inserted child / normal caller element (empty `instancePath`).
      //      Tier 2: Hitting unfilled (`fallback` or `empty`) `InstanceSlot` (including bare DOM
      //              Text like "▾" or nested fallback previews inside the slot).
      //      Tier 3: Outermost owning `Instance` when hitting internal non-slot shadow chrome.
      //      Tier 4: Deepest candidate fallback.
      let winning = path[path.length - 1]!;
      if (request.intent === 'drill-in' && request.currentSelection) {
        const curVirt = request.currentSelection.virtId;
        const curRuntime = request.currentSelection.runtimeId;
        const curIdx = path.findIndex(
          (c) =>
            (curVirt && c.ref.virtId === curVirt) ||
            c.ref.runtimeId === curRuntime ||
            (c.ref.virtId && c.ref.virtId === curRuntime),
        );
        if (curIdx >= 0 && curIdx < path.length - 1) {
          winning = path[curIdx + 1]!;
        }
      } else if (!deep) {
        const deepestEl = [...path].reverse().find((c) => c.role !== 'slot') ?? null;
        const isCallerChild =
          deepestEl !== null &&
          (!deepestEl.ref.instancePath || deepestEl.ref.instancePath.length === 0) &&
          deepestEl.role !== 'instance' &&
          deepestEl.role !== 'frame';

        if (isCallerChild && deepestEl) {
          // Tier 1: directly select caller-authored element (including caller children inside filled slots)
          winning = deepestEl;
        } else {
          // Tier 2: check if cursor hits an unfilled (`fallback` or `empty`) InstanceSlot
          const outerInstance = path.find(
            (c) =>
              c.role === 'instance' &&
              (!c.ref.instancePath || c.ref.instancePath.length === 0),
          );
          const unfilledSlots = path.filter(
            (c) =>
              c.role === 'slot' &&
              (c.ref.slotState === 'fallback' || c.ref.slotState === 'empty'),
          );
          const ownedUnfilledSlot =
            (outerInstance?.ref.virtId
              ? unfilledSlots.find((s) => s.ref.ownerVirtId === outerInstance.ref.virtId)
              : undefined) ?? unfilledSlots.find((s) => Boolean(s.ref.ownerVirtId));

          if (ownedUnfilledSlot) {
            winning = ownedUnfilledSlot;
          } else if (
            deepestEl &&
            deepestEl.ref.instancePath &&
            deepestEl.ref.instancePath.length > 0 &&
            outerInstance
          ) {
            // If `currentSelection` is already drilled into a shadow descendant of `outerInstance`
            // (via Cmd-click deep-select or drill-in), keep hover/click selection inside that
            // instance instead of snapping back out to the outer instance boundary.
            const curInstPath = request.currentSelection?.instancePath;
            const alreadyInsideOuter = Boolean(
              outerInstance.ref.virtId &&
                curInstPath &&
                curInstPath.length > 0 &&
                curInstPath[0] === outerInstance.ref.virtId &&
                deepestEl.ref.instancePath[0] === outerInstance.ref.virtId,
            );
            if (alreadyInsideOuter) {
              const curDepth = curInstPath!.length;
              if (deepestEl.ref.instancePath.length > curDepth) {
                const subInstVirtId = deepestEl.ref.instancePath.slice(0, curDepth + 1).join('.');
                const subInstId = deepestEl.ref.instancePath[curDepth];
                const subInstCand = path.find(
                  (c) =>
                    c.role === 'instance' &&
                    (c.ref.virtId === subInstVirtId || c.ref.sourceId === subInstId),
                );
                winning = subInstCand ?? deepestEl;
              } else {
                winning = deepestEl;
              }
            } else {
              // Tier 3: internal non-slot shadow chrome -> select outermost owning Instance
              winning = outerInstance;
            }
          } else if (deepestEl) {
            winning = deepestEl;
          }
        }
      }

      return {
        requestId: request.requestId,
        revision,
        target: winning,
        path,
      };
    },

    async hitTestBox(request: HitTestBoxRequest): Promise<HitTestBoxResult> {
      const revision = opts.getRevision();
      const mx = Math.min(request.start.x, request.current.x);
      const my = Math.min(request.start.y, request.current.y);
      const mw = Math.abs(request.current.x - request.start.x);
      const mh = Math.abs(request.current.y - request.start.y);
      if (mw < 1 && mh < 1) {
        return { requestId: request.requestId, revision, targets: [] };
      }

      const surface = resolveSurface(request.surfaceId);
      if (!surface) {
        return { requestId: request.requestId, revision, targets: [] };
      }
      const rootEl = surface.getRootElement();
      if (!rootEl || typeof rootEl.querySelectorAll !== 'function') {
        return { requestId: request.requestId, revision, targets: [] };
      }

      // 1. Active drilled-in `<Mount>` scope: tunnel marquee box through the mount's 2D affine matrix.
      const activeScopeId = opts.getActiveMountScope?.() ?? null;
      if (activeScopeId) {
        const scopedMount =
          surface.getMountManager().getByVirtId(activeScopeId) ??
          Array.from(surface.getChildMounts().values()).find(
            (m) =>
              m.virtId === activeScopeId ||
              m.nodeId === activeScopeId ||
              m.container.getAttribute('data-pc-source-id') === activeScopeId,
          );
        if (scopedMount?.host?.interaction?.hitTestBox) {
          const mat = computeElementMatrixToRoot(scopedMount.container, rootEl);
          // Inverse-transform all 4 corners of the world-space marquee box so a 45°-rotated
          // mount never collapses a square marquee onto a zero-width diagonal in child coords.
          const c0 = invertPoint2D(mat, { x: mx, y: my });
          const c1 = invertPoint2D(mat, { x: mx + mw, y: my });
          const c2 = invertPoint2D(mat, { x: mx + mw, y: my + mh });
          const c3 = invertPoint2D(mat, { x: mx, y: my + mh });
          if (c0 && c1 && c2 && c3) {
            const localStart: Point = {
              x: Math.min(c0.x, c1.x, c2.x, c3.x),
              y: Math.min(c0.y, c1.y, c2.y, c3.y),
            };
            const localCurrent: Point = {
              x: Math.max(c0.x, c1.x, c2.x, c3.x),
              y: Math.max(c0.y, c1.y, c2.y, c3.y),
            };
            const childW =
              typeof scopedMount.container.offsetWidth === 'number' &&
              scopedMount.container.offsetWidth > 0
                ? scopedMount.container.offsetWidth
                : (scopedMount.container.getBoundingClientRect?.().width ?? 0);
            const childH =
              typeof scopedMount.container.offsetHeight === 'number' &&
              scopedMount.container.offsetHeight > 0
                ? scopedMount.container.offsetHeight
                : (scopedMount.container.getBoundingClientRect?.().height ?? 0);
            const childRes = await scopedMount.host.interaction.hitTestBox({
              ...request,
              surfaceId: scopedMount.virtId,
              start: localStart,
              current: localCurrent,
            });
            return {
              requestId: request.requestId,
              revision,
              targets: childRes.targets.map((cand) => ({
                ...cand,
                ref: {
                  ...cand.ref,
                  mountPath: [scopedMount.virtId, ...cand.ref.mountPath],
                },
                overlays: cand.overlays.map((ov) => ({
                  ...ov,
                  shape: transformOverlayShape(ov.shape, mat, { width: childW, height: childH }),
                })),
              })),
            };
          }
        }
      }

      const index = getHitIndex(surface, rootEl);
      if (index.elements.length === 0) {
        return { requestId: request.requestId, revision, targets: [] };
      }

      const deep = Boolean(request.deep);
      const boxIntersectsMarquee = (b: Box): boolean =>
        b.width > 0 &&
        b.height > 0 &&
        mx <= b.x + b.width &&
        mx + mw >= b.x &&
        my <= b.y + b.height &&
        my + mh >= b.y;

      const entryByEl = new Map<HTMLElement, CachedHitElement>();
      for (const entry of index.elements) {
        entryByEl.set(entry.el, entry);
      }

      const childrenByEl = new Map<HTMLElement, CachedHitElement[]>();
      const topEntries: CachedHitElement[] = [];
      for (const entry of index.elements) {
        let parentEntry: CachedHitElement | undefined;
        let cur: HTMLElement | null = entry.el.parentElement;
        while (cur && cur !== rootEl) {
          const hit = entryByEl.get(cur);
          if (hit) {
            parentEntry = hit;
            break;
          }
          cur = cur.parentElement;
        }
        if (parentEntry) {
          let list = childrenByEl.get(parentEntry.el);
          if (!list) {
            list = [];
            childrenByEl.set(parentEntry.el, list);
          }
          list.push(entry);
        } else {
          topEntries.push(entry);
        }
      }

      // 2. Scope roots: Component Workshop (`request.currentScope`) or top-level artboard frames.
      let rootEntries: CachedHitElement[] = topEntries;
      const scopeVirt = request.currentScope?.virtId ?? request.currentScope?.runtimeId;
      if (scopeVirt) {
        const scopedEntry = index.elements.find(
          (entry) =>
            entry.el.getAttribute('data-pc-virt-id') === scopeVirt ||
            entry.el.getAttribute('data-pc-node-id') === scopeVirt ||
            entry.el.getAttribute('data-pc-source-id') === scopeVirt,
        );
        if (scopedEntry) {
          rootEntries = [scopedEntry];
        }
      }

      const targets: HitCandidate[] = [];
      const seen = new Set<string>();
      const pushCandidate = (entry: CachedHitElement) => {
        const cand = buildCandidate(entry.el, request.surfaceId, surface, entry.box, 'selection');
        const key = cand.ref.virtId ?? cand.ref.runtimeId;
        if (!seen.has(key)) {
          seen.add(key);
          targets.push(cand);
        }
      };

      const collect = (entries: readonly CachedHitElement[]): boolean => {
        let matchedAny = false;
        for (const entry of entries) {
          const { el, box } = entry;
          const kids = childrenByEl.get(el) ?? [];
          const isInstance = Boolean(el.getAttribute('data-pc-component-ref-name'));
          const isMount = Boolean(el.getAttribute('data-pc-mount-target'));
          const canDescend = kids.length > 0 && !isMount && (!isInstance || deep);

          if (!boxIntersectsMarquee(box)) continue;

          const startInside = pointInBox(request.start, box);
          if (startInside && canDescend) {
            if (collect(kids)) {
              matchedAny = true;
            }
            continue;
          }

          if (deep && canDescend) {
            const beforeLen = targets.length;
            const childMatched = collect(kids);
            if (childMatched || targets.length > beforeLen) {
              matchedAny = true;
              continue;
            }
          }

          pushCandidate(entry);
          matchedAny = true;
        }
        return matchedAny;
      };

      collect(rootEntries);
      return {
        requestId: request.requestId,
        revision,
        targets,
      };
    },

    observeSelection(refs, listener) {
      const surfaceId = refs[0]?.surfaceId ?? 'main';
      const surface = resolveSurface(surfaceId);
      if (!surface) return () => {};
      const rootEl = surface.getRootElement();
      const unsubs: Array<() => void> = [];

      // Group drilled-in refs by their outer mountId and subscribe to the child engine's live overlays!
      const byMount = new Map<string, NodeRef[]>();
      for (const ref of refs) {
        if (ref.mountPath.length > 0) {
          const key = ref.mountPath[0]!;
          const list = byMount.get(key) ?? [];
          list.push({ ...ref, mountPath: ref.mountPath.slice(1) });
          byMount.set(key, list);
        }
      }

      for (const [mountKey, childRefs] of byMount.entries()) {
        const liveMount =
          surface.getMountManager().getByVirtId(mountKey) ??
          Array.from(surface.getChildMounts().values()).find(
            (m) =>
              m.virtId === mountKey ||
              m.nodeId === mountKey ||
              m.container.getAttribute('data-pc-source-id') === mountKey,
          );
        if (!liveMount?.host?.interaction?.observeSelection) continue;
        const unsub = liveMount.host.interaction.observeSelection(childRefs, (update) => {
          const mat = computeElementMatrixToRoot(liveMount.container, rootEl);
          const childW =
            typeof liveMount.container.offsetWidth === 'number' &&
            liveMount.container.offsetWidth > 0
              ? liveMount.container.offsetWidth
              : (liveMount.container.getBoundingClientRect?.().width ?? 0);
          const childH =
            typeof liveMount.container.offsetHeight === 'number' &&
            liveMount.container.offsetHeight > 0
              ? liveMount.container.offsetHeight
              : (liveMount.container.getBoundingClientRect?.().height ?? 0);
          listener({
            surfaceId,
            revision: opts.getRevision(),
            frameId: update.frameId,
            overlays: update.overlays.map((ov) => ({
              ...ov,
              shape: transformOverlayShape(ov.shape, mat, { width: childW, height: childH }),
            })),
          });
        });
        unsubs.push(unsub);
      }

      return () => {
        for (const u of unsubs) u();
      };
    },

    async measure(request): Promise<OverlayPrimitive[]> {
      const surface = resolveSurface(request.surfaceId);
      if (!surface) return [];

      // Support `mountPath` measurement tunneling into a mounted child engine!
      if (request.from.mountPath.length > 0) {
        const mountKey = request.from.mountPath[0]!;
        const liveMount =
          surface.getMountManager().getByVirtId(mountKey) ??
          Array.from(surface.getChildMounts().values()).find(
            (m) =>
              m.virtId === mountKey ||
              m.nodeId === mountKey ||
              m.container.getAttribute('data-pc-source-id') === mountKey,
          );
        if (liveMount?.host?.interaction?.measure) {
          const rootEl = surface.getRootElement();
          const mat = computeElementMatrixToRoot(liveMount.container, rootEl);
          const childW =
            typeof liveMount.container.offsetWidth === 'number' &&
            liveMount.container.offsetWidth > 0
              ? liveMount.container.offsetWidth
              : (liveMount.container.getBoundingClientRect?.().width ?? 0);
          const childH =
            typeof liveMount.container.offsetHeight === 'number' &&
            liveMount.container.offsetHeight > 0
              ? liveMount.container.offsetHeight
              : (liveMount.container.getBoundingClientRect?.().height ?? 0);
          const childOverlays = await liveMount.host.interaction.measure({
            ...request,
            surfaceId: liveMount.virtId,
            from: { ...request.from, mountPath: request.from.mountPath.slice(1) },
            to:
              request.to && request.to.mountPath[0] === mountKey
                ? { ...request.to, mountPath: request.to.mountPath.slice(1) }
                : undefined,
          });
          return childOverlays.map((ov) => ({
            ...ov,
            shape: transformOverlayShape(ov.shape, mat, { width: childW, height: childH }),
          }));
        }
        return [];
      }

      const { nodeRects } = surface.measureNodeRects();
      const fromRect =
        (request.from.virtId ? nodeRects[request.from.virtId] : undefined) ??
        nodeRects[request.from.runtimeId];
      if (!fromRect) return [];

      const tokens = surface.getCurrentTokens();
      const overlays: OverlayPrimitive[] = [];
      const b = fromRect.bounds;
      const lazyInsets =
        fromRect.padding || fromRect.margin
          ? { padding: fromRect.padding, margin: fromRect.margin }
          : surface.measureNodeBoxInsets(request.from.virtId ?? fromRect.nodeId);

      // 1. Padding bands (green translucent insets inside `from`)
      const pad = lazyInsets.padding;
      if (pad) {
        if (pad.top > 0) {
          overlays.push({
            id: `pad-t-${fromRect.nodeId}`,
            tone: 'padding',
            shape: { kind: 'rect', box: { x: b.x, y: b.y, width: b.width, height: pad.top } },
            label: formatDistanceLabel(pad.top, tokens),
          });
        }
        if (pad.bottom > 0) {
          overlays.push({
            id: `pad-b-${fromRect.nodeId}`,
            tone: 'padding',
            shape: {
              kind: 'rect',
              box: { x: b.x, y: b.y + b.height - pad.bottom, width: b.width, height: pad.bottom },
            },
            label: formatDistanceLabel(pad.bottom, tokens),
          });
        }
        if (pad.left > 0) {
          overlays.push({
            id: `pad-l-${fromRect.nodeId}`,
            tone: 'padding',
            shape: {
              kind: 'rect',
              box: {
                x: b.x,
                y: b.y + pad.top,
                width: pad.left,
                height: Math.max(0, b.height - pad.top - pad.bottom),
              },
            },
            label: formatDistanceLabel(pad.left, tokens),
          });
        }
        if (pad.right > 0) {
          overlays.push({
            id: `pad-r-${fromRect.nodeId}`,
            tone: 'padding',
            shape: {
              kind: 'rect',
              box: {
                x: b.x + b.width - pad.right,
                y: b.y + pad.top,
                width: pad.right,
                height: Math.max(0, b.height - pad.top - pad.bottom),
              },
            },
            label: formatDistanceLabel(pad.right, tokens),
          });
        }
      }

      // 2. Margin bands (amber translucent outsets outside `from`)
      const mar = lazyInsets.margin;
      if (mar) {
        if (mar.top > 0) {
          overlays.push({
            id: `mar-t-${fromRect.nodeId}`,
            tone: 'margin',
            shape: {
              kind: 'rect',
              box: { x: b.x, y: b.y - mar.top, width: b.width, height: mar.top },
            },
            label: formatDistanceLabel(mar.top, tokens),
          });
        }
        if (mar.bottom > 0) {
          overlays.push({
            id: `mar-b-${fromRect.nodeId}`,
            tone: 'margin',
            shape: {
              kind: 'rect',
              box: { x: b.x, y: b.y + b.height, width: b.width, height: mar.bottom },
            },
            label: formatDistanceLabel(mar.bottom, tokens),
          });
        }
        if (mar.left > 0) {
          overlays.push({
            id: `mar-l-${fromRect.nodeId}`,
            tone: 'margin',
            shape: {
              kind: 'rect',
              box: { x: b.x - mar.left, y: b.y, width: mar.left, height: b.height },
            },
            label: formatDistanceLabel(mar.left, tokens),
          });
        }
        if (mar.right > 0) {
          overlays.push({
            id: `mar-r-${fromRect.nodeId}`,
            tone: 'margin',
            shape: {
              kind: 'rect',
              box: { x: b.x + b.width, y: b.y, width: mar.right, height: b.height },
            },
            label: formatDistanceLabel(mar.right, tokens),
          });
        }
      }

      // 3. Distance rulers to `to` (sibling gap OR parent-child inset distances)
      const toRect = request.to ? nodeRects[request.to.runtimeId] : null;
      if (toRect && toRect.nodeId !== fromRect.nodeId) {
        const tb = toRect.bounds;
        const midX = b.x + b.width / 2;
        const midY = b.y + b.height / 2;

        // Disjoint horizontal gap
        if (tb.x >= b.x + b.width) {
          const d = tb.x - (b.x + b.width);
          overlays.push({
            id: `dist-rx-${fromRect.nodeId}`,
            tone: 'measurement',
            shape: {
              kind: 'polyline',
              points: [
                { x: b.x + b.width, y: midY },
                { x: tb.x, y: midY },
              ],
            },
            label: formatDistanceLabel(d, tokens),
          });
        } else if (b.x >= tb.x + tb.width) {
          const d = b.x - (tb.x + tb.width);
          overlays.push({
            id: `dist-lx-${fromRect.nodeId}`,
            tone: 'measurement',
            shape: {
              kind: 'polyline',
              points: [
                { x: tb.x + tb.width, y: midY },
                { x: b.x, y: midY },
              ],
            },
            label: formatDistanceLabel(d, tokens),
          });
        }

        // Disjoint vertical gap
        if (tb.y >= b.y + b.height) {
          const d = tb.y - (b.y + b.height);
          overlays.push({
            id: `dist-by-${fromRect.nodeId}`,
            tone: 'measurement',
            shape: {
              kind: 'polyline',
              points: [
                { x: midX, y: b.y + b.height },
                { x: midX, y: tb.y },
              ],
            },
            label: formatDistanceLabel(d, tokens),
          });
        } else if (b.y >= tb.y + tb.height) {
          const d = b.y - (tb.y + tb.height);
          overlays.push({
            id: `dist-ty-${fromRect.nodeId}`,
            tone: 'measurement',
            shape: {
              kind: 'polyline',
              points: [
                { x: midX, y: tb.y + tb.height },
                { x: midX, y: b.y },
              ],
            },
            label: formatDistanceLabel(d, tokens),
          });
        }

        // Enclosing box (`to` wraps `from`): measure all 4 inset distances!
        if (
          tb.x <= b.x &&
          tb.y <= b.y &&
          tb.x + tb.width >= b.x + b.width &&
          tb.y + tb.height >= b.y + b.height
        ) {
          const topD = b.y - tb.y;
          const botD = tb.y + tb.height - (b.y + b.height);
          const leftD = b.x - tb.x;
          const rightD = tb.x + tb.width - (b.x + b.width);
          if (topD > 0) {
            overlays.push({
              id: `inset-t-${fromRect.nodeId}`,
              tone: 'measurement',
              shape: { kind: 'polyline', points: [{ x: midX, y: tb.y }, { x: midX, y: b.y }] },
              label: formatDistanceLabel(topD, tokens),
            });
          }
          if (botD > 0) {
            overlays.push({
              id: `inset-b-${fromRect.nodeId}`,
              tone: 'measurement',
              shape: {
                kind: 'polyline',
                points: [{ x: midX, y: b.y + b.height }, { x: midX, y: tb.y + tb.height }],
              },
              label: formatDistanceLabel(botD, tokens),
            });
          }
          if (leftD > 0) {
            overlays.push({
              id: `inset-l-${fromRect.nodeId}`,
              tone: 'measurement',
              shape: { kind: 'polyline', points: [{ x: tb.x, y: midY }, { x: b.x, y: midY }] },
              label: formatDistanceLabel(leftD, tokens),
            });
          }
          if (rightD > 0) {
            overlays.push({
              id: `inset-r-${fromRect.nodeId}`,
              tone: 'measurement',
              shape: {
                kind: 'polyline',
                points: [{ x: b.x + b.width, y: midY }, { x: tb.x + tb.width, y: midY }],
              },
              label: formatDistanceLabel(rightD, tokens),
            });
          }
        }
      }

      return overlays;
    },

    async resolveDropTargets(request): Promise<DropTarget[]> {
      const surface = resolveSurface(request.surfaceId);
      if (!surface) return [];

      const rootEl = surface.getRootElement();
      if (!rootEl || typeof rootEl.querySelectorAll !== 'function') return [];

      const { rootRect, scaleX, scaleY } = getSurfaceScale(rootEl);
      const revision = request.documentRevision;
      const targets: DropTarget[] = [];

      // 1. Check live comment-anchor slot drop zones first (highest priority!)
      const doc = surface.getDocument();
      const slotAnchors = surface.listSlotAnchors();
      for (const anchor of slotAnchors) {
        const slotName = anchor.name || 'children';
        const box = computeSlotAnchorBox(anchor, doc, rootRect, scaleX, scaleY);
        if (!pointInBox(request.point, box)) continue;

        const ownerEl =
          (anchor.parentElement.closest?.('[data-pc-source-id]') as HTMLElement | null) ??
          anchor.parentElement;
        const ownerRef: NodeRef = {
          targetId: 'html',
          surfaceId: request.surfaceId,
          mountPath: [],
          runtimeId: ownerEl.getAttribute('data-pc-node-id') ?? anchor.virtId,
          virtId: anchor.ownerVirtId ?? ownerEl.getAttribute('data-pc-virt-id') ?? anchor.virtId,
          sourceId: ownerEl.getAttribute('data-pc-source-id') ?? undefined,
          slotName,
          slotState: anchor.state,
        };
        const zone: DropZoneSpec = {
          id: `slot:${anchor.virtId}:${slotName}`,
          owner: ownerRef,
          slot: slotName,
          targetId: 'html',
          acceptsTargets: ['html'],
          acceptsChildMounts: true,
        };
        const compat = evaluateDropCompatibility(request.source, zone, opts.registry);
        targets.push({
          id: zone.id,
          label: `Drop into slot "${slotName}"`,
          surfaceId: request.surfaceId,
          revision,
          zone,
          placement: { kind: 'inside', owner: ownerRef, slot: slotName },
          overlays: [
            {
              id: `drop-slot-${zone.id}`,
              tone: 'slot',
              shape: { kind: 'rect', box },
              label: compat.ok
                ? compat.mode === 'mount'
                  ? `Mount in slot: ${slotName}`
                  : `Drop in slot: ${slotName}`
                : compat.reason,
              dashed: true,
            },
          ],
          acceptance: compat.ok
            ? {
                status: 'accepted',
                composition: compat.mode,
                commitToken: `html-slot:${revision}:${ownerRef.sourceId ?? ownerRef.runtimeId}:${slotName}`,
              }
            : { status: 'rejected', reason: compat.reason },
        });
      }

      if (targets.length > 0) return targets;

      // 2. Container element insertion (flex/grid directional beam or empty container drop)
      const hit = await this.hitTest({
        requestId: request.requestId,
        surfaceId: request.surfaceId,
        point: request.point,
        intent: 'hover',
      });
      if (hit.target) {
        const el = rootEl.querySelector(
          `[data-pc-node-id="${hit.target.ref.runtimeId}"]`,
        ) as HTMLElement | null;
        if (el) {
          const box = elementToSurfaceBox(el, rootRect, scaleX, scaleY);
          const ownerRef = hit.target.ref;
          const zone: DropZoneSpec = {
            id: `el:${ownerRef.runtimeId}`,
            owner: ownerRef,
            targetId: 'html',
            acceptsTargets: ['html'],
            acceptsChildMounts: true,
          };
          const compat = evaluateDropCompatibility(request.source, zone, opts.registry);

          // Determine flex direction & nearest child for a crisp before/after beam
          const win = rootEl.ownerDocument?.defaultView;
          const cs = win?.getComputedStyle?.(el);
          const isRow = cs?.display?.includes('flex') && cs.flexDirection.startsWith('row');

          let placement: DropTarget['placement'] = { kind: 'inside', owner: ownerRef };
          let beamOverlay: OverlayPrimitive = {
            id: `drop-inside-${ownerRef.runtimeId}`,
            tone: 'drop',
            shape: { kind: 'rect', box },
            label: compat.ok
              ? compat.mode === 'mount'
                ? `Mount inside ${hit.target.label}`
                : `Insert inside ${hit.target.label}`
              : compat.reason,
          };

          const childEls = Array.from(el.children).filter(
            (c): c is HTMLElement =>
              c instanceof HTMLElement && Boolean(c.getAttribute('data-pc-source-id')),
          );
          if (childEls.length > 0 && compat.ok) {
            let bestChild = childEls[0]!;
            let bestDist = Number.POSITIVE_INFINITY;
            let bestSide: 'before' | 'after' = 'after';
            let bestBox = elementToSurfaceBox(bestChild, rootRect, scaleX, scaleY);

            for (const ch of childEls) {
              const cb = elementToSurfaceBox(ch, rootRect, scaleX, scaleY);
              const center = isRow ? cb.x + cb.width / 2 : cb.y + cb.height / 2;
              const cursor = isRow ? request.point.x : request.point.y;
              const dist = Math.abs(cursor - center);
              if (dist < bestDist) {
                bestDist = dist;
                bestChild = ch;
                bestBox = cb;
                bestSide = cursor < center ? 'before' : 'after';
              }
            }
            const sibSourceId = bestChild.getAttribute('data-pc-source-id');
            if (sibSourceId) {
              placement = { kind: bestSide, owner: ownerRef, siblingSourceId: sibSourceId };
              beamOverlay = {
                id: `drop-beam-${sibSourceId}-${bestSide}`,
                tone: 'drop',
                shape: {
                  kind: 'polyline',
                  points: isRow
                    ? [
                        { x: bestSide === 'before' ? bestBox.x : bestBox.x + bestBox.width, y: bestBox.y },
                        {
                          x: bestSide === 'before' ? bestBox.x : bestBox.x + bestBox.width,
                          y: bestBox.y + bestBox.height,
                        },
                      ]
                    : [
                        { x: bestBox.x, y: bestSide === 'before' ? bestBox.y : bestBox.y + bestBox.height },
                        {
                          x: bestBox.x + bestBox.width,
                          y: bestSide === 'before' ? bestBox.y : bestBox.y + bestBox.height,
                        },
                      ],
                },
                label: `${bestSide === 'before' ? 'Before' : 'After'} ${bestChild.getAttribute('data-pc-name') ?? bestChild.tagName.toLowerCase()}`,
              };
            }
          }

          targets.push({
            id: zone.id,
            label: beamOverlay.label ?? `Insert into ${hit.target.label}`,
            surfaceId: request.surfaceId,
            revision,
            zone,
            placement,
            overlays: [beamOverlay],
            acceptance: compat.ok
              ? {
                  status: 'accepted',
                  composition: compat.mode,
                  commitToken: `html-el:${revision}:${ownerRef.sourceId ?? ownerRef.runtimeId}`,
                }
              : { status: 'rejected', reason: compat.reason },
          });
          return targets;
        }
      }

      // 3. Empty canvas drop -> instantiate component as a new artboard frame at cursor!
      const canvasOwner: NodeRef = {
        targetId: 'html',
        surfaceId: request.surfaceId,
        mountPath: [],
        runtimeId: 'canvas-root',
      };
      const canvasZone: DropZoneSpec = {
        id: 'canvas-root',
        owner: canvasOwner,
        targetId: 'html',
        acceptsTargets: ['html'],
        acceptsChildMounts: true,
      };
      const compat = evaluateDropCompatibility(request.source, canvasZone, opts.registry);
      return [
        {
          id: 'canvas-root',
          label: `Place ${request.source.name} on canvas`,
          surfaceId: request.surfaceId,
          revision,
          zone: canvasZone,
          placement: { kind: 'spatial', point: request.point },
          overlays: [
            {
              id: 'drop-canvas-frame',
              tone: 'drop',
              shape: {
                kind: 'rect',
                box: { x: request.point.x - 140, y: request.point.y - 48, width: 280, height: 96 },
              },
              label: compat.ok ? `Place ${request.source.name}` : compat.reason,
              dashed: true,
            },
          ],
          acceptance: compat.ok
            ? {
                status: 'accepted',
                composition: compat.mode,
                commitToken: `html-canvas:${revision}:${Math.round(request.point.x)},${Math.round(request.point.y)}`,
              }
            : { status: 'rejected', reason: compat.reason },
        },
      ];
    },
  };
}
