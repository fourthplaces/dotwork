// Decoupled `Surface::Native` StageHost rendering real native SwiftUI / iOS frames +
// pixel-accurate `PreferenceKey` node bounds through the universal `RenderEnginePlugin` /
// `StageHost` contract. Zero React, zero Studio imports, zero hardcoded API paths.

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
  id: 'iphone' | 'ipad' | 'macos';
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

export interface NativeSurfaceHostOptions {
  /** Target ID owned by this host (e.g. `'swiftui'`). */
  targetId: string;
  /** Build the read-only preview request URL for a given device/appearance/component. */
  buildPreviewUrl: (params: {
    component?: string;
    width: number;
    height: number;
    scale: number;
    colorScheme: 'dark' | 'light';
  }) => string;
  /** Initial device preset (`'iphone' | 'ipad' | 'macos'`, defaults to `'iphone'`). */
  initialDevice?: NativeDevicePreset['id'];
  /** Initial color scheme (`'dark' | 'light'`, defaults to `'dark'`). */
  initialColorScheme?: 'dark' | 'light';
  /** Optional custom `fetch` implementation (for unit tests or custom transports). */
  fetchImpl?: typeof fetch;
  /** Optional error callback when Swift compilation or rendering reports diagnostics. */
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

export function createNativeSurfaceHost(options: NativeSurfaceHostOptions): StageHost {
  const listeners = new Set<(fact: RendererFact) => void>();
  const fetchFn =
    options.fetchImpl ?? (typeof fetch === 'function' ? fetch.bind(globalThis) : undefined);

  let containerEl: HTMLElement | null = null;
  let imgEl: HTMLImageElement | null = null;
  let frameEl: HTMLElement | null = null;
  let statusEl: HTMLElement | null = null;
  let errorEl: HTMLElement | null = null;
  let componentSelectEl: HTMLSelectElement | null = null;
  let resizeObserver: ResizeObserver | null = null;

  let disposed = false;
  let revision = 0;
  let renderGen = 0;
  let activeAbort: AbortController | null = null;

  let device: NativeDevicePreset =
    NATIVE_DEVICE_PRESETS.find((d) => d.id === options.initialDevice) ?? NATIVE_DEVICE_PRESETS[0]!;
  let colorScheme: 'dark' | 'light' = options.initialColorScheme ?? 'dark';
  let selectedComponent: string | undefined = undefined;
  let availableComponents: string[] = [];

  let latestNativePreview: NativePreviewPayload | null = null;
  let projectedRects: Record<string, Box> = {};

  const emit = (fact: RendererFact) => {
    for (const fn of listeners) fn(fact);
  };

  const syncProjectedRects = () => {
    if (disposed || !latestNativePreview || !containerEl || !imgEl) return;
    const imgRect = imgEl.getBoundingClientRect?.();
    const containerRect = containerEl.getBoundingClientRect?.();
    if (!imgRect || !containerRect || imgRect.width <= 0 || imgRect.height <= 0) {
      projectedRects = { ...latestNativePreview.rects };
    } else {
      projectedRects = projectNativeRectsToContainer(
        latestNativePreview.rects,
        latestNativePreview.width,
        latestNativePreview.height,
        imgRect,
        containerRect,
      );
    }
    emit({ kind: 'rectsUpdated', rects: projectedRects });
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
    errorEl.textContent = `Native preview error (${loc}):\n${first?.message || message}`;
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
    const current = selectedComponent ?? latestNativePreview?.component ?? availableComponents[availableComponents.length - 1];
    componentSelectEl.textContent = '';
    for (const comp of availableComponents) {
      const opt = componentSelectEl.ownerDocument.createElement('option');
      opt.value = comp;
      opt.textContent = comp;
      if (comp === current) opt.selected = true;
      componentSelectEl.appendChild(opt);
    }
  };

  const requestNativeRender = async () => {
    if (disposed || !fetchFn || !containerEl) return;
    const gen = ++renderGen;
    activeAbort?.abort();
    const ctl = typeof AbortController !== 'undefined' ? new AbortController() : null;
    activeAbort = ctl;

    if (statusEl) {
      statusEl.textContent = `SwiftUI · compiling…`;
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
        if (statusEl) statusEl.textContent = `SwiftUI · error`;
        options.onError?.(msg, diags);
        return;
      }

      setErrorView(null);
      latestNativePreview = body.preview;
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
        statusEl.textContent = `SwiftUI · ${device.label} · ${timing}`;
      }
      syncProjectedRects();
    } catch (err) {
      if (disposed || gen !== renderGen) return;
      if (err instanceof Error && err.name === 'AbortError') return;
      const msg = err instanceof Error ? err.message : String(err);
      setErrorView(msg, []);
      if (statusEl) statusEl.textContent = `SwiftUI · error`;
      options.onError?.(msg, []);
    }
  };

  const cleanupMount = () => {
    activeAbort?.abort();
    activeAbort = null;
    resizeObserver?.disconnect();
    resizeObserver = null;
    if (containerEl) {
      containerEl.textContent = '';
      containerEl = null;
    }
    imgEl = null;
    frameEl = null;
    statusEl = null;
    errorEl = null;
    componentSelectEl = null;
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

      // Minimal native device toolbar placed cleanly in flex flow below the device bezel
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

      for (const preset of NATIVE_DEVICE_PRESETS) {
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
          refreshDeviceButtonStyles();
          syncDeviceFrameChrome();
          void requestNativeRender();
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
        void requestNativeRender();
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
        void requestNativeRender();
      });
      componentSelectEl = compSelect;
      bar.appendChild(compSelect);

      const statusSpan = doc.createElement('span');
      statusSpan.setAttribute('data-native-status', 'true');
      statusSpan.style.color = '#94a3b8';
      statusSpan.style.paddingLeft = '4px';
      statusSpan.style.whiteSpace = 'nowrap';
      statusSpan.textContent = 'SwiftUI · ready';
      statusEl = statusSpan;
      bar.appendChild(statusSpan);

      // Device bezel container holding the real Retina SwiftUI PNG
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

      void requestNativeRender();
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
      const path: HitCandidate[] = hits.map(({ id, box }) => ({
        ref: {
          targetId: options.targetId,
          surfaceId: request.surfaceId,
          mountPath: [],
          runtimeId: id,
          virtId: id,
          sourceId: id,
        },
        label: id,
        role: 'object',
        selectable: true,
        drillable: false,
        overlays: [
          {
            id: `hit:${id}`,
            shape: { kind: 'rect', box },
            tone: request.intent === 'hover' ? 'hover' : 'selection',
            label: id,
          },
        ],
      }));
      return {
        requestId: request.requestId,
        revision,
        target: path.length > 0 ? path[path.length - 1]! : null,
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
          if (p && Array.isArray(p.previewableComponents) && p.previewableComponents.length > 0) {
            availableComponents = p.previewableComponents;
            if (selectedComponent && !availableComponents.includes(selectedComponent)) {
              selectedComponent = p.defaultComponent ?? availableComponents[availableComponents.length - 1];
            }
            syncComponentOptions();
          }
          void requestNativeRender();
          break;
        }
        case 'setVariants': {
          const darkFlag = command.variants?.dark ?? command.variants?.['color-scheme'];
          if (typeof darkFlag === 'boolean') {
            colorScheme = darkFlag ? 'dark' : 'light';
            syncDeviceFrameChrome();
          }
          void requestNativeRender();
          break;
        }
        case 'resetSim': {
          void requestNativeRender();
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
  /** Target ID owned by this plugin (e.g. `'swiftui'`). */
  targetId: string;
  /** Human-readable label shown in Studio. */
  label?: string;
  /** Resolve preview URL builder for each mounted host instance. */
  resolvePreview: (ctx: RenderEngineHostContext) => {
    buildPreviewUrl: NativeSurfaceHostOptions['buildPreviewUrl'];
    initialDevice?: NativeDevicePreset['id'];
    initialColorScheme?: 'dark' | 'light';
    fetchImpl?: typeof fetch;
  };
  capabilities?: Partial<EngineCapabilities>;
  onError?: NativeSurfaceHostOptions['onError'];
}

/**
 * Wrap any native compiled preview endpoint (SwiftUI / iOS Simulator / Compose) into a
 * standard target-agnostic `RenderEnginePlugin` — zero Studio core coupling.
 */
export function defineNativeSurfacePlugin(spec: NativeSurfacePluginSpec): RenderEnginePlugin {
  const label = spec.label ?? 'SwiftUI Native';
  const capabilities: EngineCapabilities = {
    targetId: spec.targetId,
    label,
    categoryLabel: 'iOS / macOS',
    pluralLabel: 'SwiftUI Views',
    surfaceKind: 'dom',
    interaction: {
      hitTest: true,
      drillIn: false,
      geometryCadence: 'on-layout',
      measurements: [],
      dropPlacements: [],
    },
    clockModel: 'static',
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
        buildPreviewUrl: resolved.buildPreviewUrl,
        initialDevice: resolved.initialDevice,
        initialColorScheme: resolved.initialColorScheme,
        fetchImpl: resolved.fetchImpl,
        onError: spec.onError,
      });
    },
  };
}
