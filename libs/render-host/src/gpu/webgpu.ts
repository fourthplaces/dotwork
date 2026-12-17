// Shared native WebGPU multi-pass renderer (`@dotwork/render-host/gpu`):
// Used identically by `@dotwork/player` and Dotwork Studio's `dotwork/skin` host.
//
// Reads directly from the Rust WASM binary `FrameArena` (`PlayerWasmArtwork.arenaView()`) with ONE
// `device.queue.writeBuffer(...)` DMA per frame, zero per-frame JS allocations, async non-blocking
// pipeline compilation (`createRenderPipelineAsync`), and zero ANGLE translation overhead.

import { ARTWORK_STATUS, type ArtworkFramePlan, type ArtworkPassPlan } from '../playerWasm.ts';
import { isStaticMedia, type FrameSize, type GpuBundleLike, type LiveMedia } from './types.ts';

interface WgpuAdapter {
  requestDevice(): Promise<WgpuDevice>;
}
interface WgpuDevice {
  readonly limits: { readonly minUniformBufferOffsetAlignment?: number };
  readonly queue: WgpuQueue;
  readonly lost: Promise<unknown>;
  createShaderModule(desc: { code: string }): unknown;
  createRenderPipelineAsync(desc: unknown): Promise<WgpuPipeline>;
  createBuffer(desc: { size: number; usage: number }): WgpuBuffer;
  createSampler(desc: unknown): unknown;
  createTexture(desc: unknown): WgpuTexture;
  createBindGroup(desc: unknown): unknown;
  createCommandEncoder(): WgpuCommandEncoder;
}
interface WgpuQueue {
  writeBuffer(
    buffer: WgpuBuffer,
    bufferOffset: number,
    data: ArrayBufferLike | ArrayBufferView,
    dataOffset?: number,
    size?: number,
  ): void;
  writeTexture(dest: unknown, data: ArrayBufferView, dataLayout: unknown, size: unknown): void;
  copyExternalImageToTexture(source: unknown, dest: unknown, copySize: unknown): void;
  submit(commands: unknown[]): void;
}
interface WgpuPipeline {
  getBindGroupLayout(index: number): unknown;
}
interface WgpuBuffer {
  destroy(): void;
}
interface WgpuTexture {
  readonly width: number;
  readonly height: number;
  createView(): unknown;
  destroy(): void;
}
interface WgpuCommandEncoder {
  beginRenderPass(desc: unknown): WgpuRenderPassEncoder;
  finish(): unknown;
}
interface WgpuRenderPassEncoder {
  setPipeline(pipeline: WgpuPipeline): void;
  setBindGroup(index: number, group: unknown): void;
  draw(vertexCount: number): void;
  end(): void;
}
interface WgpuCanvasContext {
  configure(desc: unknown): void;
  getCurrentTexture(): WgpuTexture;
}
interface WgpuNavigator {
  gpu?: {
    requestAdapter(opts?: { powerPreference?: string }): Promise<WgpuAdapter | null>;
    getPreferredCanvasFormat(): string;
  };
}

const GPU_BUFFER_USAGE_UNIFORM = 0x0040;
const GPU_BUFFER_USAGE_COPY_DST = 0x0008;
const GPU_TEX_USAGE_COPY_DST = 0x0002;
const GPU_TEX_USAGE_TEXTURE_BINDING = 0x0004;
const GPU_TEX_USAGE_RENDER_ATTACHMENT = 0x0010;

const PRESENT_COPY_WGSL = /* wgsl */ `
struct VsOut {
  @builtin(position) pos: vec4<f32>,
  @location(0) uv: vec2<f32>,
};
@vertex fn vs_copy(@builtin(vertex_index) vid: u32) -> VsOut {
  var pos = array<vec2<f32>, 3>(vec2<f32>(-1.0, -1.0), vec2<f32>(3.0, -1.0), vec2<f32>(-1.0, 3.0));
  var uv = array<vec2<f32>, 3>(vec2<f32>(0.0, 1.0), vec2<f32>(2.0, 1.0), vec2<f32>(0.0, -1.0));
  var out: VsOut;
  out.pos = vec4<f32>(pos[vid], 0.0, 1.0);
  out.uv = uv[vid];
  return out;
}
@group(0) @binding(0) var srcTex: texture_2d<f32>;
@group(0) @binding(1) var srcSamp: sampler;
@fragment fn fs_copy(in: VsOut) -> @location(0) vec4<f32> {
  return textureSample(srcTex, srcSamp, in.uv);
}
`;

