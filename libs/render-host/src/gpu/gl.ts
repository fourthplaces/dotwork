// Shared multi-pass WebGL2 renderer (`@dotwork/render-host/gpu`):
// Used identically by `@dotwork/player` and Dotwork Studio's `dotwork/skin` host.
//
// Host contract (`dotwork-compiler` `wgsl_layout.rs`): uniform block `FrameUniforms_block_0Fragment`
// at point 0 (canonical 48-byte frame; legacy 32-byte block reads its prefix),
// `Params_block_1Fragment` at point 1 (the pass's packed floats), texture slot k at unit k as
// `_group_0_binding_<2+2k>_fs`.

import {
  ARTWORK_STATUS,
  type ArtworkFramePlan,
  type EvaluatedPass,
  type ModuleManifest,
  type RenderPlan,
} from '../playerWasm.ts';
import {
  GpuRendererError,
  isStaticMedia,
  type FrameSize,
  type GpuBundleLike,
  type GraphRendererOptions,
  type LiveMedia,
  type PassGraph,
  type PassNode,
  type PassSource,
} from './types.ts';

const roleOf = (input: { kind?: string; type?: string; port?: string }) => {
  const k = input.kind ?? input.type;
  return k === 'image' || k === 'mask' || k === 'surface' || k === 'video'
    ? k
    : k === undefined && input.port === 'surface'
      ? 'surface'
      : null;
};

/** The pass graph of a compiled shader skin, or `null` when a node lacks `glsl_es300`. */
export function buildGraph(b: GpuBundleLike): PassGraph | null {
  const doc = b.skin.document;
  const modules = b.skin.modules ?? {};
  const shaders = b.baked?.shaders ?? {};
  const recipe = new Map((b.skin.recipe?.passes ?? []).map((p) => [p.id, p]));
  const edges = (
    (doc.edges ?? []) as Array<{ from?: { node: string; port?: string }; to?: { node: string; port?: string } }>
  ).filter((e) => e.from && e.to);
  const mediaSlots = [
    ...(b.skin.slots ?? [])
      .filter((s) => s.target)
      .map((s) => ({ id: s.id, node: s.target!.node, port: s.target!.port })),
    ...(doc.interface?.slots ?? []).map((s) => ({ id: s.id, node: s.target.node, port: s.target.port })),
  ];

  // Only what the output depends on, upstream first.
  const needed = new Set<string>();
  const visit = (id: string) => {
    if (needed.has(id)) return;
    needed.add(id);
    for (const e of edges) if (e.to!.node === id && e.from!.node !== id) visit(e.from!.node);
  };
  visit(doc.output.node);
  const order: string[] = [];
  const state = new Map<string, number>();
  const topo = (id: string) => {
    if (state.get(id) === 2) return;
    if (state.get(id) === 1) {
      throw new GpuRendererError('invalid-bundle', `The skin's passes loop through "${id}".`);
    }
    state.set(id, 1);
    for (const e of edges) {
      if (e.to!.node === id && e.from!.node !== id && needed.has(e.from!.node)) topo(e.from!.node);
    }
    state.set(id, 2);
    order.push(id);
  };
  for (const id of needed) topo(id);

  const nodes: PassNode[] = [];
  for (const id of order) {
    const node = doc.nodes.find((n) => n.id === id);
    if (!node) {
      throw new GpuRendererError('invalid-bundle', `The skin's output needs node "${id}", which isn't in it.`);
    }
    const module = modules[node.module] as ModuleManifest | undefined;
    const glsl = shaders[node.module]?.targets?.glsl_es300;
    if (typeof glsl !== 'string' || !module) return null;
    const pass = recipe.get(id);
    const feedback = pass?.feedback === true || module.extra?.feedback === true;
    const inputs: PassNode['inputs'] = [];
    let next = 2;
    for (const input of module.inputs ?? []) {
      const role = roleOf(input);
      if (!role) continue;
      const taken = (k: number) => inputs.some((i) => i.unit === k);
      const unit = role === 'image' && !taken(0) ? 0 : role === 'mask' && !taken(1) ? 1 : next++;
      const port = input.port ?? input.id;
      const edge = edges.find((e) => e.to!.node === id && (e.to!.port === port || e.to!.port === input.id));
      const slot = mediaSlots.find((s) => s.node === id && (s.port === port || s.port === input.id));
      inputs.push({
        unit,
        source: edge
          ? { node: edge.from!.node }
          : slot
            ? { slot: slot.id }
            : { blank: role === 'mask' ? 'white' : 'clear' },
      });
    }
    if (feedback) inputs.push({ unit: next, source: { feedback: true } });
    nodes.push({
      id,
      glsl,
      feedback,
      scale: typeof pass?.output?.scale === 'number' && pass.output.scale > 0 ? pass.output.scale : 1,
      float: /float/.test(pass?.output?.format ?? ''),
      inputs,
    });
  }
  return { nodes, output: doc.output.node, stateful: nodes.some((n) => n.feedback) };
}

