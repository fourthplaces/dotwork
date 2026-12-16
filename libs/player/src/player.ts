// The DotworkPlayer core: loads a `.dotwork`, picks its engine, runs the frame loop, and exposes every
// control the host API promises. One player = one bundle = one engine session. The engine is loaded
// lazily through a standard dynamic `import()` the first time a bundle of that kind plays.

import {
  createBehaviorRunner,
  type BehaviorCommand,
  type BehaviorRunner,
} from '@dotwork/code-runtime';
import { engineKind, guardValue, resolveInterface } from './bundle.ts';
import { Timeline, type Control } from './clock.ts';
import { LoadedDotwork, openDotwork, type OpenOptions, type PosterInfo } from './container.ts';
import { applyStyle, backingSize, fitBox, mmPerPx, parseAspect, posterStyle } from './layout.ts';
import { isCssVarColor, resolveCssColor } from './scroll.ts';
import type {
  CalmSetting, CaptureOptions, CueEvent, DotworkConfigShape, DotworkSource,
  DriverInput, DriverSubscribable, Fit, ParamInput, PlayerInterface, PlayerSnapshot,
  PlayerStateEvent, PreloadPolicy, RenderedFrame, RollMode, ScriptTrustPolicy, SlotInput,
  TransitionInput,
} from './types.ts';
import { DotworkError } from './types.ts';
import type { CreateEngine, Engine, EngineEvent, EngineSession, FrameSize } from './engines/types.ts';

type Listener<T> = (event: T) => void;

export interface PlayerOptions {
  fit?: Fit;
  aspect?: number | string | null;
  calm?: CalmSetting;
  playing?: boolean;
  preload?: PreloadPolicy;
  maxDpr?: number;
  physicalScale?: number | 'auto';
  readerWasm?: unknown;
  signal?: AbortSignal;
  /** Custom `fetch` for loading bundles and chunks (e.g. in tests or SSR). */
  fetch?: typeof globalThis.fetch;
  /** Seconds of timeline to keep for `renderFrameAt`; `null` keeps all. */
  history?: number | null;
  /** Pause rendering automatically when the element scrolls offscreen (default `true`). */
  pauseWhenOffscreen?: boolean;
  /** Optional debug/inspector hook: stop after rendering the named pass. */
  stopAtPass?: string | null;
  /** Opt into alpha-transparent canvas compositing (for layering over CSS or another engine). */
  transparent?: boolean;
  /**
   * Trust policy for optional executable `behavior.js` bundled inside a `.dotwork` ZIP.
   * Defaults to `{ mode: 'refuse' }` (matching Swift `DotworkScriptTrustPolicy`).
   */
  scriptTrustPolicy?: ScriptTrustPolicy;
}

export interface DotworkPlayer<T extends DotworkConfigShape = DotworkConfigShape> {
  /** Resolves when the bundle's manifest is read and checked; rejects on a bad bundle. */
  readonly ready: Promise<PlayerInterface>;
  /** Resolves when the first frame is drawn (the engine is loaded and running). */
  readonly mounted: Promise<void>;
  readonly interface: PlayerInterface | null;
  readonly loaded: LoadedDotwork | null;
  readonly poster: PosterInfo | null;
  /** Active rendering backend (`'webgpu' | 'webgl2' | 'canvas2d' | 'web-frame'`). */
  readonly backend: string | null;
  readonly disposed: boolean;

  // Controls
  setParam(id: string, value: ParamInput): void;
  setRole(role: string, color: string): void;
  setSlot(id: string, value: SlotInput): void;
  goToScene(id: string, transition?: TransitionInput | null): void;
  setState(node: string, layer: string, state: string): void;
  fireCue(id: string): void;
  setDriver(id: string, value: DriverInput): void;
  roll(seed: string, mode?: RollMode): void;
  highlight(ids: string[] | null): void;

  // Lifecycle
  setPlaying(playing: boolean): void;
  setCalm(calm: CalmSetting): void;
  setFit(fit: Fit): void;
  setStopAtPass(passId: string | null): void;
  /** Re-sample CSS custom-property theme roles from computed styles (for container/variant changes). */
  refreshTheme(): void;
  requestFrame(): void;
  resize(): void;
  getSnapshot(): PlayerSnapshot;
  renderFrameAt(time: number, width: number, height: number, dpr?: number): Promise<RenderedFrame>;
  capture(opts?: CaptureOptions): Promise<Blob>;
  dispose(): void;