export interface SharedGpu {
  device: WgpuDevice;
  format: string;
  alignment: number;
  sampler: unknown;
  whiteTex: WgpuTexture;
  clearTex: WgpuTexture;
  whiteView: unknown;
  clearView: unknown;
}

let sharedPromise: Promise<SharedGpu | null> | null = null;

function makeSolidTexture(device: WgpuDevice, rgba: Uint8Array): { tex: WgpuTexture; view: unknown } {
  const tex = device.createTexture({
    size: [1, 1, 1],
    format: 'rgba8unorm',
    usage: GPU_TEX_USAGE_TEXTURE_BINDING | GPU_TEX_USAGE_COPY_DST,
  });
  device.queue.writeTexture({ texture: tex }, rgba, { bytesPerRow: 4 }, [1, 1, 1]);
  return { tex, view: tex.createView() };
}

/** Acquire one shared WebGPU device for the page, or `null` when WebGPU is unavailable. */
export async function acquireWebGPU(): Promise<SharedGpu | null> {
  const nav = typeof navigator !== 'undefined' ? (navigator as unknown as WgpuNavigator) : null;
  if (!nav?.gpu) return null;
  if (!sharedPromise) {
    sharedPromise = (async () => {
      try {
        const adapter = await nav.gpu!.requestAdapter({ powerPreference: 'high-performance' });
        if (!adapter) {
          sharedPromise = null;
          return null;
        }
        const device = await adapter.requestDevice();
        const format = nav.gpu!.getPreferredCanvasFormat();
        const alignment = Math.max(256, device.limits.minUniformBufferOffsetAlignment ?? 256);
        const sampler = device.createSampler({
          magFilter: 'linear',
          minFilter: 'linear',
          addressModeU: 'clamp-to-edge',
          addressModeV: 'clamp-to-edge',
        });
        const white = makeSolidTexture(device, new Uint8Array([255, 255, 255, 255]));
        const clear = makeSolidTexture(device, new Uint8Array([0, 0, 0, 0]));
        device.lost.then(() => {
          sharedPromise = null;
        });
        return {
          device,
          format,
          alignment,
          sampler,
          whiteTex: white.tex,
          clearTex: clear.tex,
          whiteView: white.view,
          clearView: clear.view,
        };
      } catch {
        sharedPromise = null;
        return null;
      }
    })();
  }
  return sharedPromise;
}

interface DynamicBindGroupCacheEntry {
  pipeline: WgpuPipeline;
  views: unknown[];
  bindGroup: unknown;
}

interface PassResources {
  plan: ArtworkPassPlan;
  pipelineOut: WgpuPipeline;
  pipelineOffscreen: WgpuPipeline | null;
  hasTextures: boolean;
  staticBindGroup: unknown | null;
  staticBindGroupOffscreen: unknown | null;
  dynamicBindGroupCache: DynamicBindGroupCacheEntry[];
}

interface PassTarget {
  textures: [WgpuTexture, WgpuTexture];
  views: [unknown, unknown];
  presentBindGroups: [unknown, unknown];
  width: number;
  height: number;
  read: 0 | 1;
}

interface MediaSlot {
  source: LiveMedia | null;
  tex: WgpuTexture | null;
  view: unknown | null;
  width: number;
  height: number;
  uploaded: boolean;
}

const isLiveMediaSource = (m: LiveMedia) =>
  !isStaticMedia(m) &&
  ((typeof HTMLVideoElement !== 'undefined' && m instanceof HTMLVideoElement) ||
    (typeof HTMLCanvasElement !== 'undefined' && m instanceof HTMLCanvasElement) ||
    (typeof OffscreenCanvas !== 'undefined' && m instanceof OffscreenCanvas) ||
    (typeof VideoFrame !== 'undefined' && m instanceof VideoFrame));