/**
 * Convenience builder for single-module Studio previews: constructs a single-pass `PassGraph`
 * directly from a `ModuleManifest` + compiled `glsl_es300` shader without needing a full bundle.
 */
export function buildGraphFromModule(
  manifest: ModuleManifest,
  glsl: string,
  opts?: { nodeId?: string; feedback?: boolean; scale?: number; float?: boolean },
): PassGraph {
  const nodeId = opts?.nodeId ?? 'main';
  const feedback = opts?.feedback ?? manifest.extra?.feedback === true;
  const inputs: PassNode['inputs'] = [];
  let next = 2;
  for (const input of manifest.inputs ?? []) {
    const role = roleOf(input as { kind?: string; type?: string; port?: string });
    if (!role) continue;
    const taken = (k: number) => inputs.some((i) => i.unit === k);
    const unit = role === 'image' && !taken(0) ? 0 : role === 'mask' && !taken(1) ? 1 : next++;
    inputs.push({
      unit,
      source: { slot: input.id },
    });
  }
  if (feedback) inputs.push({ unit: next, source: { feedback: true } });
  return {
    nodes: [
      {
        id: nodeId,
        glsl,
        feedback,
        scale: opts?.scale && opts.scale > 0 ? opts.scale : 1,
        float: opts?.float ?? false,
        inputs,
      },
    ],
    output: nodeId,
    stateful: feedback,
  };
}

export const VERT = `#version 300 es
precision highp float;
smooth out vec2 _vs2fs_location0;
void main() {
  vec2 pos = vec2(float((gl_VertexID & 1) * 4 - 1), float(((gl_VertexID >> 1) & 1) * 4 - 1));
  _vs2fs_location0 = vec2(pos.x * 0.5 + 0.5, 0.5 - pos.y * 0.5);
  gl_Position = vec4(pos, 0.0, 1.0);
}`;

interface Program {
  program: WebGLProgram;
  frame: number;
  params: number;
  textures: Map<number, WebGLUniformLocation>;
}

const MAX_CACHED_PROGRAMS = 64;

class GlPool {
  readonly canvas: HTMLCanvasElement | OffscreenCanvas;
  readonly gl: WebGL2RenderingContext;
  readonly programs = new Map<string, Program>();
  readonly frameUbo: WebGLBuffer;
  readonly paramsUbo: WebGLBuffer;
  readonly white: WebGLTexture;
  readonly clear: WebGLTexture;
  readonly floatTargets: boolean;
  generation = 0;
  frameUboAllocated = false;
  paramsUboSize = 0;

  constructor(targetCanvas?: HTMLCanvasElement, transparent = false, preserveDrawingBuffer = false) {
    this.canvas =
      targetCanvas ??
      (typeof OffscreenCanvas !== 'undefined' ? new OffscreenCanvas(256, 256) : document.createElement('canvas'));
    const gl = this.canvas.getContext('webgl2', {
      preserveDrawingBuffer,
      antialias: false,
      depth: false,
      stencil: false,
      alpha: transparent || !targetCanvas,
      premultipliedAlpha: true,
      powerPreference: 'high-performance',
    }) as WebGL2RenderingContext | null;
    if (!gl) {
      throw new GpuRendererError('webgl-unavailable', 'WebGL2 is unavailable, so this shader skin shows its poster.');
    }
    this.gl = gl;
    this.frameUbo = gl.createBuffer()!;
    this.paramsUbo = gl.createBuffer()!;
    this.white = this.pixel([255, 255, 255, 255]);
    this.clear = this.pixel([0, 0, 0, 0]);
    this.floatTargets = !!gl.getExtension('EXT_color_buffer_float');
  }

