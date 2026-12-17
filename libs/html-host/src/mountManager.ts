// Target-agnostic live child mount manager for `HtmlPatchSurface`.
// Zero engine-specific branches: coordinates any registered `RenderEnginePlugin` via
// `CompiledMountArtifact`, `BindingSource`, `VariantPin`, canonical `MountControl`, and
// the page-global `GpuBudgetManager`.

import {
  globalGpuBudget,
  releaseWebGlContext,
  type BindingSource,
  type CompiledMountArtifact,
  type GpuBudgetManager,
  type MountControl,
  type MountSizing,
  type RenderEngineRegistry,
  type StageHost,
  type VariantPin,
} from '@dotwork/stage-protocol';

export interface LiveChildMount {
  virtId: string;
  nodeId: string;
  target: string;
  componentName: string;
  sourceFile: string;
  lookupKey: string;
  container: HTMLElement;
  host: StageHost | null;
  params: Record<string, unknown>;
  variants: Record<string, boolean>;
  bindings: Record<string, BindingSource>;
  pins: Record<string, VariantPin>;
  lastPushedValues: Map<string, string>;
  frozenPosterEl?: HTMLImageElement | null;
  resizeObserver?: ResizeObserver | null;
  intersectionObserver?: IntersectionObserver | null;
  isVisible?: boolean;
  disposeBudget?: (() => void) | null;
  mediaCleanup?: (() => void) | null;
}

export interface MountSpec {
  virtId: string;
  nodeId: string;
  target: string;
  componentName: string;
  sourceFile: string;
  params: Record<string, unknown>;
  variants: Record<string, boolean>;
  bindings?: Record<string, BindingSource>;
  pins?: Record<string, VariantPin>;
}

function byteHex(n: number): string {
  return Math.max(0, Math.min(255, Math.round(n)))
    .toString(16)
    .padStart(2, '0');
}

/**
 * Normalize CSS color strings (`#rgb`, `#rgba`, `#rrggbb`, `#rrggbbaa`, `rgb()`, `rgba()`)
 * while preserving non-opaque alpha (`#rrggbbaa`). Non-color values pass through unchanged.
 */
export function normalizeCssColorPreservingAlpha(raw: unknown): unknown {
  if (typeof raw !== 'string') return raw;
  const s = raw.trim();
  const lower = s.toLowerCase();
  let m = /^#([0-9a-f]{3})$/.exec(lower);
  if (m) {
    return `#${[...m[1]!].map((c) => c + c).join('')}`;
  }
  m = /^#([0-9a-f]{4})$/.exec(lower);
  if (m) {
    const exp = [...m[1]!].map((c) => c + c).join('');
    return exp.endsWith('ff') ? `#${exp.slice(0, 6)}` : `#${exp}`;
  }
  m = /^#([0-9a-f]{6})([0-9a-f]{2})?$/.exec(lower);
  if (m) {
    const a = m[2];
    return !a || a === 'ff' ? `#${m[1]}` : `#${m[1]}${a}`;
  }
  m = /^rgba?\(\s*([\d.]+)(%?)[,\s]+([\d.]+)(%?)[,\s]+([\d.]+)(%?)(?:\s*[,/]\s*([\d.]+)(%?))?\s*\)$/.exec(
    lower,
  );
  if (m) {
    const ch = (v: string, pct: string) => (pct ? (Number(v) / 100) * 255 : Number(v));
    const r = byteHex(ch(m[1]!, m[2]!));
    const g = byteHex(ch(m[3]!, m[4]!));
    const b = byteHex(ch(m[5]!, m[6]!));
    if (m[7] !== undefined) {
      const aNum = m[8] ? Number(m[7]) / 100 : Number(m[7]);
      const aByte = Math.max(0, Math.min(255, Math.round(aNum * 255)));
      if (aByte < 255) return `#${r}${g}${b}${byteHex(aByte)}`;
    }
    return `#${r}${g}${b}`;
  }
  return raw;
}

/**
 * Pure declarative sizing rule keyed solely off a compiled component's `MountInterface.sizing`.
 * Guarantees zero stretched pixels: responsive components render 1:1 to the container box, while
 * fixed-aspect and fixed-size components lock their backing ratio and fit via `contain`/`cover`.
 */
