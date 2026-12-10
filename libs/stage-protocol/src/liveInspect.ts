// Pure, zero-dependency, target-agnostic live inspection & source-map contracts
// shared across Web DOM (`@dotwork/live-bar`), Apple SwiftUI (`#if DEBUG .pcNode`),
// Android Jetpack Compose (`Modifier.pcNode`), and custom/GPU/canvas `<Mount>` engines.

export interface PcSourceSpan {
  start: number;
  end: number;
  startLine: number;
  startCol: number;
  endLine: number;
  endCol: number;
}

export interface PcInstanceTarget {
  file: string;
  component: string;
}

export interface PcSourceMapEntry {
  /** Canonical cross-target node key `"<file>#<ast_id>"`. */
  id: string;
  nodeId: string;
  file: string;
  component: string;
  /** Human-readable semantic layer name (prefers component name over generic `root`/`container`). */
  layerName: string;
  /** True for semantic layers; false for bare unnamed layout wrappers. */
  isMeaningfulLayer: boolean;
  rawName?: string;
  kind: string;
  tag: string;
  span: PcSourceSpan;
  parentId?: string;
  instanceOf?: PcInstanceTarget;
  tokens?: string[];
  variants?: string[];
  /** Canonical `"<file>#<StyleMixinName>"` keys of `public style` / `style` mixins extended by this node. */
  styleMixins?: string[];
  /** Verbatim `.pc` source expression sliced from `span.start..span.end`. */
  expression: string;
}

export interface PcSourceMap {
  version: number;
  files: string[];
  nodes: Record<string, PcSourceMapEntry>;
  componentReuseCounts?: Record<string, number>;
  /** Workspace-wide reuse counts keyed by `"<file>#<StyleMixinName>"`. */
  styleMixinReuseCounts?: Record<string, number>;
}

/** Screen-space logical bounding box (CSS px on Web, pt on Apple, dp on Android). */
export interface LiveHitRect {
  x: number;
  y: number;
  width: number;
  height: number;
}

/** Fallback metadata for hand-written (non-`.pc`) host views (e.g. `data-dw-src`). */
export interface LiveHitFallback {
  label: string;
  src?: string;
  tagName?: string;
  textPreview?: string;
}

/**
 * Sub-layer hit reported by a custom, canvas, WebGPU, WebGL, or Metal `<Mount>` engine
 * (e.g. `dotwork/brushwork`, `dotwork/skin`, `custom/lottie`, `custom/*`).
 */
export interface LiveEngineSubLayerHit {
  /** Engine-scoped sub-layer identifier (e.g. entity, stroke, layer, or mesh ID). */
  layerId: string;
  /** Clean human-readable label shown in the live hover badge. */
  label: string;
  /** Optional engine target identifier (e.g. `dotwork/brushwork`, `custom/lottie`). */
  engineKind?: string;
  /** Screen-space bounding box of the sub-layer in logical coordinates. */
  rect: LiveHitRect;
}

/**
 * Optional runtime hit-test provider that any mounted custom/GPU/canvas engine can attach
 * to its host surface (`element.__dotworkHitTest` on Web or native delegate on Apple/Android)
 * so the Live Design Bar inspects internal canvas/Metal/WebGPU sub-layers identically to DOM/SwiftUI views.
 */
export interface LiveHitTargetResolver {
  hitTest(clientX: number, clientY: number): LiveEngineSubLayerHit | null;
}

/**
 * Universal cross-target element hit contract emitted by any host renderer:
 * - Web DOM (`paperclip-html` `data-pc-id` / `data-pc-inst` + `data-dw-src`)
 * - iOS/macOS SwiftUI (`paperclip-native` `#if DEBUG .pcNode` / `.pcInst`)
 * - Android Compose (`paperclip-native` `Modifier.pcNode` / `Modifier.pcInst`)
 * - Custom/GPU/Canvas engines (`<Mount>` `pcId` + optional sub-layer `layerId`)
 */
