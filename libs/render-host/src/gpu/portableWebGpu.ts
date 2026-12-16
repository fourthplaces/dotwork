// Native WebGPU execution runtime for `portable-gpu` multi-pass pipelines (`@dotwork/render-host/gpu`).
//
// Runs the exact same Naga-compiled WGSL passes as Apple Metal (`DotworkPortableGpuRenderer.swift`)
// and WebGL2 (`PortableGpuWebGL2Runner`), with:
// - Per-instance vertex attributes (`float32`, `float32x2..4`, `unorm8x4`, `uint32`)
// - Named multi-pass texture `inputs` + half-res `scale` targets (`rgba16float`)
// - Dynamic blend PSO cache (`none | premultiplied-alpha | additive | multiply`)
// - Zero per-frame pipeline/buffer reallocations on steady state

import { acquireWebGPU, type SharedGpu } from './webgpu.ts';
import {
  resolvePassInstanceLayout,
  type PortableGpuBlendMode,
  type PortableGpuDrawInput,
  type PortableGpuInstanceFormat,
  type PortableGpuPassSpec,
} from './portableGpu.ts';

const GPU_BUFFER_USAGE_VERTEX = 0x0020;
const GPU_BUFFER_USAGE_UNIFORM = 0x0040;
const GPU_BUFFER_USAGE_COPY_DST = 0x0008;
const GPU_TEX_USAGE_TEXTURE_BINDING = 0x0004;
const GPU_TEX_USAGE_RENDER_ATTACHMENT = 0x0010;

function webgpuVertexFormat(fmt: PortableGpuInstanceFormat): string {
  switch (fmt) {
    case 'f32':
      return 'float32';
    case 'f32x2':
      return 'float32x2';
    case 'f32x3':
      return 'float32x3';
    case 'f32x4':
      return 'float32x4';
    case 'unorm8x4':
      return 'unorm8x4';
    case 'u32':
      return 'uint32';
  }
}

function webgpuBlendState(mode: PortableGpuBlendMode): unknown | undefined {
  if (mode === 'none') return undefined;
  switch (mode) {
    case 'premultiplied-alpha':
      return {
        color: { srcFactor: 'one', dstFactor: 'one-minus-src-alpha', operation: 'add' },
        alpha: { srcFactor: 'one', dstFactor: 'one-minus-src-alpha', operation: 'add' },
      };
    case 'additive':
      return {
        color: { srcFactor: 'one', dstFactor: 'one', operation: 'add' },
        alpha: { srcFactor: 'one', dstFactor: 'one', operation: 'add' },
      };
    case 'multiply':
      return {
        color: { srcFactor: 'dst', dstFactor: 'one-minus-src-alpha', operation: 'add' },
        alpha: { srcFactor: 'one', dstFactor: 'one-minus-src-alpha', operation: 'add' },
      };
  }
}

interface WebGpuPassState {
  spec: PortableGpuPassSpec;
  module: unknown;
  bindGroupLayout: unknown | null;
  pipelineLayout: unknown | 'auto';
  instanceLayout: ReturnType<typeof resolvePassInstanceLayout>;
  pipelines: Map<PortableGpuBlendMode, unknown>;
  targetFormat: string;
  cachedBindGroup?: unknown;
  cachedBindPso?: unknown;
  cachedInputViews?: unknown[];
}

interface WebGpuPassTarget {
  tex: { width: number; height: number; createView(): unknown; destroy(): void };
  view: unknown;
  width: number;
  height: number;
}

export class PortableGpuWebGPURunner {
  private readonly shared: SharedGpu;
  private readonly ctx: { configure(d: unknown): void; getCurrentTexture(): { createView(): unknown } };
  private passes: WebGpuPassState[] = [];
  private targets = new Map<string, WebGpuPassTarget>();
  private frameBuf: { destroy(): void };
  private paramsBuf: { destroy(): void };
  private instanceBuf: { destroy(): void } | null = null;
  private instanceCapBytes = 0;
  private disposed = false;