  private pixel(rgba: number[]): WebGLTexture {
    const gl = this.gl;
    const tex = gl.createTexture()!;
    gl.bindTexture(gl.TEXTURE_2D, tex);
    gl.texImage2D(gl.TEXTURE_2D, 0, gl.RGBA, 1, 1, 0, gl.RGBA, gl.UNSIGNED_BYTE, new Uint8Array(rgba));
    return tex;
  }

  texture(): WebGLTexture {
    const gl = this.gl;
    const tex = gl.createTexture()!;
    gl.bindTexture(gl.TEXTURE_2D, tex);
    gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_WRAP_S, gl.CLAMP_TO_EDGE);
    gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_WRAP_T, gl.CLAMP_TO_EDGE);
    gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_MIN_FILTER, gl.LINEAR);
    gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_MAG_FILTER, gl.LINEAR);
    return tex;
  }

  program(source: string): Program {
    const cached = this.programs.get(source);
    if (cached) {
      // LRU refresh: move recently used program to the end of Map iteration order.
      this.programs.delete(source);
      this.programs.set(source, cached);
      return cached;
    }
    const gl = this.gl;
    const compile = (type: number, text: string) => {
      const shader = gl.createShader(type)!;
      gl.shaderSource(shader, text);
      gl.compileShader(shader);
      if (!gl.getShaderParameter(shader, gl.COMPILE_STATUS)) {
        const log = gl.getShaderInfoLog(shader);
        gl.deleteShader(shader);
        throw new GpuRendererError('engine', `A pass's shader doesn't compile: ${log}`);
      }
      return shader;
    };
    const program = gl.createProgram()!;
    let vs: WebGLShader | null = null;
    let fs: WebGLShader | null = null;
    try {
      vs = compile(gl.VERTEX_SHADER, VERT);
      fs = compile(gl.FRAGMENT_SHADER, source);
      gl.attachShader(program, vs);
      gl.attachShader(program, fs);
      gl.linkProgram(program);
      gl.deleteShader(vs);
      vs = null;
      gl.deleteShader(fs);
      fs = null;
      if (!gl.getProgramParameter(program, gl.LINK_STATUS)) {
        const log = gl.getProgramInfoLog(program);
        gl.deleteProgram(program);
        throw new GpuRendererError('engine', `A pass's shader doesn't link: ${log}`);
      }
    } catch (err) {
      if (vs) gl.deleteShader(vs);
      if (fs) gl.deleteShader(fs);
      gl.deleteProgram(program);
      throw err;
    }
    const frame = gl.getUniformBlockIndex(program, 'FrameUniforms_block_0Fragment');
    const params = gl.getUniformBlockIndex(program, 'Params_block_1Fragment');
    if (frame !== gl.INVALID_INDEX) gl.uniformBlockBinding(program, frame, 0);
    if (params !== gl.INVALID_INDEX) gl.uniformBlockBinding(program, params, 1);
    const textures = new Map<number, WebGLUniformLocation>();
    for (let k = 0; k < 8; k++) {
      const loc = gl.getUniformLocation(program, `_group_0_binding_${2 + 2 * k}_fs`);
      if (loc) textures.set(k, loc);
    }
    const entry = { program, frame, params, textures };
    if (this.programs.size >= MAX_CACHED_PROGRAMS) {
      const oldestKey = this.programs.keys().next().value;
      if (oldestKey !== undefined) {
        const oldest = this.programs.get(oldestKey);
        this.programs.delete(oldestKey);
        if (oldest) gl.deleteProgram(oldest.program);
      }
    }
    this.programs.set(source, entry);
    return entry;
  }
}

let pool: GlPool | null = null;
let directContexts = 0;
const MAX_DIRECT_CONTEXTS = 4;

function sharedPool(): GlPool {
  if (pool && pool.gl.isContextLost()) {
    const generation = pool.generation + 1;
    pool = null;
    pool = new GlPool();
    pool.generation = generation;
  }
  return (pool ??= new GlPool());
}

/** Whether this page can run shader skins. */
export function hasWebGL2(): boolean {
  try {
    sharedPool();
    return true;
  } catch {
    return false;
  }
}

interface Target {
  tex: [WebGLTexture, WebGLTexture];
  fbo: [WebGLFramebuffer, WebGLFramebuffer];
  width: number;
  height: number;
  read: 0 | 1;
}

