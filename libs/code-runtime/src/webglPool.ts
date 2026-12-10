// Shared WebGL2 scissor/blit compositor pool + structured GLSL shader compiler.
// Prevents browser WebGL context exhaustion (~8-16 contexts/tab) when rendering dozens of
// custom WebGL2 mixed-media components on a single page: all `sharedPool: true` instances share
// 1 offscreen WebGL2 context + cached compiled programs and blit onto lightweight 2D canvases.

import { attachWebGlContextRecovery, releaseWebGlContext } from '@dotwork/stage-protocol';

export type ShaderStage = 'vertex' | 'fragment' | 'link';

export class ShaderCompileError extends Error {
  readonly stage: ShaderStage;
  readonly line?: number;
  readonly column?: number;
  readonly infoLog: string;
  readonly sourceLine?: string;

  constructor(opts: {
    stage: ShaderStage;
    infoLog: string;
    line?: number;
    column?: number;
    sourceLine?: string;
  }) {
    const loc =
      typeof opts.line === 'number'
        ? `shader.${opts.stage}.glsl:${opts.line}:${opts.column ?? 1}`
        : `shader.${opts.stage}.glsl`;
    const snippet = opts.sourceLine ? `\n  > ${opts.sourceLine.trim()}` : '';
    super(`WebGL ${opts.stage} error (${loc}): ${opts.infoLog.trim()}${snippet}`);
    this.name = 'ShaderCompileError';
    this.stage = opts.stage;
    this.line = opts.line;
    this.column = opts.column;
    this.infoLog = opts.infoLog;
    this.sourceLine = opts.sourceLine;
  }
}

/** Parse standard GLSL info log lines such as `ERROR: 0:42: 'foo' : undeclared identifier`. */
export function parseGlslErrorLocation(
  infoLog: string,
  source?: string,
): { line?: number; column?: number; sourceLine?: string } {
  const match = /(?:ERROR|WARNING):\s*(\d+):(\d+):/i.exec(infoLog);
  if (!match) return {};
  const line = Number.parseInt(match[2] ?? '', 10);
  if (!Number.isFinite(line) || line < 1) return {};
  let sourceLine: string | undefined;
  if (source) {
    const lines = source.split(/\r?\n/);
    sourceLine = lines[line - 1];
  }
  return { line, column: 1, sourceLine };
}

/** Compile and link a WebGL2 shader program, throwing structured `ShaderCompileError` on failure. */
export function compileWebGlProgram(
  gl: WebGL2RenderingContext,
  vertexSource: string,
  fragmentSource: string,
): WebGLProgram {
  const compileStage = (type: number, stage: 'vertex' | 'fragment', src: string): WebGLShader => {
    const shader = gl.createShader(type);
    if (!shader) {
      throw new ShaderCompileError({
        stage,
        infoLog: 'gl.createShader returned null (context lost or unavailable)',
      });
    }
    gl.shaderSource(shader, src);
    gl.compileShader(shader);
    if (!gl.getShaderParameter(shader, gl.COMPILE_STATUS)) {
      const infoLog = gl.getShaderInfoLog(shader) || 'Unknown shader compile error';
      gl.deleteShader(shader);
      const loc = parseGlslErrorLocation(infoLog, src);
      throw new ShaderCompileError({ stage, infoLog, ...loc });
    }
    return shader;
  };

  const vs = compileStage(gl.VERTEX_SHADER, 'vertex', vertexSource);
  let fs: WebGLShader | null = null;
  try {
    fs = compileStage(gl.FRAGMENT_SHADER, 'fragment', fragmentSource);
    const program = gl.createProgram();
    if (!program) {
      throw new ShaderCompileError({
        stage: 'link',
        infoLog: 'gl.createProgram returned null (context lost or unavailable)',
      });
    }
    gl.attachShader(program, vs);
    gl.attachShader(program, fs);
    gl.linkProgram(program);
    if (!gl.getProgramParameter(program, gl.LINK_STATUS)) {
      const infoLog = gl.getProgramInfoLog(program) || 'Unknown program link error';
      gl.deleteProgram(program);
      throw new ShaderCompileError({ stage: 'link', infoLog });
    }
    return program;
  } finally {
    gl.deleteShader(vs);
    if (fs) gl.deleteShader(fs);
  }
}

/**
 * Reset mutable WebGL2 pipeline state before every pooled engine draw so Engine A can never
 * leak blend/depth/VAO/FBO/texture state into Engine B on the shared context.
 */