  static async create(
    canvas: HTMLCanvasElement,
    passes: readonly PortableGpuPassSpec[],
  ): Promise<PortableGpuWebGPURunner | null> {
    const shared = await acquireWebGPU();
    if (!shared) return null;
    const rawCtx = canvas.getContext('webgpu') as unknown as {
      configure(d: unknown): void;
      getCurrentTexture(): { createView(): unknown };
    } | null;
    if (!rawCtx) return null;
    rawCtx.configure({
      device: shared.device,
      format: shared.format,
      alphaMode: 'premultiplied',
    });
    return PortableGpuWebGPURunner.createWithShared(shared, rawCtx, passes);
  }

  static async createWithShared(
    shared: SharedGpu,
    ctx: { configure(d: unknown): void; getCurrentTexture(): { createView(): unknown } },
    passes: readonly PortableGpuPassSpec[],
  ): Promise<PortableGpuWebGPURunner> {
    const runner = new PortableGpuWebGPURunner(shared, ctx);
    await runner.rebuildPasses(passes);
    return runner;
  }

  private constructor(
    shared: SharedGpu,
    ctx: { configure(d: unknown): void; getCurrentTexture(): { createView(): unknown } },
  ) {
    this.shared = shared;
    this.ctx = ctx;
    this.frameBuf = shared.device.createBuffer({
      size: 64,
      usage: GPU_BUFFER_USAGE_UNIFORM | GPU_BUFFER_USAGE_COPY_DST,
    });
    this.paramsBuf = shared.device.createBuffer({
      size: 256,
      usage: GPU_BUFFER_USAGE_UNIFORM | GPU_BUFFER_USAGE_COPY_DST,
    });
  }

  async rebuildPasses(nextPasses: readonly PortableGpuPassSpec[]): Promise<void> {
    const keepTargetIds = new Set(
      nextPasses.filter((p) => !p.isFinalPresent).map((p) => p.id),
    );
    for (const [id, target] of this.targets.entries()) {
      if (!keepTargetIds.has(id)) {
        target.tex.destroy();
        this.targets.delete(id);
      }
    }
    this.passes = [];
    for (const spec of nextPasses) {
      if (!spec.wgsl) {
        throw new Error(`PortableGpuWebGPURunner: pass "${spec.id}" is missing WGSL source.`);
      }
      const module = this.shared.device.createShaderModule({ code: spec.wgsl });
      const targetFormat = spec.isFinalPresent ? this.shared.format : 'rgba16float';
      const { bindGroupLayout, pipelineLayout } = this.createExplicitLayouts(spec);
      const state: WebGpuPassState = {
        spec,
        module,
        bindGroupLayout,
        pipelineLayout,
        instanceLayout: resolvePassInstanceLayout(spec),
        pipelines: new Map(),
        targetFormat,
      };
      const defaultBlend = spec.blend ?? 'none';
      const pso = await this.createPipeline(state, defaultBlend);
      state.pipelines.set(defaultBlend, pso);
      this.passes.push(state);
    }
  }

  private createExplicitLayouts(spec: PortableGpuPassSpec): {
    bindGroupLayout: unknown | null;
    pipelineLayout: unknown | 'auto';
  } {
    const dev = this.shared.device as unknown as {
      createBindGroupLayout?: (desc: unknown) => unknown;
      createPipelineLayout?: (desc: unknown) => unknown;
    };
    if (
      typeof dev.createBindGroupLayout !== 'function' ||
      typeof dev.createPipelineLayout !== 'function'
    ) {
      return { bindGroupLayout: null, pipelineLayout: 'auto' };
    }
    const VIS_ALL = 0x1 | 0x2; // GPUShaderStage.VERTEX | GPUShaderStage.FRAGMENT
    const VIS_FRAG = 0x2;
    const entries: Array<Record<string, unknown>> = [
      { binding: 0, visibility: VIS_ALL, buffer: { type: 'uniform' } },
      { binding: 1, visibility: VIS_ALL, buffer: { type: 'uniform' } },
    ];
    const inputCount =
      spec.inputs && spec.inputs.length > 0
        ? spec.inputs.length
        : spec.isFinalPresent
          ? 1
          : 0;
    let binding = 2;
    for (let i = 0; i < inputCount; i += 1) {
      entries.push({ binding: binding++, visibility: VIS_FRAG, texture: { sampleType: 'float' } });
      entries.push({ binding: binding++, visibility: VIS_FRAG, sampler: { type: 'filtering' } });
    }
    const bindGroupLayout = dev.createBindGroupLayout({ entries });
    const pipelineLayout = dev.createPipelineLayout({ bindGroupLayouts: [bindGroupLayout] });
    return { bindGroupLayout, pipelineLayout };
  }

