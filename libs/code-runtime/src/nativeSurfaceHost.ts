// Decoupled, target-agnostic streaming & snapshot `StageHost` (`Surface::Native` / `Surface::Stream`).
//
// Implements Dotwork's universal `RenderEnginePlugin` / `StageHost` contract with ZERO React,
// ZERO Studio imports, and ZERO platform/toolchain assumptions:
//  - Universal 12-byte binary WebSocket wire protocol:
//      0x01 VideoConfig (`avcC` box -> synchronous WebCodecs `VideoDecoder.configure`)
//      0x02 LosslessPng (instant first-paint, idle-settle sharpness, & PNG-only runners)
//      0x03 H264Chunk   (AVCC length-prefixed NALUs -> 60 fps HW `VideoDecoder.decode`)
//      JSON `hello` / `rects` / `stats` <-> `pointer` / `wheel` / `key` / `resize` / `colorScheme` / `component`
//  - Graceful fallback to HTTP PNG + `rects` snapshots when `buildStreamUrl` is omitted or offline.

import { SurfaceCanvasDecoder, toWebSocketUrl } from '@fourthplaces/surface-stream/browser';
import type {
  AuthoringHost,
  Box,
  CanvasToolCommitPlan,
  CanvasToolGesture,
  CanvasToolSpec,
  EngineCapabilities,
  EnginePcStyleSchema,
  EngineSelectionManipulator,
  HitCandidate,
  HitTestRequest,
  HitTestResult,
  InspectorControlValue,
  InspectorSection,
  PcLayerNode,
  PcLayerTree,
  PcMutationOp,
  RenderEngineHostContext,
  RenderEnginePlugin,
  RendererCommand,
  RendererFact,
  SelectionManipulatorContext,
  SelectionTransformGesture,
  SelectionTransformPlan,
  StageHost,
  StageInteractionHost,
  SurfaceId,
} from '@dotwork/stage-protocol';

export interface NativeDevicePreset {
  id: string;
  label: string;
  width: number;
  height: number;
  scale: number;
  cornerRadius: number;
}

export const NATIVE_DEVICE_PRESETS: readonly NativeDevicePreset[] = [
  { id: 'iphone', label: 'iPhone 17 Pro', width: 393, height: 852, scale: 2, cornerRadius: 40 },
  { id: 'ipad', label: 'iPad Pro', width: 820, height: 1180, scale: 2, cornerRadius: 22 },
  { id: 'macos', label: 'macOS', width: 960, height: 640, scale: 2, cornerRadius: 12 },
];

export interface NativePreviewDiagnostic {
  severity?: string;
  file?: string | null;
  line?: number | null;
  column?: number | null;
  message: string;
}

export interface NativePreviewPayload {
  pngBase64: string;
  width: number;
  height: number;
  pixelWidth?: number;
  pixelHeight?: number;
  scale: number;
  colorScheme: 'dark' | 'light';
  component: string;
  rects: Record<string, Box>;
  compileMs?: number;
  renderMs?: number;
  cached?: boolean;
}

export interface NativePreviewResponse {
  ok: boolean;
  components?: string[];
  preview?: NativePreviewPayload;
  error?: string;
  diagnostics?: NativePreviewDiagnostic[];
  unavailable?: boolean;
}

export interface SurfaceUrlParams {
  pcPath?: string;
  component?: string;
  width: number;
  height: number;
  scale: number;
  colorScheme: 'dark' | 'light';
}

export interface NativeSurfaceHostOptions {
  /** Target ID owned by this host (e.g. `'swiftui'`, `'compose'`, `'flutter'`). */
  targetId: string;
  /** Initial `.pc` file path for multi-page native projects. */
  initialPcPath?: string;
  /** Optional display label prefix for toolbar status (defaults to `targetId`). */
  displayLabel?: string;
  /** Device viewport presets provided by the target engine (defaults to `NATIVE_DEVICE_PRESETS`). */
  presets?: readonly NativeDevicePreset[];
  /** Build the read-only HTTP PNG snapshot URL (Design fallback & snapshot-only runners). */
  buildPreviewUrl: (params: SurfaceUrlParams) => string;
  /** Optional WebSocket stream URL for live 60 fps interactive WebCodecs/PNG streaming. */
  buildStreamUrl?: (params: SurfaceUrlParams) => string;
  /** Initial device preset id. */
  initialDevice?: string;
  /** Initial color scheme (`'dark' | 'light'`, defaults to `'dark'`). */
  initialColorScheme?: 'dark' | 'light';
  /** Optional custom `fetch` implementation (for unit tests or custom transports). */
  fetchImpl?: typeof fetch;
  /** Optional error callback when compilation or streaming reports diagnostics. */
  onError?: (error: string, diagnostics: NativePreviewDiagnostic[]) => void;
  /** Optional callback receiving the live rendered-px / logical-pt ratio for direct manipulation. */
  onLogicalScaleChange?: (scale: { x: number; y: number }) => void;
}

export function projectNativeRectsToContainer(
  nativeRects: Record<string, Box>,
  nativeWidth: number,
  nativeHeight: number,
  imgRect: { left: number; top: number; width: number; height: number },
  containerRect: { left: number; top: number },
): Record<string, Box> {
  const out: Record<string, Box> = {};
  if (nativeWidth <= 0 || nativeHeight <= 0 || imgRect.width <= 0 || imgRect.height <= 0) {
    return out;
  }
  const scaleX = imgRect.width / nativeWidth;
  const scaleY = imgRect.height / nativeHeight;
  const offX = imgRect.left - containerRect.left;
  const offY = imgRect.top - containerRect.top;
  for (const [id, box] of Object.entries(nativeRects)) {
    if (!box || (box.width <= 0 && box.height <= 0)) continue;
    out[id] = {
      x: Math.round((offX + box.x * scaleX) * 100) / 100,
      y: Math.round((offY + box.y * scaleY) * 100) / 100,
      width: Math.round(box.width * scaleX * 100) / 100,
      height: Math.round(box.height * scaleY * 100) / 100,
    };
  }
  return out;
}