function mediaDims(m: LiveMedia): [number, number] {
  if ('videoWidth' in m && typeof m.videoWidth === 'number') return [m.videoWidth, m.videoHeight];
  if ('displayWidth' in m && typeof m.displayWidth === 'number') return [m.displayWidth, m.displayHeight];
  if ('naturalWidth' in m && typeof m.naturalWidth === 'number') return [m.naturalWidth, m.naturalHeight];
  if ('width' in m && typeof m.width === 'number') return [m.width, (m as { height: number }).height];
  return [0, 0];
}

export class WebGpuRenderer {
  private readonly gpu: SharedGpu;
  private readonly canvas: HTMLCanvasElement;
  private readonly context: WgpuCanvasContext;
  private readonly arenaBuf: WgpuBuffer;
  private readonly arenaBytes: number;
  private readonly passes: PassResources[];
  private readonly presentPipeline: WgpuPipeline;
  private readonly targets = new Map<number, PassTarget>();
  private readonly media = new Map<string, MediaSlot>();
  private configured = false;
  private transparent = false;

  private constructor(
    gpu: SharedGpu,
    canvas: HTMLCanvasElement,
    context: WgpuCanvasContext,
    arenaBuf: WgpuBuffer,
    arenaBytes: number,
    passes: PassResources[],
    presentPipeline: WgpuPipeline,
  ) {
    this.gpu = gpu;
    this.canvas = canvas;
    this.context = context;
    this.arenaBuf = arenaBuf;
    this.arenaBytes = arenaBytes;
    this.passes = passes;
    this.presentPipeline = presentPipeline;
  }

  /**
   * Build a WebGPU renderer for `bundle` + `plan` on `canvas`.
   * Returns `null` if WebGPU is unavailable, any pass lacks a compiled `wgsl` shader, or pipeline
   * creation fails — letting callers fall back cleanly to WebGL2.
   */
  static async create(
    bundle: GpuBundleLike,
    plan: ArtworkFramePlan,
    canvas: HTMLCanvasElement,
    gpu?: SharedGpu | null,
    opts?: { transparent?: boolean },
  ): Promise<WebGpuRenderer | null> {
    const shared = gpu ?? (await acquireWebGPU());
    if (!shared || plan.passes.length === 0) return null;

    const shaders = bundle.baked?.shaders ?? {};
    const wgslByPass: string[] = [];
    for (const p of plan.passes) {
      const code = p.shader ? shaders[p.shader]?.targets?.wgsl : undefined;
      if (typeof code !== 'string' || !code.includes('vs_main') || !code.includes('fs_main')) {
        return null;
      }
      wgslByPass.push(code);
    }

    let arenaBuf: WgpuBuffer | null = null;
    try {
      const device = shared.device;
      const arenaBytes = Math.max(256, Math.ceil(plan.arenaLen / 256) * 256);
      arenaBuf = device.createBuffer({
        size: arenaBytes,
        usage: GPU_BUFFER_USAGE_UNIFORM | GPU_BUFFER_USAGE_COPY_DST,
      });

      const compiled = await Promise.all(
        plan.passes.map(async (pass, idx): Promise<PassResources> => {
          const module = device.createShaderModule({ code: wgslByPass[idx]! });
          const offscreenFormat = pass.format === 'rgba16_float' ? 'rgba16float' : 'rgba8unorm';
          const needsOffscreen = idx < plan.passes.length - 1 || pass.feedback !== null;

          const makePipe = (targetFormat: string) =>
            device.createRenderPipelineAsync({
              layout: 'auto',
              vertex: { module, entryPoint: 'vs_main' },
              fragment: {
                module,
                entryPoint: 'fs_main',
                targets: [{ format: targetFormat }],
              },
              primitive: { topology: 'triangle-list' },
            });

          const [pipelineOut, pipelineOffscreen] = await Promise.all([
            makePipe(shared.format),
            needsOffscreen && offscreenFormat !== shared.format ? makePipe(offscreenFormat) : Promise.resolve(null),
          ]);

          const texInputs = pass.inputs.filter((i) => i.textureSlot !== null);
          const hasTextures = texInputs.length > 0;
          let staticBindGroup: unknown | null = null;
          let staticBindGroupOffscreen: unknown | null = null;
          if (!hasTextures) {
            const entries: Array<{ binding: number; resource: unknown }> = [
              {
                binding: 0,
                resource: {
                  buffer: arenaBuf,
                  offset: pass.frame.offset,
                  size: Math.max(48, pass.frame.size),
                },
              },
            ];
            if (pass.params.size > 0) {
              entries.push({
                binding: 1,
                resource: {
                  buffer: arenaBuf,
                  offset: pass.params.offset,
                  size: pass.params.size,
                },
              });
            }
            staticBindGroup = device.createBindGroup({
              layout: pipelineOut.getBindGroupLayout(0),
              entries,
            });
            if (pipelineOffscreen) {
              staticBindGroupOffscreen = device.createBindGroup({
                layout: pipelineOffscreen.getBindGroupLayout(0),
                entries,
              });
            }
          }

          return {
            plan: pass,
            pipelineOut,
            pipelineOffscreen,
            hasTextures,
            staticBindGroup,
            staticBindGroupOffscreen,
            dynamicBindGroupCache: [],
          };
        }),
      );

      const copyModule = device.createShaderModule({ code: PRESENT_COPY_WGSL });
      const presentPipeline = await device.createRenderPipelineAsync({
        layout: 'auto',
        vertex: { module: copyModule, entryPoint: 'vs_copy' },
        fragment: {
          module: copyModule,
          entryPoint: 'fs_copy',
          targets: [{ format: shared.format }],
        },
        primitive: { topology: 'triangle-list' },
      });

      // Acquire canvas WebGPU context ONLY after all pipelines compile so a shader error
      // never locks the `<canvas>` to `'webgpu'` and breaks WebGL2/2D fallback.
      const context = canvas.getContext('webgpu') as WgpuCanvasContext | null;
      if (!context) {
        arenaBuf.destroy();
        return null;
      }

      const renderer = new WebGpuRenderer(
        shared,
        canvas,
        context,
        arenaBuf,
        arenaBytes,
        compiled,
        presentPipeline,
      );
      renderer.transparent = Boolean(opts?.transparent);
      return renderer;
    } catch {
      arenaBuf?.destroy();
      return null;
    }
  }

