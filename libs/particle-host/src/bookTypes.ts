// Brushwork-specific Book IR wire types (`BookDocument`, `BookScene`, `BookHold`, `BookBackplate`,
// `BookCue`, `BookDriverSpec`, etc.).
//
// Owned exclusively by `@dotwork/particle-host` so `@dotwork/stage-protocol` remains 100%
// engine-agnostic (matching how HTML IR types live exclusively inside `@dotwork/html-host`).

import type { Box } from '@dotwork/stage-protocol';

export type BookEntity = Record<string, unknown>;

export type RenderedEntity = {
  id: string;
  name: string;
  color: string;
  dots: number;
  indent: number;
  parentId?: string | null;
  hasChildren?: boolean;
  bodyShape: string | null;
  at: [number, number];
  size: number;
  isBackdrop: boolean;
  renderMode?: 'plane' | 'particles' | 'primitive';
  role?: string;
  depth?: number;
  /** Normalized bounding box [0..1] in stage space. */
  normRect: Box;
};

export type BookHold = {
  at?: [number, number];
  size?: number;
  on?: string;
  children?: Record<string, BookHold>;
  palette?: Record<string, unknown> | string[];
  [key: string]: unknown;
};

export type BookScene = {
  name?: string;
  holds?: Record<string, BookHold>;
  [key: string]: unknown;
};

export type BookBackplate = {
  id: string;
  label?: string;
  role?: string;
  imageUrl?: string;
  color?: string;
  /** Pre-decoded RGBA8 pixels (length = width * height * 4) for instant WebGL upload in Worker or Main host. */
  pixels?: Uint8Array;
  width?: number;
  height?: number;
  depth: number;
  size: number;
  parallax?: [number, number];
  parallaxDuration?: number;
  drift?: [number, number];
  wrap?: boolean;
  opacity?: number;
  visible?: boolean;
  bbox?: [number, number, number, number];
};

export type BookDriverTarget =
  | {
      kind: 'look';
      key: string;
      from: number;
      to: number;
      curve?: 'linear' | 'smooth' | 'easeIn' | 'easeOut';
    }
  | {
      kind: 'entity';
      entityId: string;
      prop: 'x' | 'y' | 'z' | 'scale' | 'opacity';
      from: number;
      to: number;
      curve?: 'linear' | 'smooth' | 'easeIn' | 'easeOut';
    }
  | {
      kind: 'time';
      maxTicks?: number;
    };

export type BookDriverSpec = {
  label?: string;
  kind?: 'number' | 'boolean';
  default?: number;
  min?: number;
  max?: number;
  bindings?: BookDriverTarget[];
};

export type BookCue = {
  label?: string;
  /** Optional scene target (name or 0-based index) to transition into. */
  scene?: string | number;
  /** Optional partial hold overrides applied smoothly via `book.state()` + `show.tap()`. */
  holds?: Record<string, Partial<BookHold>>;
  /** Optional base scene name or index when applying a partial `holds` patch (defaults to current scene). */
  after?: string | number;
  /** Optional named transition manner (from `book.changes`) or duration override. */
  manner?: string;
  durationSecs?: number;
  /** Optional look overrides applied when this cue fires. */
  look?: Record<string, unknown>;
};

export type BookEntityDescriptor = {
  /** Canonical Paperclip `@id` / entity key. */
  id: string;
  /** Human-readable spoken/display label. */
  label: string;
  /** Named painting sub-parts (e.g. `["body", "left_wing", "right_wing"]`). */
  parts: string[];
  /** Authored form names on this entity. */
  forms: string[];
  /** Scene names where this entity appears. */
  scenes: string[];
};

export type BookInterfaceSnapshot = {
  title: string;
  entities: BookEntityDescriptor[];
  scenes: { id: string; index: number; label: string; entityIds: string[] }[];
  manners: string[];
  knobs: { id: string; label: string; group: 'look'; min: number; max: number; value: number }[];
  drivers: { id: string; label: string; value: number; min: number; max: number; bindings: BookDriverTarget[] }[];
  cues: { id: string; label: string; scene?: string | number; manner?: string }[];
};

export type StyleKnobs = {
  density: number;
  fat: number;
  soft: number;
  glow: number;
  vivid: number;
  flow: number;
};

export const DEFAULT_STYLE_KNOBS: StyleKnobs = {
  density: 1,
  fat: 1,
  soft: 1,
  glow: 1,
  vivid: 1,
  flow: 1,
};

export type RenderStyle = {
  look: string;
  knobs: StyleKnobs;
  overrides?: Record<string, unknown>;
};

export type BookDocument = {
  name?: string;
  palette?: Record<string, unknown>;
  entities: Record<string, BookEntity>;
  scenes: BookScene[];
  backplates?: BookBackplate[];
  cues?: Record<string, BookCue>;
  drivers?: Record<string, BookDriverSpec>;
  [key: string]: unknown;
};
