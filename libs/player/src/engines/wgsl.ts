// `engines/wgsl`: dispatches compiled GPU shader skins to the lean binary-arena `shader.ts`
// engine (WebGPU primary -> direct WebGL2 fallback, backed by `@dotwork/render-host/gpu` + `pkg-player`).

import { DotworkError } from '../types.ts';
import { createShaderEngine } from './shader.ts';
import type { CreateEngine, EngineContext } from './types.ts';

export const createEngine: CreateEngine = async (ctx: EngineContext) => {
  const hasCompiledShaders = Object.keys(ctx.bundle.baked?.shaders ?? {}).length > 0;
  if (!hasCompiledShaders) {
    throw new DotworkError(
      'engine',
      'This skin bundle has no compiled WGSL/GLSL shaders. Re-compile the skin with `dotwork compile` before playing.',
    );
  }
  return createShaderEngine(ctx);
};