  get hasLiveMedia(): boolean {
    for (const m of this.media.values()) {
      if (m.source && isLiveMediaSource(m.source)) return true;
    }
    return false;
  }

  setMedia(slot: string, source: LiveMedia | null): void {
    const existing = this.media.get(slot);
    if (existing) {
      existing.source = source;
      existing.uploaded = false;
    } else {
      this.media.set(slot, { source, tex: null, view: null, width: 0, height: 0, uploaded: false });
    }
  }

  renderArena(
    arena: Uint8Array,
    status: Uint32Array,
    size: FrameSize,
    stopAtPass?: string | null,
  ): void {
    const W = Math.max(1, Math.round(size.width));
    const H = Math.max(1, Math.round(size.height));
    if (this.canvas.width !== W || this.canvas.height !== H || !this.configured) {
      this.canvas.width = W;
      this.canvas.height = H;
      this.context.configure({
        device: this.gpu.device,
        format: this.gpu.format,
        alphaMode: this.transparent ? 'premultiplied' : 'opaque',
      });
      this.configured = true;
    }

    const uploadLen = Math.min(this.arenaBytes, arena.byteLength);
    this.gpu.device.queue.writeBuffer(this.arenaBuf, 0, arena.buffer, arena.byteOffset, uploadLen);

    let lastIdx = this.passes.length - 1;
    if (stopAtPass) {
      const found = this.passes.findIndex((p) => p.plan.id === stopAtPass || p.plan.node === stopAtPass);
      if (found >= 0) lastIdx = found;
    }

    const swapView = this.context.getCurrentTexture().createView();
    const encoder = this.gpu.device.createCommandEncoder();

    for (let idx = 0; idx <= lastIdx; idx++) {
      const passRes = this.passes[idx]!;
      const p = passRes.plan;
      const isFinal = idx === lastIdx;
      const statusBase = idx * ARTWORK_STATUS.stride;
      const passW = status[statusBase] || Math.max(1, Math.round(W * p.scale));
      const passH = status[statusBase + 1] || Math.max(1, Math.round(H * p.scale));
      const flags = status[statusBase + 2] ?? 0;
      const feedbackClear = (flags & ARTWORK_STATUS.feedbackClear) !== 0;

      let targetView: unknown;
      let targetObj: PassTarget | null = null;
      let pipeline = passRes.pipelineOut;

      if (isFinal && !p.feedback) {
        targetView = swapView;
      } else {
        targetObj = this.ensureTarget(idx, p, passW, passH);
        const writeIdx = (1 - targetObj.read) as 0 | 1;
        targetView = targetObj.views[writeIdx];
        if (passRes.pipelineOffscreen) pipeline = passRes.pipelineOffscreen;
      }

      const selectedStaticBg =
        pipeline === passRes.pipelineOffscreen ? passRes.staticBindGroupOffscreen : passRes.staticBindGroup;
      const bindGroup = selectedStaticBg ?? this.makeDynamicBindGroup(passRes, pipeline, idx, feedbackClear);

      const rp = encoder.beginRenderPass({
        colorAttachments: [
          {
            view: targetView,
            clearValue: { r: 0, g: 0, b: 0, a: 1 },
            loadOp: 'clear',
            storeOp: 'store',
          },
        ],
      });
      rp.setPipeline(pipeline);
      rp.setBindGroup(0, bindGroup);
      rp.draw(3);
      rp.end();

      if (targetObj) {
        targetObj.read = (1 - targetObj.read) as 0 | 1;
        if (isFinal) {
          // Present the just-rendered feedback target via a dedicated fullscreen copy/blit
          // pipeline using the cached per-target ping-pong GPUBindGroup (0 allocs/frame).
          const copyBindGroup = targetObj.presentBindGroups[targetObj.read];
          const presentPass = encoder.beginRenderPass({
            colorAttachments: [
              {
                view: swapView,
                clearValue: { r: 0, g: 0, b: 0, a: 1 },
                loadOp: 'clear',
                storeOp: 'store',
              },
            ],
          });
          presentPass.setPipeline(this.presentPipeline);
          presentPass.setBindGroup(0, copyBindGroup);
          presentPass.draw(3);
          presentPass.end();
        }
      }
    }

    this.gpu.device.queue.submit([encoder.finish()]);
  }

