import { toWebSocketUrl } from '@fourthplaces/surface-stream/browser';
import type { Box } from '@dotwork/stage-protocol';
import {
  findNativeRect,
  type NativePreviewPayload,
  type NativePreviewResponse,
} from './typesAndLayout.ts';
import {
  MAX_BEAT_PREVIEW_CACHE,
  type ActiveElementCrop,
  type NativeSurfaceHostContext,
} from './hostContext.ts';

export interface NativeStreamAndPreviewController {
  sendStreamJson(obj: Record<string, unknown>): boolean;
  closeStream(): void;
  handleStreamJson(msg: Record<string, unknown>): void;
  connectStream(): void;
  probeHotReloadDiagnostics(): Promise<void>;
  paintNativePreviewResult(
    preview: NativePreviewPayload,
    components: string[] | undefined,
    fromClientCache: boolean,
    preserveRects?: boolean,
  ): void;
  requestNativeRender(): Promise<void>;
  cancelElementTruth(): void;
  hideElementCropOverlay(): void;
  renderElementCropOverlay(spec: ActiveElementCrop): Promise<void>;
}

export function createNativeStreamAndPreviewController(
  ctx: NativeSurfaceHostContext,
): NativeStreamAndPreviewController {
  const sendStreamJson = (obj: Record<string, unknown>): boolean => {
    if (!ctx.ws || ctx.ws.readyState !== WebSocket.OPEN) return false;
    try {
      ctx.ws.send(JSON.stringify(obj));
      return true;
    } catch {
      return false;
    }
  };

  const closeStream = () => {
    ctx.streamGen += 1;
    ctx.wsConnected = false;
    ctx.hasReceivedStreamFrame = false;
    ctx.consecutiveH264Errors = 0;
    if (ctx.ws) {
      try {
        ctx.ws.onopen = null;
        ctx.ws.onmessage = null;
        ctx.ws.onerror = null;
        ctx.ws.onclose = null;
        ctx.ws.close();
      } catch {
        /* ignore */
      }
      ctx.ws = null;
    }
    ctx.streamDecoder?.reset();
  };

  const handleStreamJson = (msg: Record<string, unknown>) => {
    if (ctx.disposed) return;
    const type = msg.type;
    if (type === 'hello') {
      ctx.setErrorView(null);
      const w = typeof msg.width === 'number' ? msg.width : ctx.device.width;
      const h = typeof msg.height === 'number' ? msg.height : ctx.device.height;
      ctx.latestLogicalWidth = w;
      ctx.latestLogicalHeight = h;
      if (Array.isArray(msg.components) && msg.components.length > 0) {
        ctx.availableComponents = msg.components.filter((c): c is string => typeof c === 'string');
      }
      if (typeof msg.component === 'string' && msg.component) {
        ctx.selectedComponent = msg.component;
      }
      ctx.snapshotFallbackComponent =
        typeof msg.snapshotComponent === 'string' && msg.snapshotComponent
          ? msg.snapshotComponent
          : undefined;
      if (msg.componentLabels && typeof msg.componentLabels === 'object') {
        const nextLabels: Record<string, string> = {};
        for (const [k, v] of Object.entries(msg.componentLabels as Record<string, unknown>)) {
          if (typeof v === 'string' && v) nextLabels[k] = v;
        }
        ctx.componentLabels = nextLabels;
      }
      ctx.syncComponentOptions();
      ctx.syncDeviceFrameChrome();
      if (ctx.canvasEl && typeof msg.component === 'string') {
        ctx.canvasEl.setAttribute('data-native-component', msg.component);
      }
      ctx.setStatusBadge('● Live', `${ctx.displayLabel} · ${ctx.device.label} · Live 60fps`, 'live');
    } else if (type === 'rects') {
      if (typeof msg.width === 'number' && msg.width > 0) ctx.latestLogicalWidth = msg.width;
      if (typeof msg.height === 'number' && msg.height > 0) ctx.latestLogicalHeight = msg.height;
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
        ctx.latestNativeRects = nextRects;
        ctx.latestRectSourceIds = nextSources;
        ctx.syncProjectedRects();
        ctx.emitNativeComputed();
      }
    } else if (type === 'clientState') {
      if (msg.state && typeof msg.state === 'object') {
        const next: Record<string, string> = {};
        for (const [k, v] of Object.entries(msg.state as Record<string, unknown>)) {
          if (typeof v === 'string') next[k] = v;
        }
        ctx.lastClientState = next;
      }
    } else if (type === 'stats') {
      const idle = msg.idle === true;
      const capMs = typeof msg.avgCaptureMs === 'number' ? msg.avgCaptureMs : 0;
      const modeTag = idle ? 'Live · Idle PNG' : 'Live · 60fps H.264';
      const perf = capMs > 0 ? ` · ${capMs.toFixed(1)} ms` : '';
      ctx.setStatusBadge('● Live', `${ctx.displayLabel} · ${ctx.device.label} · ${modeTag}${perf}`, 'live');
    } else if (type === 'baton') {
      if (typeof msg.selfSessionId === 'string' && msg.selfSessionId) {
        ctx.batonSelfSessionId = msg.selfSessionId;
      }
      if (typeof msg.selfPrincipalId === 'string' && msg.selfPrincipalId) {
        ctx.batonSelfPrincipalId = msg.selfPrincipalId;
      }
      const rawBaton = msg.baton as
        | { holder?: { sessionId?: string; principalId?: string; label?: string } | null }
        | undefined;
      const holder = rawBaton?.holder ?? null;
      const isMe =
        !holder ||
        (ctx.batonSelfSessionId !== null && holder.sessionId === ctx.batonSelfSessionId) ||
        (ctx.batonSelfPrincipalId !== null && holder.principalId === ctx.batonSelfPrincipalId);
      ctx.batonOtherDriverLabel = !isMe && holder?.label ? holder.label : null;
      ctx.syncBatonChrome();
    }
  };

  const probeHotReloadDiagnostics = async () => {
    if (ctx.disposed || !ctx.fetchFn) return;
    const rawUrl = ctx.options.buildStreamUrl
      ? ctx.options.buildStreamUrl({
          pcPath: ctx.activePcPath,
          component: ctx.selectedComponent,
          width: ctx.device.width,
          height: ctx.device.height,
          scale: ctx.device.scale,
          colorScheme: ctx.colorScheme,
        })
      : ctx.options.buildPreviewUrl({
          pcPath: ctx.activePcPath,
          component: ctx.selectedComponent,
          width: ctx.device.width,
          height: ctx.device.height,
          scale: ctx.device.scale,
          colorScheme: ctx.colorScheme,
        });
    const httpUrl = rawUrl.replace(/^ws:/i, 'http:').replace(/^wss:/i, 'https:');
    try {
      const resp = await ctx.fetchFn(httpUrl, { headers: { accept: 'application/json' } });
      if (ctx.disposed || resp.ok) return;
      const body = (await resp.json()) as NativePreviewResponse;
      if (ctx.disposed) return;
      const msg = body.error || `Native hot-reload failed (HTTP ${resp.status})`;
      const diags = Array.isArray(body.diagnostics) ? body.diagnostics : [];
      ctx.setErrorView(msg, diags);
      if (ctx.statusEl) ctx.statusEl.textContent = `${ctx.displayLabel} · compile error`;
      ctx.options.onError?.(msg, diags);
    } catch {
      /* ignore transient probe failures */
    }
  };

  const paintNativePreviewResult = (
    preview: NativePreviewPayload,
    components: string[] | undefined,
    fromClientCache: boolean,
    preserveRects = false,
  ) => {
    ctx.setErrorView(null);
    ctx.setVisualMode(false);
    ctx.latestNativePreview = preview;
    ctx.latestLogicalWidth = preview.width;
    ctx.latestLogicalHeight = preview.height;
    if (!preserveRects) {
      const nextRects: Record<string, Box> = {};
      const nextSources: Record<string, string> = {};
      for (const [k, r] of Object.entries(preview.rects ?? {})) {
        if (!r) continue;
        nextRects[k] = { x: r.x, y: r.y, width: r.width, height: r.height };
        nextSources[k] = typeof r.sourceId === 'string' && r.sourceId.length > 0 ? r.sourceId : k;
      }
      ctx.latestNativeRects = nextRects;
      ctx.latestRectSourceIds = nextSources;
      ctx.emitNativeComputed();
    }
    if (Array.isArray(components) && components.length > 0) {
      ctx.availableComponents = components;
    } else if (preview.component) {
      ctx.availableComponents = [preview.component];
    }
    if (!ctx.selectedComponent) {
      ctx.selectedComponent = preview.component;
    }
    ctx.syncComponentOptions();
    ctx.syncDeviceFrameChrome();

    if (ctx.imgEl) {
      ctx.imgEl.setAttribute('data-native-component', preview.component);
      ctx.imgEl.setAttribute('data-native-scheme', preview.colorScheme);
      ctx.imgEl.src = `data:image/png;base64,${preview.pngBase64}`;
    }
    const totalMs = (preview.compileMs ?? 0) + (preview.renderMs ?? 0);
    const timing = fromClientCache ? '0ms cached' : preview.cached ? 'cached' : `${totalMs} ms`;
    ctx.setStatusBadge('Ready', `${ctx.displayLabel} · ${ctx.device.label} · ${timing}`, 'live');
    ctx.syncProjectedRects();
  };

  const requestNativeRender = async () => {
    if (ctx.disposed || !ctx.fetchFn || !ctx.containerEl) return;
    const beatCacheKey = ctx.activeBeatId
      ? `${ctx.activeBeatId}|${ctx.activePcPath ?? ''}|${ctx.selectedComponent ?? ''}|${ctx.device.width}x${ctx.device.height}@${ctx.device.scale}|${ctx.colorScheme}`
      : null;
    if (beatCacheKey) {
      if (ctx.historyColdDebounceTimer) {
        clearTimeout(ctx.historyColdDebounceTimer);
        ctx.historyColdDebounceTimer = null;
      }
      const hit = ctx.beatPreviewCache.get(beatCacheKey);
      if (hit) {
        ctx.activeAbort?.abort();
        ctx.renderGen += 1;
        paintNativePreviewResult(hit.preview, hit.components, true);
        return;
      }
    }

    const gen = ++ctx.renderGen;
    ctx.activeAbort?.abort();
    const ctl = typeof AbortController !== 'undefined' ? new AbortController() : null;
    ctx.activeAbort = ctl;

    if (ctx.statusEl) {
      ctx.statusEl.textContent = `${ctx.displayLabel} · compiling…`;
    }

    const url = ctx.options.buildPreviewUrl({
      pcPath: ctx.activePcPath,
      component: ctx.selectedComponent,
      width: ctx.device.width,
      height: ctx.device.height,
      scale: ctx.device.scale,
      colorScheme: ctx.colorScheme,
      beatId: ctx.activeBeatId,
    });

    try {
      const resp = await ctx.fetchFn(url, {
        headers: { accept: 'application/json' },
        signal: ctl?.signal,
      });
      if (ctx.disposed || gen !== ctx.renderGen) return;
      const body = (await resp.json()) as NativePreviewResponse;
      if (ctx.disposed || gen !== ctx.renderGen) return;

      if (!resp.ok || !body.ok || !body.preview) {
        const msg = body.error || `Native preview failed (HTTP ${resp.status})`;
        const diags = Array.isArray(body.diagnostics) ? body.diagnostics : [];
        ctx.setErrorView(msg, diags);
        ctx.setStatusBadge('Error', `${ctx.displayLabel} · error`, 'error');
        ctx.options.onError?.(msg, diags);
        return;
      }

      if (beatCacheKey) {
        if (ctx.beatPreviewCache.has(beatCacheKey)) ctx.beatPreviewCache.delete(beatCacheKey);
        if (ctx.beatPreviewCache.size >= MAX_BEAT_PREVIEW_CACHE) {
          const oldest = ctx.beatPreviewCache.keys().next().value;
          if (oldest !== undefined) ctx.beatPreviewCache.delete(oldest);
        }
        ctx.beatPreviewCache.set(beatCacheKey, { preview: body.preview, components: body.components });
      }
      paintNativePreviewResult(body.preview, body.components, false);
    } catch (err) {
      if (ctx.disposed || gen !== ctx.renderGen) return;
      if (err instanceof Error && err.name === 'AbortError') return;
      const msg = err instanceof Error ? err.message : String(err);
      ctx.setErrorView(msg, []);
      ctx.setStatusBadge('Error', `${ctx.displayLabel} · error`, 'error');
      ctx.options.onError?.(msg, []);
    }
  };

  const connectStream = () => {
    if (ctx.disposed || !ctx.options.buildStreamUrl || typeof WebSocket === 'undefined' || !ctx.containerEl) {
      void requestNativeRender();
      return;
    }
    const isHotReload = ctx.hasEverPaintedCanvas;
    closeStream();
    const myGen = ctx.streamGen;
    if (isHotReload) {
      // Zero-flicker hot-swap: keep the previous crisp canvas frame visible while the
      // new runner compiles and connects; atomic paint occurs on its first 0x02 PNG frame.
      ctx.setVisualMode(true);
    }
    ctx.setStatusBadge(
      isHotReload ? 'Updating…' : 'Starting…',
      isHotReload
        ? `${ctx.displayLabel} · hot-reloading…`
        : `${ctx.displayLabel} · starting live runner…`,
      'busy',
    );
    const rawUrl = ctx.options.buildStreamUrl({
      pcPath: ctx.activePcPath,
      component: ctx.selectedComponent,
      width: ctx.device.width,
      height: ctx.device.height,
      scale: ctx.device.scale,
      colorScheme: ctx.colorScheme,
    });
    const wsUrl = toWebSocketUrl(rawUrl);

    try {
      const sock = new WebSocket(wsUrl);
      sock.binaryType = 'arraybuffer';
      ctx.ws = sock;

      sock.onopen = () => {
        if (ctx.disposed || myGen !== ctx.streamGen) {
          sock.close();
          return;
        }
        ctx.wsConnected = true;
        ctx.setErrorView(null);
        if (ctx.h264CircuitOpen) {
          sendStreamJson({ type: 'preferPng' });
        }
        if (ctx.lastClientState) {
          sendStreamJson({ type: 'restoreState', state: ctx.lastClientState });
        }
        if (ctx.activeDocVariants.length > 0) {
          sendStreamJson({ type: 'colorScheme', value: ctx.colorScheme });
          sendStreamJson({ type: 'variants', value: ctx.activeDocVariants });
        }
      };

      sock.onmessage = (ev) => {
        if (ctx.disposed || myGen !== ctx.streamGen) return;
        if (typeof ev.data === 'string') {
          try {
            handleStreamJson(JSON.parse(ev.data) as Record<string, unknown>);
          } catch {
            /* ignore malformed json */
          }
        } else if (ev.data instanceof ArrayBuffer) {
          if (ctx.h264CircuitOpen) {
            if (ev.data.byteLength < 1) return;
            const kindByte = new Uint8Array(ev.data, 0, 1)[0];
            // Circuit breaker open: drop 0x01 VideoConfig / 0x03 H264Chunk, accept 0x02 LosslessPng only.
            if (kindByte !== 0x02) return;
          }
          ctx.streamDecoder?.push(ev.data);
        }
      };

      sock.onerror = () => {
        if (ctx.disposed || myGen !== ctx.streamGen) return;
        if (!ctx.hasReceivedStreamFrame) {
          if (!ctx.hasEverPaintedCanvas) {
            closeStream();
            ctx.setVisualMode(false);
            void requestNativeRender();
          } else {
            // Surface structured compiler diagnostics during hot-reload while preserving last good canvas
            void probeHotReloadDiagnostics();
          }
        }
      };

      sock.onclose = () => {
        if (ctx.disposed || myGen !== ctx.streamGen) return;
        ctx.wsConnected = false;
        if (!ctx.hasReceivedStreamFrame && !ctx.hasEverPaintedCanvas) {
          ctx.setVisualMode(false);
          void requestNativeRender();
        } else if (!ctx.hasReceivedStreamFrame && ctx.hasEverPaintedCanvas) {
          void probeHotReloadDiagnostics();
        } else if (ctx.statusEl) {
          ctx.statusEl.textContent = `${ctx.displayLabel} · stream closed`;
        }
      };
    } catch {
      if (!ctx.hasEverPaintedCanvas) {
        ctx.setVisualMode(false);
        void requestNativeRender();
      }
    }
  };

  const cancelElementTruth = () => {
    if (ctx.elementTruthTimer) {
      clearTimeout(ctx.elementTruthTimer);
      ctx.elementTruthTimer = null;
    }
    ctx.elementTruthAbort?.abort();
    ctx.elementTruthAbort = null;
  };

  const hideElementCropOverlay = () => {
    ctx.elementCropGen += 1;
    cancelElementTruth();
    ctx.activeElementCrop = null;
    if (ctx.cropCanvasEl) {
      ctx.cropCanvasEl.style.display = 'none';
    }
  };

  const fetchBeatPreviewCached = async (
    beatId: string,
  ): Promise<{ preview: NativePreviewPayload; components?: string[] } | null> => {
    const key = `${beatId}|${ctx.activePcPath ?? ''}|${ctx.selectedComponent ?? ''}|${ctx.device.width}x${ctx.device.height}@${ctx.device.scale}|${ctx.colorScheme}`;
    const hit = ctx.beatPreviewCache.get(key);
    if (hit) return hit;
    if (!ctx.fetchFn) return null;
    const url = ctx.options.buildPreviewUrl({
      pcPath: ctx.activePcPath,
      component: ctx.selectedComponent,
      width: ctx.device.width,
      height: ctx.device.height,
      scale: ctx.device.scale,
      colorScheme: ctx.colorScheme,
      beatId,
    });
    const resp = await ctx.fetchFn(url, { headers: { accept: 'application/json' } });
    if (!resp.ok) return null;
    const body = (await resp.json()) as NativePreviewResponse;
    if (!body.ok || !body.preview) return null;
    const entry = { preview: body.preview, components: body.components };
    if (ctx.beatPreviewCache.has(key)) ctx.beatPreviewCache.delete(key);
    if (ctx.beatPreviewCache.size >= MAX_BEAT_PREVIEW_CACHE) {
      const oldest = ctx.beatPreviewCache.keys().next().value;
      if (oldest !== undefined) ctx.beatPreviewCache.delete(oldest);
    }
    ctx.beatPreviewCache.set(key, entry);
    return entry;
  };

  const loadDecodedCropImage = (beatKey: string, pngBase64: string): Promise<HTMLImageElement | null> => {
    const cached = ctx.decodedCropImgCache.get(beatKey);
    if (cached && cached.complete) return Promise.resolve(cached);
    if (typeof Image === 'undefined') return Promise.resolve(null);
    return new Promise((resolve) => {
      const el = new Image();
      el.onload = () => {
        if (ctx.decodedCropImgCache.size >= 256) {
          const oldest = ctx.decodedCropImgCache.keys().next().value;
          if (oldest !== undefined) ctx.decodedCropImgCache.delete(oldest);
        }
        ctx.decodedCropImgCache.set(beatKey, el);
        resolve(el);
      };
      el.onerror = () => resolve(null);
      el.src = `data:image/png;base64,${pngBase64}`;
    });
  };

  const renderElementCropOverlay = async (spec: ActiveElementCrop) => {
    if (ctx.disposed || !ctx.cropCanvasEl) return;
    const gen = ++ctx.elementCropGen;
    cancelElementTruth();

    const truthKey = `splice:${spec.baseBeatId}:${spec.pastBeatId}:${spec.elementId}|${spec.file ?? ctx.activePcPath ?? ''}|${ctx.selectedComponent ?? ''}|${ctx.device.width}x${ctx.device.height}@${ctx.device.scale}|${ctx.colorScheme}`;
    const cachedTruth = ctx.beatPreviewCache.get(truthKey);
    if (cachedTruth) {
      // Already settled & compiled once — paint 100% layout-truthful native frame in 0ms
      // while preserving HEAD's `latestNativeRects` so selection stays locked on the exact card!
      const preserve = Object.keys(ctx.latestNativeRects).length > 0;
      paintNativePreviewResult(cachedTruth.preview, cachedTruth.components, true, preserve);
      ctx.cropCanvasEl.style.display = 'none';
      ctx.setStatusBadge(
        'Isolated · exact',
        `${ctx.displayLabel} · exact native splice · ${spec.pastBeatId} (0ms cached)`,
        'live',
      );
      return;
    }

    const [baseEntry, pastEntry] = await Promise.all([
      fetchBeatPreviewCached(spec.baseBeatId),
      fetchBeatPreviewCached(spec.pastBeatId),
    ]);
    if (ctx.disposed || gen !== ctx.elementCropGen || !baseEntry || !pastEntry || !ctx.cropCanvasEl) return;

    // Fast Path (0ms): keep base frame frozen on `baseBeatId` while compositing only the cropped
    // historical element from `pastBeatId` so scrubbing stays 60fps with zero compile stalls!
    paintNativePreviewResult(baseEntry.preview, baseEntry.components, true);

    const baseRect = findNativeRect(baseEntry.preview.rects, spec.rectKey, spec.elementId);
    const pastRect =
      findNativeRect(pastEntry.preview.rects, spec.rectKey, spec.elementId) ?? baseRect;
    if (!baseRect || !pastRect) {
      // Fallback: if element did not exist in base frame, show full past frame cleanly
      paintNativePreviewResult(pastEntry.preview, pastEntry.components, true);
      ctx.cropCanvasEl.style.display = 'none';
      return;
    }

    const pastImg = await loadDecodedCropImage(
      `${spec.pastBeatId}:${pastEntry.preview.width}x${pastEntry.preview.height}@${pastEntry.preview.scale}`,
      pastEntry.preview.pngBase64,
    );
    if (ctx.disposed || gen !== ctx.elementCropGen || !pastImg || !ctx.cropCanvasEl) return;

    const pw = baseEntry.preview.pixelWidth ?? Math.round(baseEntry.preview.width * baseEntry.preview.scale);
    const ph = baseEntry.preview.pixelHeight ?? Math.round(baseEntry.preview.height * baseEntry.preview.scale);
    ctx.cropCanvasEl.width = pw;
    ctx.cropCanvasEl.height = ph;
    const ctx2d = ctx.cropCanvasEl.getContext?.('2d');
    if (!ctx2d) return;

    const sxScale = (pastEntry.preview.pixelWidth ?? pastImg.naturalWidth) / Math.max(1, pastEntry.preview.width);
    const syScale = (pastEntry.preview.pixelHeight ?? pastImg.naturalHeight) / Math.max(1, pastEntry.preview.height);
    const dxScale = pw / Math.max(1, baseEntry.preview.width);
    const dyScale = ph / Math.max(1, baseEntry.preview.height);

    const sx = Math.max(0, pastRect.x * sxScale);
    const sy = Math.max(0, pastRect.y * syScale);
    const sw = Math.max(1, pastRect.width * sxScale);
    const sh = Math.max(1, pastRect.height * syScale);

    const dx = baseRect.x * dxScale;
    const dy = baseRect.y * dyScale;
    const dw = Math.max(1, pastRect.width * dxScale);
    const dh = Math.max(1, pastRect.height * dyScale);

    ctx2d.clearRect(0, 0, pw, ph);
    // Soft scrim over untouched parts of the frozen screen
    ctx2d.fillStyle = 'rgba(0, 0, 0, 0.44)';
    ctx2d.fillRect(0, 0, pw, ph);
    // Crisp lift shadow + cropped historical element directly from past PNG
    ctx2d.save();
    ctx2d.shadowColor = 'rgba(0, 0, 0, 0.48)';
    ctx2d.shadowBlur = 18 * dxScale;
    ctx2d.shadowOffsetY = 4 * dyScale;
    ctx2d.drawImage(pastImg, sx, sy, sw, sh, dx, dy, dw, dh);
    ctx2d.restore();
    // Amber Element Time Machine focus ring
    ctx2d.strokeStyle = '#f59e0b';
    ctx2d.lineWidth = Math.max(2, 2.2 * dxScale);
    ctx2d.strokeRect(dx - 1, dy - 1, dw + 2, dh + 2);

    ctx.cropCanvasEl.style.display = 'block';
    ctx.setStatusBadge(
      'Isolated · preview',
      `${ctx.displayLabel} · fast crop preview · ${spec.pastBeatId}`,
      'live',
    );

    // Background Truth Path (350ms settle): once the playhead stops moving, compile the real
    // AST-spliced `TreeView` in the background and swap to 100% pixel-perfect reflowed native pixels!
    if (spec.pastBeatId === spec.baseBeatId || !ctx.fetchFn) return;
    ctx.elementTruthTimer = setTimeout(() => {
      ctx.elementTruthTimer = null;
      if (ctx.disposed || gen !== ctx.elementCropGen || !ctx.fetchFn) return;
      const ctl = typeof AbortController !== 'undefined' ? new AbortController() : null;
      ctx.elementTruthAbort = ctl;
      const truthUrl = ctx.options.buildPreviewUrl({
        pcPath: ctx.activePcPath,
        component: ctx.selectedComponent,
        width: ctx.device.width,
        height: ctx.device.height,
        scale: ctx.device.scale,
        colorScheme: ctx.colorScheme,
        beatId: spec.pastBeatId,
        spliceElement: spec.elementId,
        spliceFile: spec.file ?? ctx.activePcPath,
      });
      void ctx.fetchFn(truthUrl, {
        headers: { accept: 'application/json' },
        signal: ctl?.signal,
      })
        .then(async (resp) => {
          if (!resp.ok || ctx.disposed || gen !== ctx.elementCropGen) return;
          const body = (await resp.json()) as NativePreviewResponse;
          if (!body.ok || !body.preview || ctx.disposed || gen !== ctx.elementCropGen || !ctx.cropCanvasEl) {
            return;
          }
          const entry = { preview: body.preview, components: body.components };
          if (ctx.beatPreviewCache.size >= 512) {
            const oldest = ctx.beatPreviewCache.keys().next().value;
            if (oldest !== undefined) ctx.beatPreviewCache.delete(oldest);
          }
          ctx.beatPreviewCache.set(truthKey, entry);
          paintNativePreviewResult(entry.preview, entry.components, false, true);
          ctx.cropCanvasEl.style.display = 'none';
          ctx.setStatusBadge(
            'Isolated · exact',
            `${ctx.displayLabel} · exact native splice · ${spec.pastBeatId}`,
            'live',
          );
        })
        .catch(() => {
          /* keep fast crop preview cleanly if aborted or unavailable */
        });
    }, 350);
  };

  return {
    sendStreamJson,
    closeStream,
    handleStreamJson,
    connectStream,
    probeHotReloadDiagnostics,
    paintNativePreviewResult,
    requestNativeRender,
    cancelElementTruth,
    hideElementCropOverlay,
    renderElementCropOverlay,
  };
}