  // Events
  on(event: 'cue', listener: Listener<CueEvent>): () => void;
  on(event: 'scene', listener: Listener<PlayerStateEvent>): () => void;
  on(event: 'error', listener: Listener<DotworkError>): () => void;
  on(event: 'ready', listener: Listener<PlayerInterface>): () => void;
  on(event: 'frame', listener: Listener<void>): () => void;
  on(event: string, listener: Listener<unknown>): () => void;
}

/** Create a player for a `.dotwork` source. Attach `player.element` to the DOM. */
export function createPlayer(source: DotworkSource, opts: PlayerOptions = {}): DotworkPlayer & { element: HTMLElement } {
  return new PlayerImpl(source, opts) as unknown as DotworkPlayer & { element: HTMLElement };
}

// ---------------------------------------------------------------------------

type EngineLoader = () => Promise<CreateEngine>;

const ENGINE_LOADERS: Record<string, EngineLoader> = {
  wgsl: () => import('./engines/wgsl.ts').then((m) => m.createEngine),
  brushwork: () => import('./engines/brushwork.ts').then((m) => m.createEngine),
  'web-frame': () => import('./engines/web-frame.ts').then((m) => m.createEngine),
};

const SUPPORTED = ['wgsl', 'brushwork-gpu', 'brushwork-js', 'web-frame'];

/** Check whether a bundle's `behavior.js` is permitted under the caller's `ScriptTrustPolicy`. */
export function isBehaviorScriptAllowed(
  policy: ScriptTrustPolicy | undefined,
  behaviorJsSha256: string | null,
): boolean {
  const effective: ScriptTrustPolicy = policy ?? { mode: 'refuse' };
  if (effective.mode === 'allow-all') return true;
  if (effective.mode === 'allow-verified') {
    if (!behaviorJsSha256) return false;
    const expected = behaviorJsSha256.toLowerCase();
    return effective.sha256.some((h) => h.trim().toLowerCase() === expected);
  }
  return false;
}

class PlayerImpl {
  // Public state
  readonly element: HTMLDivElement;
  readonly ready: Promise<PlayerInterface>;
  readonly mounted: Promise<void>;
  interface: PlayerInterface | null = null;
  loaded: LoadedDotwork | null = null;
  poster: PosterInfo | null = null;
  backend: string | null = null;
  disposed = false;

  // Internal
  private engine: Engine | null = null;
  private session: EngineSession | null = null;
  private posterImg: HTMLImageElement | null = null;
  private timeline: Timeline;
  private time = 0;
  private frameCount = 0;
  private lastFrameMs: number | null = null;
  private animating = false;
  private rafId = 0;
  private fit: Fit;
  private aspect: number | null;
  private calm: CalmSetting;
  private playing: boolean;
  private maxDpr: number;
  private physicalScale: number | 'auto' | undefined;
  private pauseWhenOffscreen: boolean;
  private stopAtPass: string | null;
  private visible = true;
  private ro: ResizeObserver | null = null;
  private io: IntersectionObserver | null = null;
  private themeMo: MutationObserver | null = null;
  private colorSchemeMq: MediaQueryList | null = null;
  private onThemeChange = () => this.refreshCssVarRoles();
  private cssVarRoles = new Map<string, string>();
  private cssWidth = 0;
  private cssHeight = 0;
  private driverSubs = new Map<string, () => void>();
  private driverPolls = new Map<string, () => number>();
  private assetObjectUrls = new Map<string, string>();
  private onExternalAbort: (() => void) | null = null;
  private lastPolledDrivers = new Map<string, number>();
  private listeners = new Map<string, Set<Listener<unknown>>>();
  private resolveReady!: (iface: PlayerInterface) => void;
  private rejectReady!: (err: unknown) => void;
  private resolveMounted!: () => void;
  private rejectMounted!: (err: unknown) => void;
  private ac: AbortController;
  private lastScene: string | null = null;
  private lastPlan: import('@dotwork/render-host/player-wasm').RenderPlan | null = null;
  private behaviorRunner: BehaviorRunner | null = null;
  private pointerX = 0.5;
  private pointerY = 0.5;
  private pointerDown = false;
  private pointerCleanup: (() => void) | null = null;

