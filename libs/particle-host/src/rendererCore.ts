// Encapsulated production rendering engine core over @dotwork/particle-shapes.
// Works identically on HTMLCanvasElement (main thread) AND OffscreenCanvas (Web Worker).
// Zero studio vocabulary: speaks ONLY BookDocument, Scene, RenderStyle, Playback, Rects, Capture.

import {
  bookOf,
  createShow,
  dotsAt,
  madeBefore,
  PLAIN,
  strokePainter,
  type CompiledBook,
  type ShowHandle,
} from '@dotwork/particle-shapes';
import type { Box } from './geom.ts';
import type {
  BookBackplate,
  BookDocument,
  BookHold,
  InspectorControlValue,
  RenderedEntity,
  RendererCommand,
  RendererFact,
  RenderStyle,
  Swatch,
  VariantItem,
} from './protocol.ts';
import { DEFAULT_STYLE_KNOBS } from './protocol.ts';
import { DEFAULT_PALETTE } from './palette.ts';
import { resolveRenderStyle } from './style.ts';
import { createParticleBehaviorBridge } from './behaviorBridge.ts';
import {
  describeBookInterface,
  evaluateDriverBindings,
  mergeDriverSpecs,
  resolveCueTransition,
  type DriverBindingMap,
} from './affordances.ts';
import {
  buildStoryboardTimeline,
  storyboardTickForProgress,
} from './storyboard.ts';
import {
  DEFAULT_PARTICLE_TRANSITION,
  applyParticleTransitionControlValue,
  buildParticleTransitionManner,
  buildParticleTransitionSection,
  cloneParticleTransition,
  compileBookEntityTransitions,
  getParticleTransitionStroke,
  sanitizeEntitiesForCompile,
  sanitizeHoldsForCompile,
  type ParticleTransitionConfig,
} from './transitions.ts';
export { buildParticleTransitionManner } from './transitions.ts';

export type PaintingResolver = (name: string) => unknown;

export type RendererCoreOptions = {
  emit: (fact: RendererFact) => void;
  resolvePainting?: PaintingResolver;
  useGpuCard?: boolean;
  /** Suppress core's own playtest/inspector emission when wrapped by a multi-surface AuthoringHost. */
  suppressSnapshots?: boolean;
  onCompiled?: (info: {
    compiled: CompiledBook;
    book: BookDocument;
    sceneIndex: number;
    style: RenderStyle;
    entities: RenderedEntity[];
    backplates: Array<Record<string, unknown>>;
  }) => void;
  onTick?: (tick: number) => void;
};

function prettyName(id: string): string {
  return String(id || '')
    .replace(/^sk_/, '')
    .replace(/_/g, ' ')
    .replace(/\b\w/g, (c) => c.toUpperCase());
}

function primaryColorOf(
  entityId: string,
  hold: BookHold,
  book: BookDocument,
  paintingNamed: PaintingResolver,
): string {
  const ent = (book.entities?.[entityId] ?? {}) as Record<string, unknown>;
  if (Array.isArray(hold.palette) && hold.palette.length > 0) {
    return String(hold.palette[Math.floor(hold.palette.length * 0.65)]);
  }
  if (Array.isArray(ent.palette) && ent.palette.length > 0) {
    return String(ent.palette[Math.floor(ent.palette.length * 0.65)]);
  }
  const forms = (ent.forms ?? {}) as Record<string, Record<string, unknown>>;
  const form = typeof hold.as === 'string' ? forms[hold.as] : forms.main ?? Object.values(forms)[0];
  if (form) {
    if (Array.isArray(form.palette) && form.palette.length > 0) {
      return String(form.palette[Math.floor(form.palette.length * 0.65)]);
    }
    const thread = form.thread as { palette?: string[] } | undefined;
    if (thread?.palette?.length) {
      return String(thread.palette[Math.floor(thread.palette.length * 0.65)]);
    }
    const pObj = form.painting as { colours?: string[]; palette?: string[] } | string | undefined;
    if (typeof pObj === 'string') {
      const resolved = paintingNamed(pObj) as { palette?: string[] } | null;
      if (resolved?.palette?.length) {
        return String(resolved.palette[Math.floor(resolved.palette.length * 0.65)]);
      }
    } else if (pObj && Array.isArray(pObj.colours) && pObj.colours.length > 0) {
      return String(pObj.colours[Math.floor(pObj.colours.length * 0.65)]);
    } else if (pObj && Array.isArray(pObj.palette) && pObj.palette.length > 0) {
      return String(pObj.palette[Math.floor(pObj.palette.length * 0.65)]);
    }
  }
  return '#e8c47a';
}

/** Compute a stable normalized [0..1] bounding box for an entity hold. */
export function computeEntityNormRect(id: string, hold: BookHold): Box {
  const isBackdrop = /sky|backdrop|background|night/i.test(id);
  if (isBackdrop) {
    return { x: 0.02, y: 0.02, width: 0.96, height: 0.96 };
  }
  const at: [number, number] = Array.isArray(hold.at) && hold.at.length >= 2
    ? [Number(hold.at[0]) || 0, Number(hold.at[1]) || 0]
    : [0, 0];
  const size = typeof hold.size === 'number' && Number.isFinite(hold.size) ? hold.size : 0.45;
  const cx = Math.max(0.06, Math.min(0.94, 0.5 + at[0] * 0.78));
  const cy = Math.max(0.08, Math.min(0.92, 0.5 + at[1] * 0.96));
  const w = Math.max(0.09, Math.min(0.75, size * 0.34));
  const h = Math.max(0.11, Math.min(0.78, size * 0.44));
  const x = Math.max(0.01, Math.min(1 - w - 0.01, cx - w / 2));
  const y = Math.max(0.01, Math.min(1 - h - 0.01, cy - h / 2));
  return { x, y, width: w, height: h };
}

