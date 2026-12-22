import type { SurfaceCanvasDecoder } from '@fourthplaces/surface-stream/browser';
import {
  createStageGeometryChannel,
  type Box,
  type ComputedNodeState,
  type NodeRect,
  type RendererFact,
  type StageGeometryChannel,
} from '@dotwork/stage-protocol';
import {
  fingerprintNativeSource,
  NATIVE_DEVICE_PRESETS,
  parseLiteralTextIds,
  parseNativeArtboardFrames,
  parseNodeLabels,
  projectNativeRectsToContainer,
  type NativeArtboardFrame,
  type NativeDevicePreset,
  type NativePreviewDiagnostic,
  type NativePreviewPayload,
  type NativePreviewRect,
  type NativeSurfaceHostOptions,
} from './typesAndLayout.ts';

export type CachedFramePreview = {
  dataUrl: string;
  width: number;
  height: number;
  rects: Record<string, NativePreviewRect>;
};

export type FramesCardEntry = {
  frame: NativeArtboardFrame;
  rectKey: string;
  card: HTMLElement;
  header: HTMLElement;
  bezel: HTMLElement;
  img: HTMLImageElement;
  placeholder: HTMLElement;
  dimLabel: HTMLElement;
  lastPreview?: CachedFramePreview;
};

export type MultiDeviceCardEntry = {
  preset: NativeDevicePreset;
  card: HTMLElement;
  bezel: HTMLElement;
  img: HTMLImageElement;
  status: HTMLElement;
};

export type ActiveElementCrop = {
  baseBeatId: string;
  pastBeatId: string;
  elementId: string;
  file?: string;
  rectKey?: string;
};

export const MAX_FRAME_PREVIEW_CACHE = 64;
export const MAX_BEAT_PREVIEW_CACHE = 64;
export const MAX_CONSECUTIVE_H264_ERRORS = 3;

export interface NativeSurfaceHostContext {
  readonly options: NativeSurfaceHostOptions;
  readonly listeners: Set<(fact: RendererFact) => void>;
  readonly fetchFn: typeof fetch | undefined;
  readonly presets: readonly NativeDevicePreset[];
  readonly displayLabel: string;
  readonly geometry: StageGeometryChannel;
  readonly framePreviewCache: Map<string, CachedFramePreview>;
  readonly beatPreviewCache: Map<string, { preview: NativePreviewPayload; components?: string[] }>;
  readonly decodedCropImgCache: Map<string, HTMLImageElement>;

  containerEl: HTMLElement | null;
  shellHostEl: HTMLElement | null;
  viewportInsets: { left: number; right: number; top: number; bottom: number } | null;
  viewportZoom: number;
  viewportMode: 'design' | 'preview';
  barEl: HTMLElement | null;
  barMountedExternally: boolean;
  canvasEl: HTMLCanvasElement | null;
  cropCanvasEl: HTMLCanvasElement | null;
  streamDecoder: SurfaceCanvasDecoder | null;
  imgEl: HTMLImageElement | null;
  frameEl: HTMLElement | null;
  framesStageEl: HTMLElement | null;
  framesButtonEl: HTMLButtonElement | null;
  addFrameButtonEl: HTMLButtonElement | null;
  framesCardEntries: FramesCardEntry[];
  artboardFrames: NativeArtboardFrame[];
  literalTextNodeIds: Set<string>;
  nodeLabels: Record<string, string>;
  framesStageBoxes: Record<string, Box>;
  framesScale: number;
  framesMinX: number;
  framesMinY: number;
  framesOriginX: number;
  framesOriginY: number;
  framesRenderGen: number;
  sourceFingerprint: string;
  activeFrameDragCleanup: (() => void) | null;
  multiDeviceEl: HTMLElement | null;
  multiDeviceCards: MultiDeviceCardEntry[];
  viewMode: 'single' | 'allDevices' | 'frames';
  userChoseViewMode: boolean;
  multiRenderGen: number;
  statusEl: HTMLElement | null;
  batonPillEl: HTMLElement | null;
  batonLabelEl: HTMLElement | null;
  batonSelfSessionId: string | null;
  batonSelfPrincipalId: string | null;
  batonOtherDriverLabel: string | null;
  errorEl: HTMLElement | null;
  schemeBtnEl: HTMLButtonElement | null;
  componentSelectEl: HTMLSelectElement | null;
  resizeObserver: ResizeObserver | null;
  refreshDeviceButtonStylesFn: (() => void) | null;
  activateSingleDeviceFn: ((preset: NativeDevicePreset, componentOverride?: string) => void) | null;
  activateFramesModeFn: ((fromUser: boolean) => void) | null;