interface Media {
  source: LiveMedia | null;
  tex: WebGLTexture | null;
  uploaded: boolean;
}

const isLive = (m: LiveMedia) =>
  !isStaticMedia(m) &&
  ((typeof HTMLVideoElement !== 'undefined' && m instanceof HTMLVideoElement) ||
    (typeof HTMLCanvasElement !== 'undefined' && m instanceof HTMLCanvasElement) ||
    (typeof OffscreenCanvas !== 'undefined' && m instanceof OffscreenCanvas) ||
    (typeof VideoFrame !== 'undefined' && m instanceof VideoFrame));

/** Blend a scene transition's passes per node (packed floats, by progress). */
export function passesOf(plan: RenderPlan): Map<string, EvaluatedPass> {
  const out = new Map(plan.passes.map((p) => [p.node_id, p] as const));
  const t = plan.transition;
  if (t?.from_passes && t.to_passes) {
    for (const to of t.to_passes) {
      const from = t.from_passes.find((p) => p.node_id === to.node_id);
      if (!from) continue;
      const a = from.packed.floats;
      const b = to.packed.floats;
      const floats = b.map((v, i) => (i < a.length ? a[i]! + (v - a[i]!) * t.progress : v));
      out.set(to.node_id, { ...to, packed: { ...to.packed, floats } });
    }
  }
  return out;
}

/**
 * One session's GPU resources: renders directly into its own WebGL2 canvas (zero blit copy) for up
 * to 4 live canvases on a page, falling back seamlessly to the shared WebGL2 pool beyond that.
 */
export class GraphRenderer {
  private targets = new Map<string, Target>();
  private media = new Map<string, Media>();
  private generation = -1;
  private readonly frame = new ArrayBuffer(48);
  private directPool: GlPool | null = null;

  constructor(
    private readonly graph: PassGraph,
    directCanvasOrOptions?: HTMLCanvasElement | GraphRendererOptions | null,
    transparent = false,
  ) {
    const opts: GraphRendererOptions =
      directCanvasOrOptions && typeof directCanvasOrOptions === 'object' && 'directCanvas' in directCanvasOrOptions
        ? directCanvasOrOptions
        : {
            directCanvas: directCanvasOrOptions as HTMLCanvasElement | null | undefined,
            transparent,
            preserveDrawingBuffer: false,
          };
    if (opts.directCanvas && directContexts < MAX_DIRECT_CONTEXTS) {
      try {
        this.directPool = new GlPool(
          opts.directCanvas,
          Boolean(opts.transparent),
          Boolean(opts.preserveDrawingBuffer),
        );
        directContexts++;
        return;
      } catch {
        // Fall through to shared pool if direct context fails.
      }
    }
    sharedPool(); // throws webgl-unavailable now rather than at the first frame
  }

  /** True when rendering directly into the target canvas with zero 2D blit overhead. */
  get isDirect(): boolean {
    return this.directPool !== null;
  }

  private activePool(): GlPool {
    return this.directPool ?? sharedPool();
  }

  setMedia(slot: string, source: LiveMedia | null): void {
    const m = this.media.get(slot);
    if (m) {
      m.source = source;
      m.uploaded = false;
    } else this.media.set(slot, { source, tex: null, uploaded: false });
  }

  /** Whether a slot shows a playing video or live canvas (so frames keep coming). */
  get hasLiveMedia(): boolean {
    for (const m of this.media.values()) if (m.source && isLive(m.source)) return true;
    return false;
  }

  /** Capture the active canvas as a PNG/WebP data URL when backed by an HTMLCanvasElement. */
  captureDataUrl(format: 'png' | 'webp' = 'png'): string | null {
    const canvas = this.activePool().canvas;
    if (typeof HTMLCanvasElement !== 'undefined' && canvas instanceof HTMLCanvasElement) {
      if (canvas.width <= 0 || canvas.height <= 0) return null;
      try {
        return canvas.toDataURL(format === 'webp' ? 'image/webp' : 'image/png');
      } catch {
        return null;
      }
    }
    return null;
  }