  constructor(source: DotworkSource, private opts: PlayerOptions) {
    this.fit = opts.fit ?? 'cover';
    this.aspect = parseAspect(opts.aspect);
    this.calm = opts.calm ?? 'auto';
    this.playing = opts.playing ?? true;
    this.maxDpr = opts.maxDpr ?? 2;
    this.physicalScale = opts.physicalScale;
    this.pauseWhenOffscreen = opts.pauseWhenOffscreen ?? true;
    this.stopAtPass = opts.stopAtPass ?? null;
    this.ac = new AbortController();
    if (opts.signal) {
      if (opts.signal.aborted) {
        this.ac.abort();
      } else {
        this.onExternalAbort = () => this.dispose();
        opts.signal.addEventListener('abort', this.onExternalAbort, { once: true });
      }
    }

    this.timeline = new Timeline(
      { playing: this.playing, calm: this.effectiveCalm() },
      opts.history ?? null,
    );

    this.element = document.createElement('div');
    this.element.style.cssText = this.aspect
      ? 'position:relative;display:block;overflow:hidden;width:100%'
      : 'position:relative;display:block;overflow:hidden;width:100%;height:100%';
    if (this.aspect) this.element.style.aspectRatio = String(Math.round(this.aspect * 1e6) / 1e6);

    this.ready = new Promise<PlayerInterface>((resolve, reject) => {
      this.resolveReady = resolve;
      this.rejectReady = reject;
    });
    this.mounted = new Promise<void>((resolve, reject) => {
      this.resolveMounted = resolve;
      this.rejectMounted = reject;
    });

    this.boot(source).catch((err) => {
      // Quietly swallow fetch/boot aborts triggered by dispose() (e.g. React 19 StrictMode).
      if (this.disposed || this.ac.signal.aborted) return;
      this.rejectReady(err);
      this.rejectMounted(err);
      this.emit('error', err instanceof DotworkError ? err : new DotworkError('invalid-bundle', String(err)));
    });
  }

  // -- boot -----------------------------------------------------------------