export function resolveSurfaceForSizing(
  containerWidth: number,
  containerHeight: number,
  dpr: number,
  sizing?: MountSizing | null,
): { width: number; height: number; backingScale: number; objectFit: 'fill' | 'contain' | 'cover' } {
  const w = Math.max(1, Math.round(containerWidth));
  const h = Math.max(1, Math.round(containerHeight));
  const backingScale = Math.max(1, Math.min(2, dpr || 1));
  if (!sizing || sizing.mode === 'responsive') {
    return {
      width: Math.max(Math.round(sizing?.minWidth ?? 1), w),
      height: Math.max(Math.round(sizing?.minHeight ?? 1), h),
      backingScale,
      objectFit: 'fill',
    };
  }
  if (sizing.mode === 'fixedSize') {
    return {
      width: Math.max(1, Math.round(sizing.width)),
      height: Math.max(1, Math.round(sizing.height)),
      backingScale,
      objectFit: sizing.fit === 'cover' ? 'cover' : 'contain',
    };
  }
  // `fixedAspect`: compute an exact aspect-preserving backing buffer fitting the container.
  const aspect = Number.isFinite(sizing.aspect) && sizing.aspect > 0 ? sizing.aspect : w / h;
  const fit = sizing.fit === 'cover' ? 'cover' : 'contain';
  const containerAspect = w / h;
  const targetW =
    (fit === 'cover' ? containerAspect > aspect : containerAspect < aspect)
      ? w
      : Math.max(1, Math.round(h * aspect));
  const targetH =
    (fit === 'cover' ? containerAspect > aspect : containerAspect < aspect)
      ? Math.max(1, Math.round(w / aspect))
      : h;
  return { width: targetW, height: targetH, backingScale, objectFit: fit };
}

function lookupKeyOf(sourceFile: string, componentName: string): string {
  return `${sourceFile}::${componentName}`;
}

export class HtmlMountManager {
  private readonly doc: Document;
  private readonly registry: RenderEngineRegistry;
  private readonly budget: GpuBudgetManager;
  private readonly mountsByVirtId = new Map<string, LiveChildMount>();
  private readonly mountsByElement = new Map<HTMLElement, LiveChildMount>();
  private readonly artifacts = new Map<string, CompiledMountArtifact>();
  private activeDocVariants: string[] = [];
  private activeScopeVirtId: string | null = null;
  private renderMode: 'design' | 'preview' = 'design';
  private currentZoom = 1;
  private globalPlaying = true;

  constructor(opts: {
    doc: Document;
    registry: RenderEngineRegistry;
    budget?: GpuBudgetManager;
    initialArtifacts?: Record<string, CompiledMountArtifact>;
  }) {
    this.doc = opts.doc;
    this.registry = opts.registry;
    this.budget = opts.budget ?? globalGpuBudget;
    if (opts.initialArtifacts) {
      for (const [k, v] of Object.entries(opts.initialArtifacts)) {
        this.artifacts.set(k, v);
      }
    }
  }

  get size(): number {
    return this.mountsByVirtId.size;
  }

  getByElement(el: HTMLElement): LiveChildMount | undefined {
    return this.mountsByElement.get(el);
  }

  getByVirtId(virtId: string): LiveChildMount | undefined {
    return this.mountsByVirtId.get(virtId);
  }

  getMountsByElementMap(): Map<HTMLElement, LiveChildMount> {
    return this.mountsByElement;
  }

  getArtifact(sourceFile: string, componentName: string): CompiledMountArtifact | undefined {
    return this.artifacts.get(lookupKeyOf(sourceFile, componentName));
  }

  values(): IterableIterator<LiveChildMount> {
    return this.mountsByVirtId.values();
  }

  /**
   * Update active drilled-in mount scope so the focused child receives maximum GPU priority
   * and is thawed immediately if it was previously frozen.
   */
  setActiveScope(virtId: string | null): void {
    const prev = this.activeScopeVirtId;
    this.activeScopeVirtId = virtId;
    if (prev && prev !== virtId && this.mountsByVirtId.has(prev)) {
      void this.budget.touch(prev, { priority: 10 });
    }
    if (virtId && this.mountsByVirtId.has(virtId)) {
      void this.budget.touch(virtId, { priority: 100, visible: true });
    }
  }