export function createNativeSurfaceHost(options: NativeSurfaceHostOptions): StageHost {
  const listeners = new Set<(fact: RendererFact) => void>();
  const fetchFn =
    options.fetchImpl ?? (typeof fetch === 'function' ? fetch.bind(globalThis) : undefined);
  const presets: readonly NativeDevicePreset[] =
    options.presets && options.presets.length > 0 ? options.presets : NATIVE_DEVICE_PRESETS;
  const displayLabel = options.displayLabel ?? options.targetId;

  let containerEl: HTMLElement | null = null;
  let canvasEl: HTMLCanvasElement | null = null;
  let streamDecoder: SurfaceCanvasDecoder | null = null;
  let imgEl: HTMLImageElement | null = null;
  let frameEl: HTMLElement | null = null;
  let multiDeviceEl: HTMLElement | null = null;
  let multiDeviceCards: Array<{
    preset: NativeDevicePreset;
    card: HTMLElement;
    bezel: HTMLElement;
    img: HTMLImageElement;
    status: HTMLElement;
  }> = [];
  let multiDeviceMode = false;
  let multiRenderGen = 0;
  let statusEl: HTMLElement | null = null;
  let errorEl: HTMLElement | null = null;
  let componentSelectEl: HTMLSelectElement | null = null;
  let resizeObserver: ResizeObserver | null = null;

  let disposed = false;
  let revision = 0;
  let renderGen = 0;
  let streamGen = 0;
  let activeAbort: AbortController | null = null;

  let ws: WebSocket | null = null;
  let wsConnected = false;
  let streamActiveMode = false;
  let hasReceivedStreamFrame = false;
  let hasEverPaintedCanvas = false;
  let lastClientState: Record<string, string> | null = null;
  let isPointerDown = false;
  let lastMoveSentAt = 0;
  let payloadInitialized = false;

  let device: NativeDevicePreset =
    presets.find((d) => d.id === options.initialDevice) ?? presets[0]!;
  let colorScheme: 'dark' | 'light' = options.initialColorScheme ?? 'dark';
  let activePcPath: string | undefined = options.initialPcPath;
  let selectedComponent: string | undefined = undefined;
  let snapshotFallbackComponent: string | undefined = undefined;
  let componentLabels: Record<string, string> = {};
  let availableComponents: string[] = [];

  let latestLogicalWidth = device.width;
  let latestLogicalHeight = device.height;
  let latestNativeRects: Record<string, Box> = {};
  let latestRectSourceIds: Record<string, string> = {};
  const selectedRuntimeBySource = new Map<string, string>();
  let latestNativePreview: NativePreviewPayload | null = null;
  let projectedRects: Record<string, Box> = {};

  const emit = (fact: RendererFact) => {
    for (const fn of listeners) fn(fact);
  };

  const buildStudioRectsMap = (): Record<string, Box> => {
    const out: Record<string, Box> = { ...projectedRects };
    for (const [runtimeId, box] of Object.entries(projectedRects)) {
      const srcId = latestRectSourceIds[runtimeId];
      if (!srcId || srcId === runtimeId) continue;
      const preferred = selectedRuntimeBySource.get(srcId);
      if (preferred === runtimeId || !(srcId in out)) {
        out[srcId] = box;
      }
    }
    return out;
  };

  const getActiveMediaEl = (): HTMLElement | null => {
    if (streamActiveMode && canvasEl) return canvasEl;
    return imgEl ?? canvasEl;
  };

  const syncProjectedRects = () => {
    const mediaEl = getActiveMediaEl();
    if (disposed || !containerEl || !mediaEl) return;
    const mediaRect = mediaEl.getBoundingClientRect?.();
    const containerRect = containerEl.getBoundingClientRect?.();
    if (!mediaRect || !containerRect || mediaRect.width <= 0 || mediaRect.height <= 0) {
      projectedRects = { ...latestNativeRects };
    } else {
      if (latestLogicalWidth > 0 && latestLogicalHeight > 0) {
        options.onLogicalScaleChange?.({
          x: mediaRect.width / latestLogicalWidth,
          y: mediaRect.height / latestLogicalHeight,
        });
      }
      projectedRects = projectNativeRectsToContainer(
        latestNativeRects,
        latestLogicalWidth,
        latestLogicalHeight,
        mediaRect,
        containerRect,
      );
    }
    emit({ kind: 'rectsUpdated', rects: buildStudioRectsMap() });
  };

  const setErrorView = (message: string | null, diagnostics: NativePreviewDiagnostic[] = []) => {
    if (!errorEl) return;
    if (!message) {
      errorEl.style.display = 'none';
      errorEl.textContent = '';
      return;
    }
    const first = diagnostics[0];
    const loc = first?.file
      ? `${first.file}${first.line ? `:${first.line}${first.column ? `:${first.column}` : ''}` : ''}`
      : options.targetId;
    errorEl.style.display = 'block';
    errorEl.textContent = `Native surface error (${loc}):\n${first?.message || message}`;
  };

  const syncDeviceFrameChrome = () => {
    const bg = colorScheme === 'light' ? '#f5f7fb' : '#0a0f1c';
    const border =
      colorScheme === 'light'
        ? '1px solid rgba(15, 23, 42, 0.14)'
        : '1px solid rgba(148, 163, 184, 0.22)';
    if (frameEl) {
      frameEl.style.borderRadius = `${device.cornerRadius}px`;
      frameEl.style.aspectRatio = `${device.width} / ${device.height}`;
      frameEl.style.background = bg;
      frameEl.style.border = border;
    }
    for (const entry of multiDeviceCards) {
      entry.bezel.style.background = bg;
      entry.bezel.style.border = border;
    }
  };

  const requestMultiDeviceRender = async () => {
    if (disposed || !multiDeviceMode || !fetchFn || multiDeviceCards.length === 0) return;
    const gen = ++multiRenderGen;
    if (statusEl) {
      statusEl.textContent = `${displayLabel} · All ${presets.length} devices · rendering…`;
    }
    const snapshotComponent = snapshotFallbackComponent ?? selectedComponent;
    let okCount = 0;
    await Promise.all(
      multiDeviceCards.map(async (entry) => {
        entry.status.textContent = `${entry.preset.width}×${entry.preset.height} · …`;
        const url = options.buildPreviewUrl({
          pcPath: activePcPath,
          component: snapshotComponent,
          width: entry.preset.width,
          height: entry.preset.height,
          scale: entry.preset.scale,
          colorScheme,
        });
        try {
          const resp = await fetchFn(url, { headers: { accept: 'application/json' } });
          if (disposed || gen !== multiRenderGen) return;
          const body = (await resp.json()) as NativePreviewResponse;
          if (disposed || gen !== multiRenderGen) return;
          if (!resp.ok || !body.ok || !body.preview) {
            entry.status.textContent = body.unavailable
              ? 'Click to stream live'
              : body.error || `HTTP ${resp.status}`;
            return;
          }
          okCount += 1;
          entry.img.src = `data:image/png;base64,${body.preview.pngBase64}`;
          entry.img.style.display = 'block';
          const timing = body.preview.cached
            ? 'cached'
            : `${(body.preview.compileMs ?? 0) + (body.preview.renderMs ?? 0)} ms`;
          entry.status.textContent = `${entry.preset.width}×${entry.preset.height} · ${timing}`;
        } catch {
          if (disposed || gen !== multiRenderGen) return;
          entry.status.textContent = 'Click to stream live';
        }
      }),
    );
    if (disposed || gen !== multiRenderGen) return;
    if (statusEl) {
      statusEl.textContent =
        okCount > 0
          ? `${displayLabel} · All ${okCount}/${presets.length} devices · synced`
          : `${displayLabel} · All ${presets.length} devices · click any device to stream`;
    }
  };

  const syncComponentOptions = () => {
    if (!componentSelectEl) return;
    if (availableComponents.length <= 1) {
      componentSelectEl.style.display = 'none';
      return;
    }
    componentSelectEl.style.display = 'inline-block';
    const current =
      selectedComponent ??
      latestNativePreview?.component ??
      availableComponents[0];
    componentSelectEl.textContent = '';
    for (const comp of availableComponents) {
      const opt = componentSelectEl.ownerDocument.createElement('option');
      opt.value = comp;
      opt.textContent = componentLabels[comp] ?? comp;
      if (comp === current) opt.selected = true;
      componentSelectEl.appendChild(opt);
    }
  };

  const setVisualMode = (liveCanvas: boolean) => {
    streamActiveMode = liveCanvas;
    if (canvasEl) canvasEl.style.display = liveCanvas ? 'block' : 'none';
    if (imgEl) imgEl.style.display = liveCanvas ? 'none' : 'block';
  };

  const sendStreamJson = (obj: Record<string, unknown>): boolean => {
    if (!ws || ws.readyState !== WebSocket.OPEN) return false;
    try {
      ws.send(JSON.stringify(obj));
      return true;
    } catch {
      return false;
    }
  };

  const closeStream = () => {
    streamGen += 1;
    wsConnected = false;
    hasReceivedStreamFrame = false;
    if (ws) {
      try {
        ws.onopen = null;
        ws.onmessage = null;
        ws.onerror = null;
        ws.onclose = null;
        ws.close();
      } catch {
        /* ignore */
      }
      ws = null;
    }
    streamDecoder?.reset();
  };

  const setStatusBadge = (
    shortText: string,
    detail: string,
    tone: 'live' | 'busy' | 'error' | 'idle' = 'idle',
  ) => {
    if (!statusEl) return;
    statusEl.textContent = shortText;
    statusEl.title = detail;
    statusEl.setAttribute('data-native-telemetry', detail);
    statusEl.style.color =
      tone === 'live'
        ? '#52ffd8'
        : tone === 'error'
          ? '#fb7185'
          : '#94a3b8';
  };

  const handleStreamJson = (msg: Record<string, unknown>) => {
    if (disposed) return;
    const type = msg.type;
    if (type === 'hello') {
      setErrorView(null);
      const w = typeof msg.width === 'number' ? msg.width : device.width;
      const h = typeof msg.height === 'number' ? msg.height : device.height;
      latestLogicalWidth = w;
      latestLogicalHeight = h;
      if (Array.isArray(msg.components) && msg.components.length > 0) {
        availableComponents = msg.components.filter((c): c is string => typeof c === 'string');
      }
      if (typeof msg.component === 'string' && msg.component) {
        selectedComponent = msg.component;
      }
      snapshotFallbackComponent =
        typeof msg.snapshotComponent === 'string' && msg.snapshotComponent
          ? msg.snapshotComponent
          : undefined;
      if (msg.componentLabels && typeof msg.componentLabels === 'object') {
        const nextLabels: Record<string, string> = {};
        for (const [k, v] of Object.entries(msg.componentLabels as Record<string, unknown>)) {
          if (typeof v === 'string' && v) nextLabels[k] = v;
        }
        componentLabels = nextLabels;
      }
      syncComponentOptions();
      syncDeviceFrameChrome();
      if (canvasEl && typeof msg.component === 'string') {
        canvasEl.setAttribute('data-native-component', msg.component);
      }
      setStatusBadge('● Live', `${displayLabel} · ${device.label} · Live 60fps`, 'live');
    } else if (type === 'rects') {
      if (typeof msg.width === 'number' && msg.width > 0) latestLogicalWidth = msg.width;
      if (typeof msg.height === 'number' && msg.height > 0) latestLogicalHeight = msg.height;
      if (msg.rects && typeof msg.rects === 'object') {
        const nextRects: Record<string, Box> = {};
        const nextSources: Record<string, string> = {};
        for (const [runtimeId, raw] of Object.entries(
          msg.rects as Record<string, Box & { sourceId?: string }>,
        )) {
          if (!raw) continue;
          nextRects[runtimeId] = {
            x: raw.x,
            y: raw.y,
            width: raw.width,
            height: raw.height,
          };
          nextSources[runtimeId] =
            typeof raw.sourceId === 'string' && raw.sourceId.length > 0 ? raw.sourceId : runtimeId;
        }
        latestNativeRects = nextRects;
        latestRectSourceIds = nextSources;
        syncProjectedRects();
      }
    } else if (type === 'clientState') {
      if (msg.state && typeof msg.state === 'object') {
        const next: Record<string, string> = {};
        for (const [k, v] of Object.entries(msg.state as Record<string, unknown>)) {
          if (typeof v === 'string') next[k] = v;
        }
        lastClientState = next;
      }
    } else if (type === 'stats') {
      const idle = msg.idle === true;
      const capMs = typeof msg.avgCaptureMs === 'number' ? msg.avgCaptureMs : 0;
      const modeTag = idle ? 'Live · Idle PNG' : 'Live · 60fps H.264';
      const perf = capMs > 0 ? ` · ${capMs.toFixed(1)} ms` : '';
      setStatusBadge('● Live', `${displayLabel} · ${device.label} · ${modeTag}${perf}`, 'live');
    }
  };

  const connectStream = () => {
    if (disposed || !options.buildStreamUrl || typeof WebSocket === 'undefined' || !containerEl) {
      void requestNativeRender();
      return;
    }
    const isHotReload = hasEverPaintedCanvas;
    closeStream();
    const myGen = streamGen;
    if (isHotReload) {
      // Zero-flicker hot-swap: keep the previous crisp canvas frame visible while the
      // new runner compiles and connects; atomic paint occurs on its first 0x02 PNG frame.
      setVisualMode(true);
    }
    setStatusBadge(
      isHotReload ? 'Updating…' : 'Starting…',
      isHotReload
        ? `${displayLabel} · hot-reloading…`
        : `${displayLabel} · starting live runner…`,
      'busy',
    );
    const rawUrl = options.buildStreamUrl({
      pcPath: activePcPath,
      component: selectedComponent,
      width: device.width,
      height: device.height,
      scale: device.scale,
      colorScheme,
    });
    const wsUrl = toWebSocketUrl(rawUrl);

    try {
      const sock = new WebSocket(wsUrl);
      sock.binaryType = 'arraybuffer';
      ws = sock;

      sock.onopen = () => {
        if (disposed || myGen !== streamGen) {
          sock.close();
          return;
        }
        wsConnected = true;
        setErrorView(null);
        if (lastClientState) {
          sendStreamJson({ type: 'restoreState', state: lastClientState });
        }
      };

      sock.onmessage = (ev) => {
        if (disposed || myGen !== streamGen) return;
        if (typeof ev.data === 'string') {
          try {
            handleStreamJson(JSON.parse(ev.data) as Record<string, unknown>);
          } catch {
            /* ignore malformed json */
          }
        } else if (ev.data instanceof ArrayBuffer) {
          streamDecoder?.push(ev.data);
        }
      };

      sock.onerror = () => {
        if (disposed || myGen !== streamGen) return;
        if (!hasReceivedStreamFrame) {
          if (!hasEverPaintedCanvas) {
            closeStream();
            setVisualMode(false);
            void requestNativeRender();
          } else {
            // Surface structured compiler diagnostics during hot-reload while preserving last good canvas
            void probeHotReloadDiagnostics();
          }
        }
      };

      sock.onclose = () => {
        if (disposed || myGen !== streamGen) return;
        wsConnected = false;
        if (!hasReceivedStreamFrame && !hasEverPaintedCanvas) {
          setVisualMode(false);
          void requestNativeRender();
        } else if (!hasReceivedStreamFrame && hasEverPaintedCanvas) {
          void probeHotReloadDiagnostics();
        } else if (statusEl) {
          statusEl.textContent = `${displayLabel} · stream closed`;
        }
      };
    } catch {
      if (!hasEverPaintedCanvas) {
        setVisualMode(false);
        void requestNativeRender();
      }
    }
  };

  const probeHotReloadDiagnostics = async () => {
    if (disposed || !fetchFn) return;
    const rawUrl = options.buildStreamUrl
      ? options.buildStreamUrl({
          pcPath: activePcPath,
          component: selectedComponent,
          width: device.width,
          height: device.height,
          scale: device.scale,
          colorScheme,
        })
      : options.buildPreviewUrl({
          pcPath: activePcPath,
          component: selectedComponent,
          width: device.width,
          height: device.height,
          scale: device.scale,
          colorScheme,
        });
    const httpUrl = rawUrl.replace(/^ws:/i, 'http:').replace(/^wss:/i, 'https:');
    try {
      const resp = await fetchFn(httpUrl, { headers: { accept: 'application/json' } });
      if (disposed || resp.ok) return;
      const body = (await resp.json()) as NativePreviewResponse;
      if (disposed) return;
      const msg = body.error || `Native hot-reload failed (HTTP ${resp.status})`;
      const diags = Array.isArray(body.diagnostics) ? body.diagnostics : [];
      setErrorView(msg, diags);
      if (statusEl) statusEl.textContent = `${displayLabel} · compile error`;
      options.onError?.(msg, diags);
    } catch {
      /* ignore transient probe failures */
    }
  };

  const requestNativeRender = async () => {
    if (disposed || !fetchFn || !containerEl) return;
    const gen = ++renderGen;
    activeAbort?.abort();
    const ctl = typeof AbortController !== 'undefined' ? new AbortController() : null;
    activeAbort = ctl;

    if (statusEl) {
      statusEl.textContent = `${displayLabel} · compiling…`;
    }

    const url = options.buildPreviewUrl({
      pcPath: activePcPath,
      component: selectedComponent,
      width: device.width,
      height: device.height,
      scale: device.scale,
      colorScheme,
    });

    try {
      const resp = await fetchFn(url, {
        headers: { accept: 'application/json' },
        signal: ctl?.signal,
      });
      if (disposed || gen !== renderGen) return;
      const body = (await resp.json()) as NativePreviewResponse;
      if (disposed || gen !== renderGen) return;

      if (!resp.ok || !body.ok || !body.preview) {
        const msg = body.error || `Native preview failed (HTTP ${resp.status})`;
        const diags = Array.isArray(body.diagnostics) ? body.diagnostics : [];
        setErrorView(msg, diags);
        setStatusBadge('Error', `${displayLabel} · error`, 'error');
        options.onError?.(msg, diags);
        return;
      }

      setErrorView(null);
      setVisualMode(false);
      latestNativePreview = body.preview;
      latestLogicalWidth = body.preview.width;
      latestLogicalHeight = body.preview.height;
      latestNativeRects = body.preview.rects ?? {};
      if (Array.isArray(body.components) && body.components.length > 0) {
        availableComponents = body.components;
      } else if (body.preview.component) {
        availableComponents = [body.preview.component];
      }
      if (!selectedComponent) {
        selectedComponent = body.preview.component;
      }
      syncComponentOptions();
      syncDeviceFrameChrome();

      if (imgEl) {
        imgEl.setAttribute('data-native-component', body.preview.component);
        imgEl.setAttribute('data-native-scheme', body.preview.colorScheme);
        imgEl.src = `data:image/png;base64,${body.preview.pngBase64}`;
      }
      const totalMs = (body.preview.compileMs ?? 0) + (body.preview.renderMs ?? 0);
      const timing = body.preview.cached ? 'cached' : `${totalMs} ms`;
      setStatusBadge('Ready', `${displayLabel} · ${device.label} · ${timing}`, 'live');
      syncProjectedRects();
    } catch (err) {
      if (disposed || gen !== renderGen) return;
      if (err instanceof Error && err.name === 'AbortError') return;
      const msg = err instanceof Error ? err.message : String(err);
      setErrorView(msg, []);
      setStatusBadge('Error', `${displayLabel} · error`, 'error');
      options.onError?.(msg, []);
    }
  };

  const mapPointerToLogical = (ev: MouseEvent | PointerEvent | WheelEvent): { x: number; y: number } | null => {
    if (!canvasEl) return null;
    const rect = canvasEl.getBoundingClientRect();
    if (rect.width <= 0 || rect.height <= 0) return null;
    const x = ((ev.clientX - rect.left) / rect.width) * latestLogicalWidth;
    const y = ((ev.clientY - rect.top) / rect.height) * latestLogicalHeight;
    return {
      x: Math.max(0, Math.min(latestLogicalWidth, x)),
      y: Math.max(0, Math.min(latestLogicalHeight, y)),
    };
  };

  const onWindowBlur = () => {
    isPointerDown = false;
    sendStreamJson({ type: 'key', action: 'releaseModifiers' });
  };

  const cleanupMount = () => {
    closeStream();
    activeAbort?.abort();
    activeAbort = null;
    resizeObserver?.disconnect();
    resizeObserver = null;
    if (typeof window !== 'undefined') {
      window.removeEventListener('blur', onWindowBlur);
    }
    if (containerEl) {
      containerEl.textContent = '';
      containerEl = null;
    }
    streamDecoder?.dispose();
    streamDecoder = null;
    canvasEl = null;
    imgEl = null;
    frameEl = null;
    multiDeviceEl = null;
    multiDeviceCards = [];
    multiDeviceMode = false;
    statusEl = null;
    errorEl = null;
    componentSelectEl = null;
    payloadInitialized = false;
  };

  const disposeHost = () => {
    if (disposed) return;
    disposed = true;
    cleanupMount();
    listeners.clear();
  };

  const authoring: AuthoringHost = {
    attachSurfaceElement(_surfaceId: SurfaceId, container: HTMLElement | null) {
      cleanupMount();
      if (!container || disposed) return;
      containerEl = container;
      const doc = container.ownerDocument;
      container.textContent = '';

      const stageWrap = doc.createElement('div');
      stageWrap.setAttribute('data-dotwork-native-surface', options.targetId);
      stageWrap.style.position = 'relative';
      stageWrap.style.width = '100%';
      stageWrap.style.height = '100%';
      stageWrap.style.display = 'flex';
      stageWrap.style.flexDirection = 'column';
      stageWrap.style.alignItems = 'center';
      stageWrap.style.justifyContent = 'center';
      stageWrap.style.gap = '10px';
      stageWrap.style.padding = '66px 16px 76px';
      stageWrap.style.boxSizing = 'border-box';
      stageWrap.style.overflow = 'hidden';

      const bar = doc.createElement('div');
      bar.setAttribute('data-dotwork-native-toolbar', 'true');
      bar.style.flexShrink = '0';
      bar.style.display = 'flex';
      bar.style.alignItems = 'center';
      bar.style.justifyContent = 'center';
      bar.style.flexWrap = 'wrap';
      bar.style.maxWidth = '100%';
      bar.style.gap = '4px';
      bar.style.padding = '3px 8px';
      bar.style.borderRadius = '16px';
      bar.style.background = 'rgba(15, 23, 42, 0.88)';
      bar.style.border = '1px solid rgba(148, 163, 184, 0.2)';
      bar.style.color = '#e2e8f0';
      bar.style.fontFamily = 'ui-sans-serif, -apple-system, BlinkMacSystemFont, sans-serif';
      bar.style.fontSize = '11px';
      bar.style.pointerEvents = 'auto';

      const deviceButtons: HTMLButtonElement[] = [];
      const refreshDeviceButtonStyles = () => {
        for (const btn of deviceButtons) {
          const btnId = btn.getAttribute('data-device-id');
          const active = multiDeviceMode ? btnId === '__all__' : btnId === device.id;
          btn.style.background = active ? 'rgba(82, 255, 216, 0.18)' : 'transparent';
          btn.style.color = active ? '#52ffd8' : '#cbd5e1';
          btn.style.borderColor = active ? 'rgba(82, 255, 216, 0.45)' : 'transparent';
        }
      };

      const activateSingleDevice = (preset: NativeDevicePreset) => {
        const wasMulti = multiDeviceMode;
        if (!wasMulti && device.id === preset.id) return;
        multiDeviceMode = false;
        device = preset;
        latestLogicalWidth = device.width;
        latestLogicalHeight = device.height;
        if (frameEl) frameEl.style.display = 'flex';
        if (multiDeviceEl) multiDeviceEl.style.display = 'none';
        refreshDeviceButtonStyles();
        syncDeviceFrameChrome();
        if (wsConnected) {
          sendStreamJson({
            type: 'resize',
            width: device.width,
            height: device.height,
            scale: device.scale,
          });
        } else if (options.buildStreamUrl && typeof WebSocket !== 'undefined') {
          connectStream();
        } else {
          void requestNativeRender();
        }
      };

      const activateMultiDevice = () => {
        if (multiDeviceMode) return;
        multiDeviceMode = true;
        if (frameEl) frameEl.style.display = 'none';
        if (multiDeviceEl) multiDeviceEl.style.display = 'grid';
        refreshDeviceButtonStyles();
        syncDeviceFrameChrome();
        emit({ kind: 'rectsUpdated', rects: {} });
        void requestMultiDeviceRender();
      };

      for (const preset of presets) {
        const btn = doc.createElement('button');
        btn.type = 'button';
        btn.setAttribute('data-device-id', preset.id);
        btn.textContent = preset.label;
        btn.style.border = '1px solid transparent';
        btn.style.borderRadius = '999px';
        btn.style.padding = '3px 8px';
        btn.style.cursor = 'pointer';
        btn.style.fontSize = '11px';
        btn.style.fontWeight = '600';
        btn.addEventListener('click', () => activateSingleDevice(preset));
        deviceButtons.push(btn);
        bar.appendChild(btn);
      }

      if (presets.length > 1) {
        const allBtn = doc.createElement('button');
        allBtn.type = 'button';
        allBtn.setAttribute('data-device-id', '__all__');
        allBtn.textContent = 'All';
        allBtn.title = 'Compare all device presets side-by-side';
        allBtn.style.border = '1px solid transparent';
        allBtn.style.borderRadius = '999px';
        allBtn.style.padding = '3px 8px';
        allBtn.style.cursor = 'pointer';
        allBtn.style.fontSize = '11px';
        allBtn.style.fontWeight = '600';
        allBtn.addEventListener('click', activateMultiDevice);
        deviceButtons.push(allBtn);
        bar.appendChild(allBtn);
      }
      refreshDeviceButtonStyles();

      const schemeBtn = doc.createElement('button');
      schemeBtn.type = 'button';
      schemeBtn.setAttribute('data-native-scheme-toggle', 'true');
      schemeBtn.textContent = colorScheme === 'dark' ? 'Dark' : 'Light';
      schemeBtn.style.border = '1px solid rgba(148, 163, 184, 0.28)';
      schemeBtn.style.borderRadius = '999px';
      schemeBtn.style.padding = '3px 8px';
      schemeBtn.style.cursor = 'pointer';
      schemeBtn.style.background = 'rgba(255, 255, 255, 0.06)';
      schemeBtn.style.color = '#f8fafc';
      schemeBtn.style.fontSize = '11px';
      schemeBtn.style.fontWeight = '600';
      schemeBtn.addEventListener('click', () => {
        colorScheme = colorScheme === 'dark' ? 'light' : 'dark';
        schemeBtn.textContent = colorScheme === 'dark' ? 'Dark' : 'Light';
        syncDeviceFrameChrome();
        if (multiDeviceMode) {
          void requestMultiDeviceRender();
        } else if (wsConnected) {
          sendStreamJson({ type: 'colorScheme', value: colorScheme });
        } else {
          void requestNativeRender();
        }
      });
      bar.appendChild(schemeBtn);

      const compSelect = doc.createElement('select');
      compSelect.setAttribute('data-native-component-select', 'true');
      compSelect.style.display = 'none';
      compSelect.style.background = 'rgba(15, 23, 42, 0.9)';
      compSelect.style.color = '#f8fafc';
      compSelect.style.border = '1px solid rgba(148, 163, 184, 0.28)';
      compSelect.style.borderRadius = '999px';
      compSelect.style.padding = '2px 8px';
      compSelect.style.height = '24px';
      compSelect.style.lineHeight = '18px';
      compSelect.style.whiteSpace = 'nowrap';
      compSelect.style.fontSize = '11px';
      compSelect.addEventListener('change', () => {
        selectedComponent = compSelect.value || undefined;
        if (multiDeviceMode) {
          void requestMultiDeviceRender();
        } else if (wsConnected && selectedComponent) {
          sendStreamJson({ type: 'component', name: selectedComponent });
        } else {
          void requestNativeRender();
        }
      });
      componentSelectEl = compSelect;
      bar.appendChild(compSelect);

      const statusSpan = doc.createElement('span');
      statusSpan.setAttribute('data-native-status', 'true');
      statusSpan.style.color = '#94a3b8';
      statusSpan.style.paddingLeft = '4px';
      statusSpan.style.fontWeight = '600';
      statusSpan.style.fontSize = '10.5px';
      statusSpan.style.whiteSpace = 'nowrap';
      statusSpan.textContent = 'Ready';
      statusSpan.title = `${displayLabel} · ready`;
      statusEl = statusSpan;
      bar.appendChild(statusSpan);

      const bezel = doc.createElement('div');
      bezel.setAttribute('data-dotwork-native-bezel', 'true');
      bezel.style.position = 'relative';
      bezel.style.flex = '1 1 auto';
      bezel.style.minHeight = '0';
      bezel.style.maxHeight = '100%';
      bezel.style.maxWidth = '100%';
      bezel.style.display = 'flex';
      bezel.style.alignItems = 'center';
      bezel.style.justifyContent = 'center';
      bezel.style.overflow = 'hidden';
      bezel.style.boxShadow = '0 24px 64px rgba(0, 0, 0, 0.55)';
      frameEl = bezel;
      syncDeviceFrameChrome();

      // Live WebCodecs / PNG interactive canvas
      const canvas = doc.createElement('canvas');
      canvas.setAttribute('data-dotwork-native-stream', options.targetId);
      canvas.tabIndex = 0;
      canvas.width = Math.round(device.width * device.scale);
      canvas.height = Math.round(device.height * device.scale);
      canvas.style.width = '100%';
      canvas.style.height = '100%';
      canvas.style.display = 'none';
      canvas.style.outline = 'none';
      canvas.style.userSelect = 'none';
      canvas.style.cursor = 'pointer';
      canvas.style.touchAction = 'none';

      canvas.addEventListener('pointerdown', (ev) => {
        if (!wsConnected) return;
        const pt = mapPointerToLogical(ev);
        if (!pt) return;
        isPointerDown = true;
        canvas.focus({ preventScroll: true });
        try {
          canvas.setPointerCapture?.(ev.pointerId);
        } catch {
          /* ignore */
        }
        sendStreamJson({ type: 'pointer', action: 'down', x: pt.x, y: pt.y });
      });

      canvas.addEventListener('pointermove', (ev) => {
        if (!wsConnected) return;
        const pt = mapPointerToLogical(ev);
        if (!pt) return;
        const now = performance.now();
        if (isPointerDown) {
          if (now - lastMoveSentAt < 12) return;
          lastMoveSentAt = now;
          sendStreamJson({ type: 'pointer', action: 'drag', x: pt.x, y: pt.y });
        } else {
          if (now - lastMoveSentAt < 32) return;
          lastMoveSentAt = now;
          sendStreamJson({ type: 'pointer', action: 'move', x: pt.x, y: pt.y });
        }
      });

      const handlePointerEnd = (ev: PointerEvent) => {
        if (!wsConnected || !isPointerDown) return;
        isPointerDown = false;
        const pt = mapPointerToLogical(ev);
        if (!pt) return;
        sendStreamJson({ type: 'pointer', action: 'up', x: pt.x, y: pt.y });
      };
      canvas.addEventListener('pointerup', handlePointerEnd);
      canvas.addEventListener('pointercancel', handlePointerEnd);

      canvas.addEventListener(
        'wheel',
        (ev) => {
          if (!wsConnected) return;
          const pt = mapPointerToLogical(ev);
          if (!pt) return;
          ev.preventDefault();
          sendStreamJson({
            type: 'wheel',
            x: pt.x,
            y: pt.y,
            deltaX: ev.deltaX,
            deltaY: ev.deltaY,
          });
        },
        { passive: false },
      );

      canvas.addEventListener('keydown', (ev) => {
        if (!wsConnected) return;
        if (ev.key === 'Backspace') {
          ev.preventDefault();
          ev.stopPropagation();
          sendStreamJson({ type: 'key', action: 'backspace' });
        } else if (ev.key === 'Enter') {
          ev.preventDefault();
          ev.stopPropagation();
          sendStreamJson({ type: 'key', action: 'enter' });
        } else if (ev.key === 'Escape') {
          ev.preventDefault();
          ev.stopPropagation();
          sendStreamJson({ type: 'key', action: 'escape' });
        } else if (ev.key.length === 1 && !ev.metaKey && !ev.ctrlKey && !ev.altKey) {
          ev.preventDefault();
          ev.stopPropagation();
          sendStreamJson({ type: 'key', action: 'text', text: ev.key });
        }
      });

      canvasEl = canvas;
      streamDecoder =
        typeof canvas.getContext === 'function'
          ? new SurfaceCanvasDecoder(canvas, {
              onKeyframeRequest: () => {
                sendStreamJson({ type: 'requestKeyframe' });
              },
              onPaint: () => {
                if (!hasReceivedStreamFrame) {
                  hasReceivedStreamFrame = true;
                  hasEverPaintedCanvas = true;
                  setVisualMode(true);
                  syncProjectedRects();
                }
              },
            })
          : null;
      bezel.appendChild(canvas);

      // Snapshot fallback image
      const img = doc.createElement('img');
      img.setAttribute('data-dotwork-native-frame', options.targetId);
      img.alt = `${options.targetId} native preview`;
      img.style.width = '100%';
      img.style.height = '100%';
      img.style.display = 'block';
      img.style.objectFit = 'contain';
      img.style.userSelect = 'none';
      img.draggable = false;
      img.addEventListener('load', () => syncProjectedRects());
      imgEl = img;
      bezel.appendChild(img);

      const errBox = doc.createElement('pre');
      errBox.setAttribute('data-dotwork-native-error', 'true');
      errBox.style.display = 'none';
      errBox.style.position = 'absolute';
      errBox.style.left = '16px';
      errBox.style.right = '16px';
      errBox.style.bottom = '16px';
      errBox.style.margin = '0';
      errBox.style.padding = '12px 14px';
      errBox.style.borderRadius = '10px';
      errBox.style.background = 'rgba(24, 10, 14, 0.94)';
      errBox.style.border = '1px solid rgba(248, 113, 113, 0.6)';
      errBox.style.color = '#fecaca';
      errBox.style.fontFamily = 'ui-monospace, SFMono-Regular, Menlo, monospace';
      errBox.style.fontSize = '12px';
      errBox.style.whiteSpace = 'pre-wrap';
      errBox.style.zIndex = '20';
      errorEl = errBox;

      // Multi-device side-by-side simultaneous viewport gallery (activated via "All" preset button)
      const gallery = doc.createElement('div');
      gallery.setAttribute('data-dotwork-native-multidevice', 'true');
      gallery.style.display = 'none';
      gallery.style.flex = '1 1 auto';
      gallery.style.minHeight = '0';
      gallery.style.width = '100%';
      gallery.style.maxWidth = '100%';
      gallery.style.height = '100%';
      gallery.style.gridTemplateColumns = `repeat(${Math.max(1, presets.length)}, minmax(0, 1fr))`;
      gallery.style.alignItems = 'center';
      gallery.style.justifyItems = 'center';
      gallery.style.gap = '16px';
      gallery.style.overflow = 'hidden';
      gallery.style.padding = '8px 16px';
      gallery.style.boxSizing = 'border-box';
      gallery.style.pointerEvents = 'auto';

      const builtCards: typeof multiDeviceCards = [];
      for (const preset of presets) {
        const card = doc.createElement('div');
        card.setAttribute('data-multi-device-card', preset.id);
        card.style.display = 'flex';
        card.style.flexDirection = 'column';
        card.style.alignItems = 'center';
        card.style.justifyContent = 'center';
        card.style.gap = '6px';
        card.style.width = '100%';
        card.style.height = '100%';
        card.style.minWidth = '0';
        card.style.minHeight = '0';
        card.style.overflow = 'hidden';
        card.style.cursor = 'pointer';
        card.title = `Click to focus ${preset.label} live 60fps stream`;
        card.addEventListener('click', () => activateSingleDevice(preset));

        const header = doc.createElement('div');
        header.style.display = 'flex';
        header.style.alignItems = 'center';
        header.style.gap = '6px';
        header.style.flexShrink = '0';
        header.style.fontFamily = 'ui-sans-serif, -apple-system, BlinkMacSystemFont, sans-serif';
        header.style.fontSize = '11px';
        header.style.color = '#e2e8f0';
        header.style.whiteSpace = 'nowrap';
        header.style.overflow = 'hidden';
        header.style.textOverflow = 'ellipsis';
        header.style.maxWidth = '100%';

        const titleSpan = doc.createElement('strong');
        titleSpan.textContent = preset.label;
        const metaSpan = doc.createElement('span');
        metaSpan.style.color = '#94a3b8';
        metaSpan.textContent = `${preset.width}×${preset.height}`;
        header.appendChild(titleSpan);
        header.appendChild(metaSpan);

        const miniBezel = doc.createElement('div');
        miniBezel.style.position = 'relative';
        miniBezel.style.width = '100%';
        miniBezel.style.flex = '0 1 auto';
        miniBezel.style.minWidth = '0';
        miniBezel.style.minHeight = '0';
        miniBezel.style.maxWidth = '100%';
        miniBezel.style.maxHeight = 'calc(100% - 24px)';
        miniBezel.style.aspectRatio = `${preset.width} / ${preset.height}`;
        miniBezel.style.borderRadius = `${Math.max(8, Math.round(preset.cornerRadius * 0.55))}px`;
        miniBezel.style.overflow = 'hidden';
        miniBezel.style.display = 'flex';
        miniBezel.style.alignItems = 'center';
        miniBezel.style.justifyContent = 'center';
        miniBezel.style.boxShadow = '0 16px 40px rgba(0, 0, 0, 0.45)';

        const miniImg = doc.createElement('img');
        miniImg.alt = `${preset.label} preview`;
        miniImg.style.width = '100%';
        miniImg.style.height = '100%';
        miniImg.style.objectFit = 'contain';
        miniImg.style.display = 'none';
        miniImg.draggable = false;
        miniBezel.appendChild(miniImg);

        card.appendChild(header);
        card.appendChild(miniBezel);
        gallery.appendChild(card);
        builtCards.push({ preset, card, bezel: miniBezel, img: miniImg, status: metaSpan });
      }
      multiDeviceEl = gallery;
      multiDeviceCards = builtCards;
      syncDeviceFrameChrome();

      stageWrap.appendChild(bar);
      stageWrap.appendChild(bezel);
      stageWrap.appendChild(gallery);
      stageWrap.appendChild(errBox);
      container.appendChild(stageWrap);

      if (typeof ResizeObserver !== 'undefined') {
        resizeObserver = new ResizeObserver(() => syncProjectedRects());
        resizeObserver.observe(stageWrap);
      }
      if (typeof window !== 'undefined') {
        window.addEventListener('blur', onWindowBlur);
      }

      if (options.buildStreamUrl && typeof WebSocket !== 'undefined') {
        connectStream();
      } else {
        void requestNativeRender();
      }
    },
  };

  const interaction: StageInteractionHost = {
    async hitTest(request: HitTestRequest): Promise<HitTestResult> {
      const hits: Array<{ id: string; box: Box; area: number }> = [];
      for (const [id, box] of Object.entries(projectedRects)) {
        if (
          box.width > 0 &&
          box.height > 0 &&
          request.point.x >= box.x &&
          request.point.x <= box.x + box.width &&
          request.point.y >= box.y &&
          request.point.y <= box.y + box.height
        ) {
          hits.push({ id, box, area: box.width * box.height });
        }
      }
      hits.sort((a, b) => b.area - a.area);
      const path: HitCandidate[] = hits.map(({ id, box }) => {
        const srcId = latestRectSourceIds[id] ?? id;
        return {
          ref: {
            targetId: options.targetId,
            surfaceId: request.surfaceId,
            mountPath: [],
            runtimeId: id,
            virtId: srcId,
            sourceId: srcId,
          },
          label: srcId,
          role: 'object',
          selectable: true,
          drillable: false,
          overlays: [
            {
              id: `hit:${id}`,
              shape: { kind: 'rect', box },
              tone: request.intent === 'hover' ? 'hover' : 'selection',
              label: srcId,
            },
          ],
        };
      });
      const target = path.length > 0 ? path[path.length - 1]! : null;
      if (request.intent === 'select' && target?.ref.sourceId && target.ref.runtimeId) {
        selectedRuntimeBySource.set(target.ref.sourceId, target.ref.runtimeId);
        emit({ kind: 'rectsUpdated', rects: buildStudioRectsMap() });
      }
      return {
        requestId: request.requestId,
        revision,
        target,
        path,
      };
    },
  };

  return {
    send(command: RendererCommand) {
      if (disposed) return;
      switch (command.kind) {
        case 'applyPayload': {
          revision += 1;
          const p = command.payload as {
            pcPath?: string;
            previewableComponents?: string[];
            defaultComponent?: string;
          } | null;
          const nextPcPath = typeof p?.pcPath === 'string' && p.pcPath ? p.pcPath : undefined;
          const pcPathChanged = Boolean(nextPcPath && nextPcPath !== activePcPath);
          if (pcPathChanged) {
            activePcPath = nextPcPath;
            selectedComponent = undefined;
            availableComponents = [];
            lastClientState = null;
            selectedRuntimeBySource.clear();
          }
          if ((!wsConnected || pcPathChanged) && p && Array.isArray(p.previewableComponents) && p.previewableComponents.length > 0) {
            availableComponents = p.previewableComponents;
            if (!selectedComponent || !availableComponents.includes(selectedComponent)) {
              selectedComponent = p.defaultComponent ?? availableComponents[availableComponents.length - 1];
            }
            syncComponentOptions();
          }
          if (multiDeviceMode) {
            void requestMultiDeviceRender();
          } else if (options.buildStreamUrl && typeof WebSocket !== 'undefined') {
            // Skip redundant reconnect on initial payload right after attachSurfaceElement;
            // reconnect cleanly on subsequent `.pc` edits or page switches!
            if (payloadInitialized || pcPathChanged) {
              connectStream();
            }
            payloadInitialized = true;
          } else {
            void requestNativeRender();
          }
          break;
        }
        case 'setVariants': {
          const darkFlag = command.variants?.dark ?? command.variants?.['color-scheme'];
          if (typeof darkFlag === 'boolean') {
            colorScheme = darkFlag ? 'dark' : 'light';
            syncDeviceFrameChrome();
          }
          if (multiDeviceMode) {
            void requestMultiDeviceRender();
          } else if (wsConnected) {
            sendStreamJson({ type: 'colorScheme', value: colorScheme });
          } else {
            void requestNativeRender();
          }
          break;
        }
        case 'resetSim': {
          if (options.buildStreamUrl && typeof WebSocket !== 'undefined') {
            connectStream();
          } else {
            void requestNativeRender();
          }
          break;
        }
        case 'dispose': {
          disposeHost();
          break;
        }
      }
    },
    subscribe(listener) {
      listeners.add(listener);
      return () => {
        listeners.delete(listener);
      };
    },
    async captureFrame() {
      if (streamActiveMode && canvasEl) {
        try {
          return {
            dataUrl: canvasEl.toDataURL('image/png'),
            width: canvasEl.width,
            height: canvasEl.height,
            format: 'png',
          };
        } catch {
          return null;
        }
      }
      if (!latestNativePreview) return null;
      return {
        dataUrl: `data:image/png;base64,${latestNativePreview.pngBase64}`,
        width: latestNativePreview.pixelWidth ?? Math.round(latestNativePreview.width * latestNativePreview.scale),
        height: latestNativePreview.pixelHeight ?? Math.round(latestNativePreview.height * latestNativePreview.scale),
        format: 'png',
      };
    },
    dispose: disposeHost,
    authoring,
    interaction,
  };
}