  private async createPipeline(state: WebGpuPassState, blend: PortableGpuBlendMode): Promise<unknown> {
    const instLayout = state.instanceLayout;
    const buffers = instLayout
      ? [
          {
            arrayStride: instLayout.strideBytes,
            stepMode: 'instance',
            attributes: instLayout.attributes.map((a) => ({
              shaderLocation: a.location,
              offset: a.offsetBytes,
              format: webgpuVertexFormat(a.format),
            })),
          },
        ]
      : [];
    return this.shared.device.createRenderPipelineAsync({
      layout: state.pipelineLayout,
      vertex: {
        module: state.module,
        entryPoint: 'vs_main',
        buffers,
      },
      fragment: {
        module: state.module,
        entryPoint: 'fs_main',
        targets: [
          {
            format: state.targetFormat,
            blend: webgpuBlendState(blend),
          },
        ],
      },
      primitive: { topology: 'triangle-list' },
    });
  }

  private ensureTarget(id: string, width: number, height: number): WebGpuPassTarget {
    const cur = this.targets.get(id);
    if (cur && cur.width === width && cur.height === height) return cur;
    if (cur) cur.tex.destroy();
    const tex = this.shared.device.createTexture({
      size: [width, height, 1],
      format: 'rgba16float',
      usage: GPU_TEX_USAGE_RENDER_ATTACHMENT | GPU_TEX_USAGE_TEXTURE_BINDING,
    });
    const next: WebGpuPassTarget = { tex, view: tex.createView(), width, height };
    this.targets.set(id, next);
    return next;
  }

  private ensureInstanceBuffer(byteLength: number): { destroy(): void } {
    if (this.instanceBuf && this.instanceCapBytes >= byteLength) {
      return this.instanceBuf;
    }
    if (this.instanceBuf) this.instanceBuf.destroy();
    const cap = Math.max(4096, Math.ceil(byteLength / 4096) * 4096);
    this.instanceBuf = this.shared.device.createBuffer({
      size: cap,
      usage: GPU_BUFFER_USAGE_VERTEX | GPU_BUFFER_USAGE_COPY_DST,
    });
    this.instanceCapBytes = cap;
    return this.instanceBuf;
  }