  /** Forward Studio Design/Preview mode transitions to all live mounted child hosts. */
  setMode(mode: 'design' | 'preview'): void {
    this.renderMode = mode;
    for (const mount of this.mountsByVirtId.values()) {
      mount.host?.send({ kind: 'setMode', mode });
    }
  }

  /** Forward play/pause transport commands to all live mounted child hosts (respecting off-screen culling). */
  setPlaying(playing: boolean): void {
    this.globalPlaying = playing;
    for (const mount of this.mountsByVirtId.values()) {
      const effectivePlaying = playing && mount.isVisible !== false;
      mount.host?.send({ kind: 'setPlaying', playing: effectivePlaying });
    }
  }

  /** Forward simulation reset to all live mounted child hosts. */
  resetSim(): void {
    for (const mount of this.mountsByVirtId.values()) {
      mount.host?.send({ kind: 'resetSim' });
    }
  }

  /**
   * Store / update precompiled cross-target artifacts and push updated payloads in-place
   * to every matching live mount instance without tearing down WebGL contexts!
   */
  updateMountedArtifacts(delta: Record<string, CompiledMountArtifact>): void {
    for (const [key, artifact] of Object.entries(delta)) {
      this.artifacts.set(key, artifact);
      for (const mount of this.mountsByVirtId.values()) {
        if (mount.lookupKey === key) {
          if (mount.host) {
            mount.host.send({ kind: 'applyPayload', payload: artifact.payload });
            const localW = mount.container.clientWidth || mount.container.offsetWidth || 0;
            const localH = mount.container.clientHeight || mount.container.offsetHeight || 0;
            const rect = localW > 0 && localH > 0 ? null : mount.container.getBoundingClientRect?.();
            const w = localW > 0 ? localW : (rect?.width ?? 0);
            const h = localH > 0 ? localH : (rect?.height ?? 0);
            if (w > 0 && h > 0) {
              this.pushSurfaceSizing(mount, w, h);
            }
            this.pushResolvedBindings(mount);
          } else {
            // Re-try mounting if plugin is now available
            this.attachHostToMount(mount, artifact);
          }
        }
      }
    }
  }

  setDocVariants(variants: string[]): void {
    this.activeDocVariants = [...variants];
    this.resampleAllTokens();
  }

  setZoom(zoom: number): void {
    const safeZoom = Number.isFinite(zoom) && zoom > 0 ? zoom : 1;
    this.currentZoom = safeZoom;
    for (const mount of this.mountsByVirtId.values()) {
      mount.host?.send({ kind: 'setViewport', zoom: safeZoom });
    }
  }

  resampleAllTokens(): void {
    for (const mount of this.mountsByVirtId.values()) {
      this.pushResolvedBindings(mount);
    }
  }