function extractEntitiesAndRects(
  book: BookDocument,
  sceneIndex: number,
  paintingNamed: PaintingResolver,
): { entities: RenderedEntity[]; rects: Record<string, Box>; palette: Swatch[] } {
  const sc = book.scenes?.[Math.max(0, Math.min(sceneIndex, (book.scenes?.length || 1) - 1))];
  if (!sc?.holds) {
    return {
      entities: [],
      rects: {},
      palette: DEFAULT_PALETTE.map((c) => ({ hex: c.hex, name: c.name, entities: [] })),
    };
  }

  type RawNode = {
    id: string;
    parentId: string | null;
    entity: RenderedEntity;
  };
  const raw: RawNode[] = [];

  const collectHolds = (
    holdsMap: Record<string, BookHold>,
    treeParentId: string | null,
    parentAt: [number, number],
    parentSize: number,
  ) => {
    for (const [id, hold] of Object.entries(holdsMap)) {
      if (!hold || typeof hold !== 'object') continue;
      const entityKey = typeof hold.of === 'string' ? hold.of : id;
      const ent = (book.entities?.[entityKey] ?? {}) as Record<string, unknown>;
      const forms = (ent.forms ?? {}) as Record<string, Record<string, unknown>>;
      const form = typeof hold.as === 'string' ? forms[hold.as] : forms.main ?? Object.values(forms)[0];
      const localAt: [number, number] =
        Array.isArray(hold.at) && hold.at.length >= 2
          ? [Number(hold.at[0]) || 0, Number(hold.at[1]) || 0]
          : [0, 0];
      const localSize = typeof hold.size === 'number' && Number.isFinite(hold.size) ? hold.size : 1.0;
      const worldAt: [number, number] = treeParentId
        ? [parentAt[0] + localAt[0] * parentSize, parentAt[1] + localAt[1] * parentSize]
        : localAt;
      const worldSize = treeParentId ? localSize * parentSize : localSize;
      const isBackdrop = /sky|backdrop|background|night/i.test(id);
      const normRect = computeEntityNormRect(id, { ...hold, at: worldAt, size: worldSize });
      const body = form?.body as { shape?: string } | undefined;
      const parentId = treeParentId ?? (typeof hold.on === 'string' ? hold.on : null);
      const isPrimitive = Boolean(
        form?.thread ||
        (form?.painting && typeof form.painting === 'object') ||
        body?.shape === 'ball' ||
        /ripple|orb|sphere|thread/i.test(id),
      );

      raw.push({
        id,
        parentId,
        entity: {
          id,
          name: typeof ent.label === 'string' && ent.label.trim() ? ent.label.trim() : prettyName(id),
          color: primaryColorOf(entityKey, hold, book, paintingNamed),
          dots: typeof hold.dots === 'number' ? hold.dots : typeof ent.dots === 'number' ? ent.dots : 0,
          indent: 0,
          parentId,
          hasChildren: false,
          bodyShape: body?.shape ?? null,
          at: worldAt,
          size: worldSize,
          isBackdrop,
          renderMode: isPrimitive ? 'primitive' : 'particles',
          role: typeof ent.role === 'string' ? ent.role : undefined,
          depth: typeof hold.depth === 'number' ? hold.depth : 0,
          normRect,
        },
      });

      if (hold.children && typeof hold.children === 'object' && !Array.isArray(hold.children)) {
        collectHolds(hold.children, id, worldAt, worldSize);
      }
    }
  };

  collectHolds(sc.holds, null, [0, 0], 1);

  // Order arbitrary-depth children directly after their parent (supports both hold.children and hold.on)
  const byId = new Map(raw.map((r) => [r.id, r]));
  const childrenByParent = new Map<string, RawNode[]>();
  const roots: RawNode[] = [];
  for (const r of raw) {
    if (r.parentId && r.parentId !== r.id && byId.has(r.parentId)) {
      const list = childrenByParent.get(r.parentId) ?? [];
      list.push(r);
      childrenByParent.set(r.parentId, list);
    } else {
      roots.push(r);
    }
  }

  const entities: RenderedEntity[] = [];
  const visited = new Set<string>();
  const visit = (node: RawNode, depth: number) => {
    if (visited.has(node.id)) return;
    visited.add(node.id);
    const kids = childrenByParent.get(node.id) ?? [];
    entities.push({
      ...node.entity,
      indent: depth,
      parentId: depth > 0 ? node.parentId : null,
      hasChildren: kids.length > 0,
    });
    for (const child of kids) visit(child, depth + 1);
  };
  for (const r of roots) visit(r, 0);
  for (const r of raw) visit(r, 0);

  // Include painted multiplane backplates (sorted back-to-front) so Studio can select, solo, or toggle them too
  const backplateEntities: RenderedEntity[] = [];
  if (Array.isArray(book.backplates)) {
    const sortedBp = [...book.backplates].sort((a, b) => (b.depth ?? 0) - (a.depth ?? 0));
    for (const bp of sortedBp) {
      if (!bp || !bp.id || bp.visible === false || visited.has(bp.id)) continue;
      visited.add(bp.id);
      const b = Array.isArray(bp.bbox) && bp.bbox.length >= 4 ? bp.bbox : [0.02, 0.02, 0.98, 0.98];
      const normRect: Box = {
        x: Math.max(0.01, Math.min(0.95, b[0])),
        y: Math.max(0.01, Math.min(0.95, b[1])),
        width: Math.max(0.04, Math.min(0.98, b[2] - b[0])),
        height: Math.max(0.04, Math.min(0.98, b[3] - b[1])),
      };
      backplateEntities.push({
        id: bp.id,
        name: bp.label || prettyName(bp.id),
        color: bp.color || '#8ec5e8',
        dots: 0,
        indent: 0,
        parentId: null,
        hasChildren: false,
        bodyShape: null,
        at: [0, 0],
        size: bp.size || 1.12,
        isBackdrop: bp.role === 'sky' || bp.role === 'background' || /sky|backdrop|background/i.test(bp.id),
        renderMode: 'plane',
        role: bp.role || 'sky',
        depth: typeof bp.depth === 'number' ? bp.depth : 0.4,
        normRect,
      });
    }
  }
  const allEntities = [...backplateEntities, ...entities];

  const rects: Record<string, Box> = {};
  for (const e of allEntities) rects[e.id] = e.normRect;

  const palette: Swatch[] = DEFAULT_PALETTE.map((c) => ({
    hex: c.hex,
    name: c.name,
    entities: allEntities.filter((e) => e.color.toLowerCase() === c.hex.toLowerCase()).map((e) => e.id),
  }));

  return { entities: allEntities, rects, palette };
}

