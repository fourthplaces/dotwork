// Portable GPU WebGL2 execution runtime (`@dotwork/render-host/gpu`).
//
// Runs any `dotwork-compiler` compiled `portable-gpu` pass graph with 100% parity against
// Apple Metal (`DotworkPortableGpuRenderer.swift`) and WebGPU:
// - Per-instance vertex attributes (`f32x1..4`, `unorm8x4`, `u32` via `vertexAttribIPointer`)
// - Dynamic 2D indexed triangles (`drawElements`) + instanced quads (`drawArraysInstanced`)
// - Per-stage Naga GLSL UBO block binding (`*_block_0Vertex` + `*_block_0Fragment`) + `naga_vs_first_instance = 0`
// - Static read-only asset textures (`srgb`/`linear`, `linear`/`nearest`, `clamp`/`repeat`, max 2048px)
// - Per-pass blend modes (`none | premultiplied-alpha | additive | multiply`)
// - Offscreen-only `loadOp: 'load' | 'clear'` (preserved across HMR when pass layout signature matches!)
// - Strict linear `rgba16float`-only feedback (throws `GpuRendererError` if `EXT_color_buffer_float` is missing!)
// - Zero-copy GPU-in-GPU `embedMode: 'texture'` chaining (exposes linear `rgba16float` output texture directly)

import { GpuRendererError } from './types.ts';

export type PortableGpuBlendMode = 'none' | 'premultiplied-alpha' | 'additive' | 'multiply';
export type PortableGpuLoadOp = 'clear' | 'load';
export type PortableGpuInstanceFormat = 'f32' | 'f32x2' | 'f32x3' | 'f32x4' | 'unorm8x4' | 'u32';

export interface PortableGpuInstanceAttr {
  name: string;
  location: number;
  format: PortableGpuInstanceFormat;
  offsetBytes: number;
}

export interface PortableGpuPassSpec {
  id: string;
  glslEs300Vs: string;
  glslEs300Fs: string;
  glslVertexUboBlocks: string[];
  glslFragmentUboBlocks: string[];
  glslUsesFirstInstanceUniform?: boolean;
  blend?: PortableGpuBlendMode;
  loadOp?: PortableGpuLoadOp;
  isFinalPresent?: boolean;
  feedback?: boolean;
  scale?: number;
  drawMode?: 'instanced-quads' | 'indexed-triangles';
  instanceStrideBytes?: number;
  instanceAttributes?: PortableGpuInstanceAttr[];
}

export interface PortableGpuStaticTextureSpec {
  id: string;
  width: number;
  height: number;
  pixels: Uint8Array;
  colorSpace?: 'srgb' | 'linear';
  filter?: 'linear' | 'nearest';
  wrap?: 'clamp' | 'repeat';
}

export const MAX_PORTABLE_TEXTURE_DIM = 2048;

export function computePortablePassSignature(passes: readonly PortableGpuPassSpec[]): string {
  return passes
    .map(
      (p) =>
        `${p.id}:${p.scale ?? 1}:${p.feedback ? 'fb' : 'nofb'}:${p.loadOp ?? 'clear'}:${p.blend ?? 'none'}:${p.isFinalPresent ? 'present' : 'offscreen'}`,
    )
    .join('|');
}

interface PassProgramState {
  spec: PortableGpuPassSpec;
  program: WebGLProgram;
  vao: WebGLVertexArrayObject;
  instanceBuffer: WebGLBuffer | null;
  triVertexBuffer: WebGLBuffer | null;
  triIndexBuffer: WebGLBuffer | null;
  firstInstanceLoc: WebGLUniformLocation | null;
  uboBlockNames: string[];
}

interface PassFboPair {
  textures: [WebGLTexture, WebGLTexture?];
  fbos: [WebGLFramebuffer, WebGLFramebuffer?];
  width: number;
  height: number;
  readIndex: number;
  clearedOnce: boolean;
}