export interface SurfacePrimitivesDescriptor {
  stack: string;
  row: string;
  overlay?: string;
  text: string;
  icon?: string;
  iconArgName?: string;
}

const DEFAULT_SURFACE_PRIMITIVES: SurfacePrimitivesDescriptor = {
  stack: 'Box',
  row: 'Row',
  text: 'Text',
  icon: 'Icon',
};

export interface NativeSurfacePluginSpec {
  /** Target ID owned by this plugin (e.g. a native or streamed target). */
  targetId: string;
  /** Human-readable label shown in Studio. */
  label?: string;
  /** Category label shown in Studio (defaults to `'Native'`). */
  categoryLabel?: string;
  /** Plural label shown in Studio (defaults to `'Views'`). */
  pluralLabel?: string;
  /** Device presets supplied by this target engine. */
  presets?: readonly NativeDevicePreset[];
  /** Declarative element primitive names supplied by this target engine. */
  primitives?: SurfacePrimitivesDescriptor;
  /** Optional explicit canvas tools override (when omitted, synthesized strictly from `primitives`). */
  canvasTools?: readonly CanvasToolSpec[];
  /** Optional explicit canvas gesture mutation handler override. */
  buildToolGestureOps?: RenderEnginePlugin['buildToolGestureOps'];
  /** Resolve snapshot/stream URL builders for each mounted host instance. */
  resolvePreview: (ctx: RenderEngineHostContext) => {
    buildPreviewUrl: NativeSurfaceHostOptions['buildPreviewUrl'];
    buildStreamUrl?: NativeSurfaceHostOptions['buildStreamUrl'];
    initialPcPath?: string;
    presets?: readonly NativeDevicePreset[];
    initialDevice?: string;
    initialColorScheme?: 'dark' | 'light';
    fetchImpl?: typeof fetch;
  };
  capabilities?: Partial<EngineCapabilities>;
  onError?: NativeSurfaceHostOptions['onError'];
}

