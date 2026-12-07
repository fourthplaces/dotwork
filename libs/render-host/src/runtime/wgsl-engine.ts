// Generic WebGL2 runner for ANY write-once WGSL module compiled by `rm_shader` (`naga` GLSL ES 3.00).
// Driven strictly by Rust `FrameUniforms` + `PackedDials` UBOs + standard optional `source` / `mask` textures!

import type { CanvasEngine, RenderFrameInput } from './types.js';
import { createDemoSourceCanvas } from './utils.js';

const FULLSCREEN_VERT = `#version 300 es
precision highp float;
smooth out vec2 _vs2fs_location0;
void main() {
  vec2 pos = vec2((gl_VertexID & 1) * 4 - 1, (gl_VertexID >> 1) * 4 - 1);
  _vs2fs_location0 = vec2(pos.x * 0.5 + 0.5, 0.5 - pos.y * 0.5);
  gl_Position = vec4(pos, 0.0, 1.0);
}`;

function compileShader(gl: WebGL2RenderingContext, type: number, src: string): WebGLShader {
  const shader = gl.createShader(type);
  if (!shader) throw new Error('WebGL2 failed to allocate shader');
  gl.shaderSource(shader, src);
  gl.compileShader(shader);
  if (!gl.getShaderParameter(shader, gl.COMPILE_STATUS)) {
    const log = gl.getShaderInfoLog(shader) ?? 'Shader compile error';
    gl.deleteShader(shader);
    throw new Error(log);
  }
  return shader;
}

function makeTexture(gl: WebGL2RenderingContext, unit: number): WebGLTexture {
  const tex = gl.createTexture();
  if (!tex) throw new Error('WebGL2 failed to allocate texture');
  gl.activeTexture(gl.TEXTURE0 + unit);
  gl.bindTexture(gl.TEXTURE_2D, tex);
  gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_WRAP_S, gl.CLAMP_TO_EDGE);
  gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_WRAP_T, gl.CLAMP_TO_EDGE);
  gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_MIN_FILTER, gl.LINEAR);
  gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_MAG_FILTER, gl.LINEAR);
  return tex;
}

export interface WgslEngineOptions {
  /**
   * When true, renders through a single shared offscreen WebGL2 context pool and blits
   * to the target 2D canvas. Allows mounting 20+ `<render-canvas>` icons/widgets on one
   * page without exhausting browser WebGL2 context limits (~8-16).
   */
  useSharedContext?: boolean;
  /**
   * When true, configures WebGL2 with `alpha: true, premultipliedAlpha: true` and clears
   * transparent `(0, 0, 0, 0)` before drawing so the shader composites cleanly over siblings.
   */
  transparent?: boolean;
}

interface SharedProgramEntry {
  program: WebGLProgram;
  frameIdx: number;
  paramsIdx: number;
  sourceTexLoc: WebGLUniformLocation | null;
  maskTexLoc: WebGLUniformLocation | null;
}

class SharedWgslContextPool {
  readonly canvas: HTMLCanvasElement;
  readonly gl: WebGL2RenderingContext;
  private readonly programs = new Map<string, SharedProgramEntry>();
  private readonly texSource: WebGLTexture;
  private readonly texMask: WebGLTexture;
  private readonly frameUbo: WebGLBuffer | null;
  private readonly paramsUbo: WebGLBuffer | null;
  private readonly frameBuf = new Float32Array(8);
  private readonly whitePixel = new Uint8Array([255, 255, 255, 255]);

  constructor() {
    this.canvas = document.createElement('canvas');
    this.canvas.width = 512;
    this.canvas.height = 512;
    const gl = this.canvas.getContext('webgl2', {
      preserveDrawingBuffer: true,
      antialias: false,
      alpha: true,
      premultipliedAlpha: true,
    });
    if (!gl) throw new Error('Shared WebGL2 context unavailable');
    this.gl = gl;
    this.texSource = makeTexture(gl, 0);
    this.texMask = makeTexture(gl, 1);
    this.frameUbo = gl.createBuffer();
    this.paramsUbo = gl.createBuffer();
  }