  private ensureTarget(idx: number, pass: ArtworkPassPlan, w: number, h: number): PassTarget {
    const existing = this.targets.get(idx);
    if (existing && existing.width === w && existing.height === h) return existing;
    if (existing) {
      existing.textures[0].destroy();
      existing.textures[1].destroy();
    }
    const format = pass.format === 'rgba16_float' ? 'rgba16float' : 'rgba8unorm';
    const usage = GPU_TEX_USAGE_RENDER_ATTACHMENT | GPU_TEX_USAGE_TEXTURE_BINDING | GPU_TEX_USAGE_COPY_DST;
    const t0 = this.gpu.device.createTexture({ size: [w, h, 1], format, usage });
    const t1 = this.gpu.device.createTexture({ size: [w, h, 1], format, usage });
    const v0 = t0.createView();
    const v1 = t1.createView();
    const presentLayout = this.presentPipeline.getBindGroupLayout(0);
    const bg0 = this.gpu.device.createBindGroup({
      layout: presentLayout,
      entries: [
        { binding: 0, resource: v0 },
        { binding: 1, resource: this.gpu.sampler },
      ],
    });
    const bg1 = this.gpu.device.createBindGroup({
      layout: presentLayout,
      entries: [
        { binding: 0, resource: v1 },
        { binding: 1, resource: this.gpu.sampler },
      ],
    });
    const created: PassTarget = {
      textures: [t0, t1],
      views: [v0, v1],
      presentBindGroups: [bg0, bg1],
      width: w,
      height: h,
      read: 0,
    };
    // Target texture views changed (resize/recreate) — invalidate cached dynamic bind groups.
    for (const p of this.passes) {
      p.dynamicBindGroupCache.length = 0;
    }
    this.targets.set(idx, created);
    return created;
  }