function findEditableNativeElementNode(
  entityId: string | null | undefined,
  pcTree: PcLayerTree | null | undefined,
): PcLayerNode | null {
  if (!entityId || !pcTree?.nodes?.length) return null;
  const walk = (nodes: readonly PcLayerNode[]): PcLayerNode | null => {
    for (const n of nodes) {
      if (n.virtId === entityId || n.sourceId === entityId) {
        if (!n.isFallbackPreview && n.sourceId && (n.kind === 'element' || n.kind === 'instance')) {
          return n;
        }
        return null;
      }
      if (n.children?.length) {
        const hit = walk(n.children);
        if (hit) return hit;
      }
    }
    return null;
  };
  return walk(pcTree.nodes);
}

/**
 * Universal direct-manipulation adapter for streamed native surfaces (SwiftUI, Compose, Flutter, …).
 * Exposes truthful 8-handle box resizing that projects stage pixels back into native logical points
 * and commits canonical Paperclip `width` / `height` style declarations only for changed axes.
 */
export function createNativeSelectionManipulator(
  getLogicalScale: () => { x: number; y: number } = () => ({ x: 1, y: 1 }),
): EngineSelectionManipulator {
  return {
    describeSelection(ctx: SelectionManipulatorContext) {
      const node = findEditableNativeElementNode(ctx.entityId, ctx.pcTree);
      if (!node) {
        return {
          canMove: false,
          canResizeBox: false,
          canScale: false,
          canRotate: false,
        };
      }
      return {
        canMove: false,
        canResizeBox: true,
        canScale: false,
        canRotate: false,
      };
    },

    planTransform(
      gesture: SelectionTransformGesture,
      ctx: SelectionManipulatorContext,
    ): SelectionTransformPlan | null {
      if (gesture.kind !== 'resizeBox' || gesture.phase !== 'end') return null;
      const node = findEditableNativeElementNode(ctx.entityId, ctx.pcTree);
      if (!node?.sourceId) return null;

      const scale = getLogicalScale();
      const sx = Number.isFinite(scale.x) && scale.x > 0 ? scale.x : 1;
      const sy = Number.isFinite(scale.y) && scale.y > 0 ? scale.y : 1;

      const widthChanged = Math.abs(gesture.nextBox.width - ctx.box.width) >= 1;
      const heightChanged = Math.abs(gesture.nextBox.height - ctx.box.height) >= 1;
      const ops: PcMutationOp[] = [];

      if (widthChanged) {
        const logicalW = Math.max(8, Math.round(gesture.nextBox.width / sx));
        ops.push({
          op: 'setElementStyleDecl',
          elementId: node.sourceId,
          property: 'width',
          value: { kind: 'raw', value: `${logicalW}px` },
        });
      }
      if (heightChanged) {
        const logicalH = Math.max(8, Math.round(gesture.nextBox.height / sy));
        ops.push({
          op: 'setElementStyleDecl',
          elementId: node.sourceId,
          property: 'height',
          value: { kind: 'raw', value: `${logicalH}px` },
        });
      }
      if (ops.length === 0) return null;
      return {
        kind: 'pcMutate',
        label: `Resize ${ctx.entityLabel}`,
        ops,
      };
    },
  };
}