  /**
   * Mount (or adopt) a child target engine inside `mountEl`, keyed by stable instance `virtId`.
   */
  mount(mountEl: HTMLElement, spec: MountSpec): LiveChildMount {
    // Clean up any stale instance with the same virtId before remounting.
    const existing = this.mountsByVirtId.get(spec.virtId);
    if (existing) {
      this.disposeMount(existing);
    }

    const lookupKey = lookupKeyOf(spec.sourceFile, spec.componentName);
    const artifact = this.artifacts.get(lookupKey);

    const mount: LiveChildMount = {
      virtId: spec.virtId,
      nodeId: spec.nodeId,
      target: spec.target,
      componentName: spec.componentName,
      sourceFile: spec.sourceFile,
      lookupKey,
      container: mountEl,
      host: null,
      params: { ...(spec.params ?? {}) },
      variants: { ...(spec.variants ?? {}) },
      bindings: { ...(spec.bindings ?? {}) },
      pins: { ...(spec.pins ?? {}) },
      lastPushedValues: new Map<string, string>(),
    };

    this.mountsByVirtId.set(spec.virtId, mount);
    this.mountsByElement.set(mountEl, mount);

    const isWrapperMount = mountEl.getAttribute?.('data-dw-wrapper') === 'true';

    // Apply low-specificity intrinsic aspect-ratio fallback ONLY for standalone (non-wrapper)
    // mounts where CSS / parent layout hasn't given an explicit box; wrapper mounts let their
    // `.pc` CSS class (`display: inline-flex`, intrinsic wrapped-HTML height, `overflow: visible`
    // for shader bleed) govern layout cleanly.
    if (!mountEl.style.boxSizing) {
      mountEl.style.boxSizing = 'border-box';
    }
    if (!mountEl.style.position) {
      mountEl.style.position = 'relative';
    }
    if (!isWrapperMount) {
      if (!mountEl.style.display) {
        mountEl.style.display = 'block';
      }
      if (!mountEl.style.width) {
        mountEl.style.width = '100%';
      }
      if (!mountEl.style.overflow) {
        mountEl.style.overflow = 'hidden';
      }
      const pluginCaps = artifact?.capabilities ?? this.registry.get(spec.target)?.capabilities;
      const intrinsicAspect = pluginCaps?.composition?.intrinsicAspect;
      const localH = mountEl.offsetHeight || mountEl.clientHeight || 0;
      const measuredH = localH > 0 ? localH : mountEl.getBoundingClientRect().height;
      const cs = mountEl.ownerDocument?.defaultView?.getComputedStyle?.(mountEl);
      const hasExplicitHeight = Boolean(
        mountEl.style.height ||
          (measuredH >= 4 && cs && cs.height && cs.height !== 'auto' && cs.height !== '0px'),
      );
      if (intrinsicAspect && Number.isFinite(intrinsicAspect) && intrinsicAspect > 0) {
        if (!mountEl.style.aspectRatio && !hasExplicitHeight) {
          mountEl.style.aspectRatio = String(intrinsicAspect);
        }
      } else if (!mountEl.style.minHeight && !hasExplicitHeight) {
        mountEl.style.minHeight = '80px';
      }
    }

    this.attachHostToMount(mount, artifact);
    this.setupObservers(mount);
    return mount;
  }

  /**
   * Update a live mount's call-site args/bindings/pins in-place without tearing down its WebGL context.
   */
  updateMount(
    el: HTMLElement,
    update: {
      params: Record<string, unknown>;
      variants: Record<string, boolean>;
      bindings?: Record<string, BindingSource>;
      pins?: Record<string, VariantPin>;
    },
  ): void {
    const live = this.mountsByElement.get(el);
    if (!live) return;
    live.params = { ...(update.params ?? {}) };
    live.variants = { ...(update.variants ?? {}) };
    if (update.bindings) {
      live.bindings = { ...update.bindings };
    }
    if (update.pins) {
      live.pins = { ...update.pins };
    }
    this.pushResolvedBindings(live);
    if (live.host) {
      live.host.send({ kind: 'setVariants', variants: live.variants });
    }
  }

  /**
   * Capture every mounted child frame at one shared deterministic clock `time`
   * (or use its cached frozen bitmap when frozen under GPU budget pressure).
   */
  async captureAllMountFrames(opts?: { time?: number }): Promise<Map<string, string>> {
    const frames = new Map<string, string>();
    const entries = Array.from(this.mountsByVirtId.values());
    await Promise.all(
      entries.map(async (mount) => {
        if (this.budget.isFrozen(mount.virtId)) {
          const poster = this.budget.getFrozenPoster(mount.virtId);
          if (poster) {
            frames.set(mount.virtId, poster);
            return;
          }
        }
        if (mount.host?.captureFrame) {
          try {
            const cap = await mount.host.captureFrame({
              format: 'png',
              time: opts?.time,
            } as { width?: number; height?: number; format?: 'png' | 'webp' | 'svg'; time?: number });
            if (cap?.dataUrl) {
              frames.set(mount.virtId, cap.dataUrl);
              return;
            }
          } catch {
            // Fall through to direct canvas snapshot
          }
        }
        const canvas = mount.container.querySelector?.('canvas') as HTMLCanvasElement | null;
        if (canvas && canvas.width > 0 && canvas.height > 0 && typeof canvas.toDataURL === 'function') {
          try {
            frames.set(mount.virtId, canvas.toDataURL('image/png'));
          } catch {
            // Ignore tainted/unreadable canvas in test environments
          }
        }
      }),
    );
    return frames;
  }

  disposeInSubtree(root: HTMLElement): void {
    for (const mount of Array.from(this.mountsByVirtId.values())) {
      if (
        mount.container === root ||
        (typeof root.contains === 'function' && root.contains(mount.container))
      ) {
        this.disposeMount(mount);
      }
    }
  }