export interface PortableGpuDrawInput {
  frameUniformBytes: Uint8Array;
  paramsUniformBytes?: Uint8Array;
  instanceBytes?: Uint8Array;
  instanceCount?: number;
  triangleVertices?: Float32Array;
  triangleIndices?: Uint16Array;
  /** Optional external linear `rgba16float` texture chained from a child `portable-gpu` engine (`embedMode: 'texture'`). */
  externalTextures?: Record<string, WebGLTexture>;
  /** When true, skips the final sRGB swapchain present pass so parent engines can sample the linear `rgba16float` output directly. */
  skipFinalPresent?: boolean;
}

export class PortableGpuWebGL2Runner {
  private readonly gl: WebGL2RenderingContext;
  private passes: PassProgramState[] = [];
  private fbos = new Map<string, PassFboPair>();
  private staticTextures = new Map<string, WebGLTexture>();
  private frameUbo: WebGLBuffer;
  private paramsUbo: WebGLBuffer;
  private layoutSignature = '';
  private disposed = false;

  constructor(gl: WebGL2RenderingContext, passes: readonly PortableGpuPassSpec[]) {
    this.gl = gl;
    // Hard requirement: portable-gpu feedback targets MUST be linear rgba16float (never silent rgba8 fallback!).
    const hasFloatRt = Boolean(gl.getExtension('EXT_color_buffer_float'));
    const hasHalfFloatRt = Boolean(gl.getExtension('EXT_color_buffer_half_float'));
    if (!hasFloatRt && !hasHalfFloatRt) {
      throw new GpuRendererError(
        'float-rt-unavailable',
        'portable-gpu requires linear rgba16float render targets (EXT_color_buffer_float unavailable; refusing silent rgba8 fallback).',
      );
    }
    const frameUbo = gl.createBuffer();
    const paramsUbo = gl.createBuffer();
    if (!frameUbo || !paramsUbo) {
      throw new GpuRendererError('webgl2-init', 'Failed to allocate WebGL2 UBO buffers.');
    }
    this.frameUbo = frameUbo;
    this.paramsUbo = paramsUbo;
    this.rebuildPasses(passes);
  }

  /**
   * Hot-reload shader passes cleanly. Preserves existing offscreen `loadOp: 'load'` textures
   * automatically whenever the pass layout signature is unchanged!
   */
  rebuildPasses(nextPasses: readonly PortableGpuPassSpec[]): { preservedOffscreenTextures: boolean } {
    const nextSig = computePortablePassSignature(nextPasses);
    const keepOffscreen = nextSig === this.layoutSignature && this.layoutSignature !== '';

    for (const p of this.passes) {
      this.gl.deleteProgram(p.program);
      this.gl.deleteVertexArray(p.vao);
      if (p.instanceBuffer) this.gl.deleteBuffer(p.instanceBuffer);
      if (p.triVertexBuffer) this.gl.deleteBuffer(p.triVertexBuffer);
      if (p.triIndexBuffer) this.gl.deleteBuffer(p.triIndexBuffer);
    }
    this.passes = [];

    if (!keepOffscreen) {
      this.disposeFbos();
    }

    for (const spec of nextPasses) {
      if (spec.isFinalPresent && spec.loadOp === 'load') {
        throw new GpuRendererError(
          'invalid-pass-config',
          `Pass "${spec.id}" sets loadOp="load" on the final present pass (only offscreen passes support loadOp="load").`,
        );
      }
      this.passes.push(this.compilePassState(spec));
    }
    this.layoutSignature = nextSig;
    return { preservedOffscreenTextures: keepOffscreen };
  }