export const NATIVE_CANVAS_TOOLS: readonly CanvasToolSpec[] = [
  { id: 'select', label: 'Select', icon: 'select', shortcut: 'V', cursor: 'default' },
  { id: 'frame', label: 'Container', icon: 'box', shortcut: 'F', cursor: 'crosshair' },
  { id: 'text', label: 'Text', icon: 'text', shortcut: 'T', cursor: 'text' },
];

/**
 * Synthesize only the two universal UI primitives (`Container` + `Text`, alongside `Select`)
 * when backed by a surface's declared `primitives`. Non-UI stream surfaces (e.g. 3D/game/shader
 * viewports that omit `primitives`) get `undefined` so Studio hides UI layout tools automatically.
 */
export function buildCanvasToolsFromPrimitives(
  primitives?: SurfacePrimitivesDescriptor,
): readonly CanvasToolSpec[] | undefined {
  if (!primitives) return undefined;
  const tools: CanvasToolSpec[] = [
    { id: 'select', label: 'Select', icon: 'select', shortcut: 'V', cursor: 'default' },
  ];
  if (primitives.stack?.trim()) {
    tools.push({ id: 'frame', label: 'Container', icon: 'box', shortcut: 'F', cursor: 'crosshair' });
  }
  if (primitives.text?.trim()) {
    tools.push({ id: 'text', label: 'Text', icon: 'text', shortcut: 'T', cursor: 'text' });
  }
  return tools.length > 1 ? tools : undefined;
}