  disposed: boolean;
  revision: number;
  renderGen: number;
  streamGen: number;
  activeAbort: AbortController | null;
  ws: WebSocket | null;
  wsConnected: boolean;
  streamActiveMode: boolean;
  activeDocVariants: string[];
  hasReceivedStreamFrame: boolean;
  hasEverPaintedCanvas: boolean;
  consecutiveH264Errors: number;
  h264CircuitOpen: boolean;
  lastClientState: Record<string, string> | null;
  isPointerDown: boolean;
  lastMoveSentAt: number;
  payloadInitialized: boolean;

  device: NativeDevicePreset;
  colorScheme: 'dark' | 'light';
  activePcPath: string | undefined;
  activeBeatId: string | undefined;
  historyColdDebounceTimer: ReturnType<typeof setTimeout> | null;
  elementCropGen: number;
  elementTruthTimer: ReturnType<typeof setTimeout> | null;
  elementTruthAbort: AbortController | null;
  activeElementCrop: ActiveElementCrop | null;
  selectedComponent: string | undefined;
  snapshotFallbackComponent: string | undefined;
  componentLabels: Record<string, string>;
  availableComponents: string[];

  latestLogicalWidth: number;
  latestLogicalHeight: number;
  latestNativeRects: Record<string, Box>;
  latestRectSourceIds: Record<string, string>;
  latestNativePreview: NativePreviewPayload | null;
  inspectedNodeIds: string[];
  inspectedSelectionRev: number | undefined;
  geomRevision: number;

  emit(fact: RendererFact): void;
  resolveNativeNodeLabel(srcId: string, baseSrcId: string): string;
  syncBatonChrome(): void;
  emitNativeComputed(): void;
  getActiveMediaEl(): HTMLElement | null;
  syncProjectedRects(): void;
  setErrorView(message: string | null, diagnostics?: NativePreviewDiagnostic[]): void;
  syncDeviceFrameChrome(): void;
  getStageSideInsets(): { left: number; right: number };
  syncNativePixelRendering(): void;
  syncExternalBarPosition(): void;
  notifyFramesState(): void;
  syncComponentOptions(): void;
  setVisualMode(liveCanvas: boolean): void;
  setStatusBadge(shortText: string, detail: string, tone?: 'live' | 'busy' | 'error' | 'idle'): void;
}

