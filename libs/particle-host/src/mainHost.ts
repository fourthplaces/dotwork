// Multi-surface Main-Thread Particle StageHost + AuthoringHost.
// Shares ONE CompiledBook across N live sibling canvases (e.g. Scene 1 beside Scene 6 of The Gull,
// or Crafted beside a Rolled painterly take), with full 6-block DSL parity via sampler.ts:
//   Roll (Sweet | Explore | Wild), Sweep 4, Preview, Morph A↔B, Pick subset, Locks,
//   + Save Current / Remove Variant, Spawn Surface, Undo/Redo, and River/Apart Transitions.

import type { StageHost } from './protocol.ts';
import { loadBrushworkWasm } from './brushworkWasm.ts';
import { subscribeBrushworkPortableGpuConfig } from './portableStageHost.ts';
import {
  createMainHostState,
  type MainHostOps,
  type MainStageHostOptions,
} from './mainHost/context.ts';
import { createMainHostNativeBackend } from './mainHost/nativeBackend.ts';
import { createMainHostPaintingAndLoop } from './mainHost/paintingAndLoop.ts';
import { createMainHostCompileAndTransitions } from './mainHost/compileAndTransitions.ts';
import { createMainHostAuthoring } from './mainHost/authoring.ts';
import { createMainHostCommands } from './mainHost/commands.ts';

export type { MainStageHostOptions } from './mainHost/context.ts';

export function createMainStageHost(
  fallbackCanvas: HTMLCanvasElement,
  options: MainStageHostOptions = {},
): StageHost {
  const state = createMainHostState(fallbackCanvas, options);
  const ops = {} as MainHostOps;

  const nativeBackend = createMainHostNativeBackend(state, ops);
  const painting = createMainHostPaintingAndLoop(state, ops);
  const compile = createMainHostCompileAndTransitions(state, ops);
  const authoringMod = createMainHostAuthoring(state, ops);
  const commands = createMainHostCommands(state, ops);

  Object.assign(ops, nativeBackend, painting, compile, {
    spawnSurfaceInternal: authoringMod.spawnSurfaceInternal,
    getAuthoring: () => authoringMod.authoring,
    send: commands.send,
    dispose: commands.dispose,
  });

  state.unsubPortableConfig = subscribeBrushworkPortableGpuConfig(() => {
    if (state.disposed || !state.book) return;
    const activeSlot = state.getActiveSurface();
    nativeBackend.syncNativeBackend(state.book, activeSlot ? activeSlot.sceneIndex : 0);
  });

  void loadBrushworkWasm()
    .then(() => {
      if (state.disposed || !state.book) return;
      const activeSlot = state.getActiveSurface();
      nativeBackend.syncNativeBackend(state.book, activeSlot ? activeSlot.sceneIndex : 0);
    })
    .catch(() => {
      // Headless/no-WASM test environments continue on js-fallback cleanly.
    });

  return {
    send: commands.send,
    subscribe(listener) {
      state.listeners.add(listener);
      return () => {
        state.listeners.delete(listener);
      };
    },
    captureFrame: commands.captureFrame,
    dispose: commands.dispose,
    authoring: authoringMod.authoring,
    interaction: authoringMod.interaction,
  };
}