const NATIVE_LAYOUT_CONTROL_ID = 'native.layout.direction';

/**
 * Generic Design-tab Container Layout switcher driven strictly by `SurfacePrimitivesDescriptor`
 * (`stack` / `row` / optional `overlay`). Clicking Vertical / Horizontal / Overlay emits a
 * reversible `setElementTag` AST op so designers think in one Container primitive while generated
 * code stays 100% idiomatic native (`VStack`/`HStack`/`ZStack`, `Column`/`Row`/`Box`, etc.).
 */
export function createNativeContainerStyleSchema(
  primitives: SurfacePrimitivesDescriptor,
): EnginePcStyleSchema {
  const options: Array<{ value: string; label: string }> = [];
  if (primitives.stack?.trim()) {
    options.push({ value: primitives.stack.trim(), label: 'Vertical' });
  }
  if (primitives.row?.trim() && primitives.row.trim() !== primitives.stack?.trim()) {
    options.push({ value: primitives.row.trim(), label: 'Horizontal' });
  }
  if (
    primitives.overlay?.trim() &&
    !options.some((o) => o.value === primitives.overlay!.trim())
  ) {
    options.push({ value: primitives.overlay.trim(), label: 'Overlay' });
  }
  const allowedTags = new Set(options.map((o) => o.value));

  return {
    ownsControl: (controlId: string) => controlId === NATIVE_LAYOUT_CONTROL_ID,
    buildSections: ({ node }): InspectorSection[] => {
      if (options.length < 2) return [];
      const tag = typeof node.tag === 'string' ? node.tag.trim() : '';
      if (!tag || !allowedTags.has(tag)) return [];
      if ('isReadOnly' in node && node.isReadOnly) return [];
      return [
        {
          id: 'native.layout',
          title: 'Layout',
          scope: 'entity',
          tab: 'design',
          replacesRawStyles: false,
          controls: [
            {
              kind: 'pills',
              id: NATIVE_LAYOUT_CONTROL_ID,
              label: 'Direction',
              value: tag,
              options,
            },
          ],
        },
      ];
    },
    buildMutations: (controlId: string, value: InspectorControlValue, { elementId }): PcMutationOp[] => {
      if (controlId !== NATIVE_LAYOUT_CONTROL_ID || typeof value !== 'string') return [];
      const nextTag = value.trim();
      if (!allowedTags.has(nextTag)) return [];
      return [{ op: 'setElementTag', elementId, tag: nextTag }];
    },
    buildResetMutations: (controlId: string, { elementId }): PcMutationOp[] => {
      if (controlId !== NATIVE_LAYOUT_CONTROL_ID || !primitives.stack?.trim()) return [];
      return [{ op: 'setElementTag', elementId, tag: primitives.stack.trim() }];
    },
  };
}