  private resolveInputView(
    input: ArtworkPassPlan['inputs'][number],
    currentIdx: number,
    feedbackClear: boolean,
  ): unknown {
    const from = input.from;
    if (from.kind === 'pass') {
      const t = this.targets.get(from.pass);
      return t ? t.views[t.read] : this.gpu.clearView;
    }
    if (from.kind === 'feedback') {
      if (feedbackClear) return this.gpu.clearView;
      const t = this.targets.get(currentIdx);
      return t ? t.views[t.read] : this.gpu.clearView;
    }
    if (from.kind === 'slot') {
      const m = this.media.get(from.slot);
      if (!m?.source) return from.slot.includes('mask') ? this.gpu.whiteView : this.gpu.clearView;
      const ready = !(
        typeof HTMLVideoElement !== 'undefined' &&
        m.source instanceof HTMLVideoElement &&
        m.source.readyState < 2
      );
      if (ready && (!m.uploaded || isLiveMediaSource(m.source))) {
        const [w, h] = mediaDims(m.source);
        if (w > 0 && h > 0) {
          if (!m.tex || m.width !== w || m.height !== h) {
            m.tex?.destroy();
            m.tex = this.gpu.device.createTexture({
              size: [w, h, 1],
              format: 'rgba8unorm',
              usage: GPU_TEX_USAGE_TEXTURE_BINDING | GPU_TEX_USAGE_COPY_DST | GPU_TEX_USAGE_RENDER_ATTACHMENT,
            });
            m.view = m.tex.createView();
            m.width = w;
            m.height = h;
            for (const p of this.passes) {
              p.dynamicBindGroupCache.length = 0;
            }
          }
          this.gpu.device.queue.copyExternalImageToTexture({ source: m.source }, { texture: m.tex }, [w, h]);
          m.uploaded = true;
        }
      }
      return m.view ?? this.gpu.clearView;
    }
    return this.gpu.clearView;
  }

  private makeDynamicBindGroup(
    passRes: PassResources,
    pipeline: WgpuPipeline,
    passIdx: number,
    feedbackClear: boolean,
  ): unknown {
    const p = passRes.plan;
    const resolvedViews: unknown[] = [];
    for (const input of p.inputs) {
      if (input.textureSlot === null) continue;
      resolvedViews.push(this.resolveInputView(input, passIdx, feedbackClear));
    }
    // Check bounded per-pass cache (steady-state ping-pong hits 100% with <= 2 entries).
    for (const cached of passRes.dynamicBindGroupCache) {
      if (cached.pipeline !== pipeline || cached.views.length !== resolvedViews.length) continue;
      let match = true;
      for (let i = 0; i < resolvedViews.length; i += 1) {
        if (cached.views[i] !== resolvedViews[i]) {
          match = false;
          break;
        }
      }
      if (match) return cached.bindGroup;
    }

    const entries: Array<{ binding: number; resource: unknown }> = [
      {
        binding: 0,
        resource: {
          buffer: this.arenaBuf,
          offset: p.frame.offset,
          size: Math.max(48, p.frame.size),
        },
      },
    ];
    if (p.params.size > 0) {
      entries.push({
        binding: 1,
        resource: {
          buffer: this.arenaBuf,
          offset: p.params.offset,
          size: p.params.size,
        },
      });
    }
    let viewIdx = 0;
    for (const input of p.inputs) {
      if (input.textureSlot === null) continue;
      const k = input.textureSlot;
      entries.push({ binding: 2 + 2 * k, resource: resolvedViews[viewIdx++]! });
      entries.push({ binding: 3 + 2 * k, resource: this.gpu.sampler });
    }
    const bindGroup = this.gpu.device.createBindGroup({
      layout: pipeline.getBindGroupLayout(0),
      entries,
    });
    if (passRes.dynamicBindGroupCache.length >= 8) {
      passRes.dynamicBindGroupCache.shift();
    }
    passRes.dynamicBindGroupCache.push({ pipeline, views: resolvedViews, bindGroup });
    return bindGroup;
  }

  dispose(): void {
    this.arenaBuf.destroy();
    for (const t of this.targets.values()) {
      t.textures[0].destroy();
      t.textures[1].destroy();
    }
    this.targets.clear();
    for (const m of this.media.values()) {
      m.tex?.destroy();
    }
    this.media.clear();
  }
}