  getProgram(glslEs300Source: string): SharedProgramEntry {
    const existing = this.programs.get(glslEs300Source);
    if (existing) return existing;
    const gl = this.gl;
    const program = gl.createProgram();
    if (!program) throw new Error('WebGL2 failed to create shared program');
    const vs = compileShader(gl, gl.VERTEX_SHADER, FULLSCREEN_VERT);
    const fs = compileShader(gl, gl.FRAGMENT_SHADER, glslEs300Source);
    gl.attachShader(program, vs);
    gl.attachShader(program, fs);
    gl.linkProgram(program);
    gl.deleteShader(vs);
    gl.deleteShader(fs);
    if (!gl.getProgramParameter(program, gl.LINK_STATUS)) {
      const log = gl.getProgramInfoLog(program) ?? 'Program link error';
      gl.deleteProgram(program);
      throw new Error(log);
    }
    const frameIdx = gl.getUniformBlockIndex(program, 'FrameUniforms_block_0Fragment');
    const paramsIdx = gl.getUniformBlockIndex(program, 'Params_block_1Fragment');
    if (frameIdx !== gl.INVALID_INDEX) gl.uniformBlockBinding(program, frameIdx, 0);
    if (paramsIdx !== gl.INVALID_INDEX) gl.uniformBlockBinding(program, paramsIdx, 1);
    const entry: SharedProgramEntry = {
      program,
      frameIdx,
      paramsIdx,
      sourceTexLoc: gl.getUniformLocation(program, '_group_0_binding_2_fs'),
      maskTexLoc: gl.getUniformLocation(program, '_group_0_binding_4_fs'),
    };
    this.programs.set(glslEs300Source, entry);
    return entry;
  }

  renderToCanvas(
    targetCanvas: HTMLCanvasElement,
    targetCtx: CanvasRenderingContext2D,
    entry: SharedProgramEntry,
    input: RenderFrameInput,
    sourceImg: HTMLCanvasElement | HTMLImageElement | null,
    maskImg: HTMLCanvasElement | HTMLImageElement | null
  ): void {
    const gl = this.gl;
    const rw = Math.max(1, Math.round(input.width));
    const rh = Math.max(1, Math.round(input.height));
    // Grow the shared offscreen WebGL2 backing buffer monotonically so mixed canvas
    // sizes on a multi-canvas board never trigger per-frame WebGL backbuffer reallocations.
    if (this.canvas.width < rw) this.canvas.width = rw;
    if (this.canvas.height < rh) this.canvas.height = rh;
    if (targetCanvas.width !== rw || targetCanvas.height !== rh) {
      targetCanvas.width = rw;
      targetCanvas.height = rh;
    }

    // WebGL y=0 is bottom-left while 2D drawImage y=0 is top-left; placing the viewport
    // at (0, poolHeight - rh) aligns the rendered pixels cleanly with (0, 0, rw, rh).
    gl.viewport(0, this.canvas.height - rh, rw, rh);
    gl.clearColor(0, 0, 0, 0);
    gl.clear(gl.COLOR_BUFFER_BIT);
    gl.useProgram(entry.program);

    if (entry.sourceTexLoc && sourceImg) {
      gl.activeTexture(gl.TEXTURE0);
      gl.bindTexture(gl.TEXTURE_2D, this.texSource);
      gl.pixelStorei(gl.UNPACK_FLIP_Y_WEBGL, false);
      gl.texImage2D(gl.TEXTURE_2D, 0, gl.RGBA, gl.RGBA, gl.UNSIGNED_BYTE, sourceImg);
      gl.uniform1i(entry.sourceTexLoc, 0);
    }
    if (entry.maskTexLoc) {
      gl.activeTexture(gl.TEXTURE1);
      gl.bindTexture(gl.TEXTURE_2D, this.texMask);
      gl.pixelStorei(gl.UNPACK_FLIP_Y_WEBGL, false);
      if (maskImg) {
        gl.texImage2D(gl.TEXTURE_2D, 0, gl.RGBA, gl.RGBA, gl.UNSIGNED_BYTE, maskImg);
      } else {
        gl.texImage2D(gl.TEXTURE_2D, 0, gl.RGBA, 1, 1, 0, gl.RGBA, gl.UNSIGNED_BYTE, this.whitePixel);
      }
      gl.uniform1i(entry.maskTexLoc, 1);
    }

    const fu = input.plan.frame_uniforms;
    this.frameBuf[0] = rw;
    this.frameBuf[1] = rh;
    this.frameBuf[2] = fu.backing_scale || 1.0;
    this.frameBuf[3] = fu.mm_per_px ?? 0.25;
    this.frameBuf[4] = fu.ambient_secs || 0.0;
    this.frameBuf[5] = fu.cue_secs || 0.0;
    this.frameBuf[6] = fu.transition_secs || 0.0;
    this.frameBuf[7] = fu.calm ? 1.0 : 0.0;

    if (entry.frameIdx !== gl.INVALID_INDEX && this.frameUbo) {
      gl.bindBufferBase(gl.UNIFORM_BUFFER, 0, this.frameUbo);
      gl.bufferData(gl.UNIFORM_BUFFER, this.frameBuf, gl.DYNAMIC_DRAW);
    }

    if (entry.paramsIdx !== gl.INVALID_INDEX && this.paramsUbo) {
      const raw = input.pass.packed?.floats ?? [];
      const paddedLen = Math.max(4, Math.ceil(raw.length / 4) * 4);
      const pArr = new Float32Array(paddedLen);
      pArr.set(raw);
      gl.bindBufferBase(gl.UNIFORM_BUFFER, 1, this.paramsUbo);
      gl.bufferData(gl.UNIFORM_BUFFER, pArr, gl.DYNAMIC_DRAW);
    }

    gl.drawArrays(gl.TRIANGLES, 0, 3);
    targetCtx.clearRect(0, 0, rw, rh);
    targetCtx.drawImage(this.canvas, 0, 0, rw, rh, 0, 0, rw, rh);
  }
}