  draw(width: number, height: number, input: PortableGpuDrawInput): void {
    if (this.disposed) return;
    const { device, sampler, clearView } = this.shared;
    const w = Math.max(1, Math.round(width));
    const h = Math.max(1, Math.round(height));

    device.queue.writeBuffer(this.frameBuf as never, 0, input.frameUniformBytes);
    if (input.paramsUniformBytes && input.paramsUniformBytes.byteLength > 0) {
      device.queue.writeBuffer(this.paramsBuf as never, 0, input.paramsUniformBytes);
    }
    let instBuf: { destroy(): void } | null = null;
    if (input.instanceBytes && input.instanceBytes.byteLength > 0) {
      instBuf = this.ensureInstanceBuffer(input.instanceBytes.byteLength);
      device.queue.writeBuffer(instBuf as never, 0, input.instanceBytes);
    }

    const encoder = device.createCommandEncoder();
    let lastOffscreenView: unknown = clearView;

    for (const pass of this.passes) {
      if (pass.spec.isFinalPresent && input.skipFinalPresent) continue;
      const scale = pass.spec.scale ?? 1;
      const pw = Math.max(1, Math.round(w * scale));
      const ph = Math.max(1, Math.round(h * scale));

      const colorView = pass.spec.isFinalPresent
        ? this.ctx.getCurrentTexture().createView()
        : this.ensureTarget(pass.spec.id, pw, ph).view;

      const pso = pass.pipelines.get(pass.spec.blend ?? 'none') as { getBindGroupLayout(i: number): unknown } | undefined;
      if (!pso) continue;

      const inputViews: unknown[] = [];
      if (pass.spec.inputs && pass.spec.inputs.length > 0) {
        for (const inId of pass.spec.inputs) {
          inputViews.push(this.targets.get(inId)?.view ?? clearView);
        }
      } else if (pass.spec.isFinalPresent) {
        inputViews.push(lastOffscreenView);
      }

      let bindGroup = pass.cachedBindGroup;
      const cacheValid =
        bindGroup != null &&
        pass.cachedBindPso === pso &&
        pass.cachedInputViews != null &&
        pass.cachedInputViews.length === inputViews.length &&
        pass.cachedInputViews.every((v, idx) => v === inputViews[idx]);
      if (!cacheValid) {
        const entries: Array<{ binding: number; resource: unknown }> = [
          { binding: 0, resource: { buffer: this.frameBuf } },
          { binding: 1, resource: { buffer: this.paramsBuf } },
        ];
        let binding = 2;
        for (const view of inputViews) {
          entries.push({ binding: binding++, resource: view });
          entries.push({ binding: binding++, resource: sampler });
        }
        bindGroup = device.createBindGroup({
          layout: pass.bindGroupLayout ?? pso.getBindGroupLayout(0),
          entries,
        });
        pass.cachedBindGroup = bindGroup;
        pass.cachedBindPso = pso;
        pass.cachedInputViews = inputViews;
      }

      const rp = encoder.beginRenderPass({
        colorAttachments: [
          {
            view: colorView,
            loadOp: pass.spec.isFinalPresent || (pass.spec.loadOp ?? 'clear') === 'clear' ? 'clear' : 'load',
            storeOp: 'store',
            clearValue: { r: 0, g: 0, b: 0, a: 0 },
          },
        ],
      }) as unknown as {
        setPipeline(p: unknown): void;
        setBindGroup(i: number, g: unknown): void;
        setVertexBuffer(slot: number, b: unknown): void;
        draw(v: number, inst?: number, fv?: number, fi?: number): void;
        end(): void;
      };

      rp.setPipeline(pso);
      rp.setBindGroup(0, bindGroup);
      if (pass.instanceLayout && !pass.spec.isFinalPresent) {
        if (instBuf && (input.instanceCount ?? 0) > 0) {
          rp.setVertexBuffer(0, instBuf);
          const slices = input.passDraws?.[pass.spec.id];
          if (slices && slices.length > 0) {
            for (const sl of slices) {
              if (sl.instanceCount <= 0) continue;
              rp.draw(6, sl.instanceCount, 0, sl.firstInstance);
            }
          } else {
            rp.draw(6, input.instanceCount ?? 0, 0, 0);
          }
        }
      } else {
        rp.draw(3, 1, 0, 0);
      }
      rp.end();

      if (!pass.spec.isFinalPresent) {
        lastOffscreenView = colorView;
      }
    }

    device.queue.submit([encoder.finish()]);
  }

  onDeviceLost(cb: (reason?: string) => void): void {
    const dev = this.shared.device as unknown as { lost?: Promise<{ message?: string }> };
    dev.lost?.then((info) => {
      if (!this.disposed) cb(info?.message);
    });
  }

  dispose(): void {
    if (this.disposed) return;
    this.disposed = true;
    for (const t of this.targets.values()) t.tex.destroy();
    this.targets.clear();
    this.frameBuf.destroy();
    this.paramsBuf.destroy();
    if (this.instanceBuf) this.instanceBuf.destroy();
    this.instanceBuf = null;
    this.passes = [];
  }
}