  private async boot(source: DotworkSource) {
    const loaded = source instanceof LoadedDotwork ? source : await openDotwork(source, {
      signal: this.ac.signal,
      fetch: this.opts.fetch,
    });
    if (this.disposed) return;
    this.loaded = loaded;
    this.poster = loaded.poster();

    if (loaded.behaviorJs) {
      const policy: ScriptTrustPolicy = this.opts.scriptTrustPolicy ?? { mode: 'refuse' };
      if (!isBehaviorScriptAllowed(policy, loaded.behaviorJsSha256)) {
        throw new DotworkError(
          'integrity',
          `Refused to execute unverified behavior.js under scriptTrustPolicy "${policy.mode}". Pass scriptTrustPolicy: { mode: 'allow-verified', sha256: [...] } to opt in.`,
        );
      }
      this.behaviorRunner = createBehaviorRunner(loaded.behaviorJs);
      if (typeof this.element.addEventListener === 'function') {
        const updatePtr = (ev: PointerEvent) => {
          const rect = this.element.getBoundingClientRect();
          if (rect.width > 0 && rect.height > 0) {
            this.pointerX = Math.max(0, Math.min(1, (ev.clientX - rect.left) / rect.width));
            this.pointerY = Math.max(0, Math.min(1, (ev.clientY - rect.top) / rect.height));
          }
        };
        const onDown = (ev: PointerEvent) => {
          this.pointerDown = true;
          updatePtr(ev);
          this.scheduleFrame();
        };
        const onMove = (ev: PointerEvent) => {
          updatePtr(ev);
          this.scheduleFrame();
        };
        const onUp = () => {
          this.pointerDown = false;
          this.scheduleFrame();
        };
        this.element.addEventListener('pointerdown', onDown);
        this.element.addEventListener('pointermove', onMove);
        this.element.addEventListener('pointerup', onUp);
        this.pointerCleanup = () => {
          this.element.removeEventListener('pointerdown', onDown);
          this.element.removeEventListener('pointermove', onMove);
          this.element.removeEventListener('pointerup', onUp);
        };
      }
    }

    // Instant first paint: show the bundle's poster immediately while WASM + WebGPU/WebGL2 boot.
    if (this.poster?.src && typeof document !== 'undefined') {
      const img = document.createElement('img');
      img.src = this.poster.src;
      img.alt = '';
      applyStyle(img, posterStyle(this.fit));
      img.style.zIndex = '2';
      this.element.appendChild(img);
      this.posterImg = img;
    }

    const iface = resolveInterface(loaded.bundle, SUPPORTED);
    this.interface = iface;
    this.resolveReady(iface);
    this.emit('ready', iface);

    if (!this.aspect && this.poster) {
      const pa = this.poster.width && this.poster.height ? this.poster.width / this.poster.height : null;
      if (pa) {
        this.aspect = pa;
        const rect = this.element.getBoundingClientRect();
        if (rect.height <= 0) {
          this.element.style.aspectRatio = String(Math.round(pa * 1e6) / 1e6);
        }
      }
    }

    // Load the engine
    const kind = engineKind(loaded.bundle);
    const loader = ENGINE_LOADERS[kind];
    if (!loader) throw new DotworkError('unsupported-runtime', `No engine for "${kind}".`);

    const assetUrl = async (key: string) => {
      let url = this.assetObjectUrls.get(key);
      if (!url) {
        const bytes = await loaded.load(key, this.ac.signal);
        if (this.disposed) return '';
        const copy = new Uint8Array(bytes.byteLength);
        copy.set(bytes);
        const blob = new Blob([copy.buffer], { type: loaded.assets[key]?.mimeType ?? 'application/octet-stream' });
        url = URL.createObjectURL(blob);
        this.assetObjectUrls.set(key, url);
      }
      return url;
    };

    const createEngine = await loader();
    if (this.disposed) return;

    const engine = await createEngine({
      bundle: loaded.bundle,
      loaded,
      iface,
      readerWasm: this.opts.readerWasm as never,
      transparent: this.opts.transparent,
      signal: this.ac.signal,
      emit: (ev) => this.onEngineEvent(ev),
      assetUrl,
    });
    if (this.disposed) { engine.dispose(); return; }
    this.engine = engine;

    const session = await engine.createSession({ offscreen: false });
    if (this.disposed) { session.dispose(); engine.dispose(); return; }
    this.session = session;
    this.backend = session.backend ?? kind;
    session.setStopAtPass?.(this.stopAtPass);

    // Replay any controls pushed before async engine boot completed (e.g. initial roles/scene/scroll).
    for (const tc of this.timeline.between(null, this.time)) {
      session.apply(tc.control, this.timeline.clockAt(tc.at));
    }

    session.element.style.cssText = 'position:absolute;inset:0;width:100%;height:100%';
    this.element.appendChild(session.element);

    this.ro = new ResizeObserver(() => this.onResize());
    this.ro.observe(this.element);
    if (this.pauseWhenOffscreen && typeof IntersectionObserver !== 'undefined') {
      this.io = new IntersectionObserver((entries) => {
        const entry = entries[entries.length - 1];
        if (!entry) return;
        const wasVisible = this.visible;
        this.visible = entry.isIntersecting;
        if (this.visible && !wasVisible) {
          this.lastFrameMs = null;
          this.scheduleFrame();
        }
      });
      this.io.observe(this.element);
    }
    this.onResize();
    this.scheduleFrame();
    this.resolveMounted();
  }

  // -- events ---------------------------------------------------------------

  on(event: string, listener: Listener<unknown>): () => void {
    let set = this.listeners.get(event);
    if (!set) { set = new Set(); this.listeners.set(event, set); }
    set.add(listener);
    return () => set!.delete(listener);
  }

  private emit(event: string, data?: unknown) {
    const set = this.listeners.get(event);
    if (set) for (const fn of set) fn(data);
  }

