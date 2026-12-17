// Paperclip `target html` IR & Patch types (1:1 mirror of `libs/rust/paperclip-html`).
// Strictly scoped to `@dotwork/html-host` — NEVER leaked into `@dotwork/stage-protocol`.

import type { BindingSource, VariantPin } from '@dotwork/stage-protocol';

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
  layer?: string;
  startingStyle?: boolean;
  positionTry?: string;
  declarations: Array<[string, string]>;
};

export type HtmlComponentRefMeta = {
  file: string;
  name: string;
};

export type HtmlSlotState = 'filled' | 'fallback' | 'empty' | 'unrendered';

export type HtmlNode =
  | {
      kind: 'element';
      sourceId: string;
      virtId?: string;
      sourceFile?: string;
      instancePath?: string[];
      componentRef?: HtmlComponentRefMeta;
      tag: string;
      className: string;
      name?: string;
      attrs?: Record<string, string>;
      children?: HtmlNode[];
    }
  | {
      kind: 'text';
      sourceId: string;
      virtId?: string;
      sourceFile?: string;
      instancePath?: string[];
      value: string;
      propName?: string;
      className?: string;
    }
  | {
      kind: 'slotStart';
      virtId: string;
      sourceId?: string;
      name: string;
      ownerVirtId?: string;
      state: HtmlSlotState;
    }
  | {
      kind: 'slotEnd';
      virtId: string;
      name: string;
    }
  | {
      kind: 'mountedTarget';
      virtId?: string;
      sourceId: string;
      target: string;
      componentName: string;
      sourceFile: string;
      className: string;
      params?: Record<string, unknown>;
      bindings?: Record<string, BindingSource>;
      pins?: Record<string, VariantPin>;
      variants?: Record<string, boolean>;
      children?: HtmlNode[];
    };

export type HtmlLoweredScript = {
  src: string;
  target: string;
  name?: string;
};

export type HtmlLoweredComponent = {
  name: string;
  isPublic: boolean;
  variants: Array<Record<string, unknown>>;
  blendDrivenVariants?: string[];
  scripts?: HtmlLoweredScript[];
  frame?: HtmlFrameBounds;
  root: HtmlNode;
  rootClass: string;
};

export type HtmlCompiledTimelineStop = {
  id: string;
  label: string;
  percent: number;
  timeSeconds: number;
  state: string;
};

export type HtmlCompiledTimelineKeyframe = {
  id: string;
  nodeId: string;
  timeSeconds: number;
  properties: string[];
  easing?: string;
};

export type HtmlCompiledTimeline = {
  id: string;
  name?: string;
  componentName: string;
  rootClass: string;
  driver: string;
  durationSeconds: number;
  loopMode: 'once' | 'loop' | 'pingpong' | string;
  easing: string;
  whenVariant?: string;
  keyframeNames: string[];
  stops: HtmlCompiledTimelineStop[];
  keyframes: HtmlCompiledTimelineKeyframe[];
};

export type HtmlCompiledFont = {
  stylesheet?: string;
  family?: string;
  src?: string;
  format?: string;
  weight?: string;
  style?: string;
  display?: string;
  unicodeRange?: string;
  cssRule?: string;
};

export type HtmlCssOutput = {
  fonts?: HtmlCompiledFont[];
  globalStyles?: string[];
  components: HtmlLoweredComponent[];
  frames: Array<[HtmlFrameBounds | null, HtmlNode]>;
  rules: HtmlCssRule[];
  keyframes: string[];
  timelines?: HtmlCompiledTimeline[];
  css?: string;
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
      virtId?: string;
      frame: number;
      path: number[];
      params: Record<string, unknown>;
      bindings?: Record<string, BindingSource>;
      pins?: Record<string, VariantPin>;
      variants: Record<string, boolean>;
    };