export function resetSharedWebGl2State(gl: WebGL2RenderingContext): void {
  const g = gl as unknown as Record<string, unknown>;
  if (typeof gl.bindFramebuffer === 'function') gl.bindFramebuffer(gl.FRAMEBUFFER, null);
  if (typeof gl.bindVertexArray === 'function') gl.bindVertexArray(null);
  if (typeof gl.bindBuffer === 'function') {
    gl.bindBuffer(gl.ARRAY_BUFFER, null);
    gl.bindBuffer(gl.ELEMENT_ARRAY_BUFFER, null);
  }
  if (typeof gl.disable === 'function') {
    if (typeof g.DEPTH_TEST === 'number') gl.disable(gl.DEPTH_TEST);
    if (typeof g.CULL_FACE === 'number') gl.disable(gl.CULL_FACE);
    if (typeof g.STENCIL_TEST === 'number') gl.disable(gl.STENCIL_TEST);
    if (typeof g.BLEND === 'number') gl.disable(gl.BLEND);
  }
  if (typeof gl.colorMask === 'function') gl.colorMask(true, true, true, true);
  if (typeof gl.depthMask === 'function') gl.depthMask(true);
  if (typeof gl.activeTexture === 'function' && typeof g.TEXTURE0 === 'number') {
    gl.activeTexture(gl.TEXTURE0);
  }
}

const uniformLocationCache = new WeakMap<WebGLProgram, Map<string, WebGLUniformLocation | null>>();

/** Cached `gl.getUniformLocation` lookup per compiled program (zero string-lookup churn per frame). */
export function getCachedUniformLocation(
  gl: WebGL2RenderingContext,
  program: WebGLProgram,
  name: string,
): WebGLUniformLocation | null {
  let map = uniformLocationCache.get(program);
  if (!map) {
    map = new Map();
    uniformLocationCache.set(program, map);
  }
  if (map.has(name)) return map.get(name) ?? null;
  const loc = typeof gl.getUniformLocation === 'function' ? gl.getUniformLocation(program, name) : null;
  map.set(name, loc);
  return loc;
}

export type WebGlProgramCompiler = (
  vertexSource: string,
  fragmentSource: string,
  cacheKey?: string,
) => WebGLProgram;

export interface SharedWebGl2PoolStats {
  activeContextCount: number;
  cachedPrograms: number;
  blitCount: number;
  contextLost: boolean;
  backingWidth: number;
  backingHeight: number;
}

export interface SharedWebGl2PoolOptions {
  /** Optional document used to create the shared offscreen `<canvas>`. */
  doc?: Document;
  /** Optional factory override for unit tests or custom offscreen canvases. */
  createCanvas?: () => HTMLCanvasElement;
  /** Maximum backing dimension in physical pixels (default 2048). */
  maxDimension?: number;
}

export class SharedWebGl2Pool {
  private readonly doc?: Document;
  private readonly createCanvasFn?: () => HTMLCanvasElement;
  private readonly maxDimension: number;
  private offscreenCanvas: HTMLCanvasElement | null = null;
  private gl: WebGL2RenderingContext | null = null;
  private detachRecovery: (() => void) | null = null;
  private readonly programCache = new Map<string, WebGLProgram>();
  private contextLost = false;
  private blitCount = 0;
  private windowDraws = 0;
  private windowMaxW = 64;
  private windowMaxH = 64;

  constructor(opts: SharedWebGl2PoolOptions = {}) {
    this.doc = opts.doc;
    this.createCanvasFn = opts.createCanvas;
    this.maxDimension = Math.max(256, opts.maxDimension ?? 2048);
  }

  private ensureContext(): WebGL2RenderingContext | null {
    if (this.contextLost) return null;
    if (this.gl) return this.gl;

    let canvas: HTMLCanvasElement | null = null;
    if (this.createCanvasFn) {
      canvas = this.createCanvasFn();
    } else {
      const doc = this.doc ?? (typeof document !== 'undefined' ? document : null);
      if (doc && typeof doc.createElement === 'function') {
        canvas = doc.createElement('canvas');
      }
    }
    if (!canvas || typeof canvas.getContext !== 'function') return null;

    canvas.width = 64;
    canvas.height = 64;
    const gl = canvas.getContext('webgl2', {
      alpha: true,
      antialias: true,
      premultipliedAlpha: true,
      preserveDrawingBuffer: true,
      powerPreference: 'default',
    }) as WebGL2RenderingContext | null;
    if (!gl) return null;

    this.offscreenCanvas = canvas;
    this.gl = gl;
    this.detachRecovery = attachWebGlContextRecovery(canvas, {
      onLost: () => {
        this.contextLost = true;
        this.programCache.clear();
      },
      onRestored: () => {
        this.contextLost = false;
        this.programCache.clear();
      },
    });
    return gl;
  }

  getOrCreateProgram(
    vertexSource: string,
    fragmentSource: string,
    cacheKey?: string,
  ): WebGLProgram {
    const gl = this.ensureContext();
    if (!gl) {
      throw new ShaderCompileError({
        stage: 'link',
        infoLog: 'WebGL2 context unavailable in SharedWebGl2Pool',
      });
    }
    const key = cacheKey ?? `${vertexSource}\u0000${fragmentSource}`;
    const existing = this.programCache.get(key);
    if (existing) return existing;
    const program = compileWebGlProgram(gl, vertexSource, fragmentSource);
    this.programCache.set(key, program);
    return program;
  }

