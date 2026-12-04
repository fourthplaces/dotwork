// Canonical TypeScript wire types matching Rust `rm_schema`, `rm_eval`, `rm_studio`, and `rm_bridge`.

export type EngineTarget =
  | { backend: 'wgsl'; entry: string; libs?: string[] }
  | { backend: 'webgl2'; entry?: string; libs?: string[] }
  | { backend: 'web'; entry: string; spices?: string[] }
  | { backend: 'metal'; entry: string; spices?: string[] }
  | { backend: 'plugin'; runtime: string }
  | { backend: 'unknown' };

export type ParamCost = 'live' | 'rebake' | { custom: string };

export type PressPolicy =
  | { policy: 'fixed' }
  | { policy: 'rollable' }
  | { policy: 'sweet_range'; min: number; max: number }
  | { policy: 'sweet_palette'; colors: string[] }
  | { policy: 'sweet_options'; options: string[] };

export type ParamSpecBase = {
  id: string;
  label?: string;
  help?: string;
  group?: string;
  role?: string;
  unit?: string;
  cost?: ParamCost;
  hidden?: boolean;
  press?: PressPolicy;
};

export type ParamSpec =
  | (ParamSpecBase & { type: 'number'; min?: number; max?: number; step?: number; default: number })
  | (ParamSpecBase & { type: 'bool'; default: boolean })
  | (ParamSpecBase & { type: 'color'; default: string })
  | (ParamSpecBase & { type: 'choice'; options: string[]; default: string })
  | (ParamSpecBase & { type: 'seed'; default: string })
  | (ParamSpecBase & { type: 'vec2'; default: [number, number] })
  | (ParamSpecBase & { type: 'vec3'; default: [number, number, number] })
  | (ParamSpecBase & {
      type: 'camera3d';
      default: {
        yaw_deg: number;
        pitch_deg: number;
        distance: number;
        fov_deg: number;
        target: [number, number, number];
      };
    });

export interface PresetSpec {
  label?: string;
  values: Record<string, unknown>;
}

export interface ModuleManifest {
  schema: string;
  id: string;
  name: string;
  description?: string;
  temporal: 'clockless' | 'continuous' | 'stepped';
  targets: EngineTarget[];
  inputs?: Array<{ id: string; label?: string; required?: boolean; port?: string; kind?: string }>;
  outputs?: Array<{ id: string; label?: string; port?: string }>;
  params: ParamSpec[];
  presets: Record<string, PresetSpec>;
  states?: Array<{ id: string; layer?: string; values: Record<string, unknown> }>;
  transitions?: Array<{ from: string; to: string; layer?: string; when?: string; duration?: number; curve?: string }>;
  layers?: Array<{
    id: string;
    dials?: string[];
    params?: string[];
    initial?: string;
    blend?: { input: string; stops: Array<{ at: number; state: string } | [number, string]> };
  }>;
  stages?: string[];
  extra?: Record<string, unknown>;
}

export type ParamValue =
  | { kind: 'float'; value: number }
  | { kind: 'bool'; value: boolean }
  | { kind: 'color'; value: string }
  | { kind: 'choice'; value: string }
  | { kind: 'seed'; value: string }
  | { kind: 'vec2'; value: [number, number] }
  | { kind: 'vec3'; value: [number, number, number] }
  | { kind: 'camera3d'; value: Record<string, unknown> };

export interface PackedField {
  param: string;
  offset: number;
  width: number;
}

export interface PackedDials {
  floats: number[];
  layout: PackedField[];
}

export type SlotInputValue =
  | { kind: 'text'; text: string }
  | { kind: 'asset'; hash: string }
  | { kind: 'json'; data: unknown }
  | { kind: 'clear' };

export interface FrameUniforms {
  width: number;
  height: number;
  backing_scale: number;
  mm_per_px: number | null;
  transition_secs: number;
  cue_secs: number;
  cue_remaining_secs: number | null;
  ambient_secs: number;
  since_last_input_secs: number;
  calm: boolean;
}