  disposeAll(): void {
    for (const mount of Array.from(this.mountsByVirtId.values())) {
      this.disposeMount(mount);
    }
    this.mountsByVirtId.clear();
    this.mountsByElement.clear();
  }

  private attachHostToMount(mount: LiveChildMount, artifact?: CompiledMountArtifact): void {
    const resolvedParams = this.resolveParamsForMount(mount, artifact);
    const childHost = this.registry.createHost(mount.target, {
      initialPayload: artifact?.payload,
      mount: {
        instanceVirtId: mount.virtId,
        artifactKey: artifact?.artifactKey,
        componentName: mount.componentName,
        sourceFile: mount.sourceFile,
        params: resolvedParams,
        variants: mount.variants,
        bindings: mount.bindings,
        pins: mount.pins,
        compiledPayload: artifact?.payload,
        interface: artifact?.interface,
      },
    });
    mount.host = childHost;

    if (childHost?.authoring?.attachSurfaceElement) {
      childHost.authoring.attachSurfaceElement(mount.virtId, mount.container);
    } else if (childHost?.authoring?.attachCanvasElement) {
      const canvas = this.doc.createElement('canvas');
      canvas.style.width = '100%';
      canvas.style.height = '100%';
      canvas.style.display = 'block';
      mount.container.appendChild(canvas);
      childHost.authoring.attachCanvasElement(mount.virtId, canvas);
    } else if (!childHost) {
      // Wrapper mounts preserve real semantic HTML children even when the exotic skin is unavailable!
      if (mount.container.getAttribute?.('data-dw-wrapper') === 'true') {
        return;
      }
      mount.container.style.display = 'flex';
      mount.container.style.alignItems = 'center';
      mount.container.style.justifyContent = 'center';
      mount.container.style.minHeight = '120px';
      mount.container.style.borderRadius = '10px';
      mount.container.style.background =
        'radial-gradient(circle at 30% 30%, rgba(82, 255, 216, 0.22), rgba(24, 16, 40, 0.9))';
      mount.container.style.border = '1px solid rgba(255,255,255,0.14)';
      mount.container.style.color = '#e6f7f2';
      mount.container.style.fontSize = '12px';
      mount.container.style.fontFamily = 'ui-monospace, SFMono-Regular, monospace';
      mount.container.textContent = `${mount.componentName} · ${mount.target}`;
      return;
    }

    if (this.renderMode === 'preview') {
      childHost?.send({ kind: 'setMode', mode: 'preview' });
    }
    if (this.currentZoom !== 1) {
      childHost?.send({ kind: 'setViewport', zoom: this.currentZoom });
    }

    // Record initial params already delivered via `ctx.mount.params` so we don't redundantly re-push unchanged values.
    mount.lastPushedValues.clear();
    for (const [k, v] of Object.entries(resolvedParams)) {
      mount.lastPushedValues.set(k, JSON.stringify(v));
    }
    // Push role-typed or scene bindings immediately so roles & initial scenes sync cleanly on mount.
    if (
      artifact?.interface?.params?.some(
        (p) => typeof p.constraints?.['role'] === 'string' || p.name === 'scene' || p.bind === 'scene',
      ) ||
      'scene' in resolvedParams
    ) {
      mount.lastPushedValues.clear();
      this.pushResolvedBindings(mount);
    }

    // Register GPU-backed mounts with the page-global GPU budget registry (capability-driven!).
    const caps = artifact?.capabilities ?? this.registry.get(mount.target)?.capabilities;
    const isGpuMount =
      caps?.surfaceKind === 'canvas' || caps?.previewPolicy?.cost === 'gpu';
    if (isGpuMount) {
      const usesSharedPool = Boolean(caps?.supportsMultiSurface);
      mount.disposeBudget = this.budget.register({
        id: mount.virtId,
        targetId: mount.target,
        sharedPool: usesSharedPool,
        priority: this.activeScopeVirtId === mount.virtId ? 100 : 10,
        visible: true,
        onFreeze: async () => {
          let poster: string | null = null;
          if (mount.host?.captureFrame) {
            const cap = await mount.host.captureFrame({ format: 'png' });
            poster = cap?.dataUrl ?? null;
          }
          // Guard against disposal or remount while async captureFrame was in flight
          if (this.mountsByElement.get(mount.container) !== mount) {
            return null;
          }
          const canvas = mount.container.querySelector?.('canvas') as HTMLCanvasElement | null;
          if (!poster && canvas && canvas.width > 0 && canvas.height > 0) {
            try {
              poster = canvas.toDataURL('image/png');
            } catch {
              poster = null;
            }
          }
          if (poster && typeof this.doc.createElement === 'function') {
            let img = mount.frozenPosterEl;
            if (!img) {
              img = this.doc.createElement('img');
              img.setAttribute('data-pc-frozen-poster', '1');
              img.style.position = 'absolute';
              img.style.inset = '0';
              img.style.width = '100%';
              img.style.height = '100%';
              img.style.objectFit = 'cover';
              img.style.pointerEvents = 'none';
              img.style.borderRadius = 'inherit';
              mount.container.appendChild(img);
              mount.frozenPosterEl = img;
            }
            img.src = poster;
            img.style.opacity = '1';
          }
          if (canvas) {
            releaseWebGlContext(canvas);
          }
          mount.host?.send({ kind: 'applyControl', control: { kind: 'playing', playing: false } });
          return poster;
        },
        onThaw: () => {
          if (mount.host?.authoring?.attachSurfaceElement) {
            mount.host.authoring.attachSurfaceElement(mount.virtId, mount.container);
            const latestArt = this.artifacts.get(mount.lookupKey);
            if (latestArt?.payload) {
              mount.host.send({ kind: 'applyPayload', payload: latestArt.payload });
            }
            this.pushResolvedBindings(mount);
          }
          mount.host?.send({ kind: 'applyControl', control: { kind: 'playing', playing: true } });
          if (mount.frozenPosterEl) {
            mount.frozenPosterEl.remove();
            mount.frozenPosterEl = null;
          }
        },
      });
    }
  }