  render(
    plan: RenderPlan,
    size: FrameSize,
    frameIndex: number,
    out: CanvasRenderingContext2D | OffscreenCanvasRenderingContext2D | null,
    stopAtPass?: string | null,
  ): void {
    const p = this.activePool();
    const gl = p.gl;
    if (this.generation !== p.generation) {
      this.targets.clear();
      for (const m of this.media.values()) {
        m.tex = null;
        m.uploaded = false;
      }
      this.generation = p.generation;
    }
    const W = Math.max(1, Math.round(size.width));
    const H = Math.max(1, Math.round(size.height));
    if (this.directPool) {
      if (p.canvas.width !== W || p.canvas.height !== H) {
        p.canvas.width = W;
        p.canvas.height = H;
      }
    } else {
      if (p.canvas.width < W) p.canvas.width = W;
      if (p.canvas.height < H) p.canvas.height = H;
    }
    const poolH = p.canvas.height;
    const passes = passesOf(plan);
    const fu = plan.frame_uniforms;
    const f32 = new Float32Array(this.frame);
    const u32 = new Uint32Array(this.frame);
    const effectiveOutput =
      stopAtPass && this.graph.nodes.some((n) => n.id === stopAtPass) ? stopAtPass : this.graph.output;

    for (const node of this.graph.nodes) {
      const pass = passes.get(node.id);
      if (!pass) continue;
      const prog = p.program(node.glsl);
      const isOut = node.id === effectiveOutput;
      const w = Math.max(1, Math.round(W * node.scale));
      const h = Math.max(1, Math.round(H * node.scale));
      const target = isOut && !node.feedback ? null : this.target(p, node, w, h, isOut);
      gl.bindFramebuffer(gl.FRAMEBUFFER, target ? target.fbo[1 - target.read] : null);
      gl.viewport(0, target ? 0 : poolH - h, w, h);
      gl.useProgram(prog.program);

      for (const [unit, loc] of prog.textures) {
        const source = node.inputs.find((i) => i.unit === unit)?.source ?? { blank: 'clear' as const };
        gl.activeTexture(gl.TEXTURE0 + unit);
        gl.bindTexture(gl.TEXTURE_2D, this.textureFor(p, source, node.id));
        gl.uniform1i(loc, unit);
      }

      f32.set([
        w,
        h,
        fu.backing_scale || size.dpr,
        fu.mm_per_px ?? size.mmPerPx ?? 0.25,
        fu.ambient_secs,
        fu.cue_secs,
        fu.transition_secs,
        fu.calm ? 1 : 0,
        w / h,
        1,
      ]);
      u32[10] = frameIndex >>> 0;
      u32[11] = 0;
      if (prog.frame !== gl.INVALID_INDEX) {
        gl.bindBufferBase(gl.UNIFORM_BUFFER, 0, p.frameUbo);
        gl.bufferData(gl.UNIFORM_BUFFER, f32, gl.DYNAMIC_DRAW);
      }
      if (prog.params !== gl.INVALID_INDEX) {
        const raw = pass.packed?.floats ?? [];
        const buf = new Float32Array(Math.max(4, Math.ceil(raw.length / 4) * 4));
        buf.set(raw);
        gl.bindBufferBase(gl.UNIFORM_BUFFER, 1, p.paramsUbo);
        gl.bufferData(gl.UNIFORM_BUFFER, buf, gl.DYNAMIC_DRAW);
      }
      gl.drawArrays(gl.TRIANGLES, 0, 3);

      if (target) {
        target.read = (1 - target.read) as 0 | 1;
        if (isOut) {
          gl.bindFramebuffer(gl.READ_FRAMEBUFFER, target.fbo[target.read]);
          gl.bindFramebuffer(gl.DRAW_FRAMEBUFFER, null);
          gl.blitFramebuffer(0, 0, w, h, 0, poolH - H, W, poolH, gl.COLOR_BUFFER_BIT, gl.LINEAR);
          gl.bindFramebuffer(gl.FRAMEBUFFER, null);
        }
      }
      if (isOut) break;
    }

    if (out) {
      const canvas = out.canvas;
      if (canvas.width !== W || canvas.height !== H) {
        canvas.width = W;
        canvas.height = H;
      }
      out.clearRect(0, 0, W, H);
      out.drawImage(p.canvas, 0, 0, W, H, 0, 0, W, H);
    }
  }