  /**
   * Render a single component frame into the shared offscreen WebGL2 context and blit the rendered
   * region onto `targetCanvas`'s lightweight 2D context — consuming 0 additional WebGL contexts.
   */
  renderToCanvas(
    targetCanvas: HTMLCanvasElement,
    width: number,
    height: number,
    draw: (gl: WebGL2RenderingContext, compileProgram: WebGlProgramCompiler) => void,
  ): boolean {
    const gl = this.ensureContext();
    const offscreen = this.offscreenCanvas;
    if (!gl || !offscreen) return false;

    const w = Math.max(1, Math.min(this.maxDimension, Math.round(width)));
    const h = Math.max(1, Math.min(this.maxDimension, Math.round(height)));

    if (offscreen.width < w || offscreen.height < h) {
      if (offscreen.width < w) offscreen.width = w;
      if (offscreen.height < h) offscreen.height = h;
      this.windowDraws = 0;
      this.windowMaxW = 64;
      this.windowMaxH = 64;
    } else {
      // Rolling high-water trim: prevent a single transient large surface from pinning VRAM forever.
      this.windowDraws += 1;
      if (w > this.windowMaxW) this.windowMaxW = w;
      if (h > this.windowMaxH) this.windowMaxH = h;
      if (this.windowDraws >= 120) {
        const nextW = Math.max(64, this.windowMaxW);
        const nextH = Math.max(64, this.windowMaxH);
        if (offscreen.width * offscreen.height > nextW * nextH * 2) {
          offscreen.width = nextW;
          offscreen.height = nextH;
        }
        this.windowDraws = 0;
        this.windowMaxW = w;
        this.windowMaxH = h;
      }
    }

    resetSharedWebGl2State(gl);
    gl.enable(gl.SCISSOR_TEST);
    gl.viewport(0, 0, w, h);
    gl.scissor(0, 0, w, h);
    gl.clearColor(0, 0, 0, 0);
    gl.clear(gl.COLOR_BUFFER_BIT | gl.DEPTH_BUFFER_BIT);

    const compileProgram: WebGlProgramCompiler = (vs, fs, cacheKey) =>
      this.getOrCreateProgram(vs, fs, cacheKey);

    draw(gl, compileProgram);

    const ctx2d = targetCanvas.getContext('2d');
    if (ctx2d) {
      const targetW = Math.max(1, targetCanvas.width || w);
      const targetH = Math.max(1, targetCanvas.height || h);
      ctx2d.clearRect(0, 0, targetW, targetH);
      // WebGL's y=0 is at the bottom of the offscreen buffer; drawImage reads from top-left.
      const srcY = Math.max(0, offscreen.height - h);
      ctx2d.drawImage(offscreen, 0, srcY, w, h, 0, 0, targetW, targetH);
      this.blitCount += 1;
      return true;
    }
    return false;
  }

  getStats(): SharedWebGl2PoolStats {
    return {
      activeContextCount: this.gl && !this.contextLost ? 1 : 0,
      cachedPrograms: this.programCache.size,
      blitCount: this.blitCount,
      contextLost: this.contextLost,
      backingWidth: this.offscreenCanvas?.width ?? 0,
      backingHeight: this.offscreenCanvas?.height ?? 0,
    };
  }

  dispose(): void {
    this.detachRecovery?.();
    this.detachRecovery = null;
    if (this.gl) {
      for (const prog of this.programCache.values()) {
        try {
          this.gl.deleteProgram(prog);
        } catch {
          // Ignore delete errors after context loss
        }
      }
    }
    this.programCache.clear();
    if (this.offscreenCanvas) {
      releaseWebGlContext(this.offscreenCanvas);
    }
    this.offscreenCanvas = null;
    this.gl = null;
    this.contextLost = false;
  }
}

const poolsByDocument = new WeakMap<Document, SharedWebGl2Pool>();
let fallbackPool: SharedWebGl2Pool | null = null;

export function getSharedWebGl2Pool(doc?: Document | null): SharedWebGl2Pool {
  const resolvedDoc = doc ?? (typeof document !== 'undefined' ? document : null);
  if (resolvedDoc) {
    let pool = poolsByDocument.get(resolvedDoc);
    if (!pool) {
      pool = new SharedWebGl2Pool({ doc: resolvedDoc });
      poolsByDocument.set(resolvedDoc, pool);
    }
    return pool;
  }
  if (!fallbackPool) {
    fallbackPool = new SharedWebGl2Pool();
  }
  return fallbackPool;
}

export function resetSharedWebGl2Pools(doc?: Document | null): void {
  if (doc) {
    const pool = poolsByDocument.get(doc);
    if (pool) {
      pool.dispose();
      poolsByDocument.delete(doc);
    }
    return;
  }
  if (fallbackPool) {
    fallbackPool.dispose();
    fallbackPool = null;
  }
}
