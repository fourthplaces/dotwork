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
import {
  clipBoxToViewport,
  createStageGeometryChannel,
  type AuthoringHost,
  type Box,
  type CanvasToolCommitPlan,
  type CanvasToolGesture,
  type CanvasToolSpec,
  type ComputedNodeState,
  type EngineCapabilities,
  type EngineFrameHeader,
  type EnginePcStyleSchema,
  type EngineSelectionManipulator,
  type HitTestRequest,
  type HitTestResult,
  type InspectorControlValue,
  type InspectorSection,
  type NodeRect,
  type PcLayerNode,
  type PcLayerTree,
  type PcExpr,
  type PcMutationOp,
  type RenderEngineHostContext,
  type RenderEnginePlugin,
  type RendererCommand,
  type RendererFact,
  type SelectionManipulatorContext,
  type SelectionTransformGesture,
  type SelectionTransformPlan,
  type StageHost,
  type StageInteractionHost,
  type SurfaceId,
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

export type NativePreviewRect = Box & {
  sourceId?: string;
};

export interface NativePreviewPayload {
  pngBase64: string;
  width: number;
  height: number;
  pixelWidth?: number;
  pixelHeight?: number;
  scale: number;
  colorScheme: 'dark' | 'light';
  component: string;
  rects: Record<string, NativePreviewRect>;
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

export interface NativeArtboardFrame {
  id: string;
  rootId?: string | null;
  component: string;
  label?: string;
  x: number;
  y: number;
  width: number;
  height: number;
}

export interface NativeFramesViewportState {
  active: boolean;
  frames: readonly NativeArtboardFrame[];
  stageBoxes: Record<string, Box>;
  scale: number;
  minX?: number;
  minY?: number;
  originX?: number;
  originY?: number;
}

export interface SurfaceUrlParams {
  pcPath?: string;
  component?: string;
  width: number;
  height: number;
  scale: number;
  colorScheme: 'dark' | 'light';
  beatId?: string;
  spliceElement?: string;
  spliceFile?: string;
}

export interface NativeSurfaceHostOptions {
  /** Target ID owned by this host (e.g. `'swiftui'`, `'compose'`, `'flutter'`). */
  targetId: string;
  /** Initial `.pc` file path for multi-page native projects. */
  initialPcPath?: string;
  /** Optional initial compiled payload so multi-screen `@frame` mode activates on frame 0. */
  initialPayload?: unknown;
  /** Optional display label prefix for toolbar status (defaults to `targetId`). */
  displayLabel?: string;
  /** Device viewport presets provided by the target engine (defaults to `NATIVE_DEVICE_PRESETS`). */
  presets?: readonly NativeDevicePreset[];
  /** Declarative element primitives supplied by the target engine (for `+ Frame` creation). */
  primitives?: SurfacePrimitivesDescriptor;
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
  /** Optional callback receiving live multi-screen `@frame` viewport geometry for `ToolsLayer`. */
  onFramesStateChange?: (state: NativeFramesViewportState) => void;
}

export function parseNativeArtboardFrames(payload: unknown): NativeArtboardFrame[] {
  if (!payload || typeof payload !== 'object') return [];
  const rawFrames = (payload as { frames?: unknown }).frames;
  if (!Array.isArray(rawFrames)) return [];
  const out: NativeArtboardFrame[] = [];
  for (const item of rawFrames) {
    if (!item || typeof item !== 'object') continue;
    const f = item as Record<string, unknown>;
    const id = typeof f.id === 'string' && f.id.trim() ? f.id.trim() : null;
    const component =
      typeof f.component === 'string' && f.component.trim() ? f.component.trim() : null;
    const x = typeof f.x === 'number' && Number.isFinite(f.x) ? f.x : null;
    const y = typeof f.y === 'number' && Number.isFinite(f.y) ? f.y : null;
    const width = typeof f.width === 'number' && Number.isFinite(f.width) && f.width > 0 ? f.width : null;
    const height =
      typeof f.height === 'number' && Number.isFinite(f.height) && f.height > 0 ? f.height : null;
    if (!id || !component || x === null || y === null || width === null || height === null) {
      continue;
    }
    const rootId = typeof f.rootId === 'string' && f.rootId.trim() ? f.rootId.trim() : undefined;
    const label = typeof f.label === 'string' && f.label.trim() ? f.label.trim() : component;
    out.push({ id, rootId, component, label, x, y, width, height });
  }
  return out;
}

export function computeNativeFramesLayout(
  frames: readonly NativeArtboardFrame[],
  containerWidth: number,
  containerHeight: number,
  padding: { top: number; bottom: number; left?: number; right?: number; x?: number } = {
    top: 124,
    bottom: 96,
    x: 36,
  },
): {
  boxes: Record<string, Box>;
  scale: number;
  minX: number;
  minY: number;
  originX: number;
  originY: number;
} {
  const boxes: Record<string, Box> = {};
  if (frames.length === 0) return { boxes, scale: 1, minX: 0, minY: 0, originX: 0, originY: 0 };
  let minX = Infinity;
  let minY = Infinity;
  let maxX = -Infinity;
  let maxY = -Infinity;
  for (const f of frames) {
    if (f.x < minX) minX = f.x;
    if (f.y < minY) minY = f.y;
    if (f.x + f.width > maxX) maxX = f.x + f.width;
    if (f.y + f.height > maxY) maxY = f.y + f.height;
  }
  const padLeft = padding.left ?? padding.x ?? 36;
  const padRight = padding.right ?? padding.x ?? 36;
  const worldW = Math.max(1, maxX - minX);
  const worldH = Math.max(1, maxY - minY);
  const safeW = containerWidth > 0 ? containerWidth : 1200;
  const safeH = containerHeight > 0 ? containerHeight : 820;
  const availW = Math.max(160, safeW - padLeft - padRight);
  const availH = Math.max(160, safeH - padding.top - padding.bottom);
  const scale = Math.min(1, availW / worldW, availH / worldH);
  const originX = padLeft + (availW - worldW * scale) / 2;
  const originY = padding.top + (availH - worldH * scale) / 2;
  for (const f of frames) {
    const key = f.rootId ?? f.id;
    boxes[key] = {
      x: Math.round((originX + (f.x - minX) * scale) * 10000) / 10000,
      y: Math.round((originY + (f.y - minY) * scale) * 10000) / 10000,
      width: Math.round(f.width * scale * 10000) / 10000,
      height: Math.round(f.height * scale * 10000) / 10000,
    };
  }
  return { boxes, scale, minX, minY, originX, originY };
}

function fingerprintNativeSource(payload: unknown): string {
  if (!payload || typeof payload !== 'object') return '';
  const p = payload as { instrumentedSwift?: unknown; swift?: unknown; kotlin?: unknown };
  const src =
    typeof p.instrumentedSwift === 'string'
      ? p.instrumentedSwift
      : typeof p.kotlin === 'string'
        ? p.kotlin
        : typeof p.swift === 'string'
          ? p.swift
          : '';
  if (!src) return '';
  let h = 2166136261 >>> 0;
  for (let i = 0; i < src.length; i += 1) {
    h ^= src.charCodeAt(i);
    h = Math.imul(h, 16777619) >>> 0;
  }
  return `${src.length}:${h.toString(36)}`;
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
  let shellHostEl: HTMLElement | null = null;
  let viewportInsets: { left: number; right: number; top: number; bottom: number } | null = null;
  let viewportZoom = 1;
  let viewportMode: 'design' | 'preview' = 'design';
  let barEl: HTMLElement | null = null;
  let barMountedExternally = false;
  let canvasEl: HTMLCanvasElement | null = null;
  let cropCanvasEl: HTMLCanvasElement | null = null;
  let streamDecoder: SurfaceCanvasDecoder | null = null;
  let imgEl: HTMLImageElement | null = null;
  let frameEl: HTMLElement | null = null;
  let framesStageEl: HTMLElement | null = null;
  let framesButtonEl: HTMLButtonElement | null = null;
  let addFrameButtonEl: HTMLButtonElement | null = null;
  type CachedFramePreview = {
    dataUrl: string;
    width: number;
    height: number;
    rects: Record<string, NativePreviewRect>;
  };

  let framesCardEntries: Array<{
    frame: NativeArtboardFrame;
    rectKey: string;
    card: HTMLElement;
    header: HTMLElement;
    bezel: HTMLElement;
    img: HTMLImageElement;
    placeholder: HTMLElement;
    dimLabel: HTMLElement;
    lastPreview?: CachedFramePreview;
  }> = [];
  let artboardFrames: NativeArtboardFrame[] = parseNativeArtboardFrames(options.initialPayload);
  const parseLiteralTextIds = (payload: unknown): Set<string> => {
    const out = new Set<string>();
    const raw = (payload as { textNodeIds?: unknown } | null | undefined)?.textNodeIds;
    if (Array.isArray(raw)) {
      for (const id of raw) {
        if (typeof id === 'string' && id.length > 0) out.add(id);
      }
    }
    return out;
  };
  let literalTextNodeIds: Set<string> = parseLiteralTextIds(options.initialPayload);
  const parseNodeLabels = (payload: unknown): Record<string, string> => {
    const out: Record<string, string> = {};
    const raw = (payload as { nodeLabels?: unknown } | null | undefined)?.nodeLabels;
    if (raw && typeof raw === 'object' && !Array.isArray(raw)) {
      for (const [k, v] of Object.entries(raw as Record<string, unknown>)) {
        if (typeof v === 'string' && v.trim().length > 0) out[k] = v;
      }
    }
    return out;
  };
  let nodeLabels: Record<string, string> = parseNodeLabels(options.initialPayload);
  const resolveNativeNodeLabel = (srcId: string, baseSrcId: string): string =>
    nodeLabels[baseSrcId] ?? nodeLabels[srcId] ?? srcId;
  let framesStageBoxes: Record<string, Box> = {};
  let framesScale = 1;
  let framesMinX = 0;
  let framesMinY = 0;
  let framesOriginX = 0;
  let framesOriginY = 0;
  let framesRenderGen = 0;
  let sourceFingerprint = fingerprintNativeSource(options.initialPayload);
  const MAX_FRAME_PREVIEW_CACHE = 64;
  const MAX_BEAT_PREVIEW_CACHE = 64;
  const framePreviewCache = new Map<string, CachedFramePreview>();
  let activeFrameDragCleanup: (() => void) | null = null;
  let multiDeviceEl: HTMLElement | null = null;
  let multiDeviceCards: Array<{
    preset: NativeDevicePreset;
    card: HTMLElement;
    bezel: HTMLElement;
    img: HTMLImageElement;
    status: HTMLElement;
  }> = [];
  let viewMode: 'single' | 'allDevices' | 'frames' =
    artboardFrames.length >= 2 ? 'frames' : 'single';
  let userChoseViewMode = false;
  let multiRenderGen = 0;
  let statusEl: HTMLElement | null = null;
  let batonPillEl: HTMLElement | null = null;
  let batonLabelEl: HTMLElement | null = null;
  let batonSelfSessionId: string | null = null;
  let batonSelfPrincipalId: string | null = null;
  let batonOtherDriverLabel: string | null = null;

  const syncBatonChrome = () => {
    if (!batonPillEl || !batonLabelEl) return;
    if (batonOtherDriverLabel) {
      batonLabelEl.textContent = `${batonOtherDriverLabel} driving`;
      batonPillEl.style.display = 'inline-flex';
      if (canvasEl) canvasEl.style.cursor = 'default';
    } else {
      batonPillEl.style.display = 'none';
      if (canvasEl) canvasEl.style.cursor = 'pointer';
    }
  };
  let errorEl: HTMLElement | null = null;
  let schemeBtnEl: HTMLButtonElement | null = null;
  let componentSelectEl: HTMLSelectElement | null = null;
  let resizeObserver: ResizeObserver | null = null;
  let refreshDeviceButtonStylesFn: (() => void) | null = null;
  let activateSingleDeviceFn: ((preset: NativeDevicePreset, componentOverride?: string) => void) | null =
    null;
  let activateFramesModeFn: ((fromUser: boolean) => void) | null = null;

  let disposed = false;
  let revision = 0;
  let renderGen = 0;
  let streamGen = 0;
  let activeAbort: AbortController | null = null;

  let ws: WebSocket | null = null;
  let wsConnected = false;
  let streamActiveMode = false;
  let activeDocVariants: string[] = [];
  let hasReceivedStreamFrame = false;
  let hasEverPaintedCanvas = false;
  let consecutiveH264Errors = 0;
  let h264CircuitOpen = false;
  const MAX_CONSECUTIVE_H264_ERRORS = 3;
  let lastClientState: Record<string, string> | null = null;
  let isPointerDown = false;
  let lastMoveSentAt = 0;
  let payloadInitialized = false;

  let device: NativeDevicePreset =
    presets.find((d) => d.id === options.initialDevice) ?? presets[0]!;
  let colorScheme: 'dark' | 'light' = options.initialColorScheme ?? 'dark';
  let activePcPath: string | undefined = options.initialPcPath;
  let activeBeatId: string | undefined = undefined;
  let historyColdDebounceTimer: ReturnType<typeof setTimeout> | null = null;
  const beatPreviewCache = new Map<string, { preview: NativePreviewPayload; components?: string[] }>();
  const decodedCropImgCache = new Map<string, HTMLImageElement>();
  let elementCropGen = 0;
  let elementTruthTimer: ReturnType<typeof setTimeout> | null = null;
  let elementTruthAbort: AbortController | null = null;
  let activeElementCrop: {
    baseBeatId: string;
    pastBeatId: string;
    elementId: string;
    file?: string;
    rectKey?: string;
  } | null = null;
  let selectedComponent: string | undefined = undefined;
  let snapshotFallbackComponent: string | undefined = undefined;
  let componentLabels: Record<string, string> = {};
  let availableComponents: string[] = [];

  let latestLogicalWidth = device.width;
  let latestLogicalHeight = device.height;
  let latestNativeRects: Record<string, Box> = {};
  let latestRectSourceIds: Record<string, string> = {};
  let latestNativePreview: NativePreviewPayload | null = null;
  let inspectedNodeIds: string[] = [];
  let inspectedSelectionRev: number | undefined = undefined;
  let geomRevision = 0;

  const emit = (fact: RendererFact) => {
    for (const fn of listeners) fn(fact);
  };

  const emitNativeComputed = () => {
    if (disposed || inspectedNodeIds.length === 0) return;
    const byNodeId: Record<string, ComputedNodeState> = {};
    for (const id of inspectedNodeIds) {
      if (!id) continue;
      let matchedKey: string | null = latestNativeRects[id] ? id : null;
      if (!matchedKey) {
        for (const [runtimeKey, srcId] of Object.entries(latestRectSourceIds)) {
          if (srcId === id && latestNativeRects[runtimeKey]) {
            matchedKey = runtimeKey;
            break;
          }
        }
      }
      if (!matchedKey) continue;
      const rect = latestNativeRects[matchedKey]!;
      const sourceId = latestRectSourceIds[matchedKey] ?? id;
      byNodeId[id] = {
        nodeId: id,
        sourceId,
        kind: 'element',
        properties: {
          width: `${Math.round(rect.width)}px`,
          height: `${Math.round(rect.height)}px`,
          'color-scheme': colorScheme,
        },
        fidelity: 'live-simulator',
        ...(inspectedSelectionRev !== undefined ? { selectionRev: inspectedSelectionRev } : {}),
      };
    }
    if (Object.keys(byNodeId).length > 0) {
      emit({
        kind: 'computedBatchUpdated',
        byNodeId,
        ...(inspectedSelectionRev !== undefined ? { selectionRev: inspectedSelectionRev } : {}),
      });
    }
  };

  const geometry = createStageGeometryChannel({
    targetId: options.targetId,
    space: 'world-px',
    emit,
  });

  const getActiveMediaEl = (): HTMLElement | null => {
    if (streamActiveMode && canvasEl) return canvasEl;
    return imgEl ?? canvasEl;
  };

  const syncProjectedRects = () => {
    const mediaEl = getActiveMediaEl();
    if (disposed || !containerEl || !mediaEl || viewMode !== 'single') return;
    const rawMediaRect = mediaEl.getBoundingClientRect?.();
    const rawContainerRect = containerEl.getBoundingClientRect?.();
    let projected: Record<string, Box>;
    let viewportBox: Box | undefined;
    if (!rawMediaRect || !rawContainerRect || rawMediaRect.width <= 0 || rawMediaRect.height <= 0) {
      projected = { ...latestNativeRects };
    } else {
      const localCW =
        typeof containerEl.clientWidth === 'number' && containerEl.clientWidth > 0
          ? containerEl.clientWidth
          : typeof containerEl.offsetWidth === 'number' && containerEl.offsetWidth > 0
            ? containerEl.offsetWidth
            : 0;
      const localCH =
        typeof containerEl.clientHeight === 'number' && containerEl.clientHeight > 0
          ? containerEl.clientHeight
          : typeof containerEl.offsetHeight === 'number' && containerEl.offsetHeight > 0
            ? containerEl.offsetHeight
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
      if (latestLogicalWidth > 0 && latestLogicalHeight > 0) {
        options.onLogicalScaleChange?.({
          x: mediaRect.width / latestLogicalWidth,
          y: mediaRect.height / latestLogicalHeight,
        });
      }
      viewportBox = {
        x: Math.round((mediaRect.left - containerRect.left) * 100) / 100,
        y: Math.round((mediaRect.top - containerRect.top) * 100) / 100,
        width: Math.round(mediaRect.width * 100) / 100,
        height: Math.round(mediaRect.height * 100) / 100,
      };
      projected = projectNativeRectsToContainer(
        latestNativeRects,
        latestLogicalWidth,
        latestLogicalHeight,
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
      const srcId = latestRectSourceIds[runtimeId] ?? runtimeId;
      const baseSrcId = srcId.replace(/@\d+$/, '');
      const instancePath = parseNativeInstancePath(runtimeId);
      nodes.push({
        nodeId: runtimeId,
        sourceId: srcId,
        ...(instancePath ? { instancePath } : {}),
        label: resolveNativeNodeLabel(srcId, baseSrcId),
        role: literalTextNodeIds.has(baseSrcId) ? 'text' : 'object',
        bounds: box,
        zOrder: z++,
      });
    }
    geometry.commit({
      revision: ++geomRevision,
      epoch: geometry.getEpoch(),
      viewport: viewportBox,
      nodes,
    });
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
    if (schemeBtnEl) {
      schemeBtnEl.textContent = colorScheme === 'dark' ? 'Dark' : 'Light';
    }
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
    const frameRing =
      colorScheme === 'light' ? 'rgba(15, 23, 42, 0.14)' : 'rgba(148, 163, 184, 0.25)';
    for (const entry of framesCardEntries) {
      const isSelected = selectedComponent === entry.frame.component;
      entry.bezel.style.background = bg;
      // Keep `border: none` so the inner preview `<img>` occupies the exact `(0, 0, 100%, 100%)`
      // coordinate box of `frameBox` (zero 1px border offset when zoomed!). Draw the subtle ring
      // via an outer `box-shadow` instead.
      entry.bezel.style.border = 'none';
      const ringShadow =
        !barMountedExternally && isSelected
          ? '0 0 0 1.5px rgba(82, 255, 216, 0.65)'
          : `0 0 0 1px ${frameRing}`;
      entry.bezel.style.boxShadow = `${ringShadow}, 0 20px 50px rgba(0, 0, 0, 0.52)`;
      entry.dimLabel.style.display = barMountedExternally || isSelected ? 'none' : 'block';
    }
  };

  const getStageSideInsets = (): { left: number; right: number } => {
    if (viewportInsets) {
      return { left: viewportInsets.left, right: viewportInsets.right };
    }
    return { left: 36, right: 36 };
  };

  const syncNativePixelRendering = () => {
    const isDesign = viewportMode === 'design';
    const singleScale = Math.max(1, device.scale || 2);
    const singlePixelated = isDesign && viewportZoom >= 1.5 * singleScale;
    const singleRendering = singlePixelated ? 'pixelated' : '';
    if (canvasEl) canvasEl.style.imageRendering = singleRendering;
    if (imgEl) imgEl.style.imageRendering = singleRendering;

    const framePitch = framesScale > 0 ? framesScale / 3 : 1 / 3;
    const frameRendering = isDesign && viewportZoom * framePitch >= 1.5 ? 'pixelated' : '';
    for (const entry of framesCardEntries.values()) {
      entry.img.style.imageRendering = frameRendering;
    }
  };

  const syncExternalBarPosition = () => {
    if (!barEl || !barMountedExternally || !shellHostEl) return;
    const { left, right } = getStageSideInsets();
    const offset = Math.round((left - right) / 2);
    barEl.style.left = `calc(50% + ${offset}px)`;
    barEl.style.maxWidth = `calc(100% - ${left + right - 24}px)`;
  };

  const notifyFramesState = () => {
    options.onFramesStateChange?.({
      active: viewMode === 'frames' && artboardFrames.length > 0,
      frames: artboardFrames,
      stageBoxes: { ...framesStageBoxes },
      scale: framesScale,
      minX: framesMinX,
      minY: framesMinY,
      originX: framesOriginX,
      originY: framesOriginY,
    });
  };

  const syncFramesToolbarButtons = () => {
    if (framesButtonEl) {
      if (artboardFrames.length > 0) {
        framesButtonEl.style.display = 'inline-flex';
        framesButtonEl.textContent = `Frames (${artboardFrames.length})`;
      } else {
        framesButtonEl.style.display = 'none';
      }
    }
    if (addFrameButtonEl) {
      addFrameButtonEl.style.display = options.primitives?.stack?.trim()
        ? 'inline-flex'
        : 'none';
    }
    syncComponentOptions();
    syncExternalBarPosition();
    refreshDeviceButtonStylesFn?.();
  };

  const commitFramesGeometry = () => {
    if (disposed || viewMode !== 'frames') return;
    const nodes: NodeRect[] = [];
    let z = 0;
    for (const entry of framesCardEntries) {
      const f = entry.frame;
      const frameBox = framesStageBoxes[entry.rectKey];
      if (!frameBox || frameBox.width <= 0 || frameBox.height <= 0) continue;
      nodes.push({
        nodeId: entry.rectKey,
        sourceId: entry.rectKey,
        frameId: f.id,
        label: f.label || f.component,
        role: 'frame',
        bounds: frameBox,
        zOrder: z++,
      });
      const w = Math.max(120, Math.round(f.width));
      const h = Math.max(120, Math.round(f.height));
      const cacheKey = `${activePcPath ?? ''}|${f.component}|${w}x${h}|${colorScheme}|${sourceFingerprint}`;
      const preview = framePreviewCache.get(cacheKey) ?? entry.lastPreview;
      if (preview && preview.width > 0 && preview.height > 0 && preview.rects) {
        const sx = frameBox.width / preview.width;
        const sy = frameBox.height / preview.height;
        for (const [rawKey, rawRect] of Object.entries(preview.rects)) {
          if (!rawRect || (rawRect.width <= 0 && rawRect.height <= 0)) continue;
          const srcId =
            typeof rawRect.sourceId === 'string' && rawRect.sourceId.length > 0
              ? rawRect.sourceId
              : rawKey;
          // The owning screen's root container is already represented by the outer `frame` node.
          if (srcId === f.rootId || srcId === f.id) continue;
          const projected: Box = {
            x: Math.round((frameBox.x + rawRect.x * sx) * 10000) / 10000,
            y: Math.round((frameBox.y + rawRect.y * sy) * 10000) / 10000,
            width: Math.round(rawRect.width * sx * 10000) / 10000,
            height: Math.round(rawRect.height * sy * 10000) / 10000,
          };
          const clipped = clipBoxToViewport(projected, frameBox);
          if (!clipped) continue;
          const baseSrcId = srcId.replace(/@\d+$/, '');
          const rawSegments = rawKey.includes('/') ? rawKey.split('/').filter(Boolean) : [];
          const instancePath = rawSegments.length > 1 ? rawSegments.slice(0, -1) : undefined;
          nodes.push({
            nodeId: `${f.component}::${rawKey}`,
            sourceId: srcId,
            frameId: f.id,
            ...(instancePath ? { instancePath } : {}),
            label: resolveNativeNodeLabel(srcId, baseSrcId),
            role: literalTextNodeIds.has(baseSrcId) ? 'text' : 'object',
            bounds: clipped,
            zOrder: z++,
          });
        }
      }
    }
    geometry.commit({
      revision: ++geomRevision,
      epoch: geometry.getEpoch(),
      nodes,
    });
  };

  const computeAndApplyFramesGeometry = () => {
    if (!containerEl || viewMode !== 'frames') return;
    // Prefer untransformed local layout dimensions (`clientWidth`/`offsetWidth`) so zooming
    // `.dw-render-layer` via CSS `transform: scale(z)` never inflates `cW`/`cH` and launches
    // artboard frames off-screen when a sidebar toggles or ResizeObserver fires.
    const localW =
      typeof containerEl.clientWidth === 'number' && containerEl.clientWidth > 0
        ? containerEl.clientWidth
        : typeof containerEl.offsetWidth === 'number' && containerEl.offsetWidth > 0
          ? containerEl.offsetWidth
          : 0;
    const localH =
      typeof containerEl.clientHeight === 'number' && containerEl.clientHeight > 0
        ? containerEl.clientHeight
        : typeof containerEl.offsetHeight === 'number' && containerEl.offsetHeight > 0
          ? containerEl.offsetHeight
          : 0;
    const rect = localW > 0 && localH > 0 ? null : containerEl.getBoundingClientRect?.();
    const cW = localW > 0 ? localW : rect && rect.width > 0 ? rect.width : 1200;
    const cH = localH > 0 ? localH : rect && rect.height > 0 ? rect.height : 820;
    const padTop = barMountedExternally ? 76 : 96;
    const { left, right } = getStageSideInsets();
    const layout = computeNativeFramesLayout(artboardFrames, cW, cH, {
      top: padTop,
      bottom: 96,
      left,
      right,
    });
    syncExternalBarPosition();
    framesStageBoxes = layout.boxes;
    framesScale = layout.scale;
    framesMinX = layout.minX;
    framesMinY = layout.minY;
    framesOriginX = layout.originX;
    framesOriginY = layout.originY;
    for (const entry of framesCardEntries) {
      const b = layout.boxes[entry.rectKey];
      if (!b) continue;
      entry.card.style.left = `${b.x}px`;
      entry.card.style.top = `${b.y}px`;
      entry.card.style.width = `${b.width}px`;
      entry.card.style.height = `${b.height}px`;
      const r = Math.max(10, Math.min(30, Math.round(Math.min(b.width, b.height) * 0.08)));
      entry.bezel.style.borderRadius = `${r}px`;
    }
    notifyFramesState();
    commitFramesGeometry();
  };

  const buildFramesCardsDom = () => {
    if (!framesStageEl || !containerEl) return;
    const doc = containerEl.ownerDocument;
    framesStageEl.textContent = '';
    const built: typeof framesCardEntries = [];
    const inStudioShell = barMountedExternally;

    for (const frame of artboardFrames) {
      const rectKey = frame.rootId ?? frame.id;
      const card = doc.createElement('div');
      card.setAttribute('data-native-frame-id', frame.id);
      card.setAttribute('data-native-frame-component', frame.component);
      card.style.position = 'absolute';
      card.style.boxSizing = 'border-box';
      card.style.pointerEvents = 'auto';

      // Standalone / Preview-mode header (Studio Design mode draws canonical ToolsLayer `.dw-frame-header` above)
      const header = doc.createElement('div');
      header.setAttribute('data-native-frame-header', frame.id);
      header.style.position = 'absolute';
      header.style.left = '0';
      header.style.top = '-24px';
      header.style.right = '0';
      header.style.height = '20px';
      header.style.display = inStudioShell ? 'none' : 'flex';
      header.style.alignItems = 'center';
      header.style.justifyContent = 'space-between';
      header.style.gap = '6px';
      header.style.fontFamily = 'ui-sans-serif, -apple-system, BlinkMacSystemFont, sans-serif';
      header.style.fontSize = '11px';
      header.style.fontWeight = '600';
      header.style.color = '#cbd5e1';
      header.style.cursor = 'grab';
      header.style.userSelect = 'none';
      header.style.whiteSpace = 'nowrap';
      header.textContent = frame.label || frame.component;

      // Direct header drag in Preview / standalone mode
      header.addEventListener('pointerdown', (ev) => {
        if (ev.button !== 0) return;
        ev.preventDefault();
        ev.stopPropagation();
        const startX = ev.clientX;
        const startY = ev.clientY;
        const baseLeft = Number.parseFloat(card.style.left) || 0;
        const baseTop = Number.parseFloat(card.style.top) || 0;
        let dxLogical = 0;
        let dyLogical = 0;
        let moved = false;
        header.style.cursor = 'grabbing';
        const onMove = (mev: PointerEvent) => {
          const dxPx = mev.clientX - startX;
          const dyPx = mev.clientY - startY;
          if (!moved && Math.hypot(dxPx, dyPx) < 3) return;
          moved = true;
          card.style.left = `${baseLeft + dxPx}px`;
          card.style.top = `${baseTop + dyPx}px`;
          const s = Math.max(0.05, framesScale);
          dxLogical = Math.round(dxPx / s);
          dyLogical = Math.round(dyPx / s);
        };
        const cleanupDrag = () => {
          window.removeEventListener('pointermove', onMove);
          window.removeEventListener('pointerup', onUp);
          window.removeEventListener('pointercancel', onUp);
          if (activeFrameDragCleanup === cleanupDrag) activeFrameDragCleanup = null;
        };
        const onUp = () => {
          cleanupDrag();
          header.style.cursor = 'grab';
          if (moved && (dxLogical !== 0 || dyLogical !== 0)) {
            emit({
              kind: 'pcMutationRequested',
              label: `Move ${frame.label || frame.component}`,
              ops: [
                {
                  op: 'setFrameBounds',
                  targetId: frame.id,
                  x: Math.round(frame.x + dxLogical),
                  y: Math.round(frame.y + dyLogical),
                  width: Math.round(frame.width),
                  height: Math.round(frame.height),
                },
              ],
            });
          }
        };
        activeFrameDragCleanup?.();
        activeFrameDragCleanup = cleanupDrag;
        window.addEventListener('pointermove', onMove);
        window.addEventListener('pointerup', onUp);
        window.addEventListener('pointercancel', onUp);
      });

      const bezel = doc.createElement('div');
      bezel.setAttribute('data-native-frame-bezel', frame.component);
      bezel.style.position = 'relative';
      bezel.style.boxSizing = 'border-box';
      bezel.style.border = 'none';
      bezel.style.width = '100%';
      bezel.style.height = '100%';
      bezel.style.overflow = 'hidden';
      bezel.style.display = 'flex';
      bezel.style.alignItems = 'center';
      bezel.style.justifyContent = 'center';
      bezel.style.boxShadow = '0 0 0 1px rgba(148, 163, 184, 0.25), 0 20px 50px rgba(0, 0, 0, 0.52)';
      bezel.style.cursor = 'pointer';
      bezel.title = `Double-click to open ${frame.label || frame.component} in live 60fps stream`;

      bezel.addEventListener('click', () => {
        selectedComponent = frame.component;
        syncComponentOptions();
        syncDeviceFrameChrome();
      });
      bezel.addEventListener('dblclick', () => {
        activateSingleDeviceFn?.(device, frame.component);
      });

      const placeholder = doc.createElement('span');
      placeholder.style.fontFamily = 'ui-sans-serif, -apple-system, BlinkMacSystemFont, sans-serif';
      placeholder.style.fontSize = '11px';
      placeholder.style.color = '#64748b';
      placeholder.textContent = 'Rendering…';

      const img = doc.createElement('img');
      img.setAttribute('data-native-frame-img', frame.component);
      img.alt = `${frame.label || frame.component} preview`;
      img.style.width = '100%';
      img.style.height = '100%';
      img.style.objectFit = 'fill';
      img.style.display = 'none';
      img.style.userSelect = 'none';
      img.draggable = false;

      const dimLabel = doc.createElement('div');
      dimLabel.style.position = 'absolute';
      dimLabel.style.left = '0';
      dimLabel.style.right = '0';
      dimLabel.style.bottom = '-20px';
      dimLabel.style.textAlign = 'center';
      dimLabel.style.fontFamily = 'ui-monospace, SFMono-Regular, Menlo, monospace';
      dimLabel.style.fontSize = '10px';
      dimLabel.style.color = 'rgba(148, 163, 184, 0.72)';
      dimLabel.style.pointerEvents = 'none';
      dimLabel.textContent = `${Math.round(frame.width)}×${Math.round(frame.height)}`;

      bezel.appendChild(placeholder);
      bezel.appendChild(img);
      card.appendChild(header);
      card.appendChild(bezel);
      card.appendChild(dimLabel);
      framesStageEl.appendChild(card);
      built.push({ frame, rectKey, card, header, bezel, img, placeholder, dimLabel });
    }

    framesCardEntries = built;
    syncDeviceFrameChrome();
    computeAndApplyFramesGeometry();
  };

  const requestFramesRender = async () => {
    if (disposed || viewMode !== 'frames' || !fetchFn || framesCardEntries.length === 0) return;
    const gen = ++framesRenderGen;
    let cachedCount = 0;
    let needsFetch = false;

    const tasks = framesCardEntries.map((entry) => {
      const f = entry.frame;
      const w = Math.max(120, Math.round(f.width));
      const h = Math.max(120, Math.round(f.height));
      const cacheKey = `${activePcPath ?? ''}|${f.component}|${w}x${h}|${colorScheme}|${sourceFingerprint}`;
      const hit = framePreviewCache.get(cacheKey);
      if (hit) {
        entry.lastPreview = hit;
        entry.img.src = hit.dataUrl;
        entry.img.style.display = 'block';
        entry.placeholder.style.display = 'none';
        cachedCount += 1;
        return null;
      }
      needsFetch = true;
      return { entry, w, h, cacheKey };
    });

    if (!needsFetch) {
      commitFramesGeometry();
      setStatusBadge(
        '',
        `${displayLabel} · ${cachedCount} @frame artboards · double-click any screen to stream live`,
        'live',
      );
      return;
    }

    setStatusBadge(
      'Rendering…',
      `${displayLabel} · rendering ${framesCardEntries.length} @frame artboards…`,
      'busy',
    );

    let okCount = cachedCount;
    await Promise.all(
      tasks.map(async (task) => {
        if (!task) return;
        const { entry, w, h, cacheKey } = task;
        const url = options.buildPreviewUrl({
          pcPath: activePcPath,
          component: entry.frame.component,
          width: w,
          height: h,
          scale: Math.min(3, Math.max(device.scale || 2, 3)),
          colorScheme,
          beatId: activeBeatId,
        });
        try {
          const resp = await fetchFn(url, { headers: { accept: 'application/json' } });
          if (disposed || gen !== framesRenderGen) return;
          const body = (await resp.json()) as NativePreviewResponse;
          if (disposed || gen !== framesRenderGen) return;
          if (!resp.ok || !body.ok || !body.preview) {
            entry.placeholder.textContent = body.unavailable
              ? 'Double-click to stream'
              : body.error || `HTTP ${resp.status}`;
            return;
          }
          const cachedEntry: CachedFramePreview = {
            dataUrl: `data:image/png;base64,${body.preview.pngBase64}`,
            width: body.preview.width || w,
            height: body.preview.height || h,
            rects: body.preview.rects ?? {},
          };
          if (framePreviewCache.has(cacheKey)) framePreviewCache.delete(cacheKey);
          if (framePreviewCache.size >= MAX_FRAME_PREVIEW_CACHE) {
            const oldest = framePreviewCache.keys().next().value;
            if (oldest !== undefined) framePreviewCache.delete(oldest);
          }
          framePreviewCache.set(cacheKey, cachedEntry);
          entry.lastPreview = cachedEntry;
          entry.img.src = cachedEntry.dataUrl;
          entry.img.style.display = 'block';
          entry.placeholder.style.display = 'none';
          okCount += 1;
        } catch {
          if (disposed || gen !== framesRenderGen) return;
          entry.placeholder.textContent = 'Double-click to stream';
        }
      }),
    );

    if (disposed || gen !== framesRenderGen) return;
    commitFramesGeometry();
    setStatusBadge(
      '',
      `${displayLabel} · ${okCount}/${framesCardEntries.length} @frame artboards synced · double-click any screen to stream live`,
      okCount > 0 ? 'live' : 'idle',
    );
  };

  const emitAddArtboardFrame = () => {
    const stackTag = options.primitives?.stack?.trim() || DEFAULT_SURFACE_PRIMITIVES.stack;
    const textTag = options.primitives?.text?.trim();
    const existingNames = new Set<string>([
      ...availableComponents,
      ...artboardFrames.map((f) => f.component),
    ]);
    let idx = Math.max(1, artboardFrames.length + 1);
    while (existingNames.has(`Screen${idx}`)) idx += 1;
    const name = `Screen${idx}`;
    const compId = `comp:${name}`;
    const rootId = `el:${name}:root`;

    const defaultW = device.width;
    const defaultH = device.height;
    let nextX = 0;
    let nextY = 0;
    if (artboardFrames.length > 0) {
      let maxRight = -Infinity;
      for (const f of artboardFrames) {
        if (f.x + f.width > maxRight) maxRight = f.x + f.width;
      }
      nextX = Math.round(maxRight + 47);
      nextY = Math.round(artboardFrames[0]!.y);
    }

    const bgHex = colorScheme === 'light' ? '#f8fafc' : '#0b0e14';
    const fgHex = colorScheme === 'light' ? '#0f172a' : '#f8fafc';
    const ops: PcMutationOp[] = [
      { op: 'createComponent', name, isPublic: true, rootTag: stackTag },
      { op: 'setFrameBounds', targetId: compId, x: nextX, y: nextY, width: defaultW, height: defaultH },
      { op: 'setElementStyleDecl', elementId: rootId, property: 'width', value: { kind: 'measurement', value: { value: 100, unit: '%' } } },
      { op: 'setElementStyleDecl', elementId: rootId, property: 'height', value: { kind: 'measurement', value: { value: 100, unit: '%' } } },
      { op: 'setElementStyleDecl', elementId: rootId, property: 'padding', value: { kind: 'measurement', value: { value: 20, unit: 'px' } } },
      { op: 'setElementStyleDecl', elementId: rootId, property: 'gap', value: { kind: 'measurement', value: { value: 14, unit: 'px' } } },
      { op: 'setElementStyleDecl', elementId: rootId, property: 'background', value: { kind: 'hexColor', value: bgHex } },
    ];
    if (textTag) {
      const titleId = `${name.toLowerCase()}_title`;
      ops.push(
        {
          op: 'insertChildElement',
          parentId: rootId,
          element: {
            id: titleId,
            tag: textTag,
            name: null,
            args: [],
            styles: [],
            overrides: [],
            children: [
              {
                kind: 'text',
                id: `${titleId}_t`,
                value: { kind: 'str', value: name },
              },
            ],
          },
        },
        { op: 'setElementStyleDecl', elementId: titleId, property: 'color', value: { kind: 'hexColor', value: fgHex } },
        { op: 'setElementStyleDecl', elementId: titleId, property: 'fontSize', value: { kind: 'measurement', value: { value: 24, unit: 'px' } } },
        { op: 'setElementStyleDecl', elementId: titleId, property: 'fontWeight', value: { kind: 'raw', value: '700' } },
      );
    }

    userChoseViewMode = false;
    emit({ kind: 'pcMutationRequested', ops, label: `Add Frame ${name}` });
  };

  const requestMultiDeviceRender = async () => {
    if (disposed || viewMode !== 'allDevices' || !fetchFn || multiDeviceCards.length === 0) return;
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
          beatId: activeBeatId,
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
    if (viewMode === 'frames' || availableComponents.length <= 1) {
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
    consecutiveH264Errors = 0;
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
    statusEl.style.display = shortText ? 'inline' : 'none';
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
        emitNativeComputed();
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
    } else if (type === 'baton') {
      if (typeof msg.selfSessionId === 'string' && msg.selfSessionId) {
        batonSelfSessionId = msg.selfSessionId;
      }
      if (typeof msg.selfPrincipalId === 'string' && msg.selfPrincipalId) {
        batonSelfPrincipalId = msg.selfPrincipalId;
      }
      const rawBaton = msg.baton as
        | { holder?: { sessionId?: string; principalId?: string; label?: string } | null }
        | undefined;
      const holder = rawBaton?.holder ?? null;
      const isMe =
        !holder ||
        (batonSelfSessionId !== null && holder.sessionId === batonSelfSessionId) ||
        (batonSelfPrincipalId !== null && holder.principalId === batonSelfPrincipalId);
      batonOtherDriverLabel = !isMe && holder?.label ? holder.label : null;
      syncBatonChrome();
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
        if (h264CircuitOpen) {
          sendStreamJson({ type: 'preferPng' });
        }
        if (lastClientState) {
          sendStreamJson({ type: 'restoreState', state: lastClientState });
        }
        if (activeDocVariants.length > 0) {
          sendStreamJson({ type: 'colorScheme', value: colorScheme });
          sendStreamJson({ type: 'variants', value: activeDocVariants });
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
          if (h264CircuitOpen) {
            if (ev.data.byteLength < 1) return;
            const kindByte = new Uint8Array(ev.data, 0, 1)[0];
            // Circuit breaker open: drop 0x01 VideoConfig / 0x03 H264Chunk, accept 0x02 LosslessPng only.
            if (kindByte !== 0x02) return;
          }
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

  const paintNativePreviewResult = (
    preview: NativePreviewPayload,
    components: string[] | undefined,
    fromClientCache: boolean,
    preserveRects = false,
  ) => {
    setErrorView(null);
    setVisualMode(false);
    latestNativePreview = preview;
    latestLogicalWidth = preview.width;
    latestLogicalHeight = preview.height;
    if (!preserveRects) {
      const nextRects: Record<string, Box> = {};
      const nextSources: Record<string, string> = {};
      for (const [k, r] of Object.entries(preview.rects ?? {})) {
        if (!r) continue;
        nextRects[k] = { x: r.x, y: r.y, width: r.width, height: r.height };
        nextSources[k] = typeof r.sourceId === 'string' && r.sourceId.length > 0 ? r.sourceId : k;
      }
      latestNativeRects = nextRects;
      latestRectSourceIds = nextSources;
      emitNativeComputed();
    }
    if (Array.isArray(components) && components.length > 0) {
      availableComponents = components;
    } else if (preview.component) {
      availableComponents = [preview.component];
    }
    if (!selectedComponent) {
      selectedComponent = preview.component;
    }
    syncComponentOptions();
    syncDeviceFrameChrome();

    if (imgEl) {
      imgEl.setAttribute('data-native-component', preview.component);
      imgEl.setAttribute('data-native-scheme', preview.colorScheme);
      imgEl.src = `data:image/png;base64,${preview.pngBase64}`;
    }
    const totalMs = (preview.compileMs ?? 0) + (preview.renderMs ?? 0);
    const timing = fromClientCache ? '0ms cached' : preview.cached ? 'cached' : `${totalMs} ms`;
    setStatusBadge('Ready', `${displayLabel} · ${device.label} · ${timing}`, 'live');
    syncProjectedRects();
  };

  const requestNativeRender = async () => {
    if (disposed || !fetchFn || !containerEl) return;
    const beatCacheKey = activeBeatId
      ? `${activeBeatId}|${activePcPath ?? ''}|${selectedComponent ?? ''}|${device.width}x${device.height}@${device.scale}|${colorScheme}`
      : null;
    if (beatCacheKey) {
      if (historyColdDebounceTimer) {
        clearTimeout(historyColdDebounceTimer);
        historyColdDebounceTimer = null;
      }
      const hit = beatPreviewCache.get(beatCacheKey);
      if (hit) {
        activeAbort?.abort();
        renderGen += 1;
        paintNativePreviewResult(hit.preview, hit.components, true);
        return;
      }
    }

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
      beatId: activeBeatId,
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

      if (beatCacheKey) {
        if (beatPreviewCache.has(beatCacheKey)) beatPreviewCache.delete(beatCacheKey);
        if (beatPreviewCache.size >= MAX_BEAT_PREVIEW_CACHE) {
          const oldest = beatPreviewCache.keys().next().value;
          if (oldest !== undefined) beatPreviewCache.delete(oldest);
        }
        beatPreviewCache.set(beatCacheKey, { preview: body.preview, components: body.components });
      }
      paintNativePreviewResult(body.preview, body.components, false);
    } catch (err) {
      if (disposed || gen !== renderGen) return;
      if (err instanceof Error && err.name === 'AbortError') return;
      const msg = err instanceof Error ? err.message : String(err);
      setErrorView(msg, []);
      setStatusBadge('Error', `${displayLabel} · error`, 'error');
      options.onError?.(msg, []);
    }
  };

  const cancelElementTruth = () => {
    if (elementTruthTimer) {
      clearTimeout(elementTruthTimer);
      elementTruthTimer = null;
    }
    elementTruthAbort?.abort();
    elementTruthAbort = null;
  };

  const hideElementCropOverlay = () => {
    elementCropGen += 1;
    cancelElementTruth();
    activeElementCrop = null;
    if (cropCanvasEl) {
      cropCanvasEl.style.display = 'none';
    }
  };

  const findNativeRect = (
    rects: Record<string, NativePreviewRect> | undefined,
    rectKey: string | undefined,
    elementId: string,
  ): NativePreviewRect | null => {
    if (!rects) return null;
    const cleanKey = rectKey?.includes('::') ? rectKey.slice(rectKey.indexOf('::') + 2) : rectKey;
    const cleanElementId = elementId.includes('::')
      ? elementId.slice(elementId.indexOf('::') + 2)
      : elementId;
    if (rectKey && rects[rectKey]) return rects[rectKey]!;
    if (cleanKey && rects[cleanKey]) return rects[cleanKey]!;
    if (rects[elementId]) return rects[elementId]!;
    if (rects[cleanElementId]) return rects[cleanElementId]!;
    for (const r of Object.values(rects)) {
      if (r && (r.sourceId === elementId || r.sourceId === cleanElementId)) return r;
    }
    return null;
  };

  const fetchBeatPreviewCached = async (
    beatId: string,
  ): Promise<{ preview: NativePreviewPayload; components?: string[] } | null> => {
    const key = `${beatId}|${activePcPath ?? ''}|${selectedComponent ?? ''}|${device.width}x${device.height}@${device.scale}|${colorScheme}`;
    const hit = beatPreviewCache.get(key);
    if (hit) return hit;
    if (!fetchFn) return null;
    const url = options.buildPreviewUrl({
      pcPath: activePcPath,
      component: selectedComponent,
      width: device.width,
      height: device.height,
      scale: device.scale,
      colorScheme,
      beatId,
    });
    const resp = await fetchFn(url, { headers: { accept: 'application/json' } });
    if (!resp.ok) return null;
    const body = (await resp.json()) as NativePreviewResponse;
    if (!body.ok || !body.preview) return null;
    const entry = { preview: body.preview, components: body.components };
    if (beatPreviewCache.has(key)) beatPreviewCache.delete(key);
    if (beatPreviewCache.size >= MAX_BEAT_PREVIEW_CACHE) {
      const oldest = beatPreviewCache.keys().next().value;
      if (oldest !== undefined) beatPreviewCache.delete(oldest);
    }
    beatPreviewCache.set(key, entry);
    return entry;
  };

  const loadDecodedCropImage = (beatKey: string, pngBase64: string): Promise<HTMLImageElement | null> => {
    const cached = decodedCropImgCache.get(beatKey);
    if (cached && cached.complete) return Promise.resolve(cached);
    if (typeof Image === 'undefined') return Promise.resolve(null);
    return new Promise((resolve) => {
      const el = new Image();
      el.onload = () => {
        if (decodedCropImgCache.size >= 256) {
          const oldest = decodedCropImgCache.keys().next().value;
          if (oldest !== undefined) decodedCropImgCache.delete(oldest);
        }
        decodedCropImgCache.set(beatKey, el);
        resolve(el);
      };
      el.onerror = () => resolve(null);
      el.src = `data:image/png;base64,${pngBase64}`;
    });
  };

  const renderElementCropOverlay = async (spec: {
    baseBeatId: string;
    pastBeatId: string;
    elementId: string;
    file?: string;
    rectKey?: string;
  }) => {
    if (disposed || !cropCanvasEl) return;
    const gen = ++elementCropGen;
    cancelElementTruth();

    const truthKey = `splice:${spec.baseBeatId}:${spec.pastBeatId}:${spec.elementId}|${spec.file ?? activePcPath ?? ''}|${selectedComponent ?? ''}|${device.width}x${device.height}@${device.scale}|${colorScheme}`;
    const cachedTruth = beatPreviewCache.get(truthKey);
    if (cachedTruth) {
      // Already settled & compiled once — paint 100% layout-truthful native frame in 0ms
      // while preserving HEAD's `latestNativeRects` so selection stays locked on the exact card!
      const preserve = Object.keys(latestNativeRects).length > 0;
      paintNativePreviewResult(cachedTruth.preview, cachedTruth.components, true, preserve);
      cropCanvasEl.style.display = 'none';
      setStatusBadge(
        'Isolated · exact',
        `${displayLabel} · exact native splice · ${spec.pastBeatId} (0ms cached)`,
        'live',
      );
      return;
    }

    const [baseEntry, pastEntry] = await Promise.all([
      fetchBeatPreviewCached(spec.baseBeatId),
      fetchBeatPreviewCached(spec.pastBeatId),
    ]);
    if (disposed || gen !== elementCropGen || !baseEntry || !pastEntry || !cropCanvasEl) return;

    // Fast Path (0ms): keep base frame frozen on `baseBeatId` while compositing only the cropped
    // historical element from `pastBeatId` so scrubbing stays 60fps with zero compile stalls!
    paintNativePreviewResult(baseEntry.preview, baseEntry.components, true);

    const baseRect = findNativeRect(baseEntry.preview.rects, spec.rectKey, spec.elementId);
    const pastRect =
      findNativeRect(pastEntry.preview.rects, spec.rectKey, spec.elementId) ?? baseRect;
    if (!baseRect || !pastRect) {
      // Fallback: if element did not exist in base frame, show full past frame cleanly
      paintNativePreviewResult(pastEntry.preview, pastEntry.components, true);
      cropCanvasEl.style.display = 'none';
      return;
    }

    const pastImg = await loadDecodedCropImage(
      `${spec.pastBeatId}:${pastEntry.preview.width}x${pastEntry.preview.height}@${pastEntry.preview.scale}`,
      pastEntry.preview.pngBase64,
    );
    if (disposed || gen !== elementCropGen || !pastImg || !cropCanvasEl) return;

    const pw = baseEntry.preview.pixelWidth ?? Math.round(baseEntry.preview.width * baseEntry.preview.scale);
    const ph = baseEntry.preview.pixelHeight ?? Math.round(baseEntry.preview.height * baseEntry.preview.scale);
    cropCanvasEl.width = pw;
    cropCanvasEl.height = ph;
    const ctx2d = cropCanvasEl.getContext?.('2d');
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

    cropCanvasEl.style.display = 'block';
    setStatusBadge(
      'Isolated · preview',
      `${displayLabel} · fast crop preview · ${spec.pastBeatId}`,
      'live',
    );

    // Background Truth Path (350ms settle): once the playhead stops moving, compile the real
    // AST-spliced `TreeView` in the background and swap to 100% pixel-perfect reflowed native pixels!
    if (spec.pastBeatId === spec.baseBeatId || !fetchFn) return;
    elementTruthTimer = setTimeout(() => {
      elementTruthTimer = null;
      if (disposed || gen !== elementCropGen || !fetchFn) return;
      const ctl = typeof AbortController !== 'undefined' ? new AbortController() : null;
      elementTruthAbort = ctl;
      const truthUrl = options.buildPreviewUrl({
        pcPath: activePcPath,
        component: selectedComponent,
        width: device.width,
        height: device.height,
        scale: device.scale,
        colorScheme,
        beatId: spec.pastBeatId,
        spliceElement: spec.elementId,
        spliceFile: spec.file ?? activePcPath,
      });
      void fetchFn(truthUrl, {
        headers: { accept: 'application/json' },
        signal: ctl?.signal,
      })
        .then(async (resp) => {
          if (!resp.ok || disposed || gen !== elementCropGen) return;
          const body = (await resp.json()) as NativePreviewResponse;
          if (!body.ok || !body.preview || disposed || gen !== elementCropGen || !cropCanvasEl) {
            return;
          }
          const entry = { preview: body.preview, components: body.components };
          if (beatPreviewCache.size >= 512) {
            const oldest = beatPreviewCache.keys().next().value;
            if (oldest !== undefined) beatPreviewCache.delete(oldest);
          }
          beatPreviewCache.set(truthKey, entry);
          paintNativePreviewResult(entry.preview, entry.components, false, true);
          cropCanvasEl.style.display = 'none';
          setStatusBadge(
            'Isolated · exact',
            `${displayLabel} · exact native splice · ${spec.pastBeatId}`,
            'live',
          );
        })
        .catch(() => {
          /* keep fast crop preview cleanly if aborted or unavailable */
        });
    }, 350);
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
    cancelElementTruth();
    activeAbort?.abort();
    activeAbort = null;
    resizeObserver?.disconnect();
    resizeObserver = null;
    shellHostEl = null;
    if (typeof window !== 'undefined') {
      window.removeEventListener('blur', onWindowBlur);
    }
    activeFrameDragCleanup?.();
    activeFrameDragCleanup = null;
    if (barEl) {
      barEl.remove?.();
      barEl = null;
    }
    barMountedExternally = false;
    if (containerEl) {
      containerEl.textContent = '';
      containerEl = null;
    }
    streamDecoder?.dispose();
    streamDecoder = null;
    schemeBtnEl = null;
    h264CircuitOpen = false;
    canvasEl = null;
    imgEl = null;
    cropCanvasEl = null;
    activeElementCrop = null;
    frameEl = null;
    framesStageEl = null;
    framesButtonEl = null;
    addFrameButtonEl = null;
    framesCardEntries = [];
    framesStageBoxes = {};
    multiDeviceEl = null;
    multiDeviceCards = [];
    statusEl = null;
    errorEl = null;
    componentSelectEl = null;
    refreshDeviceButtonStylesFn = null;
    activateSingleDeviceFn = null;
    activateFramesModeFn = null;
    payloadInitialized = false;
    notifyFramesState();
  };

  const disposeHost = () => {
    if (disposed) return;
    disposed = true;
    if (historyColdDebounceTimer) {
      clearTimeout(historyColdDebounceTimer);
      historyColdDebounceTimer = null;
    }
    cleanupMount();
    framePreviewCache.clear();
    beatPreviewCache.clear();
    geometry.dispose();
    listeners.clear();
  };

  const authoring: AuthoringHost = {
    attachSurfaceElement(_surfaceId: SurfaceId, container: HTMLElement | null) {
      cleanupMount();
      if (!container || disposed) return;
      containerEl = container;
      const doc = container.ownerDocument;
      container.textContent = '';

      const shellHost =
        typeof container.closest === 'function'
          ? (container.closest('.dw-stage-shell') as HTMLElement | null)
          : null;
      shellHostEl = shellHost;
      barMountedExternally = Boolean(shellHost);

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
      stageWrap.style.padding = shellHost ? '76px 20px 78px' : '66px 16px 76px';
      stageWrap.style.boxSizing = 'border-box';
      stageWrap.style.overflow = shellHost ? 'visible' : 'hidden';

      const bar = doc.createElement('div');
      bar.setAttribute('data-dotwork-native-toolbar', 'true');
      bar.style.flexShrink = '0';
      bar.style.display = 'flex';
      bar.style.alignItems = 'center';
      bar.style.justifyContent = 'center';
      bar.style.flexWrap = 'nowrap';
      bar.style.whiteSpace = 'nowrap';
      bar.style.maxWidth = shellHost ? 'calc(100% - 32px)' : '100%';
      bar.style.gap = '4px';
      bar.style.padding = '3px 8px';
      bar.style.borderRadius = '16px';
      bar.style.background = 'rgba(15, 23, 42, 0.9)';
      bar.style.border = '1px solid rgba(148, 163, 184, 0.22)';
      bar.style.boxShadow = '0 6px 20px rgba(0, 0, 0, 0.35)';
      bar.style.color = '#e2e8f0';
      bar.style.fontFamily = 'ui-sans-serif, -apple-system, BlinkMacSystemFont, sans-serif';
      bar.style.fontSize = '11px';
      bar.style.pointerEvents = 'auto';
      if (shellHost) {
        bar.style.position = 'absolute';
        bar.style.top = '58px';
        bar.style.left = '50%';
        bar.style.transform = 'translateX(-50%)';
        bar.style.zIndex = '16';
      }
      barEl = bar;
      syncExternalBarPosition();

      const deviceButtons: HTMLButtonElement[] = [];
      const refreshDeviceButtonStyles = () => {
        for (const btn of deviceButtons) {
          const btnId = btn.getAttribute('data-device-id');
          const active =
            viewMode === 'frames'
              ? btnId === '__frames__'
              : viewMode === 'allDevices'
                ? btnId === '__all__'
                : btnId === device.id;
          btn.style.background = active ? 'rgba(82, 255, 216, 0.18)' : 'transparent';
          btn.style.color = active ? '#52ffd8' : '#cbd5e1';
          btn.style.borderColor = active ? 'rgba(82, 255, 216, 0.45)' : 'transparent';
        }
      };
      refreshDeviceButtonStylesFn = refreshDeviceButtonStyles;

      const activateSingleDevice = (
        preset: NativeDevicePreset,
        componentOverride?: string,
      ) => {
        userChoseViewMode = true;
        const wasSingle = viewMode === 'single';
        const compChanged = Boolean(componentOverride && componentOverride !== selectedComponent);
        if (componentOverride) {
          selectedComponent = componentOverride;
          syncComponentOptions();
        }
        if (wasSingle && device.id === preset.id && !compChanged) return;
        viewMode = 'single';
        device = preset;
        latestLogicalWidth = device.width;
        latestLogicalHeight = device.height;
        latestNativeRects = {};
        latestRectSourceIds = {};
        geometry.resetEpoch();
        if (frameEl) frameEl.style.display = 'flex';
        if (multiDeviceEl) multiDeviceEl.style.display = 'none';
        if (framesStageEl) framesStageEl.style.display = 'none';
        notifyFramesState();
        syncComponentOptions();
        refreshDeviceButtonStyles();
        syncDeviceFrameChrome();
        if (activeElementCrop) {
          void renderElementCropOverlay(activeElementCrop);
        } else if (wsConnected) {
          if (compChanged && selectedComponent) {
            sendStreamJson({ type: 'component', name: selectedComponent });
          }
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
      activateSingleDeviceFn = activateSingleDevice;

      const activateFramesMode = (fromUser: boolean) => {
        if (fromUser) userChoseViewMode = true;
        if (artboardFrames.length === 0) return;
        viewMode = 'frames';
        closeStream();
        geometry.resetEpoch();
        if (frameEl) frameEl.style.display = 'none';
        if (multiDeviceEl) multiDeviceEl.style.display = 'none';
        if (framesStageEl) framesStageEl.style.display = 'block';
        syncComponentOptions();
        refreshDeviceButtonStyles();
        buildFramesCardsDom();
        void requestFramesRender();
      };
      activateFramesModeFn = activateFramesMode;

      const activateMultiDevice = () => {
        userChoseViewMode = true;
        if (viewMode === 'allDevices') return;
        viewMode = 'allDevices';
        geometry.resetEpoch();
        if (frameEl) frameEl.style.display = 'none';
        if (framesStageEl) framesStageEl.style.display = 'none';
        if (multiDeviceEl) multiDeviceEl.style.display = 'grid';
        notifyFramesState();
        syncComponentOptions();
        refreshDeviceButtonStyles();
        syncDeviceFrameChrome();
        void requestMultiDeviceRender();
      };

      const framesBtn = doc.createElement('button');
      framesBtn.type = 'button';
      framesBtn.setAttribute('data-device-id', '__frames__');
      framesBtn.textContent = `Frames (${artboardFrames.length})`;
      framesBtn.title = 'View all @frame screens side-by-side (double-click any screen to stream live)';
      framesBtn.style.display = artboardFrames.length > 0 ? 'inline-flex' : 'none';
      framesBtn.style.alignItems = 'center';
      framesBtn.style.border = '1px solid transparent';
      framesBtn.style.borderRadius = '999px';
      framesBtn.style.padding = '3px 8px';
      framesBtn.style.cursor = 'pointer';
      framesBtn.style.fontSize = '11px';
      framesBtn.style.fontWeight = '600';
      framesBtn.addEventListener('click', () => activateFramesMode(true));
      framesButtonEl = framesBtn;
      deviceButtons.push(framesBtn);
      bar.appendChild(framesBtn);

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
      schemeBtnEl = schemeBtn;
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
        if (viewMode === 'frames') {
          void requestFramesRender();
        } else if (viewMode === 'allDevices') {
          void requestMultiDeviceRender();
        } else if (activeElementCrop) {
          void renderElementCropOverlay(activeElementCrop);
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
        if (viewMode === 'frames') {
          syncDeviceFrameChrome();
        } else if (viewMode === 'allDevices') {
          void requestMultiDeviceRender();
        } else if (activeElementCrop) {
          void renderElementCropOverlay(activeElementCrop);
        } else if (wsConnected && selectedComponent) {
          sendStreamJson({ type: 'component', name: selectedComponent });
        } else {
          void requestNativeRender();
        }
      });
      componentSelectEl = compSelect;
      bar.appendChild(compSelect);

      const addFrameBtn = doc.createElement('button');
      addFrameBtn.type = 'button';
      addFrameBtn.setAttribute('data-native-add-frame', 'true');
      addFrameBtn.textContent = '+ Frame';
      addFrameBtn.title = 'Add a new @frame screen to this file';
      addFrameBtn.style.display = options.primitives?.stack?.trim() ? 'inline-flex' : 'none';
      addFrameBtn.style.alignItems = 'center';
      addFrameBtn.style.border = '1px solid rgba(82, 255, 216, 0.32)';
      addFrameBtn.style.borderRadius = '999px';
      addFrameBtn.style.padding = '3px 8px';
      addFrameBtn.style.cursor = 'pointer';
      addFrameBtn.style.background = 'rgba(82, 255, 216, 0.08)';
      addFrameBtn.style.color = '#52ffd8';
      addFrameBtn.style.fontSize = '11px';
      addFrameBtn.style.fontWeight = '600';
      addFrameBtn.addEventListener('click', emitAddArtboardFrame);
      addFrameButtonEl = addFrameBtn;
      bar.appendChild(addFrameBtn);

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

      // Quiet single-driver Live runner baton pill: hidden when solo or when you hold the wheel;
      // appears only when another teammate/agent currently drives this shared native runner.
      const batonWrap = doc.createElement('span');
      batonWrap.setAttribute('data-native-baton', 'true');
      batonWrap.style.display = 'none';
      batonWrap.style.alignItems = 'center';
      batonWrap.style.gap = '6px';
      batonWrap.style.marginLeft = '4px';

      const batonLbl = doc.createElement('span');
      batonLbl.style.color = '#C67D3B';
      batonLbl.style.fontSize = '10.5px';
      batonLbl.style.fontWeight = '600';
      batonLbl.style.whiteSpace = 'nowrap';
      batonWrap.appendChild(batonLbl);

      const takeControlBtn = doc.createElement('button');
      takeControlBtn.type = 'button';
      takeControlBtn.textContent = 'Take control';
      takeControlBtn.style.border = '1px solid rgba(198, 125, 59, 0.45)';
      takeControlBtn.style.borderRadius = '999px';
      takeControlBtn.style.padding = '2px 8px';
      takeControlBtn.style.cursor = 'pointer';
      takeControlBtn.style.background = 'rgba(198, 125, 59, 0.14)';
      takeControlBtn.style.color = '#f8fafc';
      takeControlBtn.style.fontSize = '10.5px';
      takeControlBtn.style.fontWeight = '600';
      takeControlBtn.addEventListener('click', (ev) => {
        ev.stopPropagation();
        sendStreamJson({ type: 'baton_claim' });
      });
      batonWrap.appendChild(takeControlBtn);
      batonPillEl = batonWrap;
      batonLabelEl = batonLbl;
      bar.appendChild(batonWrap);
      syncBatonChrome();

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
        if (!wsConnected || batonOtherDriverLabel) return;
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
                if (disposed || h264CircuitOpen) return;
                consecutiveH264Errors += 1;
                if (consecutiveH264Errors >= MAX_CONSECUTIVE_H264_ERRORS) {
                  // Trip VideoDecoder error circuit breaker: fall back cleanly to lossless PNG
                  // instead of looping `requestKeyframe` indefinitely.
                  h264CircuitOpen = true;
                  streamDecoder?.reset();
                  sendStreamJson({ type: 'preferPng' });
                  return;
                }
                sendStreamJson({ type: 'requestKeyframe' });
              },
              onPaint: (event) => {
                if (disposed) return;
                if (event.kind === 'h264') {
                  consecutiveH264Errors = 0;
                }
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

      // Isolated Element Time Machine crop overlay (0ms rect-guided composite over frozen base frame)
      const cropCanvas = doc.createElement('canvas');
      cropCanvas.setAttribute('data-dotwork-native-element-crop', options.targetId);
      cropCanvas.style.position = 'absolute';
      cropCanvas.style.inset = '0';
      cropCanvas.style.width = '100%';
      cropCanvas.style.height = '100%';
      cropCanvas.style.pointerEvents = 'none';
      cropCanvas.style.display = 'none';
      cropCanvas.style.zIndex = '12';
      cropCanvasEl = cropCanvas;
      bezel.appendChild(cropCanvas);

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

      const framesStage = doc.createElement('div');
      framesStage.setAttribute('data-dotwork-native-frames', 'true');
      framesStage.style.position = 'absolute';
      framesStage.style.inset = '0';
      framesStage.style.display = 'none';
      framesStage.style.overflow = shellHost ? 'visible' : 'hidden';
      framesStageEl = framesStage;

      // Only mount the built-in device toolbar in standalone / headless hosts. Inside Dotwork
      // Studio (`shellHost`), Studio owns all top/bottom chrome so target engines never inject
      // mismatched floating bars over the canvas.
      if (!shellHost) {
        stageWrap.appendChild(bar);
      }
      stageWrap.appendChild(bezel);
      stageWrap.appendChild(gallery);
      stageWrap.appendChild(framesStage);
      stageWrap.appendChild(errBox);
      container.appendChild(stageWrap);

      if (typeof ResizeObserver !== 'undefined') {
        resizeObserver = new ResizeObserver(() => {
          if (viewMode === 'frames') {
            computeAndApplyFramesGeometry();
            syncNativePixelRendering();
          } else {
            syncExternalBarPosition();
            syncProjectedRects();
          }
        });
        resizeObserver.observe(stageWrap);
      }
      if (typeof window !== 'undefined') {
        window.addEventListener('blur', onWindowBlur);
      }

      syncFramesToolbarButtons();
      if (viewMode === 'frames' && artboardFrames.length > 0) {
        activateFramesMode(false);
      } else if (options.buildStreamUrl && typeof WebSocket !== 'undefined') {
        connectStream();
      } else {
        void requestNativeRender();
      }
    },
  };

  const interaction: StageInteractionHost = {
    async hitTest(request: HitTestRequest): Promise<HitTestResult> {
      const res = geometry.hitTest(request);
      if (viewMode === 'frames' && res.target) {
        const hitNode = geometry.getNode(res.target.ref.runtimeId);
        const ownerFrame =
          artboardFrames.find(
            (f) =>
              f.id === hitNode?.frameId ||
              f.id === res.target?.ref.runtimeId ||
              f.rootId === res.target?.ref.runtimeId,
          ) ??
          artboardFrames.find((f) =>
            res.path.some((cand) => cand.ref.runtimeId === (f.rootId ?? f.id)),
          );
        if (ownerFrame) {
          if (request.intent === 'select') {
            selectedComponent = ownerFrame.component;
            syncComponentOptions();
            syncDeviceFrameChrome();
          } else if (request.intent === 'drill-in') {
            // Inside Dotwork Studio (`barMountedExternally`), stay in Frames mode so double-click
            // performs Figma-style drill-in into component instances & nested children in place.
            // In standalone hosts with the built-in native toolbar, double-clicking a non-text
            // element opens Single-Device live view for that screen.
            if (!barMountedExternally && hitNode?.role !== 'text') {
              const matchedPreset =
                presets.find(
                  (p) =>
                    Math.abs(p.width - ownerFrame.width) <= 8 &&
                    Math.abs(p.height - ownerFrame.height) <= 8,
                ) ?? device;
              activateSingleDeviceFn?.(matchedPreset, ownerFrame.component);
              return { ...res, handled: true };
            }
          }
        }
      }
      return res;
    },
    async hitTestBox(request) {
      return geometry.hitTestBox(request);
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
            historyBeatId?: string;
            historyElementCrop?: {
              baseBeatId: string;
              pastBeatId: string;
              elementId: string;
              file?: string;
              rectKey?: string;
            };
            previewableComponents?: string[];
            defaultComponent?: string;
            frames?: unknown;
          } | null;
          if (p?.historyElementCrop) {
            if (historyColdDebounceTimer) {
              clearTimeout(historyColdDebounceTimer);
              historyColdDebounceTimer = null;
            }
            activeAbort?.abort();
            renderGen += 1;
            closeStream();
            activeBeatId = p.historyElementCrop.pastBeatId;
            activeElementCrop = p.historyElementCrop;
            void renderElementCropOverlay(p.historyElementCrop);
            payloadInitialized = true;
            break;
          }
          hideElementCropOverlay();
          const prevBeatId = activeBeatId;
          const nextBeatId =
            typeof p?.historyBeatId === 'string' && p.historyBeatId.trim()
              ? p.historyBeatId.trim()
              : undefined;
          activeBeatId = nextBeatId;
          const exitedHistoryMode = Boolean(prevBeatId && !nextBeatId);
          const nextPcPath = typeof p?.pcPath === 'string' && p.pcPath ? p.pcPath : undefined;
          const pcPathChanged = Boolean(nextPcPath && nextPcPath !== activePcPath);
          if (pcPathChanged) {
            activePcPath = nextPcPath;
            selectedComponent = undefined;
            availableComponents = [];
            lastClientState = null;
            framePreviewCache.clear();
            userChoseViewMode = false;
            geometry.resetEpoch();
          }
          const nextFp = fingerprintNativeSource(p);
          if (nextFp && nextFp !== sourceFingerprint) {
            sourceFingerprint = nextFp;
          }
          if (p && 'frames' in p) {
            artboardFrames = parseNativeArtboardFrames(p);
          }
          if (p && 'textNodeIds' in p) {
            literalTextNodeIds = parseLiteralTextIds(p);
          }
          if (p && 'nodeLabels' in p) {
            nodeLabels = parseNodeLabels(p);
          }
          if ((!wsConnected || pcPathChanged) && p && Array.isArray(p.previewableComponents) && p.previewableComponents.length > 0) {
            availableComponents = p.previewableComponents;
            if (!selectedComponent || !availableComponents.includes(selectedComponent)) {
              selectedComponent = p.defaultComponent ?? availableComponents[availableComponents.length - 1];
            }
            syncComponentOptions();
          }
          syncFramesToolbarButtons();

          if (!userChoseViewMode && artboardFrames.length >= 2) {
            if (containerEl) {
              activateFramesModeFn?.(false);
            } else {
              viewMode = 'frames';
            }
            payloadInitialized = true;
            break;
          }
          if (viewMode === 'frames' && artboardFrames.length === 0) {
            viewMode = 'single';
            if (frameEl) frameEl.style.display = 'flex';
            if (framesStageEl) framesStageEl.style.display = 'none';
            notifyFramesState();
            refreshDeviceButtonStylesFn?.();
          }

          if (viewMode === 'frames') {
            buildFramesCardsDom();
            void requestFramesRender();
          } else if (viewMode === 'allDevices') {
            void requestMultiDeviceRender();
          } else if (activeBeatId) {
            // History Mode: scrub via cached native PNG+rects snapshots (zero WS runner churn!).
            // Warm cache hits paint in 0ms synchronously; cold un-cached beats settle-debounce (120ms)
            // so dragging across 100 un-cached Swift/Kotlin beats never spawns a compile storm!
            closeStream();
            const beatKey = `${activeBeatId}|${activePcPath ?? ''}|${selectedComponent ?? ''}|${device.width}x${device.height}@${device.scale}|${colorScheme}`;
            if (historyColdDebounceTimer) {
              clearTimeout(historyColdDebounceTimer);
              historyColdDebounceTimer = null;
            }
            if (beatPreviewCache.has(beatKey)) {
              void requestNativeRender();
            } else {
              activeAbort?.abort();
              if (statusEl) {
                statusEl.textContent = `${displayLabel} · scrubbing…`;
              }
              historyColdDebounceTimer = setTimeout(() => {
                historyColdDebounceTimer = null;
                if (!disposed && activeBeatId) {
                  void requestNativeRender();
                }
              }, 120);
            }
            payloadInitialized = true;
          } else if (options.buildStreamUrl && typeof WebSocket !== 'undefined') {
            if (historyColdDebounceTimer) {
              clearTimeout(historyColdDebounceTimer);
              historyColdDebounceTimer = null;
            }
            // Skip redundant reconnect on initial payload right after attachSurfaceElement;
            // reconnect cleanly on subsequent `.pc` edits, page switches, or exiting History Mode!
            if (payloadInitialized || pcPathChanged || exitedHistoryMode) {
              connectStream();
            }
            payloadInitialized = true;
          } else {
            void requestNativeRender();
          }
          break;
        }
        case 'setMode': {
          viewportMode = command.mode;
          syncNativePixelRendering();
          break;
        }
        case 'setViewport': {
          let insetsChanged = false;
          if (command.insets) {
            const next = command.insets;
            if (
              !viewportInsets ||
              viewportInsets.left !== next.left ||
              viewportInsets.right !== next.right ||
              viewportInsets.top !== next.top ||
              viewportInsets.bottom !== next.bottom
            ) {
              viewportInsets = { ...next };
              insetsChanged = true;
            }
          }
          if (typeof command.zoom === 'number' && Number.isFinite(command.zoom) && command.zoom > 0) {
            viewportZoom = command.zoom;
          }
          if (insetsChanged) {
            syncExternalBarPosition();
            if (viewMode === 'frames') {
              computeAndApplyFramesGeometry();
            }
          }
          syncNativePixelRendering();
          break;
        }
        case 'setControl': {
          if (command.controlId === 'previewViewportWidth') {
            const w = typeof command.value === 'number' && Number.isFinite(command.value) && command.value > 0
              ? Math.round(command.value)
              : null;
            if (w && w !== device.width) {
              device = { ...device, width: w };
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
            }
          } else if (command.controlId === 'docVariants') {
            const list =
              typeof command.value === 'string'
                ? command.value.split(/\s+/).filter(Boolean)
                : [];
            activeDocVariants = list;
            const nextScheme: 'dark' | 'light' = list.includes('dark') ? 'dark' : 'light';
            if (nextScheme !== colorScheme) {
              colorScheme = nextScheme;
              syncDeviceFrameChrome();
            }
            if (wsConnected) {
              sendStreamJson({ type: 'colorScheme', value: colorScheme });
              sendStreamJson({ type: 'variants', value: list });
            } else {
              void requestNativeRender();
            }
          }
          break;
        }
        case 'setVariants': {
          const darkFlag = command.variants?.dark ?? command.variants?.['color-scheme'];
          if (typeof darkFlag === 'boolean') {
            colorScheme = darkFlag ? 'dark' : 'light';
            syncDeviceFrameChrome();
          }
          if (viewMode === 'frames') {
            void requestFramesRender();
          } else if (viewMode === 'allDevices') {
            void requestMultiDeviceRender();
          } else if (activeElementCrop) {
            void renderElementCropOverlay(activeElementCrop);
          } else if (wsConnected) {
            sendStreamJson({ type: 'colorScheme', value: colorScheme });
          } else {
            void requestNativeRender();
          }
          break;
        }
        case 'resetSim': {
          if (viewMode === 'frames') {
            framePreviewCache.clear();
            void requestFramesRender();
          } else if (viewMode === 'allDevices') {
            void requestMultiDeviceRender();
          } else if (options.buildStreamUrl && typeof WebSocket !== 'undefined') {
            connectStream();
          } else {
            void requestNativeRender();
          }
          break;
        }
        case 'inspectNode':
        case 'inspectNodes': {
          inspectedNodeIds =
            command.kind === 'inspectNodes'
              ? [...command.nodeIds].filter(Boolean)
              : command.nodeId
                ? [command.nodeId]
                : [];
          inspectedSelectionRev = command.selectionRev;
          emitNativeComputed();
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

function stripNativeInstanceSuffix(id: string): string {
  const afterScope = id.includes('::') ? id.slice(id.indexOf('::') + 2) : id;
  const leaf = afterScope.includes('/') ? afterScope.slice(afterScope.lastIndexOf('/') + 1) : afterScope;
  return leaf.replace(/@\d+$/, '');
}

interface EditableNativeNodeContext {
  node: PcLayerNode;
  parent: PcLayerNode | null;
  siblings: readonly PcLayerNode[];
  index: number;
}

function findEditableNativeNodeContext(
  entityId: string | null | undefined,
  pcTree: PcLayerTree | null | undefined,
): EditableNativeNodeContext | null {
  if (!entityId || !pcTree?.nodes?.length) return null;
  const baseId = stripNativeInstanceSuffix(entityId);
  const matches = (n: PcLayerNode) =>
    n.virtId === entityId ||
    n.sourceId === entityId ||
    (baseId !== entityId && (n.virtId === baseId || n.sourceId === baseId));

  const walk = (
    nodes: readonly PcLayerNode[],
    parent: PcLayerNode | null,
  ): EditableNativeNodeContext | null => {
    for (let i = 0; i < nodes.length; i += 1) {
      const n = nodes[i]!;
      if (matches(n)) {
        if (!n.isFallbackPreview && n.sourceId && (n.kind === 'element' || n.kind === 'instance')) {
          return { node: n, parent, siblings: nodes, index: i };
        }
        return null;
      }
      if (n.children?.length) {
        const hit = walk(n.children, n);
        if (hit) return hit;
      }
    }
    return null;
  };
  return walk(pcTree.nodes, null);
}

function findEditableNativeElementNode(
  entityId: string | null | undefined,
  pcTree: PcLayerTree | null | undefined,
): PcLayerNode | null {
  return findEditableNativeNodeContext(entityId, pcTree)?.node ?? null;
}

const EMPTY_FRAMES_VIEWPORT: NativeFramesViewportState = {
  active: false,
  frames: [],
  stageBoxes: {},
  scale: 1,
};

/**
 * Universal direct-manipulation & `@frame` artboard header adapter for streamed native surfaces
 * (SwiftUI, Compose, Flutter, …):
 *  - In multi-screen `Frames` mode: exposes Figma-style draggable artboard headers (`buildFrameHeaders`
 *    + `planFrameHeaderMove`), artboard move & resize (`setFrameBounds`), converting stage pixels
 *    back into logical Paperclip `@frame(x, y, width, height)` coordinates.
 *  - On child elements (in both `Frames` and single-device live modes): exposes truthful 8-handle
 *    element resizing projecting stage pixels back into logical points (`width` / `height` style
 *    declarations) AND sibling drag-to-reorder (`moveNode`) inside vertical/horizontal stacks.
 */
export function createNativeSelectionManipulator(
  getLogicalScale: () => { x: number; y: number } = () => ({ x: 1, y: 1 }),
  getFramesState: () => NativeFramesViewportState = () => EMPTY_FRAMES_VIEWPORT,
  primitives?: SurfacePrimitivesDescriptor,
): EngineSelectionManipulator {
  const findFrameForEntity = (entityId: string | null | undefined): NativeArtboardFrame | null => {
    if (!entityId) return null;
    const state = getFramesState();
    if (!state.active || state.frames.length === 0) return null;
    return (
      state.frames.find((f) => f.id === entityId || (Boolean(f.rootId) && f.rootId === entityId)) ??
      null
    );
  };

  const resolveSiblingBox = (
    sib: PcLayerNode,
    rects: Record<string, Box>,
    framePrefix: string | null,
  ): Box | null => {
    if (framePrefix) {
      if (sib.sourceId && rects[`${framePrefix}${sib.sourceId}`]) {
        return rects[`${framePrefix}${sib.sourceId}`]!;
      }
      if (sib.virtId && rects[`${framePrefix}${sib.virtId}`]) {
        return rects[`${framePrefix}${sib.virtId}`]!;
      }
    }
    if (sib.virtId && rects[sib.virtId]) return rects[sib.virtId]!;
    if (sib.sourceId && rects[sib.sourceId]) return rects[sib.sourceId]!;
    return null;
  };

  return {
    describeSelection(ctx: SelectionManipulatorContext) {
      const frame = findFrameForEntity(ctx.entityId);
      if (frame) {
        return {
          canMove: true,
          canResizeBox: true,
          canScale: false,
          canRotate: false,
        };
      }
      const editable = findEditableNativeNodeContext(ctx.entityId, ctx.pcTree);
      if (!editable) {
        return {
          canMove: false,
          canResizeBox: false,
          canScale: false,
          canRotate: false,
        };
      }
      const reorderableSiblings = editable.siblings.filter(
        (s) => !s.isFallbackPreview && Boolean(s.sourceId) && (s.kind === 'element' || s.kind === 'instance'),
      );
      return {
        canMove: Boolean(editable.parent && reorderableSiblings.length > 1),
        canResizeBox: true,
        canScale: false,
        canRotate: false,
      };
    },

    planTransform(
      gesture: SelectionTransformGesture,
      ctx: SelectionManipulatorContext,
    ): SelectionTransformPlan | null {
      const frame = findFrameForEntity(ctx.entityId);
      if (frame) {
        const state = getFramesState();
        const scale = Math.max(0.05, Number.isFinite(state.scale) && state.scale > 0 ? state.scale : 1);
        const zoom = Math.max(0.05, Number.isFinite(ctx.zoom) && ctx.zoom > 0 ? ctx.zoom : 1);
        if (gesture.kind === 'move') {
          if (gesture.phase !== 'end') return null;
          const dx = Math.round(gesture.dxScreen / zoom / scale);
          const dy = Math.round(gesture.dyScreen / zoom / scale);
          if (dx === 0 && dy === 0) return null;
          return {
            kind: 'pcMutate',
            label: `Move frame ${frame.label || frame.component}`,
            ops: [
              {
                op: 'setFrameBounds',
                targetId: frame.id,
                x: Math.round(frame.x + dx),
                y: Math.round(frame.y + dy),
                width: Math.max(120, Math.round(frame.width)),
                height: Math.max(120, Math.round(frame.height)),
              },
            ],
          };
        }
        if (gesture.kind === 'nudge') {
          const dx = Math.round((gesture.dxPx ?? 0) / scale);
          const dy = Math.round((gesture.dyPx ?? 0) / scale);
          if (dx === 0 && dy === 0) return null;
          return {
            kind: 'pcMutate',
            label: `Nudge frame ${frame.label || frame.component}`,
            ops: [
              {
                op: 'setFrameBounds',
                targetId: frame.id,
                x: Math.round(frame.x + dx),
                y: Math.round(frame.y + dy),
                width: Math.max(120, Math.round(frame.width)),
                height: Math.max(120, Math.round(frame.height)),
              },
            ],
          };
        }
        if (gesture.kind === 'resizeBox') {
          if (gesture.phase !== 'end') return null;
          const dx = Math.round((gesture.nextBox.x - ctx.box.x) / scale);
          const dy = Math.round((gesture.nextBox.y - ctx.box.y) / scale);
          const nextW = Math.max(160, Math.round(gesture.nextBox.width / scale));
          const nextH = Math.max(160, Math.round(gesture.nextBox.height / scale));
          if (
            dx === 0 &&
            dy === 0 &&
            nextW === Math.round(frame.width) &&
            nextH === Math.round(frame.height)
          ) {
            return null;
          }
          return {
            kind: 'pcMutate',
            label: `Resize frame ${frame.label || frame.component}`,
            ops: [
              {
                op: 'setFrameBounds',
                targetId: frame.id,
                x: Math.round(frame.x + dx),
                y: Math.round(frame.y + dy),
                width: nextW,
                height: nextH,
              },
            ],
          };
        }
        return null;
      }

      const editable = findEditableNativeNodeContext(ctx.entityId, ctx.pcTree);
      const node = editable?.node ?? null;
      if (!node?.sourceId || !editable) return null;

      // Drag-to-reorder sibling elements inside vertical/horizontal native stacks.
      if (gesture.kind === 'move' && gesture.phase === 'end' && editable.parent) {
        const zoom = Math.max(0.05, Number.isFinite(ctx.zoom) && ctx.zoom > 0 ? ctx.zoom : 1);
        const dxWorld = gesture.dxScreen / zoom;
        const dyWorld = gesture.dyScreen / zoom;
        if (Math.hypot(dxWorld, dyWorld) < 6) return null;
        const framePrefix = ctx.entityId.includes('::')
          ? ctx.entityId.slice(0, ctx.entityId.indexOf('::') + 2)
          : null;
        const rowTag = (primitives?.row ?? DEFAULT_SURFACE_PRIMITIVES.row).toLowerCase();
        const parentTag = (editable.parent.tagType ?? '').toLowerCase();
        const isHorizontal = parentTag === rowTag || parentTag === 'hstack' || parentTag === 'row';
        const targetCenter = isHorizontal
          ? ctx.box.x + ctx.box.width / 2 + dxWorld
          : ctx.box.y + ctx.box.height / 2 + dyWorld;

        const rectsMap = ctx.rects ?? {};
        const others = editable.siblings
          .map((s, idx) => ({
            sib: s,
            idx,
            box: s.sourceId && s.sourceId !== node.sourceId
              ? resolveSiblingBox(s, rectsMap, framePrefix)
              : null,
          }))
          .filter(
            (entry): entry is { sib: PcLayerNode; idx: number; box: Box } =>
              Boolean(entry.box && entry.sib.sourceId && !entry.sib.isFallbackPreview),
          );
        if (others.length === 0) return null;

        // Sort siblings visually along the layout axis and pick the crossed neighbor.
        others.sort((a, b) =>
          isHorizontal
            ? a.box.x + a.box.width / 2 - (b.box.x + b.box.width / 2)
            : a.box.y + a.box.height / 2 - (b.box.y + b.box.height / 2),
        );
        const movingForward = (isHorizontal ? dxWorld : dyWorld) > 0;
        let target: { sib: PcLayerNode; idx: number; box: Box } | null = null;
        if (movingForward) {
          for (const entry of others) {
            const mid = isHorizontal
              ? entry.box.x + entry.box.width / 2
              : entry.box.y + entry.box.height / 2;
            if (entry.idx > editable.index && targetCenter > mid) {
              target = entry;
            }
          }
          if (target?.sib.sourceId) {
            return {
              kind: 'pcMutate',
              label: `Reorder ${ctx.entityLabel}`,
              ops: [
                {
                  op: 'moveNode',
                  nodeId: node.sourceId,
                  targetId: target.sib.sourceId,
                  position: 'after',
                },
              ],
            };
          }
        } else {
          for (let i = others.length - 1; i >= 0; i -= 1) {
            const entry = others[i]!;
            const mid = isHorizontal
              ? entry.box.x + entry.box.width / 2
              : entry.box.y + entry.box.height / 2;
            if (entry.idx < editable.index && targetCenter < mid) {
              target = entry;
            }
          }
          if (target?.sib.sourceId) {
            return {
              kind: 'pcMutate',
              label: `Reorder ${ctx.entityLabel}`,
              ops: [
                {
                  op: 'moveNode',
                  nodeId: node.sourceId,
                  targetId: target.sib.sourceId,
                  position: 'before',
                },
              ],
            };
          }
        }
        return null;
      }

      if (gesture.kind !== 'resizeBox' || gesture.phase !== 'end') return null;

      const framesState = getFramesState();
      const scale = framesState.active
        ? {
            x: Math.max(0.05, Number.isFinite(framesState.scale) && framesState.scale > 0 ? framesState.scale : 1),
            y: Math.max(0.05, Number.isFinite(framesState.scale) && framesState.scale > 0 ? framesState.scale : 1),
          }
        : getLogicalScale();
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
          value: { kind: 'measurement', value: { value: logicalW, unit: 'px' } },
        });
      }
      if (heightChanged) {
        const logicalH = Math.max(8, Math.round(gesture.nextBox.height / sy));
        ops.push({
          op: 'setElementStyleDecl',
          elementId: node.sourceId,
          property: 'height',
          value: { kind: 'measurement', value: { value: logicalH, unit: 'px' } },
        });
      }
      if (ops.length === 0) return null;
      return {
        kind: 'pcMutate',
        label: `Resize ${ctx.entityLabel}`,
        ops,
      };
    },

    buildFrameHeaders({ rects, selectedEntityId }): EngineFrameHeader[] {
      const state = getFramesState();
      if (!state.active || state.frames.length === 0) return [];
      const headers: EngineFrameHeader[] = [];
      for (const frame of state.frames) {
        const key = frame.rootId ?? frame.id;
        const box = rects[key] ?? state.stageBoxes[key];
        if (!box || box.width <= 0 || box.height <= 0) continue;
        const renderScale = 3;
        headers.push({
          id: key,
          label: frame.label || frame.component,
          box,
          selected: selectedEntityId === key || selectedEntityId === frame.id,
          pixelWidth: Math.max(120, Math.round(frame.width)) * renderScale,
          pixelHeight: Math.max(120, Math.round(frame.height)) * renderScale,
        });
      }
      return headers;
    },

    planFrameHeaderMove({ frameId, nextBox, label }): SelectionTransformPlan | null {
      const frame = findFrameForEntity(frameId);
      if (!frame) return null;
      const state = getFramesState();
      const key = frame.rootId ?? frame.id;
      const prevBox = state.stageBoxes[key];
      const scale = Math.max(0.05, Number.isFinite(state.scale) && state.scale > 0 ? state.scale : 1);
      const dxLogical = prevBox ? Math.round((nextBox.x - prevBox.x) / scale) : 0;
      const dyLogical = prevBox ? Math.round((nextBox.y - prevBox.y) / scale) : 0;
      if (dxLogical === 0 && dyLogical === 0) return null;
      return {
        kind: 'pcMutate',
        label: `Move frame ${label || frame.label || frame.component}`,
        ops: [
          {
            op: 'setFrameBounds',
            targetId: frame.id,
            x: Math.round(frame.x + dxLogical),
            y: Math.round(frame.y + dyLogical),
            width: Math.max(120, Math.round(frame.width)),
            height: Math.max(120, Math.round(frame.height)),
          },
        ],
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

const NATIVE_LAYOUT_CONTROL_ID = 'pc.layout.direction';
const NATIVE_STYLE_PREFIX = 'pc.native.';

const NATIVE_FONT_OPTIONS: ReadonlyArray<{ value: string; label: string }> = [
  { value: '', label: 'SF Pro (System)' },
  { value: 'SF Pro', label: 'SF Pro' },
  { value: 'SF Mono', label: 'SF Mono' },
  { value: 'New York', label: 'New York (Serif)' },
  { value: 'Avenir Next', label: 'Avenir Next' },
  { value: 'Helvetica Neue', label: 'Helvetica Neue' },
  { value: 'Georgia', label: 'Georgia' },
  { value: 'Menlo', label: 'Menlo' },
];

const NATIVE_WEIGHT_OPTIONS: ReadonlyArray<{ value: string; label: string }> = [
  { value: '', label: 'Auto' },
  { value: '300', label: '300 · Light' },
  { value: '400', label: '400 · Regular' },
  { value: '500', label: '500 · Medium' },
  { value: '600', label: '600 · Semibold' },
  { value: '700', label: '700 · Bold' },
  { value: '800', label: '800 · Heavy' },
  { value: '900', label: '900 · Black' },
];

const NATIVE_TYPO_TAGS = new Set([
  'Text',
  'Label',
  'Button',
  'TextField',
  'SecureField',
  'TextEditor',
  'Image',
  'Link',
]);

function readNativeStyleRaw(
  styles: Record<string, unknown> | undefined,
  ...keys: string[]
): { raw: string; num: number | null; unit: string | null } | null {
  if (!styles) return null;
  for (const key of keys) {
    const entry = styles[key];
    if (entry === undefined || entry === null) continue;
    const val =
      typeof entry === 'object' && entry !== null && 'value' in entry
        ? (entry as { value: unknown }).value
        : entry;
    if (typeof val === 'string') {
      const trimmed = val.trim();
      const m = /^(-?\d+(?:\.\d+)?)([a-z%]*)$/i.exec(trimmed);
      return {
        raw: trimmed,
        num: m ? Number(m[1]) : null,
        unit: m && m[2] ? m[2] : null,
      };
    }
    if (typeof val === 'number' && Number.isFinite(val)) {
      return { raw: String(val), num: val, unit: null };
    }
    if (typeof val === 'object' && val !== null) {
      const obj = val as Record<string, unknown>;
      if (obj.kind === 'measurement' && typeof obj.value === 'object' && obj.value !== null) {
        const mv = obj.value as { value?: number; unit?: string };
        if (typeof mv.value === 'number') {
          return {
            raw: `${mv.value}${mv.unit ?? 'px'}`,
            num: mv.value,
            unit: mv.unit ?? 'px',
          };
        }
      }
      if (obj.kind === 'number' && typeof obj.value === 'number') {
        return { raw: String(obj.value), num: obj.value, unit: null };
      }
      if ((obj.kind === 'str' || obj.kind === 'raw' || obj.kind === 'color') && typeof obj.value === 'string') {
        const trimmed = obj.value.trim();
        const m = /^(-?\d+(?:\.\d+)?)([a-z%]*)$/i.exec(trimmed);
        return { raw: trimmed, num: m ? Number(m[1]) : null, unit: m && m[2] ? m[2] : null };
      }
      if (obj.kind === 'var' && typeof obj.value === 'object' && obj.value !== null) {
        const segs = (obj.value as { segments?: unknown }).segments;
        if (Array.isArray(segs)) {
          return { raw: segs.join('.'), num: null, unit: null };
        }
      }
    }
  }
  return null;
}

function parseNativeExprFromControl(
  raw: string,
  unitFallback?: 'px' | null,
): PcExpr {
  const trimmed = raw.trim();
  if (/^[a-zA-Z_][a-zA-Z0-9_]*\.[a-zA-Z0-9_.]+$/.test(trimmed)) {
    return { kind: 'var', value: { segments: trimmed.split('.') } };
  }
  const m = /^(-?\d+(?:\.\d+)?)(px|pt|rem|em|%)?$/i.exec(trimmed);
  if (m) {
    const n = Number(m[1]);
    const u = m[2] || unitFallback;
    if (u) {
      return { kind: 'measurement', value: { value: n, unit: u === 'pt' ? 'px' : u } };
    }
    return { kind: 'number', value: n };
  }
  if (/^#([0-9a-f]{3}|[0-9a-f]{6}|[0-9a-f]{8})$/i.test(trimmed)) {
    return { kind: 'hexColor', value: trimmed };
  }
  return { kind: 'str', value: trimmed };
}

/**
 * Native iOS / Android Design-tab style schema driven by `SurfacePrimitivesDescriptor`.
 * Synthesizes idiomatic **Layout** (`Direction`, `Gap`, `Padding`), **Typography** (`Font`,
 * `Weight`, `Size`, `Line Height`, `Color`, `Align`), and **Appearance** (`Fill`, `Radius`,
 * `Opacity`) sections backed by canonical Paperclip AST mutation ops.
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
    ownsControl: (controlId: string) =>
      controlId === NATIVE_LAYOUT_CONTROL_ID || controlId.startsWith(NATIVE_STYLE_PREFIX),
    buildSections: ({ node, tokenSwatches }): InspectorSection[] => {
      const isReadOnlyNode = 'isReadOnly' in node && Boolean(node.isReadOnly);
      const isFallbackPreview = 'isFallbackPreview' in node && Boolean(node.isFallbackPreview);
      const isOverridableShadow =
        isReadOnlyNode &&
        !isFallbackPreview &&
        'ownerInstanceSourceId' in node &&
        Boolean(node.ownerInstanceSourceId);
      if (isReadOnlyNode && !isOverridableShadow) return [];
      const tag = typeof node.tag === 'string' ? node.tag.trim() : '';
      const styles = (node.styles ?? {}) as Record<string, unknown>;
      const sections: InspectorSection[] = [];

      // 1. Layout (containers: VStack / HStack / ZStack / Column / Row / Box)
      if (options.length >= 2 && tag && allowedTags.has(tag)) {
        const gapVal = readNativeStyleRaw(styles, 'gap');
        const padVal = readNativeStyleRaw(styles, 'padding');
        const layoutControls: InspectorSection['controls'] = [
          ...(!isOverridableShadow
            ? [
                {
                  kind: 'pills' as const,
                  id: NATIVE_LAYOUT_CONTROL_ID,
                  label: 'Direction',
                  value: tag,
                  options,
                },
              ]
            : []),
          {
            kind: 'number',
            id: `${NATIVE_STYLE_PREFIX}gap`,
            label: 'Gap',
            prefix: 'Gap',
            value: gapVal?.num ?? 0,
            min: 0,
            max: 200,
            step: 1,
            unit: 'px',
          },
          {
            kind: 'text',
            id: `${NATIVE_STYLE_PREFIX}padding`,
            label: 'Padding',
            value: padVal?.raw ?? '',
            placeholder: '0px',
          },
        ];
        sections.push({
          id: 'native.layout',
          title: 'Layout',
          scope: 'entity',
          tab: 'design',
          replacesRawStyles: false,
          controls: layoutControls,
        });
      }

      // 2. Typography (Text, Button, Image SF Symbols, or any element with font/text styles)
      const hasTypoStyles = Boolean(
        styles.fontFamily ||
          styles['font-family'] ||
          styles.fontSize ||
          styles['font-size'] ||
          styles.fontWeight ||
          styles['font-weight'] ||
          styles.textAlign ||
          styles['text-align'] ||
          styles.lineHeight ||
          styles['line-height'] ||
          styles.color,
      );
      const isTextNode = 'kind' in node && node.kind === 'text';
      const isTypoNode = isTextNode || NATIVE_TYPO_TAGS.has(tag) || hasTypoStyles;

      if (isTypoNode) {
        const fontFam = readNativeStyleRaw(styles, 'fontFamily', 'font-family')?.raw ?? '';
        const fontWeight = readNativeStyleRaw(styles, 'fontWeight', 'font-weight')?.raw ?? '';
        const fontSize = readNativeStyleRaw(styles, 'fontSize', 'font-size');
        const lineHeight = readNativeStyleRaw(styles, 'lineHeight', 'line-height');
        const textColor = readNativeStyleRaw(styles, 'color')?.raw ?? '#ffffff';
        const textAlignRaw = (readNativeStyleRaw(styles, 'textAlign', 'text-align')?.raw ?? 'left').toLowerCase();

        const fontOptions = [...NATIVE_FONT_OPTIONS];
        if (fontFam && !fontOptions.some((o) => o.value.toLowerCase() === fontFam.toLowerCase())) {
          fontOptions.push({ value: fontFam, label: fontFam });
        }
        const weightOptions = [...NATIVE_WEIGHT_OPTIONS];
        if (fontWeight && !weightOptions.some((o) => o.value === fontWeight)) {
          weightOptions.push({ value: fontWeight, label: fontWeight });
        }

        sections.push({
          id: 'native.typography',
          title: 'Typography',
          scope: 'entity',
          tab: 'design',
          replacesRawStyles: false,
          controls: [
            {
              kind: 'select',
              id: `${NATIVE_STYLE_PREFIX}fontFamily`,
              label: 'Font',
              value: fontFam,
              options: fontOptions,
            },
            {
              kind: 'select',
              id: `${NATIVE_STYLE_PREFIX}fontWeight`,
              label: 'Weight',
              value: fontWeight,
              options: weightOptions,
            },
            {
              kind: 'number',
              id: `${NATIVE_STYLE_PREFIX}fontSize`,
              label: 'Size',
              prefix: 'Size',
              rowGroup: 'native-type-metrics',
              value: fontSize?.num ?? 15,
              min: 6,
              max: 144,
              step: 1,
              unit: 'px',
            },
            {
              kind: 'number',
              id: `${NATIVE_STYLE_PREFIX}lineHeight`,
              label: 'Line Height',
              prefix: 'LH',
              rowGroup: 'native-type-metrics',
              value: lineHeight?.num ?? 1.3,
              min: 0.8,
              max: 3,
              step: 0.05,
            },
            {
              kind: 'color',
              id: `${NATIVE_STYLE_PREFIX}color`,
              label: 'Color',
              value: textColor,
              tokenSwatches: tokenSwatches.length > 0 ? tokenSwatches : undefined,
            },
            {
              kind: 'segmented',
              id: `${NATIVE_STYLE_PREFIX}textAlign`,
              label: 'Align',
              value: ['left', 'center', 'right'].includes(textAlignRaw) ? textAlignRaw : 'left',
              options: [
                { value: 'left', label: 'Left' },
                { value: 'center', label: 'Center' },
                { value: 'right', label: 'Right' },
              ],
            },
          ],
        });
      }

      // 3. Appearance (Fill, Corner Radius, Opacity) on elements except Spacer / raw text
      if (!isTextNode && tag !== 'Spacer') {
        const bgVal = readNativeStyleRaw(styles, 'background', 'backgroundColor')?.raw ?? '';
        const radiusVal = readNativeStyleRaw(styles, 'borderRadius', 'border-radius');
        const opacityVal = readNativeStyleRaw(styles, 'opacity');
        const hasAppearance =
          Boolean(bgVal || radiusVal || opacityVal) ||
          allowedTags.has(tag) ||
          tag === 'Rectangle' ||
          tag === 'RoundedRectangle' ||
          tag === 'Circle' ||
          tag === 'Capsule' ||
          tag === 'Button';
        if (hasAppearance) {
          sections.push({
            id: 'native.appearance',
            title: 'Appearance',
            scope: 'entity',
            tab: 'design',
            replacesRawStyles: false,
            controls: [
              {
                kind: 'color',
                id: `${NATIVE_STYLE_PREFIX}background`,
                label: 'Fill',
                value: bgVal || '#00000000',
                tokenSwatches: tokenSwatches.length > 0 ? tokenSwatches : undefined,
              },
              {
                kind: 'number',
                id: `${NATIVE_STYLE_PREFIX}borderRadius`,
                label: 'Radius',
                prefix: 'R',
                rowGroup: 'native-appear-metrics',
                value: radiusVal?.num ?? 0,
                min: 0,
                max: 999,
                step: 1,
                unit: 'px',
              },
              {
                kind: 'number',
                id: `${NATIVE_STYLE_PREFIX}opacity`,
                label: 'Opacity',
                prefix: 'Op',
                rowGroup: 'native-appear-metrics',
                value: opacityVal?.num ?? 1,
                min: 0,
                max: 1,
                step: 0.05,
              },
            ],
          });
        }
      }

      return sections;
    },
    buildMutations: (
      controlId: string,
      value: InspectorControlValue,
      { elementId, variantCombo },
    ): PcMutationOp[] => {
      if (controlId === NATIVE_LAYOUT_CONTROL_ID) {
        if (typeof value !== 'string') return [];
        const nextTag = value.trim();
        if (!allowedTags.has(nextTag)) return [];
        return [{ op: 'setElementTag', elementId, tag: nextTag }];
      }
      if (!controlId.startsWith(NATIVE_STYLE_PREFIX)) return [];
      const prop = controlId.slice(NATIVE_STYLE_PREFIX.length);
      const comboOpt = variantCombo && variantCombo.length > 0 ? { variantCombo } : {};

      if (value === '' || value === null || value === undefined) {
        return [{ op: 'removeElementStyleDecl', elementId, ...comboOpt, property: prop }];
      }

      if (prop === 'fontSize' || prop === 'gap' || prop === 'borderRadius') {
        const n = typeof value === 'number' ? value : Number(String(value).replace(/px|pt/gi, ''));
        if (!Number.isFinite(n)) return [];
        return [
          {
            op: 'setElementStyleDecl',
            elementId,
            ...comboOpt,
            property: prop,
            value: { kind: 'measurement', value: { value: n, unit: 'px' } },
          },
        ];
      }
      if (prop === 'opacity' || prop === 'lineHeight') {
        const n = typeof value === 'number' ? value : Number(value);
        if (!Number.isFinite(n)) return [];
        return [
          {
            op: 'setElementStyleDecl',
            elementId,
            ...comboOpt,
            property: prop,
            value: { kind: 'number', value: n },
          },
        ];
      }
      if (prop === 'fontWeight') {
        return [
          {
            op: 'setElementStyleDecl',
            elementId,
            ...comboOpt,
            property: prop,
            value: { kind: 'raw', value: String(value).trim() },
          },
        ];
      }
      if (prop === 'color' || prop === 'background') {
        return [
          {
            op: 'setElementStyleDecl',
            elementId,
            ...comboOpt,
            property: prop,
            value: parseNativeExprFromControl(String(value), null),
          },
        ];
      }
      if (prop === 'padding') {
        return [
          {
            op: 'setElementStyleDecl',
            elementId,
            ...comboOpt,
            property: prop,
            value: parseNativeExprFromControl(String(value), 'px'),
          },
        ];
      }
      return [
        {
          op: 'setElementStyleDecl',
          elementId,
          ...comboOpt,
          property: prop,
          value: { kind: 'str', value: String(value).trim() },
        },
      ];
    },
    buildResetMutations: (controlId: string, { elementId, variantCombo }): PcMutationOp[] => {
      if (controlId === NATIVE_LAYOUT_CONTROL_ID) {
        if (!primitives.stack?.trim()) return [];
        return [{ op: 'setElementTag', elementId, tag: primitives.stack.trim() }];
      }
      if (!controlId.startsWith(NATIVE_STYLE_PREFIX)) return [];
      const prop = controlId.slice(NATIVE_STYLE_PREFIX.length);
      const comboOpt = variantCombo && variantCombo.length > 0 ? { variantCombo } : {};
      return [{ op: 'removeElementStyleDecl', elementId, ...comboOpt, property: prop }];
    },
  };
}

export function buildNativeToolGestureOps(
  gesture: CanvasToolGesture,
  context: { targetId: string; parentId: string; sceneIndex?: number; scopeLabel?: string },
  primitives: SurfacePrimitivesDescriptor = DEFAULT_SURFACE_PRIMITIVES,
  framesState?: NativeFramesViewportState,
): CanvasToolCommitPlan | null {
  const toolId = gesture.toolId;
  if (!toolId || toolId === 'select') return null;
  const uid = `${Date.now().toString(36).slice(-4)}${Math.floor(Math.random() * 1296).toString(36)}`;
  const stackTag = primitives.stack || DEFAULT_SURFACE_PRIMITIVES.stack;
  const rowTag = primitives.row || DEFAULT_SURFACE_PRIMITIVES.row;
  const textTag = primitives.text || DEFAULT_SURFACE_PRIMITIVES.text;
  const iconTag = primitives.icon || DEFAULT_SURFACE_PRIMITIVES.icon || 'Icon';

  // Determine whether the draw gesture started inside a specific `@frame` artboard in Frames mode.
  let hitFrame: NativeArtboardFrame | null = null;
  let drawW = 0;
  let drawH = 0;
  if (framesState?.active && gesture.surfaceSize && gesture.surfaceSize.width > 0 && gesture.surfaceSize.height > 0) {
    const px0 = gesture.start[0] * gesture.surfaceSize.width;
    const py0 = gesture.start[1] * gesture.surfaceSize.height;
    const px1 = gesture.end[0] * gesture.surfaceSize.width;
    const py1 = gesture.end[1] * gesture.surfaceSize.height;
    const leftPx = Math.min(px0, px1);
    const topPx = Math.min(py0, py1);
    drawW = Math.abs(px1 - px0);
    drawH = Math.abs(py1 - py0);
    for (const frame of framesState.frames) {
      const key = frame.rootId ?? frame.id;
      const b = framesState.stageBoxes[key] ?? framesState.stageBoxes[frame.id];
      if (b && px0 >= b.x && px0 <= b.x + b.width && py0 >= b.y && py0 <= b.y + b.height) {
        hitFrame = frame;
        break;
      }
    }
    // Dragging Container (F) on empty canvas backdrop spawns a new `@frame` screen!
    if (toolId === 'frame' && !hitFrame && drawW >= 36 && drawH >= 36) {
      const s = Math.max(0.05, Number.isFinite(framesState.scale) && framesState.scale > 0 ? framesState.scale : 1);
      const minX = framesState.minX ?? 0;
      const minY = framesState.minY ?? 0;
      const originX = framesState.originX ?? 0;
      const originY = framesState.originY ?? 0;
      const logicalX = Math.round(minX + (leftPx - originX) / s);
      const logicalY = Math.round(minY + (topPx - originY) / s);
      const logicalW = Math.max(220, Math.round(drawW / s));
      const logicalH = Math.max(320, Math.round(drawH / s));
      const existing = new Set(framesState.frames.map((f) => f.component));
      let idx = Math.max(1, framesState.frames.length + 1);
      while (existing.has(`Screen${idx}`)) idx += 1;
      const name = `Screen${idx}`;
      const compId = `comp:${name}`;
      const rootId = `el:${name}:root`;
      const titleId = `${name.toLowerCase()}_title`;
      return {
        label: `Create Frame ${name}`,
        ops: [
          { op: 'createComponent', name, isPublic: true, rootTag: stackTag },
          { op: 'setFrameBounds', targetId: compId, x: logicalX, y: logicalY, width: logicalW, height: logicalH },
          { op: 'setElementStyleDecl', elementId: rootId, property: 'width', value: { kind: 'measurement', value: { value: 100, unit: '%' } } },
          { op: 'setElementStyleDecl', elementId: rootId, property: 'height', value: { kind: 'measurement', value: { value: 100, unit: '%' } } },
          { op: 'setElementStyleDecl', elementId: rootId, property: 'padding', value: { kind: 'measurement', value: { value: 20, unit: 'px' } } },
          { op: 'setElementStyleDecl', elementId: rootId, property: 'gap', value: { kind: 'measurement', value: { value: 14, unit: 'px' } } },
          { op: 'setElementStyleDecl', elementId: rootId, property: 'background', value: { kind: 'hexColor', value: '#0b0e14' } },
          {
            op: 'insertChildElement',
            parentId: rootId,
            element: {
              id: titleId,
              tag: textTag,
              name: null,
              args: [],
              styles: [],
              overrides: [],
              children: [{ kind: 'text', id: `${titleId}_t`, value: { kind: 'str', value: name } }],
            },
          },
          { op: 'setElementStyleDecl', elementId: titleId, property: 'color', value: { kind: 'hexColor', value: '#f8fafc' } },
          { op: 'setElementStyleDecl', elementId: titleId, property: 'fontSize', value: { kind: 'measurement', value: { value: 24, unit: 'px' } } },
          { op: 'setElementStyleDecl', elementId: titleId, property: 'fontWeight', value: { kind: 'raw', value: '700' } },
        ],
      };
    }
  }

  // When drawing inside a specific `@frame` artboard in multi-screen Frames mode,
  // route the insertion into THAT artboard's root container (so clicking inside Screen B
  // never accidentally inserts into a previously selected Screen A).
  const targetParentId = hitFrame?.rootId ?? context.parentId;
  const drawnScale =
    hitFrame && framesState?.active && Number.isFinite(framesState.scale) && framesState.scale > 0
      ? framesState.scale
      : 1;

  if (toolId === 'text') {
    const id = `text_${uid}`;
    return {
      label: `Insert ${textTag}`,
      ops: [
        {
          op: 'insertChildElement',
          parentId: targetParentId,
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
              },
            ],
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
          value: { kind: 'measurement', value: { value: 16, unit: 'px' } },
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
          parentId: targetParentId,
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
          value: { kind: 'measurement', value: { value: 22, unit: 'px' } },
        },
      ],
    };
  }

  const isRow = toolId === 'box';
  const id = `${isRow ? 'row' : 'card'}_${uid}`;
  const hasDrawnBounds = drawW >= 24 && drawH >= 24;
  const drawnLogicalW = hasDrawnBounds ? Math.max(48, Math.round(drawW / drawnScale)) : null;
  const drawnLogicalH = hasDrawnBounds ? Math.max(36, Math.round(drawH / drawnScale)) : null;
  const useExplicitWidth = Boolean(
    drawnLogicalW && (!hitFrame || drawnLogicalW < hitFrame.width * 0.82),
  );
  const ops: PcMutationOp[] = [
    {
      op: 'insertChildElement',
      parentId: targetParentId,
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
              },
            ],
          },
        ],
      },
    },
    {
      op: 'setElementStyleDecl',
      elementId: id,
      property: 'width',
      value: useExplicitWidth && drawnLogicalW
        ? { kind: 'measurement', value: { value: drawnLogicalW, unit: 'px' } }
        : { kind: 'measurement', value: { value: 100, unit: '%' } },
    },
    ...(drawnLogicalH
      ? [
          {
            op: 'setElementStyleDecl' as const,
            elementId: id,
            property: 'height',
            value: { kind: 'measurement' as const, value: { value: drawnLogicalH, unit: 'px' } },
          },
        ]
      : []),
    {
      op: 'setElementStyleDecl',
      elementId: id,
      property: 'padding',
      value: { kind: 'measurement', value: { value: 16, unit: 'px' } },
    },
    {
      op: 'setElementStyleDecl',
      elementId: id,
      property: 'gap',
      value: { kind: 'measurement', value: { value: 8, unit: 'px' } },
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
      value: { kind: 'measurement', value: { value: 16, unit: 'px' } },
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
      value: { kind: 'measurement', value: { value: 15, unit: 'px' } },
    },
    {
      op: 'setElementStyleDecl',
      elementId: `${id}_lbl`,
      property: 'fontWeight',
      value: { kind: 'raw', value: '600' },
    },
  ];
  return {
    label: isRow ? `Insert ${rowTag}` : `Insert ${stackTag} Card`,
    ops,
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
  let activeLogicalScale = { x: 1, y: 1 };
  let activeFramesState: NativeFramesViewportState = EMPTY_FRAMES_VIEWPORT;
  const derivedGestureHandler =
    spec.buildToolGestureOps ??
    (declaredPrimitives
      ? (gesture, context) =>
          buildNativeToolGestureOps(gesture, context, declaredPrimitives, activeFramesState)
      : undefined);
  const capabilities: EngineCapabilities = {
    targetId: spec.targetId,
    label,
    categoryLabel: spec.categoryLabel ?? 'Native',
    pluralLabel: spec.pluralLabel ?? 'Views',
    surfaceKind: 'dom',
    rectSpace: 'world-px',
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
    selectionManipulator: createNativeSelectionManipulator(
      () => activeLogicalScale,
      () => activeFramesState,
      declaredPrimitives,
    ),
    ...(declaredPrimitives
      ? {
          buildStarterPage: (compName: string) =>
            `target ${spec.targetId}\n\n/** @frame(x: 0, y: 0, width: 393, height: 852) */\npublic component ${compName} {\n  render ${declaredPrimitives.stack} {\n    style {\n      width: 100%\n      height: 100%\n      padding: 20px\n      gap: 14px\n      background: #0b0e14\n    }\n    ${declaredPrimitives.text} {\n      style {\n        color: #f8fafc\n        fontSize: 26px\n        fontWeight: 700\n      }\n      text "${compName}"\n    }\n  }\n}\n`,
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
        initialPayload: ctx.initialPayload,
        presets: resolved.presets ?? spec.presets,
        primitives: declaredPrimitives,
        buildPreviewUrl: resolved.buildPreviewUrl,
        buildStreamUrl: resolved.buildStreamUrl,
        initialDevice: resolved.initialDevice,
        initialColorScheme: resolved.initialColorScheme,
        fetchImpl: resolved.fetchImpl,
        onError: spec.onError,
        onLogicalScaleChange: (scale) => {
          activeLogicalScale = scale;
        },
        onFramesStateChange: (state) => {
          activeFramesState = state;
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
  const buildQs = ({
    component,
    width,
    height,
    scale,
    colorScheme,
    beatId,
    spliceElement,
    spliceFile,
  }: SurfaceUrlParams) => {
    const qs = new URLSearchParams({
      width: String(width),
      height: String(height),
      scale: String(scale),
      colorScheme,
    });
    if (component) qs.set('component', component);
    if (beatId) qs.set('beatId', beatId);
    if (spliceElement) qs.set('spliceElement', spliceElement);
    if (spliceFile) qs.set('spliceFile', spliceFile);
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