export function buildNativeToolGestureOps(
  gesture: CanvasToolGesture,
  context: { targetId: string; parentId: string; sceneIndex?: number; scopeLabel?: string },
  primitives: SurfacePrimitivesDescriptor = DEFAULT_SURFACE_PRIMITIVES,
): CanvasToolCommitPlan | null {
  const toolId = gesture.toolId;
  if (!toolId || toolId === 'select') return null;
  const uid = `${Date.now().toString(36).slice(-4)}${Math.floor(Math.random() * 1296).toString(36)}`;
  const stackTag = primitives.stack || DEFAULT_SURFACE_PRIMITIVES.stack;
  const rowTag = primitives.row || DEFAULT_SURFACE_PRIMITIVES.row;
  const textTag = primitives.text || DEFAULT_SURFACE_PRIMITIVES.text;
  const iconTag = primitives.icon || DEFAULT_SURFACE_PRIMITIVES.icon || 'Icon';

  const emptySpan = { start: 0, end: 0, line: 0, col: 0 };

  if (toolId === 'text') {
    const id = `text_${uid}`;
    return {
      label: `Insert ${textTag}`,
      ops: [
        {
          op: 'insertChildElement',
          parentId: context.parentId,
          element: {
            id,
            tag: textTag,
            name: null,
            args: [],
            styles: [],
            overrides: [],
            children: [
              {
                kind: 'text',
                id: `${id}_t`,
                value: { kind: 'str', value: 'New label' },
                span: emptySpan,
              },
            ],
            span: emptySpan,
          },
        },
        {
          op: 'setElementStyleDecl',
          elementId: id,
          property: 'color',
          value: { kind: 'hexColor', value: '#f8fafc' },
        },
        {
          op: 'setElementStyleDecl',
          elementId: id,
          property: 'fontSize',
          value: { kind: 'measurement', value: 16, unit: 'px' },
        },
        {
          op: 'setElementStyleDecl',
          elementId: id,
          property: 'fontWeight',
          value: { kind: 'raw', value: '600' },
        },
      ],
    };
  }

  if (toolId === 'image') {
    const id = `icon_${uid}`;
    return {
      label: `Insert ${iconTag}`,
      ops: [
        {
          op: 'insertChildElement',
          parentId: context.parentId,
          element: {
            id,
            tag: iconTag,
            name: null,
            args: primitives.iconArgName
              ? [[primitives.iconArgName, { kind: 'str', value: 'sparkles' }]]
              : [],
            styles: [],
            overrides: [],
            children: [],
            span: emptySpan,
          },
        },
        {
          op: 'setElementStyleDecl',
          elementId: id,
          property: 'color',
          value: { kind: 'hexColor', value: '#52ffd8' },
        },
        {
          op: 'setElementStyleDecl',
          elementId: id,
          property: 'fontSize',
          value: { kind: 'measurement', value: 22, unit: 'px' },
        },
      ],
    };
  }

  const isRow = toolId === 'box';
  const id = `${isRow ? 'row' : 'card'}_${uid}`;
  return {
    label: isRow ? `Insert ${rowTag}` : `Insert ${stackTag} Card`,
    ops: [
      {
        op: 'insertChildElement',
        parentId: context.parentId,
        element: {
          id,
          tag: isRow ? rowTag : stackTag,
          name: null,
          args: [],
          styles: [],
          overrides: [],
          children: [
            {
              kind: 'element',
              id: `${id}_lbl`,
              tag: textTag,
              name: null,
              args: [],
              styles: [],
              overrides: [],
              children: [
                {
                  kind: 'text',
                  id: `${id}_txt`,
                  value: { kind: 'str', value: isRow ? 'Row Item' : 'Card Title' },
                  span: emptySpan,
                },
              ],
              span: emptySpan,
            },
          ],
          span: emptySpan,
        },
      },
      {
        op: 'setElementStyleDecl',
        elementId: id,
        property: 'width',
        value: { kind: 'measurement', value: 100, unit: '%' },
      },
      {
        op: 'setElementStyleDecl',
        elementId: id,
        property: 'padding',
        value: { kind: 'measurement', value: 16, unit: 'px' },
      },
      {
        op: 'setElementStyleDecl',
        elementId: id,
        property: 'gap',
        value: { kind: 'measurement', value: 8, unit: 'px' },
      },
      {
        op: 'setElementStyleDecl',
        elementId: id,
        property: 'background',
        value: { kind: 'hexColor', value: '#151b26' },
      },
      {
        op: 'setElementStyleDecl',
        elementId: id,
        property: 'borderRadius',
        value: { kind: 'measurement', value: 16, unit: 'px' },
      },
      {
        op: 'setElementStyleDecl',
        elementId: `${id}_lbl`,
        property: 'color',
        value: { kind: 'hexColor', value: '#f8fafc' },
      },
      {
        op: 'setElementStyleDecl',
        elementId: `${id}_lbl`,
        property: 'fontSize',
        value: { kind: 'measurement', value: 15, unit: 'px' },
      },
      {
        op: 'setElementStyleDecl',
        elementId: `${id}_lbl`,
        property: 'fontWeight',
        value: { kind: 'raw', value: '600' },
      },
    ],
  };
}