export interface LiveHitTarget {
  /** Canonical Paperclip source-map key `"<file>#<ast_id>"` (universal across all `.pc` targets). */
  pcId?: string;
  /** Optional caller component instance key `"<file>#<inst_id>"` in `PcSourceMap`. */
  instId?: string;
  /** Optional sub-layer ID inside a custom/GPU/canvas `<Mount>` engine. */
  layerId?: string;
  /** Optional human-readable sub-layer label from a custom/GPU/canvas engine. */
  layerLabel?: string;
  /** Optional custom engine kind (e.g. `dotwork/brushwork`, `dotwork/skin`, `custom/lottie`). */
  engineKind?: string;
  /** Screen-space bounding box in logical viewport coordinates. */
  rect: LiveHitRect;
  /** Fallback metadata for hand-written (non-`.pc`) host views. */
  fallback?: LiveHitFallback;
}

/** How the Live Design Bar hands off a live element to a full visual designer destination. */
export type EditorHandoffMode = 'tab' | 'deeplink' | 'event';

/**
 * Pluggable destination descriptor allowing the Live Design Bar to open the selected element in:
 * - Local Web Studio (`/studio/?session={sessionId}&file={file}#node={nodeId}`)
 * - Native Dotwork Desktop (`dotwork://open?session={sessionId}&file={file}&node={nodeId}`)
 * - Cloud / Online Visual Editor (`https://...`)
 * - Host-embedded in-app designer (`mode: 'event'`, e.g. Mothership's own design surface)
 */
export interface EditorHandoffSpec {
  mode: EditorHandoffMode;
  /** Short button label (defaults to `"Studio"`). */
  label?: string;
  /** URL template supporting `{sessionId}`, `{refName}`, `{pcId}`, `{file}`, `{nodeId}`, `{component}`, `{layerId}`. */
  urlTemplate?: string;
  /** Custom DOM event name when `mode === 'event'` (defaults to `"dotwork:open-editor"`). */
  eventName?: string;
}

export interface EditorHandoffContext {
  sessionId: string;
  refName?: string;
  pcId?: string;
  file?: string;
  nodeId?: string;
  componentName?: string;
  layerId?: string;
}

/** Resolve an `EditorHandoffSpec.urlTemplate` cleanly with URL-encoded target parameters. */
export function resolveEditorHandoffUrl(template: string, ctx: EditorHandoffContext): string {
  const vars: Record<string, string> = {
    sessionId: encodeURIComponent(ctx.sessionId),
    refName: encodeURIComponent(ctx.refName ?? ''),
    pcId: encodeURIComponent(ctx.pcId ?? ''),
    file: encodeURIComponent(ctx.file ?? ''),
    nodeId: encodeURIComponent(ctx.nodeId ?? ''),
    component: encodeURIComponent(ctx.componentName ?? ''),
    layerId: encodeURIComponent(ctx.layerId ?? ''),
  };
  let resolved = template.replace(/\{([a-zA-Z0-9_]+)\}/g, (_, key: string) => vars[key] ?? '');
  // Clean empty query/hash fragments when opening without an active node selection.
  resolved = resolved
    .replace(/([?&])(file|node|pcId|component|layerId|refName)=(?=&|#|$)/g, '$1')
    .replace(/\?&+/g, '?')
    .replace(/&{2,}/g, '&')
    .replace(/[?&]#/g, '#')
    .replace(/[?&]$/, '')
    .replace(/#node=$/, '');
  return resolved;
}

/** Format a canonical Paperclip provenance key (`"<file>#<ast_id>"`). */
export function formatPcSourceId(file: string, nodeId: string): string {
  const cleanFile = file.trim().replace(/^\/+/, '');
  const cleanNode = nodeId.trim();
  return cleanFile && cleanNode ? `${cleanFile}#${cleanNode}` : cleanFile || cleanNode;
}

/** Parse a canonical Paperclip provenance key (`"<file>#<ast_id>"`) into file & nodeId. */
export function parsePcSourceId(raw: string | null | undefined): { file?: string; nodeId?: string } {
  if (!raw) return {};
  const hash = raw.indexOf('#');
  if (hash === -1) return { file: raw || undefined };
  return {
    file: raw.slice(0, hash) || undefined,
    nodeId: raw.slice(hash + 1) || undefined,
  };
}