  private onEngineEvent(ev: EngineEvent) {
    if (ev.type === 'cue') {
      this.emit('cue', { id: ev.id, source: ev.source, time: this.time } satisfies CueEvent);
    } else if (ev.type === 'scene') {
      this.lastScene = ev.id;
      this.emit('scene', { scene: ev.id, layers: {}, transitioning: false } satisfies PlayerStateEvent);
    } else if (ev.type === 'parts') {
      this.emit('parts', ev.rects);
    } else if (ev.type === 'error') {
      this.emit('error', ev.error);
    }
  }

  // -- controls -------------------------------------------------------------

  private pushControl(control: Control) {
    if (this.disposed) return;
    this.timeline.push(this.time, control);
    const clock = this.timeline.clockAt(this.time);
    this.session?.apply(control, clock);
    this.scheduleFrame();
  }

  setParam(id: string, value: ParamInput) {
    if (this.interface) {
      const p = this.interface.params.find((pp) => pp.id === id);
      if (p) value = guardValue(p, value, false) as ParamInput;
    }
    this.pushControl({ kind: 'param', id, value });
  }

  setRole(role: string, color: string) {
    if (isCssVarColor(color)) {
      this.cssVarRoles.set(role, color);
      this.ensureThemeObserver();
    } else {
      this.cssVarRoles.delete(role);
    }
    this.pushControl({ kind: 'role', role, color: resolveCssColor(color, this.element) });
  }

  refreshTheme() {
    this.refreshCssVarRoles();
  }

  private ensureThemeObserver() {
    if (this.themeMo || typeof document === 'undefined' || !document.documentElement) return;
    if (typeof MutationObserver !== 'undefined') {
      const attrs = ['class', 'style', 'data-theme', 'data-color-scheme', 'data-pc-variant'];
      this.themeMo = new MutationObserver(this.onThemeChange);
      this.themeMo.observe(document.documentElement, { attributes: true, attributeFilter: attrs });
      // Also observe enclosing ancestors & ShadowRoot host so container-scoped `data-pc-variant`
      // switches (e.g. Paperclip Shadow DOM or Mothership panels) trigger instant theme refreshes.
      let cur: Node | null = this.element.parentNode;
      while (cur) {
        if (cur instanceof Element && cur !== document.documentElement) {
          this.themeMo.observe(cur, { attributes: true, attributeFilter: attrs });
        }
        if (typeof ShadowRoot !== 'undefined' && cur instanceof ShadowRoot && cur.host) {
          this.themeMo.observe(cur.host, { attributes: true, attributeFilter: attrs });
          cur = cur.host.parentNode;
        } else {
          cur = cur.parentNode;
        }
      }
    }
    if (typeof matchMedia === 'function') {
      this.colorSchemeMq = matchMedia('(prefers-color-scheme: dark)');
      this.colorSchemeMq.addEventListener?.('change', this.onThemeChange);
    }
  }

  private refreshCssVarRoles() {
    if (this.disposed || this.cssVarRoles.size === 0) return;
    for (const [role, expr] of this.cssVarRoles) {
      try {
        this.pushControl({ kind: 'role', role, color: resolveCssColor(expr, this.element) });
      } catch {
        // Ignore transient unresolved custom properties during theme switches.
      }
    }
  }

  setSlot(id: string, value: SlotInput) {
    if (value === null) {
      this.pushControl({ kind: 'slot', id, value: { kind: 'clear' } });
    } else if (typeof value === 'string') {
      this.pushControl({ kind: 'slot', id, value: { kind: 'text', text: value } });
    } else if (typeof value === 'object' && 'text' in value) {
      this.pushControl({ kind: 'slot', id, value: { kind: 'text', text: value.text } });
    } else if (typeof value === 'object' && 'json' in value) {
      this.pushControl({ kind: 'slot', id, value: { kind: 'json', data: value.json } });
    } else if (typeof value === 'object' && 'asset' in value) {
      this.pushControl({ kind: 'slot', id, value: { kind: 'asset', hash: value.asset } });
    } else if (isLiveMedia(value)) {
      this.session?.setMedia?.(id, value as TexImageSource);
      this.scheduleFrame();
    }
  }

  goToScene(id: string, transition?: TransitionInput | null) {
    const t = transition ? {
      duration_secs: transition.duration,
      curve: transition.curve,
      mode: transition.mode as 'auto' | undefined,
    } : null;
    this.pushControl({ kind: 'scene', id, transition: t, brushwork: transition ?? null });
  }