/**
 * Wrap any external native/streaming runner into a universal, target-agnostic
 * `RenderEnginePlugin` — zero Studio core coupling and zero hardcoded target IDs.
 */
export function defineStreamSurfacePlugin(spec: NativeSurfacePluginSpec): RenderEnginePlugin {
  const label = spec.label ?? spec.targetId;
  const declaredPrimitives = spec.primitives;
  const derivedTools = spec.canvasTools ?? buildCanvasToolsFromPrimitives(declaredPrimitives);
  const derivedGestureHandler =
    spec.buildToolGestureOps ??
    (declaredPrimitives
      ? (gesture, context) => buildNativeToolGestureOps(gesture, context, declaredPrimitives)
      : undefined);
  let activeLogicalScale = { x: 1, y: 1 };
  const capabilities: EngineCapabilities = {
    targetId: spec.targetId,
    label,
    categoryLabel: spec.categoryLabel ?? 'Native',
    pluralLabel: spec.pluralLabel ?? 'Views',
    surfaceKind: 'dom',
    ...(declaredPrimitives?.stack ? { defaultElementTag: declaredPrimitives.stack } : {}),
    interaction: {
      hitTest: true,
      drillIn: false,
      geometryCadence: 'on-layout',
      measurements: [],
      dropPlacements: [],
    },
    clockModel: 'simulation',
    supportsNodeRects: true,
    supportsComputedProps: false,
    supportsVariants: true,
    supportsTimeline: false,
    supportsScenes: false,
    supportsDrivers: false,
    supportsCues: false,
    supportsRollSweep: false,
    supportsCutout: false,
    supportsMultiSurface: false,
    supportsChildMounts: false,
    supportsBundleExport: false,
    ...spec.capabilities,
  };

  return {
    targetId: spec.targetId,
    capabilities,
    ...(declaredPrimitives
      ? { pcStyleSchema: createNativeContainerStyleSchema(declaredPrimitives) }
      : {}),
    selectionManipulator: createNativeSelectionManipulator(() => activeLogicalScale),
    ...(declaredPrimitives
      ? {
          buildStarterPage: (compName: string) =>
            `target ${spec.targetId}\n\npublic component ${compName} {\n  render ${declaredPrimitives.stack} {\n    style {\n      width: 100%\n      height: 100%\n      padding: 20px\n      gap: 14px\n      background: #0b0e14\n    }\n    ${declaredPrimitives.text} {\n      style {\n        color: #f8fafc\n        fontSize: 26px\n        fontWeight: 700\n      }\n      text "${compName}"\n    }\n  }\n}\n`,
        }
      : {}),
    ...(derivedTools ? { canvasTools: derivedTools } : {}),
    ...(derivedGestureHandler ? { buildToolGestureOps: derivedGestureHandler } : {}),
    createHost(ctx: RenderEngineHostContext): StageHost {
      const resolved = spec.resolvePreview(ctx);
      return createNativeSurfaceHost({
        targetId: spec.targetId,
        displayLabel: label,
        initialPcPath: resolved.initialPcPath,
        presets: resolved.presets ?? spec.presets,
        buildPreviewUrl: resolved.buildPreviewUrl,
        buildStreamUrl: resolved.buildStreamUrl,
        initialDevice: resolved.initialDevice,
        initialColorScheme: resolved.initialColorScheme,
        fetchImpl: resolved.fetchImpl,
        onError: spec.onError,
        onLogicalScaleChange: (scale) => {
          activeLogicalScale = scale;
        },
      });
    },
  };
}

/** Backwards-compatible alias for `defineStreamSurfacePlugin`. */
export const defineNativeSurfacePlugin = defineStreamSurfacePlugin;

/** Server-advertised descriptor from `Session::snapshot_json().surfaceRunner`. */
export interface SurfaceRunnerDescriptor {
  targetId: string;
  label: string;
  categoryLabel?: string;
  pluralLabel?: string;
  supportsStream?: boolean;
  supportsSnapshot?: boolean;
  presets?: NativeDevicePreset[];
  primitives?: SurfacePrimitivesDescriptor;
}

/**
 * Create a `RenderEnginePlugin` directly from a server-advertised `surfaceRunner` descriptor
 * so thin Studio shells (`dotwork-web`, `dotwork-desktop`) never hardcode target IDs or device presets.
 */
export function createStreamSurfacePluginFromDescriptor(
  descriptor: SurfaceRunnerDescriptor,
  sessionEndpoint: string,
  activePcPath: string,
): RenderEnginePlugin {
  const encodePcPath = (rawPath: string) =>
    rawPath
      .replace(/^\/+/, '')
      .split('/')
      .map((seg) => encodeURIComponent(seg))
      .join('/');
  const base = sessionEndpoint.replace(/\/$/, '');
  const buildQs = ({ component, width, height, scale, colorScheme }: SurfaceUrlParams) => {
    const qs = new URLSearchParams({
      width: String(width),
      height: String(height),
      scale: String(scale),
      colorScheme,
    });
    if (component) qs.set('component', component);
    return qs.toString();
  };
  return defineStreamSurfacePlugin({
    targetId: descriptor.targetId,
    label: descriptor.label,
    categoryLabel: descriptor.categoryLabel,
    pluralLabel: descriptor.pluralLabel,
    presets: descriptor.presets && descriptor.presets.length > 0 ? descriptor.presets : undefined,
    primitives: descriptor.primitives,
    resolvePreview: () => ({
      initialPcPath: activePcPath,
      buildPreviewUrl: (p) => `${base}/native-preview/${encodePcPath(p.pcPath ?? activePcPath)}?${buildQs(p)}`,
      buildStreamUrl:
        descriptor.supportsStream !== false
          ? (p) => `${base}/surface-stream/${encodePcPath(p.pcPath ?? activePcPath)}?${buildQs(p)}`
          : undefined,
    }),
  });
}
