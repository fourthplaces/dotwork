// Shared GPU renderer types (`@dotwork/render-host/gpu`) used by both `@dotwork/player`
// and Dotwork Studio's `dotwork/skin` host.

import type { ModuleManifest, RenderDocument } from '../runtime/types.ts';

/** Backing pixel size and display density for one rendered frame. */
export interface FrameSize {
  width: number;
  height: number;
  dpr: number;
  mmPerPx: number | null;
}

/** Live media that can be uploaded to a GPU texture slot. */
export type LiveMedia = TexImageSource;

const staticMediaSet = new WeakSet<object>();

/** Marks a canvas-backed `LiveMedia` source as immutable so GPU renderers upload it once instead of every frame. */
export function markStaticMedia<T extends LiveMedia>(media: T): T {
  if (media && typeof media === 'object') staticMediaSet.add(media);
  return media;
}

/** Returns `true` when `media` was explicitly marked as a one-shot static texture source. */
export function isStaticMedia(media: LiveMedia): boolean {
  return Boolean(media && typeof media === 'object' && staticMediaSet.has(media));
}

/** Minimal structural shape of a `.dotwork` bundle consumed by `buildGraph` and `WebGpuRenderer`. */
export interface GpuBundleLike {
  skin: {
    document: RenderDocument;
    modules?: Record<string, ModuleManifest>;
    slots?: Array<{
      id: string;
      target?: { node: string; port: string } | null;
      [key: string]: unknown;
    }>;
    recipe?: {
      passes?: Array<{
        id: string;
        feedback?: boolean;
        output?: {
          scale?: number;
          format?: string;
        };
      }>;
    };
    [key: string]: unknown;
  };
  baked?: {
    shaders?: Record<
      string,
      {
        targets?: {
          glsl_es300?: string;
          wgsl?: string;
          msl?: string;
          metal_msl?: string;
        };
      }
    >;
    [key: string]: unknown;
  };
}

export type GpuErrorCode =
  | 'invalid-bundle'
  | 'webgl-unavailable'
  | 'engine'
  | 'float-rt-unavailable'
  | 'webgl2-init'
  | 'invalid-pass-config'
  | 'texture-too-large'
  | 'shader-compile'
  | 'shader-link';

export class GpuRendererError extends Error {
  readonly code: GpuErrorCode;

  constructor(code: GpuErrorCode, message: string, cause?: unknown) {
    super(message, cause !== undefined ? { cause } : undefined);
    this.name = 'GpuRendererError';
    this.code = code;
  }
}

export type PassSource =
  | { node: string }
  | { slot: string }
  | { feedback: true }
  | { blank: 'white' | 'clear' };

export interface PassNode {
  id: string;
  glsl: string;
  feedback: boolean;
  scale: number;
  float: boolean;
  inputs: Array<{ unit: number; source: PassSource }>;
}

export interface PassGraph {
  nodes: PassNode[];
  output: string;
  stateful: boolean;
}

export interface GraphRendererOptions {
  directCanvas?: HTMLCanvasElement | null;
  transparent?: boolean;
  /** Keep the drawing buffer intact for Studio `captureFrame` / `toDataURL()` calls. */
  preserveDrawingBuffer?: boolean;
}
