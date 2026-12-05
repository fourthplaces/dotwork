// Universal Paperclip Render Engine protocol & registry — 1:1 TypeScript mirror of
// `libs/rust/paperclip-engine`. Zero DOM/React/WebGL dependencies.

import type { Box } from './geom.ts';
import type { StageHost } from './protocol.ts';

export type BoxInsets = {
  top: number;
  right: number;
  bottom: number;
  left: number;
};

export type NodeRect = {
  nodeId: string;
  sourceId: string;
  bounds: Box;
  padding?: BoxInsets;
  margin?: BoxInsets;
  zOrder?: number;
};

export type RenderedNode = {
  id: string;
  sourceId: string;
  instanceId?: string;
  label: string;
  kind: string;
  mountTarget?: string;
  children?: RenderedNode[];
};

export type ComputedNodeState = {
  nodeId: string;
  sourceId: string;
  properties: Record<string, unknown>;
  activeVariants?: string[];
  resolvedTokens?: Record<string, unknown>;
};

export type EngineCapabilities = {
  targetId: string;
  label: string;
  supportsNodeRects: boolean;
  supportsComputedProps: boolean;
  supportsVariants: boolean;
  supportsTimeline: boolean;
  supportsScenes: boolean;
  supportsDrivers: boolean;
  supportsCues: boolean;
  supportsRollSweep: boolean;
  supportsCutout: boolean;
  supportsMultiSurface: boolean;
  supportsChildMounts: boolean;
  supportsBundleExport: boolean;
};

export type EngineCompileOutput = {
  targetId: string;
  capabilities: EngineCapabilities;
  nodes: RenderedNode[];
  payload: unknown;
};

// ── Paperclip `target html` IR + Patch types (mirror of paperclip::css & paperclip_engine::html_diff) ──

export type HtmlFrameBounds = {
  x: number;
  y: number;
  width: number;
  height: number;
};

export type HtmlCssRule = {
  selector: string;
  media?: string;
  container?: string;
  supports?: string;
  declarations: Array<[string, string]>;
};

export type HtmlNode =
  | {
      kind: 'element';
      sourceId: string;
      tag: string;
      className: string;
      name?: string;
      attrs?: Record<string, string>;
      children?: HtmlNode[];
    }
  | {
      kind: 'text';
      sourceId: string;
      value: string;
      propName?: string;
      className?: string;
    }
  | {
      kind: 'slotPlaceholder';
      name: string;
      fallback?: HtmlNode[];
    }
  | {
      kind: 'mountedTarget';
      sourceId: string;
      target: string;
      componentName: string;
      sourceFile: string;
      className: string;
      params?: Record<string, unknown>;
      variants?: Record<string, boolean>;
    };

export type HtmlLoweredComponent = {
  name: string;
  isPublic: boolean;
  variants: Array<Record<string, unknown>>;
  frame?: HtmlFrameBounds;
  root: HtmlNode;
  rootClass: string;
};

export type HtmlCssOutput = {
  components: HtmlLoweredComponent[];
  frames: Array<[HtmlFrameBounds | null, HtmlNode]>;
  rules: HtmlCssRule[];
  keyframes: string[];
  css: string;
};

export type HtmlPatch =
  | { op: 'setRootTokens'; tokens: Record<string, string> }
  | { op: 'insertCssRule'; index: number; cssText: string }
  | { op: 'deleteCssRule'; index: number }
  | { op: 'replaceCssRule'; index: number; cssText: string }
  | { op: 'addFrame'; index: number; bounds?: HtmlFrameBounds | null; node: HtmlNode }
  | { op: 'removeFrame'; index: number }
  | { op: 'updateFrameBounds'; index: number; bounds?: HtmlFrameBounds | null }
  | { op: 'setAttr'; frame: number; path: number[]; name: string; value?: string | null }
  | { op: 'setClass'; frame: number; path: number[]; className: string }
  | { op: 'setText'; frame: number; path: number[]; value: string }
  | { op: 'insertChild'; frame: number; parentPath: number[]; index: number; node: HtmlNode }
  | { op: 'removeChild'; frame: number; parentPath: number[]; index: number }
  | { op: 'replaceNode'; frame: number; path: number[]; node: HtmlNode }
  | {
      op: 'updateMount';
      frame: number;
      path: number[];
      params: Record<string, unknown>;
      variants: Record<string, boolean>;
    };

// ── Pluggable Render Engine Registry ────────────────────────────────────────

export type RenderEngineHostContext = {
  /** Shared registry so host engines (like `html`) can mount child target engines (`dotwork/skin`, etc.). */
  registry: RenderEngineRegistry;
  /** Optional initial payload (e.g. HtmlCssOutput, Skin, BookDocument, or custom JSON IR). */
  initialPayload?: unknown;
  /** Optional mount metadata when created as a nested cross-target child inside another engine. */
  mount?: {
    componentName: string;
    sourceFile: string;
    params?: Record<string, unknown>;
    variants?: Record<string, boolean>;
  };
};

export interface RenderEnginePlugin {
  readonly targetId: string;
  readonly capabilities: EngineCapabilities;
  createHost: (ctx: RenderEngineHostContext) => StageHost;
}

export class RenderEngineRegistry {
  private readonly plugins = new Map<string, RenderEnginePlugin>();

  register(plugin: RenderEnginePlugin): this {
    this.plugins.set(plugin.targetId, plugin);
    return this;
  }

  get(targetId: string): RenderEnginePlugin | undefined {
    return this.plugins.get(targetId);
  }

  has(targetId: string): boolean {
    return this.plugins.has(targetId);
  }

  list(): RenderEnginePlugin[] {
    return Array.from(this.plugins.values());
  }

  capabilities(): EngineCapabilities[] {
    return this.list().map((p) => p.capabilities);
  }

  createHost(
    targetId: string,
    opts?: Omit<RenderEngineHostContext, 'registry'>,
  ): StageHost | null {
    const plugin = this.plugins.get(targetId);
    if (!plugin) return null;
    return plugin.createHost({
      registry: this,
      initialPayload: opts?.initialPayload,
      mount: opts?.mount,
    });
  }
}