  /**
   * Zero-JSON, zero-allocation hot-path render reading packed uniforms directly from the WASM
   * binary `FrameArena` (`PlayerWasmArtwork.arenaView()`) and uploading via `gl.bufferSubData`.
   */
  renderArena(
    arena: Uint8Array,
    status: Uint32Array,
    plan: ArtworkFramePlan,
    size: FrameSize,
    out: CanvasRenderingContext2D | OffscreenCanvasRenderingContext2D | null,
    stopAtPass?: string | null,
  ): void {
    const p = this.activePool();
    const gl = p.gl;
    if (this.generation !== p.generation) {
      this.targets.clear();
      for (const m of this.media.values()) {
        m.tex = null;
        m.uploaded = false;
      }
      this.generation = p.generation;
    }

    const W = Math.max(1, Math.round(size.width));
    const H = Math.max(1, Math.round(size.height));
    if (this.directPool) {
      if (p.canvas.width !== W || p.canvas.height !== H) {
        p.canvas.width = W;
        p.canvas.height = H;
      }
    } else {
      if (p.canvas.width < W) p.canvas.width = W;
      if (p.canvas.height < H) p.canvas.height = H;
    }
    const poolH = p.canvas.height;
    const effectiveOutput =
      stopAtPass && this.graph.nodes.some((n) => n.id === stopAtPass) ? stopAtPass : this.graph.output;

    for (let idx = 0; idx < plan.passes.length; idx++) {
      const pass = plan.passes[idx]!;
      const node = this.graph.nodes.find((n) => n.id === pass.id || n.id === pass.node);
      if (!node) continue;
      const prog = p.program(node.glsl);
      const isOut = node.id === effectiveOutput;
      const statusBase = idx * ARTWORK_STATUS.stride;
      const w = status[statusBase] || Math.max(1, Math.round(W * node.scale));
      const h = status[statusBase + 1] || Math.max(1, Math.round(H * node.scale));
      const flags = status[statusBase + 2] ?? 0;
      const feedbackClear = (flags & ARTWORK_STATUS.feedbackClear) !== 0;
      const target = isOut && !node.feedback ? null : this.target(p, node, w, h, isOut);
      gl.bindFramebuffer(gl.FRAMEBUFFER, target ? target.fbo[1 - target.read] : null);
      gl.viewport(0, target ? 0 : poolH - h, w, h);
      gl.useProgram(prog.program);

      for (const [unit, loc] of prog.textures) {
        const source = node.inputs.find((i) => i.unit === unit)?.source ?? { blank: 'clear' as const };
        gl.activeTexture(gl.TEXTURE0 + unit);
        gl.bindTexture(gl.TEXTURE_2D, this.textureFor(p, source, node.id, feedbackClear));
        gl.uniform1i(loc, unit);
      }

      if (prog.frame !== gl.INVALID_INDEX) {
        const frameSlice = arena.subarray(pass.frame.offset, pass.frame.offset + pass.frame.size);
        gl.bindBufferBase(gl.UNIFORM_BUFFER, 0, p.frameUbo);
        if (!p.frameUboAllocated) {
          gl.bufferData(gl.UNIFORM_BUFFER, frameSlice, gl.DYNAMIC_DRAW);
          p.frameUboAllocated = true;
        } else {
          gl.bufferSubData(gl.UNIFORM_BUFFER, 0, frameSlice);
        }
      }
      if (prog.params !== gl.INVALID_INDEX && pass.params.size > 0) {
        const paramSlice = arena.subarray(pass.params.offset, pass.params.offset + pass.params.size);
        gl.bindBufferBase(gl.UNIFORM_BUFFER, 1, p.paramsUbo);
        if (p.paramsUboSize < paramSlice.byteLength) {
          gl.bufferData(gl.UNIFORM_BUFFER, paramSlice, gl.DYNAMIC_DRAW);
          p.paramsUboSize = paramSlice.byteLength;
        } else {
          gl.bufferSubData(gl.UNIFORM_BUFFER, 0, paramSlice);
        }
      }
      gl.drawArrays(gl.TRIANGLES, 0, 3);

      if (target) {
        target.read = (1 - target.read) as 0 | 1;
        if (isOut) {
          gl.bindFramebuffer(gl.READ_FRAMEBUFFER, target.fbo[target.read]);
          gl.bindFramebuffer(gl.DRAW_FRAMEBUFFER, null);
          gl.blitFramebuffer(0, 0, w, h, 0, poolH - H, W, poolH, gl.COLOR_BUFFER_BIT, gl.LINEAR);
          gl.bindFramebuffer(gl.FRAMEBUFFER, null);
        }
      }
      if (isOut) break;
    }

    if (out) {
      const canvas = out.canvas;
      if (canvas.width !== W || canvas.height !== H) {
        canvas.width = W;
        canvas.height = H;
      }
      out.clearRect(0, 0, W, H);
      out.drawImage(p.canvas, 0, 0, W, H, 0, 0, W, H);
    }
  }