  setState(node: string, layer: string, state: string) {
    this.pushControl({ kind: 'state', node, layer, state });
  }

  fireCue(id: string) {
    this.pushControl({ kind: 'cue', id, source: 'host' });
  }

  dispatchBehaviorEvent(event: string, payload?: Record<string, unknown>) {
    if (!this.behaviorRunner) return;
    const cmds = this.behaviorRunner.dispatchEvent(event, payload);
    if (cmds.length > 0) {
      this.applyBehaviorCommands(cmds);
      this.scheduleFrame();
    }
  }

  private applyBehaviorCommands(commands: BehaviorCommand[]) {
    for (const cmd of commands) {
      switch (cmd.kind) {
        case 'setParam':
          this.setParam(cmd.name, cmd.value as ParamInput);
          break;
        case 'fireCue':
          this.fireCue(cmd.name);
          break;
        case 'goToScene':
          this.goToScene(cmd.scene);
          break;
        case 'setVariant':
          this.setState('root', cmd.name, cmd.active ? 'on' : 'off');
          break;
        case 'setHold':
          this.setDriver(`hold:${cmd.name}`, cmd.active ? 1 : 0);
          break;
        case 'snapThread':
          this.fireCue(`snapThread:${cmd.id}`);
          break;
      }
    }
  }

  setDriver(id: string, value: DriverInput) {
    // Clean up previous subscription for this driver
    if (typeof value === 'function') {
      this.driverPolls.set(id, value);
      return;
    }
    if (typeof value === 'object' && value !== null && 'get' in value) {
      this.subscribeDriver(id, value as DriverSubscribable);
      return;
    }
    this.driverSubs.get(id)?.();
    this.driverSubs.delete(id);
    this.driverPolls.delete(id);
    const num = typeof value === 'boolean' ? (value ? 1 : 0) : value;
    this.pushControl({ kind: 'driver', id, value: num });
  }

  private subscribeDriver(id: string, sub: DriverSubscribable) {
    this.driverSubs.get(id)?.();
    this.driverSubs.delete(id);
    this.driverPolls.delete(id);
    const push = (v: number) => this.pushControl({ kind: 'driver', id, value: v });
    push(sub.get());
    if (sub.on) {
      const off = sub.on('change', push);
      if (typeof off === 'function') this.driverSubs.set(id, off);
    } else if (sub.subscribe) {
      const result = sub.subscribe(push);
      if (typeof result === 'function') this.driverSubs.set(id, result);
      else if (result && typeof result.unsubscribe === 'function') this.driverSubs.set(id, () => result.unsubscribe());
    } else {
      this.driverPolls.set(id, () => sub.get());
    }
  }

  roll(seed: string, mode: RollMode = 'sweet_only') {
    this.pushControl({ kind: 'roll', seed, mode });
  }

  highlight(ids: string[] | null) {
    this.pushControl({ kind: 'highlight', ids });
  }

  setPlaying(playing: boolean) {
    this.playing = playing;
    this.pushControl({ kind: 'playing', value: playing });
    if (playing) this.scheduleFrame();
  }

  setCalm(calm: CalmSetting) {
    this.calm = calm;
    this.pushControl({ kind: 'calm', value: this.effectiveCalm() });
  }

  setFit(fit: Fit) {
    this.fit = fit;
    this.scheduleFrame();
  }

  setStopAtPass(passId: string | null) {
    this.stopAtPass = passId;
    this.session?.setStopAtPass?.(passId);
    this.scheduleFrame();
  }

  private effectiveCalm(): boolean {
    if (this.calm === 'auto') {
      return typeof matchMedia !== 'undefined' && matchMedia('(prefers-reduced-motion: reduce)').matches;
    }
    return this.calm;
  }

  // -- sizing ---------------------------------------------------------------

  private onResize() {
    const rect = this.element.getBoundingClientRect();
    if (rect.width > 0 && rect.height > 0) {
      this.cssWidth = rect.width;
      this.cssHeight = rect.height;
      this.scheduleFrame();
    }
  }

  resize() { this.onResize(); }