async function encodeCanvasJpeg(
  canvas: HTMLCanvasElement | OffscreenCanvas,
  width = 640,
  height = 400,
): Promise<string> {
  if (typeof OffscreenCanvas !== 'undefined' && canvas instanceof OffscreenCanvas) {
    const tmp = new OffscreenCanvas(width, height);
    const ctx = tmp.getContext('2d');
    if (!ctx) return '';
    ctx.drawImage(canvas, 0, 0, width, height);
    const blob = await tmp.convertToBlob({ type: 'image/jpeg', quality: 0.8 });
    const bytes = new Uint8Array(await blob.arrayBuffer());
    let bin = '';
    for (let i = 0; i < bytes.length; i++) bin += String.fromCharCode(bytes[i]);
    return `data:image/jpeg;base64,${btoa(bin)}`;
  }

  const domCanvas = canvas as HTMLCanvasElement;
  const tmp = document.createElement('canvas');
  tmp.width = width;
  tmp.height = height;
  const ctx = tmp.getContext('2d');
  if (!ctx) return '';
  ctx.drawImage(domCanvas, 0, 0, width, height);
  return tmp.toDataURL('image/jpeg', 0.8);
}

/** Measure tight percentile-trimmed [0..1] bounding boxes directly from compiled particle dot clouds. */
function measureCompiledEntityRects(
  built: CompiledBook | null,
  entities: RenderedEntity[],
  stageWidth: number,
  stageHeight: number,
): Record<string, Box> {
  const rects: Record<string, Box> = {};
  for (const e of entities) rects[e.id] = e.normRect;
  if (!built || built.count <= 0 || typeof built.entityId !== 'function') return rects;

  const pic = built.picture(0);
  const entArr = pic?.entity;
  if (!pic || !entArr || pic.n <= 0) return rects;

  const frame = pic.at(0);
  const xs = frame?.x;
  const ys = frame?.y;
  if (!xs || !ys) return rects;

  const idToName = new Map<number, string>();
  const nonBackdrops = new Set<string>();
  for (const e of entities) {
    if (e.isBackdrop) continue;
    idToName.set(built.entityId(e.id), e.id);
    nonBackdrops.add(e.id);
  }
  if (nonBackdrops.size === 0) return rects;

  const buckets = new Map<string, { xs: number[]; ys: number[] }>();
  for (const name of nonBackdrops) buckets.set(name, { xs: [], ys: [] });

  const w = Math.max(1, stageWidth);
  const h = Math.max(1, stageHeight);
  const unit = Math.min(w / 2.4, h / 1.8);
  const total = Math.min(pic.n, entArr.length, xs.length, ys.length);
  // Stride-sample up to ~12k dots so measurement takes < 1ms even on huge scenes
  const step = Math.max(1, Math.floor(total / 12000));

  for (let i = 0; i < total; i += step) {
    const name = idToName.get(entArr[i]);
    if (!name) continue;
    const x = xs[i];
    const y = ys[i];
    if (!Number.isFinite(x) || !Number.isFinite(y)) continue;
    const b = buckets.get(name)!;
    b.xs.push(0.5 + (x * unit) / w);
    b.ys.push(0.5 + (y * unit) / h);
  }

  for (const [name, b] of buckets.entries()) {
    if (b.xs.length < 8) continue;
    b.xs.sort((a, c) => a - c);
    b.ys.sort((a, c) => a - c);
    const lo = Math.floor(b.xs.length * 0.02);
    const hi = Math.max(lo, Math.min(b.xs.length - 1, Math.floor(b.xs.length * 0.98)));
    const pad = 0.015;
    const minX = Math.max(0.01, Math.min(0.95, b.xs[lo] - pad));
    const maxX = Math.max(minX + 0.06, Math.min(0.99, b.xs[hi] + pad));
    const minY = Math.max(0.01, Math.min(0.95, b.ys[lo] - pad));
    const maxY = Math.max(minY + 0.06, Math.min(0.99, b.ys[hi] + pad));
    rects[name] = { x: minX, y: minY, width: maxX - minX, height: maxY - minY };
  }

  return rects;
}