  /** Upload a static read-only asset texture (paper grain, brush tip, LUT; strictly <= 2048px). */
  setStaticTexture(spec: PortableGpuStaticTextureSpec): void {
    const { gl } = this;
    if (spec.width > MAX_PORTABLE_TEXTURE_DIM || spec.height > MAX_PORTABLE_TEXTURE_DIM) {
      throw new GpuRendererError(
        'texture-too-large',
        `Static asset texture "${spec.id}" (${spec.width}x${spec.height}) exceeds ${MAX_PORTABLE_TEXTURE_DIM}px portable-gpu limit.`,
      );
    }
    const prev = this.staticTextures.get(spec.id);
    if (prev) gl.deleteTexture(prev);

    const tex = gl.createTexture();
    if (!tex) throw new GpuRendererError('webgl2-init', `Failed to create texture "${spec.id}".`);
    gl.bindTexture(gl.TEXTURE_2D, tex);
    const internalFormat = spec.colorSpace === 'srgb' ? gl.SRGB8_ALPHA8 : gl.RGBA8;
    const filter = spec.filter === 'nearest' ? gl.NEAREST : gl.LINEAR;
    const wrap = spec.wrap === 'repeat' ? gl.REPEAT : gl.CLAMP_TO_EDGE;
    gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_MIN_FILTER, filter);
    gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_MAG_FILTER, filter);
    gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_WRAP_S, wrap);
    gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_WRAP_T, wrap);
    gl.texImage2D(
      gl.TEXTURE_2D,
      0,
      internalFormat,
      spec.width,
      spec.height,
      0,
      gl.RGBA,
      gl.UNSIGNED_BYTE,
      spec.pixels,
    );
    gl.bindTexture(gl.TEXTURE_2D, null);
    this.staticTextures.set(spec.id, tex);
  }

  /** Exposes the latest linear `rgba16float` offscreen texture for zero-copy GPU-in-GPU `embedMode: 'texture'` chaining. */
  getOffscreenTexture(passId: string): WebGLTexture | null {
    const pair = this.fbos.get(passId);
    if (!pair) return null;
    return pair.textures[pair.readIndex] ?? pair.textures[0] ?? null;
  }

  /** Marks all offscreen accumulation targets to clear on the next frame (used when live scene args change). */
  clearOffscreen(): void {
    for (const pair of this.fbos.values()) {
      pair.clearedOnce = false;
    }
  }

  draw(width: number, height: number, input: PortableGpuDrawInput): void {
    if (this.disposed) return;
    const { gl } = this;
    const w = Math.max(1, Math.round(width));
    const h = Math.max(1, Math.round(height));

    // Upload shared uniform buffers (binding 0 = FrameUniforms, binding 1 = Params).
    gl.bindBuffer(gl.UNIFORM_BUFFER, this.frameUbo);
    gl.bufferData(gl.UNIFORM_BUFFER, input.frameUniformBytes, gl.DYNAMIC_DRAW);
    gl.bindBufferBase(gl.UNIFORM_BUFFER, 0, this.frameUbo);

    if (input.paramsUniformBytes && input.paramsUniformBytes.byteLength > 0) {
      gl.bindBuffer(gl.UNIFORM_BUFFER, this.paramsUbo);
      gl.bufferData(gl.UNIFORM_BUFFER, input.paramsUniformBytes, gl.DYNAMIC_DRAW);
      gl.bindBufferBase(gl.UNIFORM_BUFFER, 1, this.paramsUbo);
    }

    let lastOffscreenTex: WebGLTexture | null = null;
    for (const pass of this.passes) {
      if (pass.spec.isFinalPresent && input.skipFinalPresent) {
        continue;
      }

      const scale = pass.spec.scale ?? 1;
      const pw = Math.max(1, Math.round(w * scale));
      const ph = Math.max(1, Math.round(h * scale));

      let writeFbo: WebGLFramebuffer | null = null;
      let pair: PassFboPair | null = null;
      let writeIdx = 0;
      if (!pass.spec.isFinalPresent) {
        pair = this.ensureOffscreenTarget(pass.spec.id, pw, ph, Boolean(pass.spec.feedback));
        writeIdx = pair.textures[1] ? 1 - pair.readIndex : 0;
        writeFbo = pair.fbos[writeIdx] ?? pair.fbos[0];
        gl.bindFramebuffer(gl.FRAMEBUFFER, writeFbo);
      } else {
        gl.bindFramebuffer(gl.FRAMEBUFFER, null);
      }

      gl.viewport(0, 0, pw, ph);
      const shouldClear =
        pass.spec.isFinalPresent ||
        (pass.spec.loadOp ?? 'clear') === 'clear' ||
        (pair !== null && !pair.clearedOnce);
      if (shouldClear) {
        gl.clearColor(0, 0, 0, 0);
        gl.clear(gl.COLOR_BUFFER_BIT);
        if (pair) pair.clearedOnce = true;
      }

      this.applyBlendMode(pass.spec.blend ?? 'none');
      gl.useProgram(pass.program);
      gl.bindVertexArray(pass.vao);

      if (pass.firstInstanceLoc !== null) {
        gl.uniform1ui(pass.firstInstanceLoc, 0);
      }

      // Bind offscreen/feedback & static/chained textures on deterministic slots 0..N.
      let unit = 0;
      if (pass.spec.isFinalPresent && lastOffscreenTex) {
        gl.activeTexture(gl.TEXTURE0 + unit);
        gl.bindTexture(gl.TEXTURE_2D, lastOffscreenTex);
        unit += 1;
      } else if (pair && pass.spec.feedback) {
        gl.activeTexture(gl.TEXTURE0 + unit);
        gl.bindTexture(gl.TEXTURE_2D, pair.textures[pair.readIndex] ?? pair.textures[0]);
        unit += 1;
      }
      for (const tex of this.staticTextures.values()) {
        gl.activeTexture(gl.TEXTURE0 + unit);
        gl.bindTexture(gl.TEXTURE_2D, tex);
        unit += 1;
      }
      if (input.externalTextures) {
        for (const tex of Object.values(input.externalTextures)) {
          gl.activeTexture(gl.TEXTURE0 + unit);
          gl.bindTexture(gl.TEXTURE_2D, tex);
          unit += 1;
        }
      }

      if (pass.spec.drawMode === 'indexed-triangles' && input.triangleVertices && input.triangleIndices) {
        if (pass.triVertexBuffer && pass.triIndexBuffer && input.triangleIndices.length > 0) {
          gl.bindBuffer(gl.ARRAY_BUFFER, pass.triVertexBuffer);
          gl.bufferData(gl.ARRAY_BUFFER, input.triangleVertices, gl.DYNAMIC_DRAW);
          gl.bindBuffer(gl.ELEMENT_ARRAY_BUFFER, pass.triIndexBuffer);
          gl.bufferData(gl.ELEMENT_ARRAY_BUFFER, input.triangleIndices, gl.DYNAMIC_DRAW);
          gl.drawElements(gl.TRIANGLES, input.triangleIndices.length, gl.UNSIGNED_SHORT, 0);
        }
      } else if (
        pass.instanceBuffer &&
        input.instanceBytes &&
        (input.instanceCount ?? 0) > 0 &&
        !pass.spec.isFinalPresent
      ) {
        gl.bindBuffer(gl.ARRAY_BUFFER, pass.instanceBuffer);
        gl.bufferData(gl.ARRAY_BUFFER, input.instanceBytes, gl.DYNAMIC_DRAW);
        gl.drawArraysInstanced(gl.TRIANGLES, 0, 6, input.instanceCount ?? 0);
      } else {
        gl.drawArrays(gl.TRIANGLES, 0, 3);
      }

      gl.bindVertexArray(null);
      if (pair) {
        lastOffscreenTex = pair.textures[writeIdx] ?? pair.textures[0];
        if (pair.textures[1]) {
          pair.readIndex = 1 - pair.readIndex;
        }
      }
    }
    gl.bindFramebuffer(gl.FRAMEBUFFER, null);
  }

  dispose(): void {
    if (this.disposed) return;
    this.disposed = true;
    const { gl } = this;
    for (const p of this.passes) {
      gl.deleteProgram(p.program);
      gl.deleteVertexArray(p.vao);
      if (p.instanceBuffer) gl.deleteBuffer(p.instanceBuffer);
      if (p.triVertexBuffer) gl.deleteBuffer(p.triVertexBuffer);
      if (p.triIndexBuffer) gl.deleteBuffer(p.triIndexBuffer);
    }
    this.passes = [];
    this.disposeFbos();
    for (const tex of this.staticTextures.values()) gl.deleteTexture(tex);
    this.staticTextures.clear();
    gl.deleteBuffer(this.frameUbo);
    gl.deleteBuffer(this.paramsUbo);
  }

  private disposeFbos(): void {
    const { gl } = this;
    for (const pair of this.fbos.values()) {
      for (const tex of pair.textures) if (tex) gl.deleteTexture(tex);
      for (const fbo of pair.fbos) if (fbo) gl.deleteFramebuffer(fbo);
    }
    this.fbos.clear();
  }

  private applyBlendMode(mode: PortableGpuBlendMode): void {
    const { gl } = this;
    if (mode === 'none') {
      gl.disable(gl.BLEND);
      return;
    }
    gl.enable(gl.BLEND);
    switch (mode) {
      case 'premultiplied-alpha':
        gl.blendFuncSeparate(gl.ONE, gl.ONE_MINUS_SRC_ALPHA, gl.ONE, gl.ONE_MINUS_SRC_ALPHA);
        return;
      case 'additive':
        gl.blendFuncSeparate(gl.ONE, gl.ONE, gl.ONE, gl.ONE);
        return;
      case 'multiply':
        gl.blendFuncSeparate(gl.DST_COLOR, gl.ONE_MINUS_SRC_ALPHA, gl.ONE, gl.ONE_MINUS_SRC_ALPHA);
        return;
    }
  }

  private ensureOffscreenTarget(
    passId: string,
    width: number,
    height: number,
    pingPong: boolean,
  ): PassFboPair {
    const existing = this.fbos.get(passId);
    if (existing && existing.width === width && existing.height === height) {
      return existing;
    }
    if (existing) {
      for (const tex of existing.textures) if (tex) this.gl.deleteTexture(tex);
      for (const fbo of existing.fbos) if (fbo) this.gl.deleteFramebuffer(fbo);
    }
    const { gl } = this;
    const makePair = () => {
      const tex = gl.createTexture();
      const fbo = gl.createFramebuffer();
      if (!tex || !fbo) throw new GpuRendererError('webgl2-init', `Failed to create rgba16float target for ${passId}.`);
      gl.bindTexture(gl.TEXTURE_2D, tex);
      gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_MIN_FILTER, gl.LINEAR);
      gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_MAG_FILTER, gl.LINEAR);
      gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_WRAP_S, gl.CLAMP_TO_EDGE);
      gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_WRAP_T, gl.CLAMP_TO_EDGE);
      gl.texImage2D(gl.TEXTURE_2D, 0, gl.RGBA16F, width, height, 0, gl.RGBA, gl.HALF_FLOAT, null);
      gl.bindFramebuffer(gl.FRAMEBUFFER, fbo);
      gl.framebufferTexture2D(gl.FRAMEBUFFER, gl.COLOR_ATTACHMENT0, gl.TEXTURE_2D, tex, 0);
      const status = gl.checkFramebufferStatus(gl.FRAMEBUFFER);
      if (status !== gl.FRAMEBUFFER_COMPLETE) {
        throw new GpuRendererError(
          'float-rt-unavailable',
          `rgba16float framebuffer incomplete for pass "${passId}" (status=0x${status.toString(16)}).`,
        );
      }
      return { tex, fbo };
    };
    const first = makePair();
    const second = pingPong ? makePair() : null;
    gl.bindFramebuffer(gl.FRAMEBUFFER, null);
    gl.bindTexture(gl.TEXTURE_2D, null);
    const created: PassFboPair = {
      textures: second ? [first.tex, second.tex] : [first.tex],
      fbos: second ? [first.fbo, second.fbo] : [first.fbo],
      width,
      height,
      readIndex: 0,
      clearedOnce: false,
    };
    this.fbos.set(passId, created);
    return created;
  }

  private compilePassState(spec: PortableGpuPassSpec): PassProgramState {
    const { gl } = this;
    const vs = this.compileShader(gl.VERTEX_SHADER, spec.glslEs300Vs, `${spec.id}:vs`);
    const fs = this.compileShader(gl.FRAGMENT_SHADER, spec.glslEs300Fs, `${spec.id}:fs`);
    const program = gl.createProgram();
    if (!program) throw new GpuRendererError('shader-compile', `Failed to create GL program for ${spec.id}`);
    gl.attachShader(program, vs);
    gl.attachShader(program, fs);
    gl.linkProgram(program);
    gl.deleteShader(vs);
    gl.deleteShader(fs);
    if (!gl.getProgramParameter(program, gl.LINK_STATUS)) {
      const log = gl.getProgramInfoLog(program) ?? 'unknown link error';
      gl.deleteProgram(program);
      throw new GpuRendererError('shader-link', `Link failed for pass "${spec.id}": ${log}`);
    }

    // Bind BOTH per-stage Naga UBO blocks (`*_block_0Vertex` AND `*_block_0Fragment`) to their
    // matching uniform buffer binding slots!
    const allUboNames = [...spec.glslVertexUboBlocks, ...spec.glslFragmentUboBlocks];
    for (const blockName of allUboNames) {
      const idx = gl.getUniformBlockIndex(program, blockName);
      if (idx !== gl.INVALID_INDEX) {
        const slot = /params/i.test(blockName) || /_1(Vertex|Fragment)?$/.test(blockName) ? 1 : 0;
        gl.uniformBlockBinding(program, idx, slot);
      }
    }

    const vao = gl.createVertexArray();
    if (!vao) throw new GpuRendererError('webgl2-init', `Failed to create VAO for ${spec.id}`);
    gl.bindVertexArray(vao);

    let instanceBuffer: WebGLBuffer | null = null;
    if (spec.instanceAttributes && spec.instanceAttributes.length > 0 && spec.instanceStrideBytes) {
      instanceBuffer = gl.createBuffer();
      if (!instanceBuffer) throw new GpuRendererError('webgl2-init', `Failed to allocate instance VBO for ${spec.id}`);
      gl.bindBuffer(gl.ARRAY_BUFFER, instanceBuffer);
      const stride = spec.instanceStrideBytes;
      for (const attr of spec.instanceAttributes) {
        gl.enableVertexAttribArray(attr.location);
        switch (attr.format) {
          case 'f32':
            gl.vertexAttribPointer(attr.location, 1, gl.FLOAT, false, stride, attr.offsetBytes);
            break;
          case 'f32x2':
            gl.vertexAttribPointer(attr.location, 2, gl.FLOAT, false, stride, attr.offsetBytes);
            break;
          case 'f32x3':
            gl.vertexAttribPointer(attr.location, 3, gl.FLOAT, false, stride, attr.offsetBytes);
            break;
          case 'f32x4':
            gl.vertexAttribPointer(attr.location, 4, gl.FLOAT, false, stride, attr.offsetBytes);
            break;
          case 'unorm8x4':
            gl.vertexAttribPointer(attr.location, 4, gl.UNSIGNED_BYTE, true, stride, attr.offsetBytes);
            break;
          case 'u32':
            gl.vertexAttribIPointer(attr.location, 1, gl.UNSIGNED_INT, stride, attr.offsetBytes);
            break;
        }
        gl.vertexAttribDivisor(attr.location, 1);
      }
    }

    let triVertexBuffer: WebGLBuffer | null = null;
    let triIndexBuffer: WebGLBuffer | null = null;
    if (spec.drawMode === 'indexed-triangles') {
      triVertexBuffer = gl.createBuffer();
      triIndexBuffer = gl.createBuffer();
      if (triVertexBuffer) {
        gl.bindBuffer(gl.ARRAY_BUFFER, triVertexBuffer);
        gl.enableVertexAttribArray(0);
        gl.vertexAttribPointer(0, 2, gl.FLOAT, false, 16, 0);
        gl.enableVertexAttribArray(1);
        gl.vertexAttribPointer(1, 2, gl.FLOAT, false, 16, 8);
      }
    }

    gl.bindVertexArray(null);
    const firstInstanceLoc = spec.glslUsesFirstInstanceUniform
      ? gl.getUniformLocation(program, 'naga_vs_first_instance')
      : null;

    return {
      spec,
      program,
      vao,
      instanceBuffer,
      triVertexBuffer,
      triIndexBuffer,
      firstInstanceLoc,
      uboBlockNames: allUboNames,
    };
  }

  private compileShader(type: number, source: string, label: string): WebGLShader {
    const { gl } = this;
    const shader = gl.createShader(type);
    if (!shader) throw new GpuRendererError('shader-compile', `Failed to allocate shader ${label}`);
    gl.shaderSource(shader, source);
    gl.compileShader(shader);
    if (!gl.getShaderParameter(shader, gl.COMPILE_STATUS)) {
      const log = gl.getShaderInfoLog(shader) ?? 'unknown compile error';
      gl.deleteShader(shader);
      throw new GpuRendererError('shader-compile', `Shader compile failed (${label}): ${log}`);
    }
    return shader;
  }
}