  private frameSize(): FrameSize {
    const box = fitBox(this.cssWidth, this.cssHeight, this.aspect, this.fit);
    const backing = backingSize(box.width, box.height, devicePixelRatio, this.maxDpr);
    return { width: backing.width, height: backing.height, dpr: backing.dpr, mmPerPx: mmPerPx(this.physicalScale, backing.dpr) };
  }

  // -- frame loop -----------------------------------------------------------

  requestFrame() {
    this.scheduleFrame();
  }

  private scheduleFrame() {
    if (this.disposed || this.rafId || (this.pauseWhenOffscreen && !this.visible)) return;
    this.rafId = requestAnimationFrame((ts) => this.tick(ts));
  }

  private tick(timestamp: number) {
    this.rafId = 0;
    if (this.disposed || !this.session) return;

    // Advance time
    const dt = this.lastFrameMs !== null ? Math.min((timestamp - this.lastFrameMs) / 1000, 0.25) : 0;
    this.lastFrameMs = timestamp;
    if (this.playing) this.time += dt;

    // Poll drivers in-phase right before rendering (keep loop running if any driver moved).
    let driverMoved = false;
    for (const [id, poll] of this.driverPolls) {
      const v = poll();
      const prev = this.lastPolledDrivers.get(id);
      if (prev === undefined || Math.abs(v - prev) > 1e-6) {
        this.lastPolledDrivers.set(id, v);
        driverMoved = true;
        const clock = this.timeline.clockAt(this.time);
        this.session.apply({ kind: 'driver', id, value: v }, clock);
      }
    }

    const size = this.frameSize();
    if (size.width <= 0 || size.height <= 0) return;

    let behaviorActive = false;
    if (this.behaviorRunner) {
      const cmds = this.behaviorRunner.tick(dt, {
        time: this.time,
        pointerX: this.pointerX,
        pointerY: this.pointerY,
        pointerDown: this.pointerDown,
        viewportWidth: size.width,
        viewportHeight: size.height,
      });
      if (cmds.length > 0) {
        this.applyBehaviorCommands(cmds);
        behaviorActive = true;
      }
    }

    const clock = this.timeline.clockAt(this.time);
    const result = this.session.frame(size, clock);
    const resolved = result instanceof Promise ? null : result;
    this.frameCount++;

    // Cross-fade out the instant poster once the first live GPU frame is on screen.
    if (this.posterImg) {
      const img = this.posterImg;
      this.posterImg = null;
      img.style.opacity = '0';
      setTimeout(() => img.remove(), 260);
    }

    if (resolved?.plan) this.lastPlan = resolved.plan;
    this.animating = resolved?.animate ?? false;
    this.emit('frame', undefined);

    if ((this.animating && this.playing) || driverMoved || behaviorActive) this.scheduleFrame();
  }

  // -- queries --------------------------------------------------------------

  getSnapshot(): PlayerSnapshot {
    const plan = this.lastPlan;
    return {
      time: this.time,
      scene: this.lastScene,
      layers: {},
      transitioning: false,
      params: {},
      roles: {},
      drivers: {},
      diceLedger: plan?.dice_ledger ?? null,
      receipt: {
        seed: null,
        skinHash: this.interface?.skinHash ?? null,
        diceLedger: plan?.dice_ledger ?? null,
        inputHashes: {},
        gpuMs: null,
      },
      frame: {
        width: this.cssWidth,
        height: this.cssHeight,
        dpr: devicePixelRatio,
        fps: 0,
        lastFrameMs: this.lastFrameMs,
        frames: this.frameCount,
      },
    };
  }

