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

import type {
  AuthoringHost,
  Box,
  EngineCapabilities,
  HitCandidate,
  HitTestRequest,
  HitTestResult,
  RenderEngineHostContext,
  RenderEnginePlugin,
  RendererCommand,
  RendererFact,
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
  component?: string;
  width: number;
  height: number;
  scale: number;
  colorScheme: 'dark' | 'light';
}

export interface NativeSurfaceHostOptions {
  /** Target ID owned by this host (e.g. `'swiftui'`, `'compose'`, `'flutter'`). */
  targetId: string;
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

function hex2(n: number): string {
  return n.toString(16).padStart(2, '0');
}

function toWebSocketUrl(raw: string): string {
  if (/^wss?:\/\//i.test(raw)) return raw;
  if (/^https?:\/\//i.test(raw)) return raw.replace(/^http/i, 'ws');
  if (typeof window !== 'undefined' && window.location) {
    const proto = window.location.protocol === 'https:' ? 'wss:' : 'ws:';
    const path = raw.startsWith('/') ? raw : `/${raw}`;
    return `${proto}//${window.location.host}${path}`;
  }
  return raw;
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
  let canvasCtx: CanvasRenderingContext2D | null = null;
  let imgEl: HTMLImageElement | null = null;
  let frameEl: HTMLElement | null = null;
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
  let decoder: VideoDecoder | null = null;
  let awaitingKey = true;
  let streamActiveMode = false;
  let hasReceivedStreamFrame = false;
  let hasEverPaintedCanvas = false;
  let lastClientState: Record<string, string> | null = null;
  let h264Supported = typeof VideoDecoder !== 'undefined';
  let isPointerDown = false;
  let lastMoveSentAt = 0;
  let payloadInitialized = false;

  let device: NativeDevicePreset =
    presets.find((d) => d.id === options.initialDevice) ?? presets[0]!;
  let colorScheme: 'dark' | 'light' = options.initialColorScheme ?? 'dark';
  let selectedComponent: string | undefined = undefined;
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
    if (!frameEl) return;
    frameEl.style.borderRadius = `${device.cornerRadius}px`;
    frameEl.style.aspectRatio = `${device.width} / ${device.height}`;
    frameEl.style.background = colorScheme === 'light' ? '#f5f7fb' : '#0a0f1c';
    frameEl.style.border =
      colorScheme === 'light'
        ? '1px solid rgba(15, 23, 42, 0.14)'
        : '1px solid rgba(148, 163, 184, 0.22)';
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
      opt.textContent = comp === 'DotworkPreviewRoot' ? 'Interactive App' : comp;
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
    awaitingKey = true;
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
    if (decoder) {
      try {
        decoder.close();
      } catch {
        /* ignore */
      }
      decoder = null;
    }
  };

  const handleStreamBinary = (ab: ArrayBuffer) => {
    if (disposed || !canvasEl || !canvasCtx || ab.byteLength < 12) return;
    const view = new DataView(ab);
    const msgType = view.getUint8(0);

    if (msgType === 0x01) {
      // VideoConfig (avcC) — MUST configure synchronously before the next 0x03 IDR chunk arrives!
      if (!h264Supported) return;
      const codedWidth = view.getUint16(4, true);
      const codedHeight = view.getUint16(6, true);
      const profile = view.getUint8(8);
      const compat = view.getUint8(9);
      const level = view.getUint8(10);
      const codec = `avc1.${hex2(profile)}${hex2(compat)}${hex2(level)}`;
      const description = new Uint8Array(ab, 12);
      const cfg: VideoDecoderConfig = {
        codec,
        codedWidth,
        codedHeight,
        description,
        optimizeForLatency: true,
        hardwareAcceleration: 'prefer-hardware',
      };
      if (decoder) {
        try {
          decoder.close();
        } catch {
          /* ignore */
        }
      }
      try {
        decoder = new VideoDecoder({
          output: (frame) => {
            if (!disposed && canvasEl && canvasCtx) {
              if (canvasEl.width !== frame.displayWidth || canvasEl.height !== frame.displayHeight) {
                canvasEl.width = frame.displayWidth;
                canvasEl.height = frame.displayHeight;
              }
              canvasCtx.drawImage(frame, 0, 0, canvasEl.width, canvasEl.height);
              if (!hasReceivedStreamFrame) {
                hasReceivedStreamFrame = true;
                hasEverPaintedCanvas = true;
                setVisualMode(true);
                syncProjectedRects();
              }
            }
            frame.close();
          },
          error: () => {
            awaitingKey = true;
            sendStreamJson({ type: 'requestKeyframe' });
          },
        });
        decoder.configure(cfg);
        awaitingKey = true;
      } catch {
        h264Supported = false;
        decoder = null;
      }
    } else if (msgType === 0x03) {
      // H264Chunk (AVCC)
      if (!decoder || decoder.state !== 'configured') return;
      const isKey = (view.getUint8(1) & 1) !== 0;
      if (awaitingKey && !isKey) return;
      awaitingKey = false;
      const tsUs = view.getUint32(8, true);
      const data = new Uint8Array(ab, 12);
      try {
        decoder.decode(
          new EncodedVideoChunk({
            type: isKey ? 'key' : 'delta',
            timestamp: tsUs,
            data,
          }),
        );
      } catch {
        awaitingKey = true;
      }
    } else if (msgType === 0x02) {
      // Lossless PNG (instant first paint, idle-settle sharpness, or PNG-only runner)
      const pw = view.getUint16(4, true);
      const ph = view.getUint16(6, true);
      const blob = new Blob([new Uint8Array(ab, 12)], { type: 'image/png' });
      if (typeof createImageBitmap === 'function') {
        void createImageBitmap(blob)
          .then((bmp) => {
            if (disposed || !canvasEl || !canvasCtx) {
              bmp.close();
              return;
            }
            if (canvasEl.width !== pw || canvasEl.height !== ph) {
              canvasEl.width = pw;
              canvasEl.height = ph;
            }
            canvasCtx.drawImage(bmp, 0, 0, canvasEl.width, canvasEl.height);
            bmp.close();
            if (!hasReceivedStreamFrame) {
              hasReceivedStreamFrame = true;
              hasEverPaintedCanvas = true;
              setVisualMode(true);
              syncProjectedRects();
            }
          })
          .catch(() => {});
      }
    }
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
      syncComponentOptions();
      syncDeviceFrameChrome();
      if (canvasEl && typeof msg.component === 'string') {
        canvasEl.setAttribute('data-native-component', msg.component);
      }
      if (statusEl) {
        statusEl.textContent = `${displayLabel} · ${device.label} · Live 60fps`;
      }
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
      if (statusEl) {
        const idle = msg.idle === true;
        const capMs = typeof msg.avgCaptureMs === 'number' ? msg.avgCaptureMs : 0;
        const modeTag = idle ? 'Live · Idle PNG' : 'Live · 60fps H.264';
        const perf = capMs > 0 ? ` · ${capMs.toFixed(1)} ms` : '';
        statusEl.textContent = `${displayLabel} · ${device.label} · ${modeTag}${perf}`;
      }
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
    if (statusEl) {
      statusEl.textContent = isHotReload
        ? `${displayLabel} · hot-reloading…`
        : `${displayLabel} · starting live runner…`;
    }
    const rawUrl = options.buildStreamUrl({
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
          handleStreamBinary(ev.data);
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
          component: selectedComponent,
          width: device.width,
          height: device.height,
          scale: device.scale,
          colorScheme,
        })
      : options.buildPreviewUrl({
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
        if (statusEl) statusEl.textContent = `${displayLabel} · error`;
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
      if (statusEl) {
        const totalMs = (body.preview.compileMs ?? 0) + (body.preview.renderMs ?? 0);
        const timing = body.preview.cached ? 'cached' : `${totalMs} ms`;
        statusEl.textContent = `${displayLabel} · ${device.label} · ${timing}`;
      }
      syncProjectedRects();
    } catch (err) {
      if (disposed || gen !== renderGen) return;
      if (err instanceof Error && err.name === 'AbortError') return;
      const msg = err instanceof Error ? err.message : String(err);
      setErrorView(msg, []);
      if (statusEl) statusEl.textContent = `${displayLabel} · error`;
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
    canvasEl = null;
    canvasCtx = null;
    imgEl = null;
    frameEl = null;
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
      stageWrap.style.padding = '76px 24px 64px';
      stageWrap.style.boxSizing = 'border-box';
      stageWrap.style.overflow = 'hidden';

      const bar = doc.createElement('div');
      bar.setAttribute('data-dotwork-native-toolbar', 'true');
      bar.style.flexShrink = '0';
      bar.style.display = 'flex';
      bar.style.alignItems = 'center';
      bar.style.flexWrap = 'nowrap';
      bar.style.whiteSpace = 'nowrap';
      bar.style.gap = '6px';
      bar.style.padding = '4px 10px';
      bar.style.borderRadius = '999px';
      bar.style.background = 'rgba(15, 23, 42, 0.92)';
      bar.style.border = '1px solid rgba(148, 163, 184, 0.24)';
      bar.style.color = '#e2e8f0';
      bar.style.fontFamily = 'ui-sans-serif, -apple-system, BlinkMacSystemFont, sans-serif';
      bar.style.fontSize = '11px';
      bar.style.pointerEvents = 'auto';

      const deviceButtons: HTMLButtonElement[] = [];
      const refreshDeviceButtonStyles = () => {
        for (const btn of deviceButtons) {
          const active = btn.getAttribute('data-device-id') === device.id;
          btn.style.background = active ? 'rgba(82, 255, 216, 0.18)' : 'transparent';
          btn.style.color = active ? '#52ffd8' : '#cbd5e1';
          btn.style.borderColor = active ? 'rgba(82, 255, 216, 0.45)' : 'transparent';
        }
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
        btn.addEventListener('click', () => {
          if (device.id === preset.id) return;
          device = preset;
          latestLogicalWidth = device.width;
          latestLogicalHeight = device.height;
          refreshDeviceButtonStyles();
          syncDeviceFrameChrome();
          if (wsConnected) {
            sendStreamJson({
              type: 'resize',
              width: device.width,
              height: device.height,
              scale: device.scale,
            });
          } else {
            void requestNativeRender();
          }
        });
        deviceButtons.push(btn);
        bar.appendChild(btn);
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
        if (wsConnected) {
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
      compSelect.style.fontSize = '11px';
      compSelect.addEventListener('change', () => {
        selectedComponent = compSelect.value || undefined;
        if (wsConnected && selectedComponent) {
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
      statusSpan.style.whiteSpace = 'nowrap';
      statusSpan.textContent = `${displayLabel} · ready`;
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
      canvasCtx = canvas.getContext?.('2d') ?? null;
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

      stageWrap.appendChild(bezel);
      stageWrap.appendChild(bar);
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
            previewableComponents?: string[];
            defaultComponent?: string;
          } | null;
          if (!wsConnected && p && Array.isArray(p.previewableComponents) && p.previewableComponents.length > 0) {
            availableComponents = p.previewableComponents;
            if (selectedComponent && !availableComponents.includes(selectedComponent)) {
              selectedComponent = p.defaultComponent ?? availableComponents[availableComponents.length - 1];
            }
            syncComponentOptions();
          }
          if (options.buildStreamUrl && typeof WebSocket !== 'undefined') {
            // Skip redundant reconnect on initial payload right after attachSurfaceElement;
            // reconnect cleanly on subsequent `.pc` edits to hot-swap the compiled runner!
            if (payloadInitialized) {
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
          if (wsConnected) {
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

export interface NativeSurfacePluginSpec {
  /** Target ID owned by this plugin (e.g. `'swiftui'`, `'compose'`, `'flutter'`). */
  targetId: string;
  /** Human-readable label shown in Studio. */
  label?: string;
  /** Category label shown in Studio (defaults to `'Native'`). */
  categoryLabel?: string;
  /** Plural label shown in Studio (defaults to `'Views'`). */
  pluralLabel?: string;
  /** Device presets supplied by this target engine. */
  presets?: readonly NativeDevicePreset[];
  /** Resolve snapshot/stream URL builders for each mounted host instance. */
  resolvePreview: (ctx: RenderEngineHostContext) => {
    buildPreviewUrl: NativeSurfaceHostOptions['buildPreviewUrl'];
    buildStreamUrl?: NativeSurfaceHostOptions['buildStreamUrl'];
    presets?: readonly NativeDevicePreset[];
    initialDevice?: string;
    initialColorScheme?: 'dark' | 'light';
    fetchImpl?: typeof fetch;
  };
  capabilities?: Partial<EngineCapabilities>;
  onError?: NativeSurfaceHostOptions['onError'];
}

/**
 * Wrap any external native/streaming runner (SwiftUI, Jetpack Compose, Android `scrcpy`, Flutter,
 * Godot, etc.) into a universal, target-agnostic `RenderEnginePlugin` — zero Studio core coupling.
 */
export function defineStreamSurfacePlugin(spec: NativeSurfacePluginSpec): RenderEnginePlugin {
  const label = spec.label ?? spec.targetId;
  const capabilities: EngineCapabilities = {
    targetId: spec.targetId,
    label,
    categoryLabel: spec.categoryLabel ?? 'Native',
    pluralLabel: spec.pluralLabel ?? 'Views',
    surfaceKind: 'dom',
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
    createHost(ctx: RenderEngineHostContext): StageHost {
      const resolved = spec.resolvePreview(ctx);
      return createNativeSurfaceHost({
        targetId: spec.targetId,
        displayLabel: label,
        presets: resolved.presets ?? spec.presets,
        buildPreviewUrl: resolved.buildPreviewUrl,
        buildStreamUrl: resolved.buildStreamUrl,
        initialDevice: resolved.initialDevice,
        initialColorScheme: resolved.initialColorScheme,
        fetchImpl: resolved.fetchImpl,
        onError: spec.onError,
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
  const encodedPc = activePcPath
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
    resolvePreview: () => ({
      buildPreviewUrl: (p) => `${base}/native-preview/${encodedPc}?${buildQs(p)}`,
      buildStreamUrl:
        descriptor.supportsStream !== false
          ? (p) => `${base}/surface-stream/${encodedPc}?${buildQs(p)}`
          : undefined,
    }),
  });
}
