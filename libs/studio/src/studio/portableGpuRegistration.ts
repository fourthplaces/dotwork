// Registers the shared WebGL2 `portable-gpu` runner once for Studio custom GPU engines.

import { registerPortableGpuWebGL2RunnerFactory } from '@dotwork/code-runtime';
import { registerBrushworkPortableGpuRunnerFactory } from '@dotwork/particle-host';
import {
  PortableGpuWebGL2Runner,
  PortableGpuWebGPURunner,
  type PortableGpuInstanceAttr,
  type PortableGpuPassSpec,
} from '@dotwork/render-host/gpu';

export function computePortableInstanceAttributes(
  layout: readonly { name: string; format: PortableGpuInstanceAttr['format'] }[],
): PortableGpuInstanceAttr[] {
  const meta: Record<PortableGpuInstanceAttr['format'], { size: number; align: number }> = {
    f32: { size: 4, align: 4 },
    f32x2: { size: 8, align: 4 },
    f32x3: { size: 12, align: 4 },
    f32x4: { size: 16, align: 4 },
    unorm8x4: { size: 4, align: 4 },
    u32: { size: 4, align: 4 },
  };
  let offset = 0;
  return layout.map((field, location) => {
    const info = meta[field.format] ?? { size: 4, align: 4 };
    offset = Math.ceil(offset / info.align) * info.align;
    const attr: PortableGpuInstanceAttr = {
      name: field.name,
      location,
      format: field.format,
      offsetBytes: offset,
    };
    offset += info.size;
    return attr;
  });
}

let registered = false;

export function ensurePortableGpuWebGL2Registered(): void {
  if (registered) return;
  registered = true;
  registerPortableGpuWebGL2RunnerFactory((gl, passes, layout, strideBytes) => {
    const instanceAttributes = computePortableInstanceAttributes(layout);
    const specs: PortableGpuPassSpec[] = passes.map((p) => {
      const scaleMatch = p.size ? /\*\s*([0-9.]+)/.exec(p.size) : null;
      const scale = scaleMatch ? Number(scaleMatch[1]) || 1 : 1;
      return {
        id: p.id,
        glslEs300Vs: p.compiled?.glslEs300Vs ?? '',
        glslEs300Fs: p.compiled?.glslEs300Fs ?? '',
        glslVertexUboBlocks: p.compiled?.glslVertexUboBlocks ?? [],
        glslFragmentUboBlocks: p.compiled?.glslFragmentUboBlocks ?? [],
        glslUsesFirstInstanceUniform: p.compiled?.glslUsesFirstInstanceUniform,
        blend: p.blend,
        loadOp: p.loadOp,
        isFinalPresent: p.isFinalPresent,
        feedback: Boolean(p.feedback),
        scale,
        drawMode: p.drawMode,
        instanceStrideBytes: p.isFinalPresent ? undefined : strideBytes,
        instanceAttributes: p.isFinalPresent ? undefined : instanceAttributes,
      };
    });
    const runner = new PortableGpuWebGL2Runner(gl, specs);
    return {
      draw: (w, h, input) => runner.draw(w, h, input),
      clearOffscreen: () => runner.clearOffscreen(),
      dispose: () => runner.dispose(),
    };
  });

  // Register the authoritative Rust WASM + PortableGpu runner factory for Brushwork Studio previews
  // (WebGPU preferred, WebGL2 fallback — exact same 4-pass Naga pipeline used by exported bundles).
  registerBrushworkPortableGpuRunnerFactory(async (canvas, passes) => {
    const specs = passes as PortableGpuPassSpec[];
    try {
      const gpuRunner = await PortableGpuWebGPURunner.create(canvas, specs);
      if (gpuRunner) {
        return {
          backend: 'webgpu',
          draw: (w, h, input) => gpuRunner.draw(w, h, input),
          dispose: () => gpuRunner.dispose(),
        };
      }
    } catch {
      // Fall back to WebGL2 on a clean context attempt below.
    }
    const gl = canvas.getContext('webgl2', {
      alpha: true,
      premultipliedAlpha: true,
      preserveDrawingBuffer: true,
    });
    if (!gl) return null;
    try {
      const glRunner = new PortableGpuWebGL2Runner(gl, specs);
      return {
        backend: 'webgl2',
        draw: (w, h, input) => glRunner.draw(w, h, input),
        dispose: () => glRunner.dispose(),
      };
    } catch {
      gl.getExtension('WEBGL_lose_context')?.loseContext();
      return null;
    }
  });
}