  async renderFrameAt(time: number, width: number, height: number, dpr = 1): Promise<RenderedFrame> {
    if (this.disposed) throw new DotworkError('disposed', 'The player is disposed.');
    if (!this.engine || !this.loaded) {
      await this.mounted;
      if (this.disposed) throw new DotworkError('disposed', 'The player is disposed.');
    }
    const session = await this.engine!.createSession({ offscreen: true });
    try {
      const events: CueEvent[] = [];
      const controls = this.timeline.between(null, time);
      const size: FrameSize = { width: Math.round(width * dpr), height: Math.round(height * dpr), dpr, mmPerPx: null };
      for (const tc of controls) {
        const clock = this.timeline.clockAt(tc.at);
        session.apply(tc.control, clock);
      }
      const clock = this.timeline.clockAt(time);
      const result = await session.frame(size, clock);
      const plan = (result && 'plan' in result ? result.plan : null) ?? null;
      const srcCanvas = session.element instanceof HTMLCanvasElement ? session.element : null;
      // Copy pixels to a detached 2D canvas (or eagerly capture a PNG blob) BEFORE `session.dispose()`
      // frees the underlying WASM artwork and WebGL/WebGPU context!
      let snapshotCanvas: HTMLCanvasElement | null = null;
      if (srcCanvas && typeof document !== 'undefined') {
        try {
          const copy = document.createElement('canvas');
          copy.width = srcCanvas.width || size.width;
          copy.height = srcCanvas.height || size.height;
          const ctx2d = copy.getContext('2d');
          if (ctx2d) {
            ctx2d.drawImage(srcCanvas, 0, 0);
            snapshotCanvas = copy;
          }
        } catch {
          snapshotCanvas = null;
        }
      }
      const eagerBlob =
        !snapshotCanvas && session.capture
          ? await session.capture(size, clock, 'image/png').catch(() => null)
          : null;
      return {
        time,
        width,
        height,
        plan,
        canvas: snapshotCanvas ?? srcCanvas,
        events,
        async toBlob(type = 'image/png', quality?: number) {
          if (snapshotCanvas) {
            return new Promise<Blob>((resolve, reject) =>
              snapshotCanvas!.toBlob(
                (b) => (b ? resolve(b) : reject(new DotworkError('engine', 'Encode failed.'))),
                type,
                quality,
              ),
            );
          }
          if (eagerBlob) return eagerBlob;
          throw new DotworkError('engine', 'This engine cannot capture frames.');
        },
      };
    } finally {
      session.dispose();
    }
  }

  async capture(opts: CaptureOptions = {}): Promise<Blob> {
    if (!this.session?.capture) throw new DotworkError('engine', 'This engine cannot capture.');
    const size = this.frameSize();
    const w = opts.width ?? size.width;
    const h = opts.height ?? size.height;
    const dpr = opts.scale ?? size.dpr;
    const clock = this.timeline.clockAt(opts.time ?? this.time);
    return this.session.capture({ width: Math.round(w * dpr), height: Math.round(h * dpr), dpr, mmPerPx: size.mmPerPx }, clock);
  }

  // -- dispose --------------------------------------------------------------

  dispose() {
    if (this.disposed) return;
    this.disposed = true;
    this.ac.abort();
    if (this.rafId) cancelAnimationFrame(this.rafId);
    this.posterImg?.remove();
    this.posterImg = null;
    this.ro?.disconnect();
    this.io?.disconnect();
    this.themeMo?.disconnect();
    this.colorSchemeMq?.removeEventListener?.('change', this.onThemeChange);
    if (this.opts.signal && this.onExternalAbort) {
      this.opts.signal.removeEventListener('abort', this.onExternalAbort);
      this.onExternalAbort = null;
    }
    for (const off of this.driverSubs.values()) off();
    this.driverSubs.clear();
    this.driverPolls.clear();
    for (const url of this.assetObjectUrls.values()) {
      try { URL.revokeObjectURL(url); } catch { /* ignore */ }
    }
    this.assetObjectUrls.clear();
    this.pointerCleanup?.();
    this.pointerCleanup = null;
    this.behaviorRunner?.dispose();
    this.behaviorRunner = null;
    this.session?.dispose();
    this.engine?.dispose();
    this.session = null;
    this.engine = null;
  }
}

function isLiveMedia(v: unknown): boolean {
  return (
    (typeof HTMLImageElement !== 'undefined' && v instanceof HTMLImageElement) ||
    (typeof HTMLCanvasElement !== 'undefined' && v instanceof HTMLCanvasElement) ||
    (typeof HTMLVideoElement !== 'undefined' && v instanceof HTMLVideoElement) ||
    (typeof ImageBitmap !== 'undefined' && v instanceof ImageBitmap) ||
    (typeof OffscreenCanvas !== 'undefined' && v instanceof OffscreenCanvas) ||
    (typeof MediaStream !== 'undefined' && v instanceof MediaStream)
  );
}