  private pushSurfaceSizing(mount: LiveChildMount, width: number, height: number): void {
    if (width <= 0 || height <= 0 || !mount.host) return;
    const win = this.doc.defaultView;
    const artifact = this.artifacts.get(mount.lookupKey);
    const resolved = resolveSurfaceForSizing(
      width,
      height,
      win?.devicePixelRatio || 1,
      artifact?.interface?.sizing,
    );
    const canvas = mount.container.querySelector?.('canvas') as HTMLCanvasElement | null;
    if (canvas && canvas.style) {
      canvas.style.objectFit = resolved.objectFit;
    }
    mount.host.send({
      kind: 'applyControl',
      control: {
        kind: 'surface',
        surface: {
          width: resolved.width,
          height: resolved.height,
          backingScale: resolved.backingScale,
        },
      },
    });
  }

  private setupObservers(mount: LiveChildMount): void {
    const win = this.doc.defaultView;
    const localW = mount.container.clientWidth || mount.container.offsetWidth || 0;
    const localH = mount.container.clientHeight || mount.container.offsetHeight || 0;
    const initialRect = localW > 0 && localH > 0 ? null : mount.container.getBoundingClientRect?.();
    const initW = localW > 0 ? localW : (initialRect?.width ?? 0);
    const initH = localH > 0 ? localH : (initialRect?.height ?? 0);
    if (initW > 0 && initH > 0) {
      this.pushSurfaceSizing(mount, initW, initH);
    }
    if (typeof win?.ResizeObserver === 'function') {
      const ro = new win.ResizeObserver((entries) => {
        const entry = entries[0];
        if (!entry) return;
        const { width, height } = entry.contentRect;
        if (width > 0 && height > 0) {
          this.pushSurfaceSizing(mount, width, height);
          this.pushResolvedBindings(mount);
        }
      });
      ro.observe(mount.container);
      mount.resizeObserver = ro;
    }
    if (typeof win?.IntersectionObserver === 'function') {
      const io = new win.IntersectionObserver(
        (entries) => {
          const entry = entries[entries.length - 1];
          if (!entry) return;
          const visible = entry.isIntersecting;
          if (mount.isVisible === visible) return;
          mount.isVisible = visible;
          this.budget.markVisible(mount.virtId, visible);
          mount.host?.send({ kind: 'setPlaying', playing: visible && this.globalPlaying });
        },
        { rootMargin: '120px' },
      );
      io.observe(mount.container);
      mount.intersectionObserver = io;
    }
    if (typeof win?.matchMedia === 'function') {
      const mq = win.matchMedia('(prefers-color-scheme: dark)');
      const onChange = () => this.pushResolvedBindings(mount);
      if (typeof mq.addEventListener === 'function') {
        mq.addEventListener('change', onChange);
        mount.mediaCleanup = () => mq.removeEventListener('change', onChange);
      }
    }
  }

