import type {
  Box,
  CanvasToolSpec,
  EngineCapabilities,
  RenderEngineHostContext,
  RenderEnginePlugin,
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

export interface SurfacePrimitivesDescriptor {
  stack: string;
  row: string;
  overlay?: string;
  text: string;
  icon?: string;
  iconArgName?: string;
}

export const DEFAULT_SURFACE_PRIMITIVES: SurfacePrimitivesDescriptor = {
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

export const EMPTY_FRAMES_VIEWPORT: NativeFramesViewportState = {
  active: false,
  frames: [],
  stageBoxes: {},
  scale: 1,
};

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

export function fingerprintNativeSource(payload: unknown): string {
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

export function parseLiteralTextIds(payload: unknown): Set<string> {
  const out = new Set<string>();
  const raw = (payload as { textNodeIds?: unknown } | null | undefined)?.textNodeIds;
  if (Array.isArray(raw)) {
    for (const id of raw) {
      if (typeof id === 'string' && id.length > 0) out.add(id);
    }
  }
  return out;
}

export function parseNodeLabels(payload: unknown): Record<string, string> {
  const out: Record<string, string> = {};
  const raw = (payload as { nodeLabels?: unknown } | null | undefined)?.nodeLabels;
  if (raw && typeof raw === 'object' && !Array.isArray(raw)) {
    for (const [k, v] of Object.entries(raw as Record<string, unknown>)) {
      if (typeof v === 'string' && v.trim().length > 0) out[k] = v;
    }
  }
  return out;
}

export function findNativeRect(
  rects: Record<string, NativePreviewRect> | undefined,
  rectKey: string | undefined,
  elementId: string,
): NativePreviewRect | null {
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
}