export function createNativeSurfaceHostContext(
  options: NativeSurfaceHostOptions,
): NativeSurfaceHostContext {
  const listeners = new Set<(fact: RendererFact) => void>();
  const fetchFn =
    options.fetchImpl ?? (typeof fetch === 'function' ? fetch.bind(globalThis) : undefined);
  const presets: readonly NativeDevicePreset[] =
    options.presets && options.presets.length > 0 ? options.presets : NATIVE_DEVICE_PRESETS;
  const displayLabel = options.displayLabel ?? options.targetId;
  const artboardFrames = parseNativeArtboardFrames(options.initialPayload);
  const initialDevice = presets.find((d) => d.id === options.initialDevice) ?? presets[0]!;

  const emit = (fact: RendererFact) => {
    for (const fn of listeners) fn(fact);
  };

  const geometry = createStageGeometryChannel({
    targetId: options.targetId,
    space: 'world-px',
    emit,
  });

  const ctx: NativeSurfaceHostContext = {
    options,
    listeners,
    fetchFn,
    presets,
    displayLabel,
    geometry,
    framePreviewCache: new Map<string, CachedFramePreview>(),
    beatPreviewCache: new Map<string, { preview: NativePreviewPayload; components?: string[] }>(),
    decodedCropImgCache: new Map<string, HTMLImageElement>(),

    containerEl: null,
    shellHostEl: null,
    viewportInsets: null,
    viewportZoom: 1,
    viewportMode: 'design',
    barEl: null,
    barMountedExternally: false,
    canvasEl: null,
    cropCanvasEl: null,
    streamDecoder: null,
    imgEl: null,
    frameEl: null,
    framesStageEl: null,
    framesButtonEl: null,
    addFrameButtonEl: null,
    framesCardEntries: [],
    artboardFrames,
    literalTextNodeIds: parseLiteralTextIds(options.initialPayload),
    nodeLabels: parseNodeLabels(options.initialPayload),
    framesStageBoxes: {},
    framesScale: 1,
    framesMinX: 0,
    framesMinY: 0,
    framesOriginX: 0,
    framesOriginY: 0,
    framesRenderGen: 0,
    sourceFingerprint: fingerprintNativeSource(options.initialPayload),
    activeFrameDragCleanup: null,
    multiDeviceEl: null,
    multiDeviceCards: [],
    viewMode: artboardFrames.length >= 2 ? 'frames' : 'single',
    userChoseViewMode: false,
    multiRenderGen: 0,
    statusEl: null,
    batonPillEl: null,
    batonLabelEl: null,
    batonSelfSessionId: null,
    batonSelfPrincipalId: null,
    batonOtherDriverLabel: null,
    errorEl: null,
    schemeBtnEl: null,
    componentSelectEl: null,
    resizeObserver: null,
    refreshDeviceButtonStylesFn: null,
    activateSingleDeviceFn: null,
    activateFramesModeFn: null,

    disposed: false,
    revision: 0,
    renderGen: 0,
    streamGen: 0,
    activeAbort: null,
    ws: null,
    wsConnected: false,
    streamActiveMode: false,
    activeDocVariants: [],
    hasReceivedStreamFrame: false,
    hasEverPaintedCanvas: false,
    consecutiveH264Errors: 0,
    h264CircuitOpen: false,
    lastClientState: null,
    isPointerDown: false,
    lastMoveSentAt: 0,
    payloadInitialized: false,

    device: initialDevice,
    colorScheme: options.initialColorScheme ?? 'dark',
    activePcPath: options.initialPcPath,
    activeBeatId: undefined,
    historyColdDebounceTimer: null,
    elementCropGen: 0,
    elementTruthTimer: null,
    elementTruthAbort: null,
    activeElementCrop: null,
    selectedComponent: undefined,
    snapshotFallbackComponent: undefined,
    componentLabels: {},
    availableComponents: [],

    latestLogicalWidth: initialDevice.width,
    latestLogicalHeight: initialDevice.height,
    latestNativeRects: {},
    latestRectSourceIds: {},
    latestNativePreview: null,
    inspectedNodeIds: [],
    inspectedSelectionRev: undefined,
    geomRevision: 0,

    emit,

    resolveNativeNodeLabel(srcId: string, baseSrcId: string): string {
      return ctx.nodeLabels[baseSrcId] ?? ctx.nodeLabels[srcId] ?? srcId;
    },

    syncBatonChrome() {
      if (!ctx.batonPillEl || !ctx.batonLabelEl) return;
      if (ctx.batonOtherDriverLabel) {
        ctx.batonLabelEl.textContent = `${ctx.batonOtherDriverLabel} driving`;
        ctx.batonPillEl.style.display = 'inline-flex';
        if (ctx.canvasEl) ctx.canvasEl.style.cursor = 'default';
      } else {
        ctx.batonPillEl.style.display = 'none';
        if (ctx.canvasEl) ctx.canvasEl.style.cursor = 'pointer';
      }
    },

    emitNativeComputed() {
      if (ctx.disposed || ctx.inspectedNodeIds.length === 0) return;
      const byNodeId: Record<string, ComputedNodeState> = {};
      for (const id of ctx.inspectedNodeIds) {
        if (!id) continue;
        let matchedKey: string | null = ctx.latestNativeRects[id] ? id : null;
        if (!matchedKey) {
          for (const [runtimeKey, srcId] of Object.entries(ctx.latestRectSourceIds)) {
            if (srcId === id && ctx.latestNativeRects[runtimeKey]) {
              matchedKey = runtimeKey;
              break;
            }
          }
        }
        if (!matchedKey) continue;
        const rect = ctx.latestNativeRects[matchedKey]!;
        const sourceId = ctx.latestRectSourceIds[matchedKey] ?? id;
        byNodeId[id] = {
          nodeId: id,
          sourceId,
          kind: 'element',
          properties: {
            width: `${Math.round(rect.width)}px`,
            height: `${Math.round(rect.height)}px`,
            'color-scheme': ctx.colorScheme,
          },
          fidelity: 'live-simulator',
          ...(ctx.inspectedSelectionRev !== undefined ? { selectionRev: ctx.inspectedSelectionRev } : {}),
        };
      }
      if (Object.keys(byNodeId).length > 0) {
        emit({
          kind: 'computedBatchUpdated',
          byNodeId,
          ...(ctx.inspectedSelectionRev !== undefined ? { selectionRev: ctx.inspectedSelectionRev } : {}),
        });
      }
    },

    getActiveMediaEl(): HTMLElement | null {
      if (ctx.streamActiveMode && ctx.canvasEl) return ctx.canvasEl;
      return ctx.imgEl ?? ctx.canvasEl;
    },

    syncProjectedRects() {
      const mediaEl = ctx.getActiveMediaEl();
      if (ctx.disposed || !ctx.containerEl || !mediaEl || ctx.viewMode !== 'single') return;
      const rawMediaRect = mediaEl.getBoundingClientRect?.();
      const rawContainerRect = ctx.containerEl.getBoundingClientRect?.();
      let projected: Record<string, Box>;
      let viewportBox: Box | undefined;
      if (!rawMediaRect || !rawContainerRect || rawMediaRect.width <= 0 || rawMediaRect.height <= 0) {
        projected = { ...ctx.latestNativeRects };
      } else {
        const localCW =
          typeof ctx.containerEl.clientWidth === 'number' && ctx.containerEl.clientWidth > 0
            ? ctx.containerEl.clientWidth
            : typeof ctx.containerEl.offsetWidth === 'number' && ctx.containerEl.offsetWidth > 0
              ? ctx.containerEl.offsetWidth
              : 0;
        const localCH =
          typeof ctx.containerEl.clientHeight === 'number' && ctx.containerEl.clientHeight > 0
            ? ctx.containerEl.clientHeight
            : typeof ctx.containerEl.offsetHeight === 'number' && ctx.containerEl.offsetHeight > 0
              ? ctx.containerEl.offsetHeight
              : 0;
        const zoomX = localCW > 0 && rawContainerRect.width > 0 ? rawContainerRect.width / localCW : 1;
        const zoomY = localCH > 0 && rawContainerRect.height > 0 ? rawContainerRect.height / localCH : zoomX;
        const mediaRect = {
          left: rawMediaRect.left / zoomX,
          top: rawMediaRect.top / zoomY,
          width: rawMediaRect.width / zoomX,
          height: rawMediaRect.height / zoomY,
        };
        const containerRect = {
          left: rawContainerRect.left / zoomX,
          top: rawContainerRect.top / zoomY,
          width: rawContainerRect.width / zoomX,
          height: rawContainerRect.height / zoomY,
        };
        if (ctx.latestLogicalWidth > 0 && ctx.latestLogicalHeight > 0) {
          options.onLogicalScaleChange?.({
            x: mediaRect.width / ctx.latestLogicalWidth,
            y: mediaRect.height / ctx.latestLogicalHeight,
          });
        }
        viewportBox = {
          x: Math.round((mediaRect.left - containerRect.left) * 100) / 100,
          y: Math.round((mediaRect.top - containerRect.top) * 100) / 100,
          width: Math.round(mediaRect.width * 100) / 100,
          height: Math.round(mediaRect.height * 100) / 100,
        };
        projected = projectNativeRectsToContainer(
          ctx.latestNativeRects,
          ctx.latestLogicalWidth,
          ctx.latestLogicalHeight,
          mediaRect,
          containerRect,
        );
      }
      const parseNativeInstancePath = (rawKey: string): string[] | undefined => {
        if (!rawKey.includes('/')) return undefined;
        const parts = rawKey.split('/').filter(Boolean);
        return parts.length > 1 ? parts.slice(0, -1) : undefined;
      };
      const nodes: NodeRect[] = [];
      // Order legacy positional `@N` template rects before call-site instances; hierarchical `/`
      // provenance paths carry explicit `instancePath` so `StageGeometryChannel` ranks them structurally.
      const sortedEntries = Object.entries(projected).sort(([a], [b]) => {
        const aLegacy = a.includes('@') ? 0 : 1;
        const bLegacy = b.includes('@') ? 0 : 1;
        return aLegacy - bLegacy;
      });
      let z = 0;
      for (const [runtimeId, box] of sortedEntries) {
        const srcId = ctx.latestRectSourceIds[runtimeId] ?? runtimeId;
        const baseSrcId = srcId.replace(/@\d+$/, '');
        const instancePath = parseNativeInstancePath(runtimeId);
        nodes.push({
          nodeId: runtimeId,
          sourceId: srcId,
          ...(instancePath ? { instancePath } : {}),
          label: ctx.resolveNativeNodeLabel(srcId, baseSrcId),
          role: ctx.literalTextNodeIds.has(baseSrcId) ? 'text' : 'object',
          bounds: box,
          zOrder: z++,
        });
      }
      geometry.commit({
        revision: ++ctx.geomRevision,
        epoch: geometry.getEpoch(),
        viewport: viewportBox,
        nodes,
      });
    },

    setErrorView(message: string | null, diagnostics: NativePreviewDiagnostic[] = []) {
      if (!ctx.errorEl) return;
      if (!message) {
        ctx.errorEl.style.display = 'none';
        ctx.errorEl.textContent = '';
        return;
      }
      const first = diagnostics[0];
      const loc = first?.file
        ? `${first.file}${first.line ? `:${first.line}${first.column ? `:${first.column}` : ''}` : ''}`
        : options.targetId;
      ctx.errorEl.style.display = 'block';
      ctx.errorEl.textContent = `Native surface error (${loc}):\n${first?.message || message}`;
    },

    syncDeviceFrameChrome() {
      const bg = ctx.colorScheme === 'light' ? '#f5f7fb' : '#0a0f1c';
      const border =
        ctx.colorScheme === 'light'
          ? '1px solid rgba(15, 23, 42, 0.14)'
          : '1px solid rgba(148, 163, 184, 0.22)';
      if (ctx.schemeBtnEl) {
        ctx.schemeBtnEl.textContent = ctx.colorScheme === 'dark' ? 'Dark' : 'Light';
      }
      if (ctx.frameEl) {
        ctx.frameEl.style.borderRadius = `${ctx.device.cornerRadius}px`;
        ctx.frameEl.style.aspectRatio = `${ctx.device.width} / ${ctx.device.height}`;
        ctx.frameEl.style.background = bg;
        ctx.frameEl.style.border = border;
      }
      for (const entry of ctx.multiDeviceCards) {
        entry.bezel.style.background = bg;
        entry.bezel.style.border = border;
      }
      const frameRing =
        ctx.colorScheme === 'light' ? 'rgba(15, 23, 42, 0.14)' : 'rgba(148, 163, 184, 0.25)';
      for (const entry of ctx.framesCardEntries) {
        const isSelected = ctx.selectedComponent === entry.frame.component;
        entry.bezel.style.background = bg;
        // Keep `border: none` so the inner preview `<img>` occupies the exact `(0, 0, 100%, 100%)`
        // coordinate box of `frameBox` (zero 1px border offset when zoomed!). Draw the subtle ring
        // via an outer `box-shadow` instead.
        entry.bezel.style.border = 'none';
        const ringShadow =
          !ctx.barMountedExternally && isSelected
            ? '0 0 0 1.5px rgba(82, 255, 216, 0.65)'
            : `0 0 0 1px ${frameRing}`;
        entry.bezel.style.boxShadow = `${ringShadow}, 0 20px 50px rgba(0, 0, 0, 0.52)`;
        entry.dimLabel.style.display = ctx.barMountedExternally || isSelected ? 'none' : 'block';
      }
    },

    getStageSideInsets(): { left: number; right: number } {
      if (ctx.viewportInsets) {
        return { left: ctx.viewportInsets.left, right: ctx.viewportInsets.right };
      }
      return { left: 36, right: 36 };
    },

    syncNativePixelRendering() {
      const isDesign = ctx.viewportMode === 'design';
      const singleScale = Math.max(1, ctx.device.scale || 2);
      const singlePixelated = isDesign && ctx.viewportZoom >= 1.5 * singleScale;
      const singleRendering = singlePixelated ? 'pixelated' : '';
      if (ctx.canvasEl) ctx.canvasEl.style.imageRendering = singleRendering;
      if (ctx.imgEl) ctx.imgEl.style.imageRendering = singleRendering;

      const framePitch = ctx.framesScale > 0 ? ctx.framesScale / 3 : 1 / 3;
      const frameRendering = isDesign && ctx.viewportZoom * framePitch >= 1.5 ? 'pixelated' : '';
      for (const entry of ctx.framesCardEntries.values()) {
        entry.img.style.imageRendering = frameRendering;
      }
    },

    syncExternalBarPosition() {
      if (!ctx.barEl || !ctx.barMountedExternally || !ctx.shellHostEl) return;
      const { left, right } = ctx.getStageSideInsets();
      const offset = Math.round((left - right) / 2);
      ctx.barEl.style.left = `calc(50% + ${offset}px)`;
      ctx.barEl.style.maxWidth = `calc(100% - ${left + right - 24}px)`;
    },

    notifyFramesState() {
      options.onFramesStateChange?.({
        active: ctx.viewMode === 'frames' && ctx.artboardFrames.length > 0,
        frames: ctx.artboardFrames,
        stageBoxes: { ...ctx.framesStageBoxes },
        scale: ctx.framesScale,
        minX: ctx.framesMinX,
        minY: ctx.framesMinY,
        originX: ctx.framesOriginX,
        originY: ctx.framesOriginY,
      });
    },

    syncComponentOptions() {
      if (!ctx.componentSelectEl) return;
      if (ctx.viewMode === 'frames' || ctx.availableComponents.length <= 1) {
        ctx.componentSelectEl.style.display = 'none';
        return;
      }
      ctx.componentSelectEl.style.display = 'inline-block';
      const current =
        ctx.selectedComponent ??
        ctx.latestNativePreview?.component ??
        ctx.availableComponents[0];
      ctx.componentSelectEl.textContent = '';
      for (const comp of ctx.availableComponents) {
        const opt = ctx.componentSelectEl.ownerDocument.createElement('option');
        opt.value = comp;
        opt.textContent = ctx.componentLabels[comp] ?? comp;
        if (comp === current) opt.selected = true;
        ctx.componentSelectEl.appendChild(opt);
      }
    },

    setVisualMode(liveCanvas: boolean) {
      ctx.streamActiveMode = liveCanvas;
      if (ctx.canvasEl) ctx.canvasEl.style.display = liveCanvas ? 'block' : 'none';
      if (ctx.imgEl) ctx.imgEl.style.display = liveCanvas ? 'none' : 'block';
    },

    setStatusBadge(
      shortText: string,
      detail: string,
      tone: 'live' | 'busy' | 'error' | 'idle' = 'idle',
    ) {
      if (!ctx.statusEl) return;
      ctx.statusEl.textContent = shortText;
      ctx.statusEl.style.display = shortText ? 'inline' : 'none';
      ctx.statusEl.title = detail;
      ctx.statusEl.setAttribute('data-native-telemetry', detail);
      ctx.statusEl.style.color =
        tone === 'live'
          ? '#52ffd8'
          : tone === 'error'
            ? '#fb7185'
            : '#94a3b8';
    },
  };

  return ctx;
}