  /**
   * Resolve a single `BindingSource` for `mount` using per-mount `getComputedStyle(mountEl)`
   * (so `:host`, `@media`, `@container`, and `[data-pc-variant]` all resolve accurately per mount!).
   */
  private resolveBindingValue(
    mount: LiveChildMount,
    binding: BindingSource,
    artifact?: CompiledMountArtifact,
  ): unknown {
    if (binding.kind === 'literal') {
      return normalizeCssColorPreservingAlpha(binding.value);
    }
    if (binding.kind === 'hostProp') {
      return normalizeCssColorPreservingAlpha(binding.fallback);
    }
    // `binding.kind === 'token'`
    const win = this.doc.defaultView;
    if (win && typeof win.getComputedStyle === 'function') {
      try {
        const cssVar = binding.id.startsWith('--') ? binding.id : `--${binding.id}`;
        const raw = win.getComputedStyle(mount.container).getPropertyValue(cssVar).trim();
        if (raw) {
          return normalizeCssColorPreservingAlpha(raw);
        }
      } catch {
        // Ignore in headless mock DOMs
      }
    }
    // Fallback to compiled `tokenMatrix` for active canonical doc variants, then base defaults.
    if (artifact?.tokenMatrix) {
      for (const variantId of this.activeDocVariants) {
        const hit = artifact.tokenMatrix[variantId]?.[binding.id];
        if (hit !== undefined) {
          return normalizeCssColorPreservingAlpha(hit);
        }
      }
      const baseHit = artifact.tokenMatrix['']?.[binding.id];
      if (baseHit !== undefined) {
        return normalizeCssColorPreservingAlpha(baseHit);
      }
    }
    return normalizeCssColorPreservingAlpha(binding.fallback);
  }

  private resolveParamsForMount(
    mount: LiveChildMount,
    artifact?: CompiledMountArtifact,
  ): Record<string, unknown> {
    const out: Record<string, unknown> = { ...mount.params };
    for (const [key, binding] of Object.entries(mount.bindings)) {
      out[key] = this.resolveBindingValue(mount, binding, artifact);
    }
    return out;
  }

  private resolvePreviewValue(
    mount: LiveChildMount,
    rawValue: unknown,
    artifact?: CompiledMountArtifact,
  ): unknown {
    if (typeof rawValue === 'string') {
      const m = /^var\(\s*([a-zA-Z0-9_.-]+)\s*\)$/.exec(rawValue.trim());
      if (m) {
        const ref = m[1]!;
        const hyphenated = ref.replace(/\./g, '-');
        const leaf = ref.includes('.') ? ref.split('.').pop()! : ref;
        const win = this.doc.defaultView;
        if (win && typeof win.getComputedStyle === 'function') {
          try {
            const cs = win.getComputedStyle(mount.container);
            for (const cand of [hyphenated, leaf]) {
              const raw = cs.getPropertyValue(`--${cand}`).trim();
              if (raw) return normalizeCssColorPreservingAlpha(raw);
            }
          } catch {
            // ignore in headless mock DOMs
          }
        }
        if (artifact?.tokenMatrix) {
          for (const variantId of [...this.activeDocVariants, '']) {
            const row = artifact.tokenMatrix[variantId];
            if (!row) continue;
            for (const cand of [hyphenated, leaf, ref]) {
              if (row[cand] !== undefined) return normalizeCssColorPreservingAlpha(row[cand]);
            }
          }
        }
      }
      return normalizeCssColorPreservingAlpha(rawValue);
    }
    return rawValue;
  }