export function createRendererCore(
  canvas: HTMLCanvasElement | OffscreenCanvas,
  options: RendererCoreOptions,
) {
  const {
    emit,
    resolvePainting = () => null,
    useGpuCard = true,
    suppressSnapshots = false,
    onCompiled,
    onTick,
  } = options;
  const painter = strokePainter(canvas);

  let width = 1280;
  let height = 800;
  let dpr = 1;
  let book: BookDocument | null = null;
  let sceneIndex = 0;
  let style: RenderStyle = { look: 'brushed', knobs: { ...DEFAULT_STYLE_KNOBS } };
  let compiled: CompiledBook | null = null;
  let show: ShowHandle | null = null;
  let playing = true;
  let highlightIds: string[] | null = null;
  let tick = 0;
  let compileSeq = 0;
  let disposed = false;
  let rafHandle: number | null = null;
  let lastFrameMs = 0;
  let fpsAvg = 60;
  let statsCounter = 0;
  let transitionConfig: ParticleTransitionConfig = cloneParticleTransition(DEFAULT_PARTICLE_TRANSITION);
  const behaviorBridge = createParticleBehaviorBridge();
  let driverValues: Record<string, number> = { scroll: 0 };
  let runtimeDrivers: DriverBindingMap = {};
  let driverLookOverrides: Record<string, number> = {};
  let hostLookOverrides: Record<string, unknown> | null = null;
  let cueLookOverrides: Record<string, unknown> | null = null;

  function paintingNamed(name: string): unknown {
    const inline = (book as { paintings?: Record<string, unknown> } | null)?.paintings?.[name];
    if (inline) return inline;
    return resolvePainting(name);
  }

  function dropCompiled(target: CompiledBook | null) {
    if (!target || !useGpuCard) return;
    const card = painter.card as { drop?: (pic: unknown) => void } | undefined;
    if (typeof card?.drop === 'function') {
      for (let i = 0; i < target.count; i++) {
        card.drop(target.picture(i));
      }
    }
  }

  function composeEffectiveLook(): unknown {
    const rawBookLook = (book as { look?: unknown } | null)?.look;
    const baseObj =
      rawBookLook && typeof rawBookLook === 'object'
        ? { ...(rawBookLook as Record<string, unknown>) }
        : typeof rawBookLook === 'string'
          ? { preset: rawBookLook }
          : {};
    const hasExtra =
      Boolean(hostLookOverrides && Object.keys(hostLookOverrides).length > 0) ||
      Boolean(cueLookOverrides && Object.keys(cueLookOverrides).length > 0) ||
      Object.keys(driverLookOverrides).length > 0;
    if (!hasExtra) return rawBookLook;
    return {
      ...baseObj,
      ...(hostLookOverrides ?? {}),
      ...(cueLookOverrides ?? {}),
      ...driverLookOverrides,
    };
  }

  function applyStyle() {
    const resolved = resolveRenderStyle(style, composeEffectiveLook());
    painter.wear(resolved);
    painter.set('darkFrom', -0.15);
    painter.set('darkOver', 1.6);
    painter.set('darker', 0.32);
    painter.set('smaller', 0);
  }

  function syncDriverEvaluations(applyTimeScrub: boolean) {
    const specs = mergeDriverSpecs(book, runtimeDrivers);
    const evaluated = evaluateDriverBindings(driverValues, specs);
    driverLookOverrides = evaluated.lookOverrides;
    if (book) behaviorBridge.setScene(book, sceneIndex);
    behaviorBridge.setDriverDeltas(evaluated.entityTransforms);
    applyStyle();
    if (applyTimeScrub && evaluated.scrubTick !== null) {
      tick = evaluated.scrubTick;
    }
  }

  function applyHighlight() {
    const activeBackplates: BookBackplate[] = Array.isArray(book?.backplates) ? book.backplates : [];
    const hasHighlight = Boolean(highlightIds && highlightIds.length > 0);
    const hlSet = hasHighlight ? new Set(highlightIds!) : null;

    if (typeof painter.setBackplateState === 'function') {
      if (!hlSet || activeBackplates.length === 0) {
        painter.setBackplateState(null);
      } else {
        const bpState: Record<string, { dim: number }> = {};
        for (const bp of activeBackplates) {
          bpState[bp.id] = { dim: hlSet.has(bp.id) ? 1 : 0.18 };
        }
        painter.setBackplateState(bpState);
      }
    }

    if (typeof painter.focus !== 'function') return;
    if (!hlSet || !compiled || compiled.count <= 0) {
      painter.focus(null);
      return;
    }
    const pic = compiled.picture(0);
    const entArr = pic?.entity;
    if (!pic || !entArr || pic.n <= 0) {
      painter.focus(null);
      return;
    }
    const allowed = new Set<number>();
    for (const name of highlightIds!) {
      const idx = compiled.entityId(name);
      if (idx >= 0) allowed.add(idx);
    }
    const highlightedIsBackplateOnly =
      allowed.size === 0 && activeBackplates.some((bp) => hlSet.has(bp.id));
    if (allowed.size === 0 && !highlightedIsBackplateOnly) {
      painter.focus(null);
      return;
    }
    const mask = new Float32Array(pic.n);
    for (let i = 0; i < pic.n; i++) {
      mask[i] = allowed.has(entArr[i]) ? 1 : 0;
    }
    painter.focus(mask);
  }

  function applyShowDefaults(targetShow: ShowHandle) {
    const defaults: Record<string, unknown> = {
      ...PLAIN,
      ...buildParticleTransitionManner(transitionConfig),
      stroke: getParticleTransitionStroke(transitionConfig),
    };
    for (const k of Object.keys(defaults)) targetShow.set(k, defaults[k]);
  }

  function resizeCanvas(w: number, h: number, nextDpr: number) {
    width = Math.max(320, Math.round(w));
    height = Math.max(240, Math.round(h));
    // Cap backing store to ~2.35M pixels so Retina/5K displays stay silky 60fps with crisp painterly detail
    const pixelCapDpr = Math.sqrt(2_350_000 / Math.max(1, width * height));
    dpr = Math.max(1, Math.min(2, nextDpr || 1, pixelCapDpr));
    canvas.width = Math.round(width * dpr);
    canvas.height = Math.round(height * dpr);
    if (book) {
      const { entities } = extractEntitiesAndRects(book, sceneIndex, paintingNamed);
      const rects = measureCompiledEntityRects(compiled, entities, width, height);
      emit({ kind: 'rectsUpdated', rects });
    }
  }

  let storyboardActive = false;
  let storyboardScrubTick = 0;
  let storyboardTotalTicks = 0;
  let storyboardBookRef: CompiledBook | null = null;
  let storyboardAmbientShow: ShowHandle | null = null;
  let storyboardAmbientPage = -1;
  let storyboardAmbientTick = 0;

  function disposeStoryboardAmbientShow() {
    if (storyboardAmbientShow) {
      try {
        storyboardAmbientShow.letGo();
      } catch {
        // ignore
      }
      storyboardAmbientShow = null;
      storyboardAmbientPage = -1;
    }
  }

  function isStoryboardMidTransition(): boolean {
    if (!storyboardActive || !show || typeof show.turning !== 'function') return false;
    return Boolean(show.turning(storyboardScrubTick));
  }

  function exitStoryboardMode(resumeLoop = false) {
    if (!storyboardActive) return;
    storyboardActive = false;
    storyboardScrubTick = 0;
    storyboardBookRef = null;
    storyboardTotalTicks = 0;
    disposeStoryboardAmbientShow();
    tick = storyboardAmbientTick;
    if (compiled) {
      if (show) {
        try {
          show.letGo();
        } catch {
          // ignore
        }
      }
      show = createShow(compiled, {
        page: Math.max(0, Math.min(sceneIndex, compiled.count - 1)),
        ...(useGpuCard ? { strokes: painter.strokes } : {}),
      }) as ShowHandle;
      applyShowDefaults(show);
      applyStyle();
      applyHighlight();
      paintCurrent();
    }
    if (resumeLoop && playing && !calm) {
      lastFrameMs = 0;
      scheduleFrame();
    }
  }

  function scrubStoryboardProgress(progress: number) {
    if (!compiled) return;
    if (!storyboardActive || storyboardBookRef !== compiled) {
      disposeStoryboardAmbientShow();
      if (show) {
        try {
          show.letGo();
        } catch {
          // ignore
        }
      }
      const timeline = buildStoryboardTimeline({
        compiled,
        book,
        transitionConfig,
        ...(useGpuCard ? { strokes: painter.strokes } : {}),
      });
      show = timeline.show;
      storyboardTotalTicks = timeline.totalTicks;
      storyboardBookRef = compiled;
      storyboardActive = true;
      applyStyle();
      applyHighlight();
    }
    storyboardScrubTick = storyboardTickForProgress(progress, storyboardTotalTicks);
    const nextPage = typeof show?.page === 'function' ? show.page(storyboardScrubTick) : sceneIndex;
    if (Number.isInteger(nextPage) && nextPage >= 0 && nextPage < compiled.count) {
      sceneIndex = nextPage;
    }
    paintCurrent();
    if (isStoryboardMidTransition()) {
      stopLoop();
    } else if (playing && !calm) {
      scheduleFrame();
    }
  }

  function scheduleFrame() {
    if (disposed || !playing || (storyboardActive && isStoryboardMidTransition()) || !show) return;
    if (rafHandle !== null) return;
    const raf = globalThis.requestAnimationFrame;
    if (typeof raf === 'function') {
      rafHandle = raf(onFrame);
    }
  }

  function stopLoop() {
    if (rafHandle !== null) {
      const cancel = globalThis.cancelAnimationFrame;
      if (typeof cancel === 'function') cancel(rafHandle);
      rafHandle = null;
    }
  }

  function paintCurrent() {
    if (!show || disposed) return 0;
    let activeShow: ShowHandle = show;
    let renderTick = tick;
    if (storyboardActive && compiled) {
      const turning = typeof show.turning === 'function' ? show.turning(storyboardScrubTick) : null;
      if (turning) {
        activeShow = show;
        renderTick = storyboardScrubTick;
      } else {
        const settledPage = typeof show.page === 'function' ? show.page(storyboardScrubTick) : sceneIndex;
        const clampedPage = Math.max(0, Math.min(settledPage, compiled.count - 1));
        if (!storyboardAmbientShow || storyboardAmbientPage !== clampedPage) {
          disposeStoryboardAmbientShow();
          storyboardAmbientShow = createShow(compiled, {
            page: clampedPage,
            ...(useGpuCard ? { strokes: painter.strokes } : {}),
          }) as ShowHandle;
          applyShowDefaults(storyboardAmbientShow);
          storyboardAmbientPage = clampedPage;
        }
        activeShow = storyboardAmbientShow;
        renderTick = storyboardAmbientTick;
      }
    }
    const rawOut = activeShow.at(renderTick);
    const out =
      compiled && behaviorBridge.hasActiveTransforms()
        ? behaviorBridge.applyToFrame(rawOut, compiled, compiled.picture(sceneIndex)?.entity)
        : rawOut;
    painter.setClock?.(renderTick / 60);
    painter.paint(out);
    return Number(out?.n ?? out?.count ?? 0);
  }

  function onFrame(nowMs: number) {
    rafHandle = null;
    if (disposed || !playing || !show) return;
    if (storyboardActive && isStoryboardMidTransition()) return;
    if (lastFrameMs > 0) {
      const dt = Math.max(1, nowMs - lastFrameMs);
      fpsAvg = fpsAvg * 0.9 + (1000 / dt) * 0.1;
    }
    lastFrameMs = nowMs;
    if (storyboardActive) {
      storyboardAmbientTick += 1;
    } else {
      tick += 1;
    }
    const dotCount = paintCurrent();
    onTick?.(storyboardActive ? storyboardAmbientTick : tick);
    statsCounter += 1;
    if (statsCounter % 30 === 0) {
      emit({ kind: 'statsSampled', fps: Math.round(fpsAvg), dotCount });
    }
    scheduleFrame();
  }

  async function compileAndSwap(nextBook: BookDocument, nextScene: number) {
    const seq = ++compileSeq;
    book = nextBook;
    sceneIndex = Math.max(0, Math.min(nextScene, Math.max(0, (nextBook.scenes?.length || 1) - 1)));
    const sc = nextBook.scenes?.[sceneIndex];
    if (!sc) {
      emit({ kind: 'loadFailed', message: 'Book has no scenes to render.' });
      return;
    }

    const multiScene = (nextBook.scenes?.length ?? 0) > 1;

    const sanitizeScene = (s: BookDocument['scenes'][number] | undefined, fallbackName: string) => {
      const { id: _id, custom: _custom, change: _ch, ...rest } = (s ?? {}) as Record<string, unknown>;
      return {
        ...rest,
        name: (typeof s?.name === 'string' && s.name) || fallbackName,
        holds: sanitizeHoldsForCompile(s?.holds),
      };
    };

    const { change: _bookChange, name: bookName, ...bookRest } = nextBook as Record<string, unknown>;
    const compileBook: Record<string, unknown> = {
      ...bookRest,
      ...(typeof bookRest.title === 'string' && bookRest.title
        ? {}
        : typeof bookName === 'string' && bookName
          ? { title: bookName }
          : {}),
      entities: sanitizeEntitiesForCompile(nextBook.entities),
      evenDots: true,
      scenes: multiScene
        ? nextBook.scenes.map((s, i) => sanitizeScene(s, `scene-${i}`))
        : [sanitizeScene(sc, 'scene')],
    };
    delete compileBook.paintings;
    delete compileBook.backplates;
    delete compileBook.layeredManifest;
    delete compileBook.look;
    delete compileBook.cues;
    delete compileBook.drivers;
    delete compileBook.interface;
    delete compileBook.palette;
    delete compileBook.roleDefaults;
    delete compileBook.tokenBindings;
    delete compileBook.transparent;

    // Upload painted multiplane backplates (sky, distant mountains) before compiling particles
    const rawBackplates = Array.isArray(nextBook.backplates) ? nextBook.backplates : [];
    const gpuBackplates = rawBackplates
      .filter((bp) => bp && bp.pixels && (bp.width ?? 0) > 0 && (bp.height ?? 0) > 0)
      .map((bp) => ({
        id: bp.id,
        pixels: bp.pixels!,
        width: bp.width!,
        height: bp.height!,
        depth: bp.depth,
        size: bp.size,
        parallax: bp.parallax,
        parallaxDuration: bp.parallaxDuration,
        drift: bp.drift,
        wrap: bp.wrap,
        opacity: bp.opacity,
        visible: bp.visible !== false,
      }));
    painter.setBackplates?.(gpuBackplates.length > 0 ? gpuBackplates : null);

    try {
      emit({ kind: 'loadProgress', detail: 'Compiling particle simulation…', value: 0.72 });
      const budget = Math.round(dotsAt(width, height) * 1.25);
      const built = bookOf(
        { book: compileBook, paintingNamed },
        { rate: 60, budget },
      );

      let lastPct = -1;
      await madeBefore(
        built,
        (done: number, total: number) => {
          const frac = total > 0 ? done / total : 1;
          const pct = Math.round(frac * 20);
          if (pct !== lastPct) {
            lastPct = pct;
            emit({
              kind: 'loadProgress',
              detail: 'Uploading GPU particle sheets…',
              value: 0.76 + 0.18 * frac,
            });
          }
        },
        useGpuCard ? (picture) => { painter.card.of(picture); } : undefined,
      );

      if (seq !== compileSeq || disposed) {
        dropCompiled(built);
        return;
      }

      emit({ kind: 'loadProgress', detail: 'Painting first frame…', value: 0.96 });

      const prevCompiled = compiled;
      if (show) {
        try {
          show.letGo();
        } catch {
          // ignore cleanup error on superseded show
        }
      }
      if (prevCompiled && prevCompiled !== built) dropCompiled(prevCompiled);

      compiled = built;
      show = createShow(built, {
        page: multiScene ? Math.min(sceneIndex, built.count - 1) : 0,
        ...(useGpuCard ? { strokes: painter.strokes } : {}),
      }) as ShowHandle;
      applyStyle();
      applyShowDefaults(show);
      applyHighlight();

      const dotCount = paintCurrent();
      const { entities, palette } = extractEntitiesAndRects(nextBook, sceneIndex, paintingNamed);
      const rects = measureCompiledEntityRects(built, entities, width, height);
      const entitiesWithRects = entities.map((e) => ({ ...e, normRect: rects[e.id] ?? e.normRect }));
      onCompiled?.({
        compiled: built,
        book: nextBook,
        sceneIndex,
        style,
        entities: entitiesWithRects,
        backplates: gpuBackplates,
      });
      emit({ kind: 'bookLoaded', sceneIndex, entities: entitiesWithRects, rects, palette, dotCount });
      emitParticlePlaytest();
      if (playing) scheduleFrame();
    } catch (err) {
      const message = err instanceof Error ? err.message : String(err);
      emit({ kind: 'loadFailed', message });
    }
  }

  let calm = false;
  let driverScroll = 0;

  function applyTransitionControl(controlId: string, value: InspectorControlValue): boolean {
    if (!controlId.startsWith('particle.transition.')) return false;
    if (controlId === 'particle.transition.preview') {
      if (compiled && compiled.count > 1) {
        const fromIdx = sceneIndex > 0 ? sceneIndex - 1 : 1;
        if (show) {
          try {
            show.letGo();
          } catch {
            // ignore
          }
        }
        show = createShow(compiled, {
          page: fromIdx,
          ...(useGpuCard ? { strokes: painter.strokes } : {}),
        }) as ShowHandle;
        applyShowDefaults(show);
        const byEntity = compileBookEntityTransitions(book, compiled, fromIdx, sceneIndex);
        show.tap?.(sceneIndex, tick, {
          ...buildParticleTransitionManner(transitionConfig),
          ...(byEntity ? { byEntity } : {}),
        });
        paintCurrent();
        if (playing) scheduleFrame();
      }
      return true;
    }
    const next = applyParticleTransitionControlValue(transitionConfig, controlId, value);
    if (!next) return false;
    transitionConfig = next;
    if (show) applyShowDefaults(show);
    emitParticlePlaytest();
    return true;
  }

  function emitParticlePlaytest() {
    if (suppressSnapshots) return;
    const scenes = (book?.scenes ?? []).map((sc, idx) => ({
      id: String(idx),
      label: sc?.name || `Scene ${idx + 1}`,
    }));
    const variants: VariantItem[] = scenes.map((sc, idx) => ({
      id: sc.id,
      label: sc.label,
      lifecycle: 'builtIn',
      active: idx === sceneIndex,
    }));
    emit({
      kind: 'inspectorUpdated',
      sections: compiled && compiled.count > 1 ? [buildParticleTransitionSection(transitionConfig)] : [],
    });
    const iface = describeBookInterface(book, driverValues, runtimeDrivers, null);
    emit({
      kind: 'playtestSynced',
      playtest: {
        scenes,
        activeSceneIndex: sceneIndex,
        cues: iface.cues.map((c) => ({ id: c.id, label: c.label })),
        drivers: iface.drivers.map((d) => ({ id: d.id, label: d.label, value: d.value })),
        calm,
        supportsCutout: false,
        supportsExportBundle: false,
        variants,
        candidates: [],
        previewCandidateId: null,
      },
    });
  }

  async function encodeCanvasPng(target: HTMLCanvasElement | OffscreenCanvas): Promise<string> {
    if ('toDataURL' in target && typeof target.toDataURL === 'function') {
      return target.toDataURL('image/png');
    }
    if ('convertToBlob' in target && typeof target.convertToBlob === 'function') {
      const blob = await target.convertToBlob({ type: 'image/png' });
      const buf = new Uint8Array(await blob.arrayBuffer());
      let bin = '';
      for (let i = 0; i < buf.length; i++) bin += String.fromCharCode(buf[i]);
      return `data:image/png;base64,${btoa(bin)}`;
    }
    return '';
  }

  async function handleCaptureOutput(requestId: string, format: 'png') {
    if (disposed) {
      emit({ kind: 'exportFailed', requestId, message: 'Renderer is disposed.' });
      return;
    }
    try {
      if (show) paintCurrent();
      const dataUrl = await encodeCanvasPng(canvas);
      emit({ kind: 'outputCaptured', requestId, format, dataUrl });
    } catch (err) {
      emit({
        kind: 'exportFailed',
        requestId,
        message: err instanceof Error ? err.message : 'Failed to capture PNG output.',
      });
    }
  }

  async function handleCaptureFrames(requestId: string, times: number[]) {
    if (!show || disposed) {
      emit({ kind: 'framesCaptured', requestId, frames: [] });
      return;
    }
    const baseTick = tick;
    const frames: string[] = [];
    try {
      for (const sec of times) {
        const targetTick = baseTick + Math.round(sec * 60);
        painter.setClock?.(targetTick / 60);
        painter.paint(show.at(targetTick));
        const url = await encodeCanvasJpeg(canvas, 640, 400);
        frames.push(url);
      }
      painter.setClock?.(baseTick / 60);
      painter.paint(show.at(baseTick));
    } catch {
      // emit whatever frames succeeded
    }
    emit({ kind: 'framesCaptured', requestId, frames });
  }

  function handleCommand(cmd: RendererCommand) {
    if (disposed) return;
    switch (cmd.kind) {
      case 'mount':
      case 'resize':
        resizeCanvas(cmd.width, cmd.height, cmd.dpr);
        return;
      case 'setBook':
        if (cmd.style) style = cmd.style;
        void compileAndSwap(cmd.book, cmd.sceneIndex ?? 0);
        return;
      case 'setScene':
        if (book) void compileAndSwap(book, cmd.sceneIndex);
        return;
      case 'setStyle':
        style = cmd.style;
        applyStyle();
        paintCurrent();
        return;
      case 'setHighlight':
        highlightIds = cmd.entityIds && cmd.entityIds.length > 0 ? [...cmd.entityIds] : null;
        applyHighlight();
        paintCurrent();
        return;
      case 'setPlaying':
        playing = cmd.playing;
        if (playing) {
          exitStoryboardMode(false);
        }
        if (playing && !storyboardActive) {
          lastFrameMs = 0;
          scheduleFrame();
        } else {
          stopLoop();
        }
        return;
      case 'seek':
        if (storyboardActive) {
          storyboardAmbientTick = Math.max(0, Math.round(cmd.timeSeconds * 60));
        } else {
          tick = Math.max(0, Math.round(cmd.timeSeconds * 60));
        }
        paintCurrent();
        return;
      case 'captureFrames':
        void handleCaptureFrames(cmd.requestId, cmd.times);
        return;
      case 'goToScene': {
        exitStoryboardMode(false);
        if (!compiled || !show) return;
        const targetIdx = Math.max(0, Math.min(cmd.sceneIndex, compiled.count - 1));
        const byEntity = compileBookEntityTransitions(book, compiled, sceneIndex, targetIdx);
        const manner = {
          ...buildParticleTransitionManner(transitionConfig, cmd.durationSecs),
          ...(byEntity ? { byEntity } : {}),
        };
        if (typeof show.tap === 'function') {
          show.tap(targetIdx, tick, manner);
        }
        sceneIndex = targetIdx;
        paintCurrent();
        emit({ kind: 'cueFired', cueId: `scene:${targetIdx}`, source: 'manual' });
        emitParticlePlaytest();
        return;
      }
      case 'goToVariant': {
        if (!compiled || !show) return;
        const parsed = Number(cmd.variantId);
        const byName = (book?.scenes ?? []).findIndex((s) => s?.name === cmd.variantId);
        const targetIdx =
          Number.isInteger(parsed) && parsed >= 0 && parsed < compiled.count
            ? parsed
            : byName >= 0
              ? byName
              : -1;
        if (targetIdx < 0) return;
        const byEntity = compileBookEntityTransitions(book, compiled, sceneIndex, targetIdx);
        const manner = {
          ...buildParticleTransitionManner(transitionConfig, cmd.durationSecs),
          ...(byEntity ? { byEntity } : {}),
        };
        if (typeof show.tap === 'function') {
          show.tap(targetIdx, tick, manner);
        }
        sceneIndex = targetIdx;
        paintCurrent();
        emit({ kind: 'cueFired', cueId: `scene:${targetIdx}`, source: 'manual' });
        emitParticlePlaytest();
        return;
      }
      case 'setControl':
        applyTransitionControl(cmd.controlId, cmd.value);
        return;
      case 'transitionState': {
        if (!compiled || !show || !book || typeof show.tap !== 'function') return;
        const resolved = resolveCueTransition(book, sceneIndex, {
          holds: cmd.holds,
          after: cmd.after,
          manner: cmd.manner,
          durationSecs: cmd.durationSecs,
        });
        if (!resolved?.statePatch) return;
        let named: Record<string, unknown> = {};
        if (resolved.manner && typeof compiled.manner === 'function') {
          try {
            named = compiled.manner(resolved.manner) ?? {};
          } catch {
            named = {};
          }
        }
        const manner = {
          ...buildParticleTransitionManner(transitionConfig, resolved.durationSecs),
          ...named,
        };
        show.tap(resolved.statePatch, tick, manner);
        paintCurrent();
        emitParticlePlaytest();
        return;
      }
      case 'fireCue': {
        const resolved = resolveCueTransition(book, sceneIndex, cmd.cueId);
        if (resolved && compiled && show) {
          if (resolved.look) {
            cueLookOverrides = { ...(cueLookOverrides ?? {}), ...resolved.look };
            applyStyle();
          }
          let named: Record<string, unknown> = {};
          if (resolved.manner && typeof compiled.manner === 'function') {
            try {
              named = compiled.manner(resolved.manner) ?? {};
            } catch {
              named = {};
            }
          }
          const manner = {
            ...buildParticleTransitionManner(transitionConfig, resolved.durationSecs),
            ...named,
          };
          if (resolved.statePatch && typeof show.tap === 'function') {
            show.tap(resolved.statePatch, tick, manner);
          } else if (typeof resolved.sceneIndex === 'number' && typeof show.tap === 'function') {
            show.tap(resolved.sceneIndex, tick, manner);
            sceneIndex = resolved.sceneIndex;
          }
          paintCurrent();
          emitParticlePlaytest();
        } else {
          tick += 8;
          paintCurrent();
        }
        emit({ kind: 'cueFired', cueId: cmd.cueId, source: 'manual' });
        return;
      }
      case 'setDriver': {
        const numVal =
          typeof cmd.value === 'boolean'
            ? cmd.value
              ? 1
              : 0
            : typeof cmd.value === 'number' && Number.isFinite(cmd.value)
              ? cmd.value
              : null;
        if (numVal === null) return;
        const prev = driverValues[cmd.driver] ?? 0;
        driverValues = { ...driverValues, [cmd.driver]: numVal };
        if (cmd.driver === 'storyboard') {
          driverScroll = Math.max(0, Math.min(1, numVal));
          scrubStoryboardProgress(numVal);
          if ((prev < 0.5 && numVal >= 0.5) || (prev >= 0.5 && numVal < 0.5)) {
            emit({ kind: 'cueFired', cueId: 'midpoint', source: 'crossing' });
          }
          emitParticlePlaytest();
          return;
        }
        if (cmd.driver === 'scroll') driverScroll = Math.max(0, Math.min(1, numVal));
        syncDriverEvaluations(true);
        paintCurrent();
        if (cmd.driver === 'scroll' && ((prev < 0.5 && numVal >= 0.5) || (prev >= 0.5 && numVal < 0.5))) {
          emit({ kind: 'cueFired', cueId: 'midpoint', source: 'crossing' });
        }
        emitParticlePlaytest();
        return;
      }
      case 'bindDriver': {
        const existing = runtimeDrivers[cmd.driver];
        runtimeDrivers = {
          ...runtimeDrivers,
          [cmd.driver]: {
            label: cmd.label ?? existing?.label ?? cmd.driver,
            kind: existing?.kind ?? 'number',
            default: cmd.defaultValue ?? existing?.default ?? 0,
            min: existing?.min ?? 0,
            max: existing?.max ?? 1,
            bindings: [...(existing?.bindings ?? []), cmd.binding],
          },
        };
        if (driverValues[cmd.driver] === undefined) {
          driverValues = { ...driverValues, [cmd.driver]: cmd.defaultValue ?? 0 };
        }
        syncDriverEvaluations(false);
        paintCurrent();
        emitParticlePlaytest();
        return;
      }
      case 'clearDriverBindings': {
        if (runtimeDrivers[cmd.driver]) {
          const next = { ...runtimeDrivers };
          delete next[cmd.driver];
          runtimeDrivers = next;
        }
        syncDriverEvaluations(false);
        paintCurrent();
        emitParticlePlaytest();
        return;
      }
      case 'setLookOverrides': {
        hostLookOverrides = cmd.overrides ? { ...cmd.overrides } : null;
        applyStyle();
        paintCurrent();
        emitParticlePlaytest();
        return;
      }
      case 'setCalm':
        calm = Boolean(cmd.calm);
        if (calm) {
          stopLoop();
        } else if (playing) {
          lastFrameMs = 0;
          scheduleFrame();
        }
        emitParticlePlaytest();
        return;
      case 'resetSim': {
        if (!compiled) return;
        if (show) {
          try {
            show.letGo();
          } catch {
            // ignore
          }
        }
        tick = 0;
        driverScroll = 0;
        driverValues = { scroll: 0 };
        cueLookOverrides = null;
        behaviorBridge.reset();
        syncDriverEvaluations(false);
        show = createShow(compiled, {
          page: Math.max(0, Math.min(sceneIndex, compiled.count - 1)),
          ...(useGpuCard ? { strokes: painter.strokes } : {}),
        }) as ShowHandle;
        applyStyle();
        applyShowDefaults(show);
        applyHighlight();
        paintCurrent();
        emitParticlePlaytest();
        if (playing && !calm) {
          lastFrameMs = 0;
          scheduleFrame();
        }
        return;
      }
      case 'captureOutput':
        void handleCaptureOutput(cmd.requestId, cmd.format);
        return;
      case 'dispose':
        disposed = true;
        stopLoop();
        disposeStoryboardAmbientShow();
        if (show) {
          try {
            show.letGo();
          } catch {
            // ignore
          }
          show = null;
        }
        dropCompiled(compiled);
        compiled = null;
        painter.dispose?.();
        return;
    }
  }

  return {
    handleCommand,
    applyTransitionControl,
    getState() {
      return {
        compiled,
        book,
        sceneIndex,
        style,
        transitionConfig,
        tick,
        playing,
        calm,
        driverScroll,
        width,
        height,
        dpr,
      };
    },
  };
}