export interface EvaluatedPass {
  node_id: string;
  module_id: string;
  values: Record<string, ParamValue>;
  packed: PackedDials;
  layers: Record<string, { state: string | null; progress: number }>;
  resolved_slots: Record<string, SlotInputValue>;
  needs_prepare: boolean;
}

export interface RenderPlanTransition {
  from_scene: string;
  to_scene: string;
  mode: string;
  progress: number;
  settle_tail_secs?: number;
  from_passes?: EvaluatedPass[];
  to_passes?: EvaluatedPass[];
}

export interface RenderPlan {
  document_revision: number;
  frame_uniforms: FrameUniforms;
  active_scene: string | null;
  passes: EvaluatedPass[];
  transition?: RenderPlanTransition | null;
  dice_ledger: Record<string, Record<string, { param: string; value: ParamValue; explored_outside_sweet: boolean }>>;
  schedule: { schedule: 'idle' } | { schedule: 'animate'; reason: string };
}

export interface CompiledShaderBundle {
  targets: {
    glsl_es300?: string;
    metal_msl?: string;
    wgsl?: string;
  };
  entry_points: string[];
}

export type SlotKind = 'text' | 'image' | 'mask' | 'mesh' | 'unknown';

export interface PublicInterface {
  params: Array<{ id: string; label?: string; target: { node: string; param: string } }>;
  roles: Array<{ role: string; targets: Array<{ node: string; param: string }> }>;
  slots: Array<{ id: string; label?: string; kind: SlotKind; target: { node: string; port: string } }>;
  cues: Array<{ id: string; label?: string }>;
  drivers: Array<{ id: string; label?: string; kind: string }>;
}

export interface GraphNode {
  id: string;
  module: string;
  label?: string;
  params: Record<string, unknown>;
  preset?: string | null;
}

export interface RenderDocument {
  schema: string;
  id: string;
  nodes: GraphNode[];
  edges: unknown[];
  output: { node: string; port: string };
  interface: PublicInterface;
  scenes: unknown[];
  cues: Array<{ id: string; label?: string; action: Record<string, unknown> }>;
  drivers: unknown[];
}

export interface SketchMark {
  id: string;
  label?: string | null;
  geometry:
    | { kind: 'stroke'; points: Array<[number, number]> }
    | { kind: 'directed_path'; points: Array<[number, number]> }
    | { kind: 'swirl'; center: [number, number]; radius: number; turns: number }
    | { kind: 'region'; bounds: [number, number, number, number] }
    | { kind: 'point'; pos: [number, number] };
  attrs?: Record<string, unknown>;
}

export interface ReadingBinding {
  id: string;
  mark_id: string;
  projection:
    | { projection: 'start_end_vec2_to_param'; target: { node: string; param: string } }
    | { projection: 'bounds_center_to_param'; target: { node: string; param: string } }
    | { projection: 'length_to_scalar'; target: { node: string; param: string }; scale: number };
}

export interface AnnotationMessage {
  id: string;
  author: string;
  origin: 'human' | 'ai' | 'remote' | 'system_cache';
  body: string;
}

export interface Annotation {
  id: string;
  anchor:
    | { anchor: 'rect'; bounds: [number, number, number, number] }
    | { anchor: 'point'; pos: [number, number] }
    | { anchor: 'node'; node: string }
    | { anchor: 'mark'; mark: string };
  messages: AnnotationMessage[];
  verdict?: string | null;
}

export interface Candidate {
  id: string;
  label: string;
  origin: 'human' | 'ai' | 'remote' | 'system_cache';
  note?: string | null;
  patches: Record<string, unknown>;
  explored_outside_sweet: boolean;
}

export interface StudioDocument {
  revision: number;
  published: RenderDocument;
  sketch_marks?: Record<string, SketchMark>;
  annotations?: Record<string, Annotation>;
  readings?: Record<string, ReadingBinding>;
  candidates?: Record<string, Candidate>;
  locked_params: Array<{ node: string; param: string }>;
}