let sharedPoolSingleton: SharedWgslContextPool | null = null;
function getSharedWgslPool(): SharedWgslContextPool {
  if (!sharedPoolSingleton) {
    sharedPoolSingleton = new SharedWgslContextPool();
  }
  return sharedPoolSingleton;
}

export function createWgslCanvasEngine(
  canvas: HTMLCanvasElement,
  glslEs300Source: string,
  options: WgslEngineOptions = {}
): CanvasEngine {
  if (options.useSharedContext) {
    const ctx2d = canvas.getContext('2d');
    if (!ctx2d) throw new Error('2D target context unavailable for shared WebGL2 pool');
    const pool = getSharedWgslPool();
    const entry = pool.getProgram(glslEs300Source);
    let fallbackSource: HTMLCanvasElement | null = entry.sourceTexLoc
      ? createDemoSourceCanvas(512, 512, 0)
      : null;
    let customSource: HTMLCanvasElement | HTMLImageElement | null = null;
    let customMask: HTMLCanvasElement | HTMLImageElement | null = null;
    let disposed = false;

    return {
      kind: 'wgsl',
      stages: ['final'],
      setSource(src) {
        customSource = src;
      },
      setMask(mask) {
        customMask = mask;
      },
      render(input: RenderFrameInput) {
        if (disposed || input.width <= 0 || input.height <= 0) return;
        pool.renderToCanvas(
          canvas,
          ctx2d,
          entry,
          input,
          input.source ?? customSource ?? fallbackSource,
          input.mask ?? customMask
        );
      },
      dispose() {
        disposed = true;
        fallbackSource = null;
      },
    };
  }

  const gl = canvas.getContext('webgl2', {
    preserveDrawingBuffer: true,
    antialias: false,
    alpha: Boolean(options.transparent),
    premultipliedAlpha: Boolean(options.transparent),
  });
  if (!gl) throw new Error('WebGL2 unavailable');

  const program = gl.createProgram();
  if (!program) throw new Error('WebGL2 failed to create program');
  const vs = compileShader(gl, gl.VERTEX_SHADER, FULLSCREEN_VERT);
  const fs = compileShader(gl, gl.FRAGMENT_SHADER, glslEs300Source);
  gl.attachShader(program, vs);
  gl.attachShader(program, fs);
  gl.linkProgram(program);
  if (!gl.getProgramParameter(program, gl.LINK_STATUS)) {
    const log = gl.getProgramInfoLog(program) ?? 'Program link error';
    gl.deleteProgram(program);
    throw new Error(log);
  }

  const frameIdx = gl.getUniformBlockIndex(program, 'FrameUniforms_block_0Fragment');
  const paramsIdx = gl.getUniformBlockIndex(program, 'Params_block_1Fragment');
  if (frameIdx !== gl.INVALID_INDEX) gl.uniformBlockBinding(program, frameIdx, 0);
  if (paramsIdx !== gl.INVALID_INDEX) gl.uniformBlockBinding(program, paramsIdx, 1);

  // Standard optional WGSL texture inputs emitted by `rm_shader::generate_wgsl_prelude`
  const sourceTexLoc = gl.getUniformLocation(program, '_group_0_binding_2_fs');
  const maskTexLoc = gl.getUniformLocation(program, '_group_0_binding_4_fs');
  const texSource = sourceTexLoc ? makeTexture(gl, 0) : null;
  const texMask = maskTexLoc ? makeTexture(gl, 1) : null;

  if (texMask) {
    gl.activeTexture(gl.TEXTURE1);
    gl.bindTexture(gl.TEXTURE_2D, texMask);
    gl.texImage2D(
      gl.TEXTURE_2D,
      0,
      gl.RGBA,
      1,
      1,
      0,
      gl.RGBA,
      gl.UNSIGNED_BYTE,
      new Uint8Array([255, 255, 255, 255])
    );
  }

  const frameUbo = gl.createBuffer();
  const paramsUbo = gl.createBuffer();
  const frameBuf = new Float32Array(8);
  let fallbackSource: HTMLCanvasElement | null = texSource ? createDemoSourceCanvas(512, 512, 0) : null;
  let customSource: HTMLCanvasElement | HTMLImageElement | null = null;
  let customMask: HTMLCanvasElement | HTMLImageElement | null = null;
  let lastMaskRef: HTMLCanvasElement | HTMLImageElement | null = null;
  let disposed = false;

  const upload = (tex: WebGLTexture, unit: number, img: HTMLCanvasElement | HTMLImageElement) => {
    gl.activeTexture(gl.TEXTURE0 + unit);
    gl.bindTexture(gl.TEXTURE_2D, tex);
    gl.pixelStorei(gl.UNPACK_FLIP_Y_WEBGL, false);
    gl.texImage2D(gl.TEXTURE_2D, 0, gl.RGBA, gl.RGBA, gl.UNSIGNED_BYTE, img);
  };

  return {
    kind: 'wgsl',
    stages: ['final'],
    setSource(src) {
      customSource = src;
    },
    setMask(mask) {
      customMask = mask;
      lastMaskRef = null;
    },
    render({ plan, pass, width, height, source, mask }: RenderFrameInput) {
      if (disposed || width <= 0 || height <= 0) return;
      const rw = Math.round(width);
      const rh = Math.round(height);
      if (canvas.width !== rw || canvas.height !== rh) {
        canvas.width = rw;
        canvas.height = rh;
      }
      gl.viewport(0, 0, canvas.width, canvas.height);
      gl.useProgram(program);

      if (texSource && sourceTexLoc) {
        const srcImg = source ?? customSource ?? fallbackSource;
        if (srcImg) upload(texSource, 0, srcImg);
        gl.uniform1i(sourceTexLoc, 0);
      }
      if (texMask && maskTexLoc) {
        const mImg = mask ?? customMask;
        if (mImg && mImg !== lastMaskRef) {
          upload(texMask, 1, mImg);
          lastMaskRef = mImg;
        }
        gl.uniform1i(maskTexLoc, 1);
      }

      const fu = plan.frame_uniforms;
      frameBuf[0] = canvas.width;
      frameBuf[1] = canvas.height;
      frameBuf[2] = fu.backing_scale || 1.0;
      frameBuf[3] = fu.mm_per_px ?? 0.25;
      frameBuf[4] = fu.ambient_secs || 0.0;
      frameBuf[5] = fu.cue_secs || 0.0;
      frameBuf[6] = fu.transition_secs || 0.0;
      frameBuf[7] = fu.calm ? 1.0 : 0.0;

      if (frameIdx !== gl.INVALID_INDEX && frameUbo) {
        gl.bindBufferBase(gl.UNIFORM_BUFFER, 0, frameUbo);
        gl.bufferData(gl.UNIFORM_BUFFER, frameBuf, gl.DYNAMIC_DRAW);
      }

      if (paramsIdx !== gl.INVALID_INDEX && paramsUbo) {
        const raw = pass.packed?.floats ?? [];
        const paddedLen = Math.max(4, Math.ceil(raw.length / 4) * 4);
        const pArr = new Float32Array(paddedLen);
        pArr.set(raw);
        gl.bindBufferBase(gl.UNIFORM_BUFFER, 1, paramsUbo);
        gl.bufferData(gl.UNIFORM_BUFFER, pArr, gl.DYNAMIC_DRAW);
      }

      gl.drawArrays(gl.TRIANGLES, 0, 3);
    },
    dispose() {
      if (disposed) return;
      disposed = true;
      if (texSource) gl.deleteTexture(texSource);
      if (texMask) gl.deleteTexture(texMask);
      if (frameUbo) gl.deleteBuffer(frameUbo);
      if (paramsUbo) gl.deleteBuffer(paramsUbo);
      gl.deleteShader(vs);
      gl.deleteShader(fs);
      gl.deleteProgram(program);
      fallbackSource = null;
    },
  };
}
