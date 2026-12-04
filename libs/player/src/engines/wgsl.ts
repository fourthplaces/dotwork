// `engines/wgsl`: dispatches compiled GPU shader skins to the lean binary-arena `shader.ts`
// engine (WebGPU primary -> direct WebGL2 fallback), and lazy-loads `legacy-canvas.ts` only for
// uncompiled single-node legacy skins (`poster`, `riso`, `pop`).

import { createShaderEngine } from './shader.ts';
import type { CreateEngine, EngineContext } from './types.ts';

export const createEngine: CreateEngine = async (ctx: EngineContext) => {
  const hasCompiledShaders = Object.keys(ctx.bundle.baked?.shaders ?? {}).length > 0;
  if (hasCompiledShaders) {
    return createShaderEngine(ctx);
  }
  const { createLegacyCanvasEngine } = await import('./legacy-canvas.ts');
  return createLegacyCanvasEngine(ctx);
};