export interface BundledAsset {
  mime_type: string;
  data_base64: string;
}

export interface PublishedBundle {
  schema: string;
  document: RenderDocument;
  modules: Record<string, ModuleManifest>;
  shaders: Record<string, CompiledShaderBundle>;
  assets: Record<string, BundledAsset>;
  slot_assets?: Record<string, string>;
  poster?: string | null;
}

export type SceneTransitionMode = 'auto' | 'native_engine' | 'cross_dissolve' | 'cut';

export interface CanvasPart {
  id: string;
  label: string;
  at_fraction: number;
}

export interface CanvasTransition {
  duration_secs: number;
  mode: SceneTransitionMode;
  curve?: string | null;
}

export interface SequenceItem {
  canvas_id: string;
  hold_secs: number;
  transition_out: CanvasTransition;
  parts: CanvasPart[];
}

export interface ProjectSequence {
  items: SequenceItem[];
}

export interface ProjectCanvas {
  id: string;
  title: string;
  position: [number, number];
  size: [number, number];
  output_profile?: string | null;
  document: RenderDocument;
}

export interface RenderProject {
  schema: string;
  id: string;
  title: string;
  canvases: ProjectCanvas[];
  sequence?: ProjectSequence | null;
  viewport?: { center: [number, number]; zoom: number } | null;
}

export interface ProjectSnapshot {
  revision: number;
  selected_canvas: string | null;
  canvases?: ProjectCanvas[];
  can_undo: boolean;
  can_redo: boolean;
  project: RenderProject;
}

export interface TimelinePartMarker {
  id: string;
  label: string;
  at_fraction: number;
  at_secs: number;
}

export interface TimelineSegment {
  index: number;
  canvas_id: string;
  title: string;
  start_secs: number;
  hold_end_secs: number;
  transition_end_secs: number;
  parts: TimelinePartMarker[];
}

export type SequenceActive =
  | { phase: 'empty' }
  | {
      phase: 'hold';
      canvas_index: number;
      canvas_id: string;
      local_secs: number;
      remaining_secs: number;
      progress: number;
      active_part: string | null;
    }
  | {
      phase: 'transition';
      from_index: number;
      from_canvas_id: string;
      to_index: number;
      to_canvas_id: string;
      raw_progress: number;
      eased_progress: number;
      duration_secs: number;
      mode: SceneTransitionMode;
    };

export interface SequenceFrame {
  total_secs: number;
  t_secs: number;
  segments: TimelineSegment[];
  active: SequenceActive;
}

export interface RenderFrameInput {
  plan: RenderPlan;
  pass: EvaluatedPass;
  width: number;
  height: number;
  stage?: string;
  source?: HTMLCanvasElement | HTMLImageElement | null;
  mask?: HTMLCanvasElement | HTMLImageElement | null;
  text?: string;
}

/** Optional capability implemented by any engine that supports native canvas-to-canvas transitions (e.g., particle rivers, 3D camera fly). */
export interface EngineTransitionCapability {
  readonly transitionKind: string;
  canTransitionTo(other: CanvasEngine): boolean;
  renderTransition(opts: {
    fromPass: EvaluatedPass;
    toPass: EvaluatedPass;
    otherEngine: CanvasEngine;
    rawProgress: number;
    easedProgress: number;
    durationSecs: number;
    targetCanvas: HTMLCanvasElement;
    width: number;
    height: number;
  }): boolean;
}

export interface CanvasEngine {
  readonly kind: string;
  readonly stages: string[];
  readonly transition?: EngineTransitionCapability;
  render(input: RenderFrameInput): void;
  setSource?(src: HTMLCanvasElement | HTMLImageElement | null): void;
  setMask?(mask: HTMLCanvasElement | HTMLImageElement | null): void;
  trigger?(inputId: string): void;
  dispose?(): void;
}