  private target(p: GlPool, node: PassNode, w: number, h: number, isOut: boolean): Target {
    const gl = p.gl;
    let t = this.targets.get(node.id);
    if (t && t.width === w && t.height === h) return t;
    if (t) this.freeTarget(p, t);
    const float = node.float && p.floatTargets && !isOut;
    const make = () => {
      const tex = p.texture();
      if (float) gl.texImage2D(gl.TEXTURE_2D, 0, gl.RGBA16F, w, h, 0, gl.RGBA, gl.HALF_FLOAT, null);
      else gl.texImage2D(gl.TEXTURE_2D, 0, gl.RGBA, w, h, 0, gl.RGBA, gl.UNSIGNED_BYTE, null);
      const fbo = gl.createFramebuffer()!;
      gl.bindFramebuffer(gl.FRAMEBUFFER, fbo);
      gl.framebufferTexture2D(gl.FRAMEBUFFER, gl.COLOR_ATTACHMENT0, gl.TEXTURE_2D, tex, 0);
      gl.clearColor(0, 0, 0, 0);
      gl.clear(gl.COLOR_BUFFER_BIT);
      return [tex, fbo] as const;
    };
    const a = make();
    const b = make();
    gl.bindFramebuffer(gl.FRAMEBUFFER, null);
    t = { tex: [a[0], b[0]], fbo: [a[1], b[1]], width: w, height: h, read: 0 };
    this.targets.set(node.id, t);
    return t;
  }

  private textureFor(p: GlPool, source: PassSource, self: string, feedbackClear = false): WebGLTexture {
    if ('node' in source) {
      const t = this.targets.get(source.node);
      return t ? t.tex[t.read] : p.clear;
    }
    if ('feedback' in source) {
      if (feedbackClear) return p.clear;
      const t = this.targets.get(self);
      return t ? t.tex[t.read] : p.clear;
    }
    if ('blank' in source) return source.blank === 'white' ? p.white : p.clear;
    const m = this.media.get(source.slot);
    if (!m?.source) return source.slot.includes('mask') ? p.white : p.clear;
    const gl = p.gl;
    const ready = !(
      typeof HTMLVideoElement !== 'undefined' &&
      m.source instanceof HTMLVideoElement &&
      m.source.readyState < 2
    );
    if (ready && (!m.uploaded || isLive(m.source))) {
      m.tex ??= p.texture();
      gl.bindTexture(gl.TEXTURE_2D, m.tex);
      gl.pixelStorei(gl.UNPACK_FLIP_Y_WEBGL, false);
      gl.texImage2D(gl.TEXTURE_2D, 0, gl.RGBA, gl.RGBA, gl.UNSIGNED_BYTE, m.source);
      m.uploaded = true;
    }
    return m.tex ?? p.clear;
  }

  private freeTarget(p: GlPool, t: Target): void {
    for (const tex of t.tex) p.gl.deleteTexture(tex);
    for (const fbo of t.fbo) p.gl.deleteFramebuffer(fbo);
  }

  dispose(): void {
    const p = this.directPool ?? pool;
    if (p && this.generation === p.generation) {
      for (const t of this.targets.values()) this.freeTarget(p, t);
      for (const m of this.media.values()) if (m.tex) p.gl.deleteTexture(m.tex);
    }
    this.targets.clear();
    this.media.clear();
    if (this.directPool) {
      const dp = this.directPool;
      try {
        dp.gl.deleteBuffer(dp.frameUbo);
        dp.gl.deleteBuffer(dp.paramsUbo);
        dp.gl.deleteTexture(dp.white);
        dp.gl.deleteTexture(dp.clear);
        for (const prog of dp.programs.values()) dp.gl.deleteProgram(prog.program);
        dp.programs.clear();
        dp.gl.getExtension('WEBGL_lose_context')?.loseContext();
      } catch {
        // Ignore teardown faults on already-lost contexts
      }
      this.directPool = null;
      directContexts = Math.max(0, directContexts - 1);
    }
  }
}