  private pushSingleParam(
    mount: LiveChildMount,
    name: string,
    value: unknown,
    paramSpecMap: Map<string, NonNullable<NonNullable<CompiledMountArtifact['interface']>['params']>[number]>,
  ): boolean {
    if (!mount.host) return false;
    const sig = JSON.stringify(value);
    if (mount.lastPushedValues.get(name) === sig) return true;
    mount.lastPushedValues.set(name, sig);
    const spec = paramSpecMap.get(name);
    const roleName =
      spec?.constraints && typeof spec.constraints['role'] === 'string'
        ? (spec.constraints['role'] as string)
        : null;
    const targetId = spec?.bind ?? name;
    if (roleName && typeof value === 'string') {
      const ctrl: MountControl = { kind: 'role', role: roleName, colour: value };
      mount.host.send({ kind: 'applyControl', control: ctrl });
    } else if ((name === 'scene' || targetId === 'scene') && typeof value === 'string') {
      const ctrl: MountControl = { kind: 'scene', id: value };
      mount.host.send({ kind: 'applyControl', control: ctrl });
    } else {
      const ctrl: MountControl = { kind: 'param', id: targetId, value };
      mount.host.send({ kind: 'applyControl', control: ctrl });
      mount.host.authoring?.setParam?.(targetId, value);
    }
    return true;
  }

  /**
   * 0ms live preview of a single call-site arg on a mounted child engine (addressed by
   * `virtId`, `nodeId`, or `data-pc-source-id`), pushing canonical `MountControl` straight
   * into the live child WebGL/WGSL host without waiting for `.pc` AST persistence.
   */
  previewMountParam(targetId: string | null | undefined, paramName: string, rawValue: unknown): boolean {
    if (!targetId) return false;
    const outerId = targetId.includes('::') ? targetId.split('::')[0]! : targetId;
    let mount: LiveChildMount | undefined = this.mountsByVirtId.get(outerId);
    if (!mount) {
      for (const candidate of this.mountsByVirtId.values()) {
        if (
          candidate.nodeId === outerId ||
          candidate.container.getAttribute?.('data-pc-source-id') === outerId ||
          candidate.container.getAttribute?.('data-pc-virt-id') === outerId
        ) {
          mount = candidate;
          break;
        }
      }
    }
    if (!mount?.host) return false;
    const artifact = this.artifacts.get(mount.lookupKey);
    const paramSpecMap = new Map((artifact?.interface?.params ?? []).map((p) => [p.name, p]));
    const resolved = this.resolvePreviewValue(mount, rawValue, artifact);
    return this.pushSingleParam(mount, paramName, resolved, paramSpecMap);
  }

  /**
   * 0ms live preview of an enclosing HTML component `prop` fanned out to every mounted child
   * engine whose `BindingSource` references `{ kind: 'hostProp', prop: propName }`.
   */
  previewHostProp(propName: string, rawValue: unknown): boolean {
    let handled = false;
    for (const mount of this.mountsByVirtId.values()) {
      if (!mount.host) continue;
      const artifact = this.artifacts.get(mount.lookupKey);
      const paramSpecMap = new Map((artifact?.interface?.params ?? []).map((p) => [p.name, p]));
      for (const [paramKey, binding] of Object.entries(mount.bindings)) {
        if (binding.kind === 'hostProp' && binding.prop === propName) {
          const resolved = this.resolvePreviewValue(mount, rawValue, artifact);
          if (this.pushSingleParam(mount, paramKey, resolved, paramSpecMap)) {
            handled = true;
          }
        }
      }
    }
    return handled;
  }

  private pushResolvedBindings(mount: LiveChildMount): void {
    if (!mount.host) return;
    const artifact = this.artifacts.get(mount.lookupKey);
    const ifaceParams = artifact?.interface?.params ?? [];
    const paramSpecMap = new Map(ifaceParams.map((p) => [p.name, p]));

    const resolved = this.resolveParamsForMount(mount, artifact);
    for (const [name, value] of Object.entries(resolved)) {
      this.pushSingleParam(mount, name, value, paramSpecMap);
    }
  }

  private disposeMount(mount: LiveChildMount): void {
    mount.disposeBudget?.();
    mount.disposeBudget = null;
    mount.resizeObserver?.disconnect();
    mount.resizeObserver = null;
    mount.intersectionObserver?.disconnect();
    mount.intersectionObserver = null;
    mount.mediaCleanup?.();
    mount.mediaCleanup = null;
    mount.frozenPosterEl?.remove();
    mount.frozenPosterEl = null;
    mount.host?.dispose();
    mount.host = null;
    this.mountsByVirtId.delete(mount.virtId);
    this.mountsByElement.delete(mount.container);
  }
}
