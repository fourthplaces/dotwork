// End-to-end tests for the authoritative Rust WASM + PortableGpu Brushwork Studio host:
// - Real `pkg-brushwork` WASM `native_gaps()` eligibility oracle
// - `createPortableBrushworkStageHost`: `bookLoaded` facts, live 0-rebuild `previewControl`
//   (`style.*`, `entity.x/y/size/visible`) & atomic `clearPreviewControl()` restoration
// - `createBrushworkEnginePlugin`: seamless routing & fresh-canvas swapping between
//   `rust-wasm-gpu` (0-gap native books) and `js-fallback` (explicitly gapped `brushwork-js` books)

import { describe, it, before, afterEach } from 'node:test';
import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import type { RendererFact } from '@dotwork/stage-protocol';
import type { BookDocument } from '../src/bookTypes.ts';
import { initBrushworkWasmSync } from '../src/brushworkWasm.ts';
import {
  buildPreviewPatchForControl,
  createPortableBrushworkStageHost,
  evaluateBrushworkNativeEligibility,
  formatNativeGapSummary,
  registerBrushworkPortableGpuRunnerFactory,
  setBrushworkPortableGpuSpec,
  type BrushworkPortableGpuDrawInput,
  type BrushworkPortableGpuRunner,
} from '../src/portableStageHost.ts';
import { createBrushworkEnginePlugin } from '../src/enginePlugin.ts';

function nativeBook(): BookDocument {
  return {
    name: 'Native Study',
    palette: { ground: '#0e121c' },
    look: { paper: 0.2, relief: 0.4 },
    entities: {
      orb: {
        dots: 64,
        forms: {
          main: {
            painting: { shape: 'orb', colours: ['#f6d365', '#fda085'] },
            flows: [{ kind: 'orbit', duration: 4.0 }],
          },
        },
      },
    },
    scenes: [
      {
        name: 'Dawn',
        holds: {
          orb: { at: [0, 0], size: 0.4, depth: 0.0 },
        },
      },
    ],
  } as unknown as BookDocument;
}

function gappedBook(): BookDocument {
  return {
    name: 'JS-Fallback Study',
    entities: {
      globe: {
        dots: 48,
        forms: {
          main: {
            painting: { shape: 'earth', dots: 48 },
          },
        },
      },
    },
    scenes: [
      {
        name: 'Orbit',
        holds: {
          globe: { at: [0, 0], size: 0.5, depth: 0.0 },
        },
      },
    ],
  } as unknown as BookDocument;
}

function createMockCanvas() {
  const listeners = new Map<string, Set<(...args: unknown[]) => void>>();
  let removed = false;
  return {
    width: 640,
    height: 480,
    clientWidth: 640,
    clientHeight: 480,
    style: {} as Record<string, string>,
    get removed() {
      return removed;
    },
    remove() {
      removed = true;
    },
    addEventListener(type: string, fn: (...args: unknown[]) => void) {
      let set = listeners.get(type);
      if (!set) {
        set = new Set();
        listeners.set(type, set);
      }
      set.add(fn);
    },
    removeEventListener(type: string, fn: (...args: unknown[]) => void) {
      listeners.get(type)?.delete(fn);
    },
    getContext() {
      return null;
    },
    toDataURL() {
      return 'data:image/png;base64,AA==';
    },
  };
}

function createMockContainer() {
  const children: ReturnType<typeof createMockCanvas>[] = [];
  return {
    children,
    clientWidth: 640,
    clientHeight: 480,
    offsetWidth: 640,
    offsetHeight: 480,
    getBoundingClientRect: () => ({ width: 640, height: 480 }),
    ownerDocument: {
      createElement(tag: string) {
        assert.equal(tag, 'canvas');
        return createMockCanvas();
      },
    },
    appendChild(el: ReturnType<typeof createMockCanvas>) {
      children.push(el);
      return el;
    },
  };
}

async function flushMicrotasks(): Promise<void> {
  for (let i = 0; i < 6; i++) {
    await Promise.resolve();
  }
}

describe('Portable Brushwork StageHost & Engine Routing', () => {
  before(() => {
    const wasmBytes = readFileSync(
      new URL('../wasm/pkg-brushwork/brushwork_wasm_bg.wasm', import.meta.url),
    );
    initBrushworkWasmSync(wasmBytes);
  });

  afterEach(() => {
    registerBrushworkPortableGpuRunnerFactory(null);
  });

  it('evaluates native eligibility against real Rust native_gaps()', () => {
    const ok = evaluateBrushworkNativeEligibility(nativeBook());
    assert.equal(ok.eligible, true);
    assert.deepEqual(ok.gaps, []);
    assert.equal(ok.reason, null);
    assert.match(formatNativeGapSummary(ok.gaps), /Native GPU/);

    const gapped = evaluateBrushworkNativeEligibility(gappedBook());
    assert.equal(gapped.eligible, false);
    assert.ok(gapped.gaps.some((g) => g.kind === 'unsupportedShape' && g.shape === 'earth'));
    assert.match(formatNativeGapSummary(gapped.gaps), /earth/);
  });

  it('scales nested child preview deltas by parent hold size', () => {
    const nested = {
      name: 'Nested',
      entities: {},
      scenes: [
        {
          name: 'Main',
          holds: {
            house: {
              at: [0.1, 0.2],
              size: 0.5,
              children: {
                window: { at: [0.2, -0.1], size: 0.4 },
              },
            },
          },
        },
      ],
    } as unknown as BookDocument;

    const patch = buildPreviewPatchForControl(nested, 0, 'entity.x', 0.4, 'window');
    assert.ok(patch?.entities?.window);
    assert.ok(Math.abs((patch.entities.window.offsetX ?? 0) - 0.1) < 1e-6);
  });

  it('runs real WASM simulation, emits bookLoaded, and applies/clears transactional preview patches', async () => {
    const draws: Array<{
      width: number;
      height: number;
      instanceCount: number;
      params: Float32Array;
      instances: Uint8Array;
    }> = [];
    const mockRunner: BrushworkPortableGpuRunner = {
      backend: 'webgpu',
      draw(width: number, height: number, input: BrushworkPortableGpuDrawInput) {
        draws.push({
          width,
          height,
          instanceCount: input.instanceCount,
          params: new Float32Array(
            input.paramsUniformBytes.slice().buffer,
          ),
          instances: input.instanceBytes.slice(),
        });
      },
      dispose() {},
    };

    const canvas = createMockCanvas() as unknown as HTMLCanvasElement;
    const host = createPortableBrushworkStageHost(canvas, {
      passes: [{ id: 'strokes' }],
      runnerFactory: async () => mockRunner,
    });

    const facts: RendererFact[] = [];
    host.subscribe((f) => facts.push(f));
    host.send({ kind: 'mount', width: 640, height: 480, dpr: 1 });
    host.send({ kind: 'setPlaying', playing: false });
    host.send({ kind: 'setBook', book: nativeBook() as unknown as Record<string, unknown> });

    await flushMicrotasks();

    const loaded = facts.find((f) => f.kind === 'bookLoaded');
    assert.ok(loaded && loaded.kind === 'bookLoaded', 'must emit bookLoaded fact');
    assert.equal(loaded.dotCount, 64);
    assert.ok(loaded.rects['orb'], 'bookLoaded must include orb rect');

    assert.ok(draws.length >= 1);
    const baseline = draws[draws.length - 1]!;
    assert.equal(baseline.instanceCount, 64);

    // 1. Live style knob preview mutates BrushworkParams in-place
    const okStyle = host.authoring?.previewControl?.('style.paper', 0.9);
    assert.equal(okStyle, true);
    const afterStyle = draws[draws.length - 1]!;
    assert.notDeepEqual(Array.from(afterStyle.params), Array.from(baseline.params));

    // 2. Live entity placement & visibility preview
    assert.equal(host.authoring?.previewControl?.('entity.x', 0.35, 'orb'), true);
    const afterMove = draws[draws.length - 1]!;
    assert.equal(afterMove.instanceCount, 64);
    assert.notDeepEqual(Array.from(afterMove.instances), Array.from(baseline.instances));

    assert.equal(host.authoring?.previewControl?.('entity.visible', false, 'orb'), true);
    const afterHide = draws[draws.length - 1]!;
    assert.equal(afterHide.instanceCount, 0);

    // 3. Atomic clearPreviewControl restores exact baseline params & instanceCount
    host.authoring?.clearPreviewControl?.();
    const afterClear = draws[draws.length - 1]!;
    assert.equal(afterClear.instanceCount, 64);
    assert.deepEqual(Array.from(afterClear.params), Array.from(baseline.params));

    host.dispose();
  });

  it('routes native 0-gap books to rust-wasm-gpu and swaps cleanly on a fresh canvas for gapped books', async () => {
    let createdRunners = 0;
    registerBrushworkPortableGpuRunnerFactory(async () => {
      createdRunners += 1;
      return {
        backend: 'webgpu',
        draw() {},
        dispose() {},
      };
    });

    const plugin = createBrushworkEnginePlugin();
    plugin.configureRuntime({
      portableGpu: { passes: [{ id: 'strokes' }], maxInstances: 4096 },
    });

    const host = plugin.createHost({
      surfaceId: 'main',
      initialPayload: nativeBook(),
    } as unknown as Parameters<typeof plugin.createHost>[0]);

    const container = createMockContainer();
    host.authoring?.attachSurfaceElement?.('main', container as unknown as HTMLElement);
    await flushMicrotasks();

    const authoring = host.authoring as unknown as {
      getActiveEngineMode?: () => string | null;
      getNativeGaps?: () => Array<{ kind: string; shape?: string }>;
    };

    assert.equal(authoring.getActiveEngineMode?.(), 'rust-wasm-gpu');
    assert.equal(authoring.getNativeGaps?.().length, 0);
    assert.equal(container.children.length, 1);
    assert.equal(createdRunners, 1);

    // Switch to a gapped JS-only book -> must swap onto a FRESH canvas in js-fallback mode
    host.send({ kind: 'applyPayload', payload: gappedBook() });
    await flushMicrotasks();

    assert.equal(authoring.getActiveEngineMode?.(), 'js-fallback');
    assert.ok(
      authoring.getNativeGaps?.().some((g) => g.kind === 'unsupportedShape' && g.shape === 'earth'),
    );
    assert.equal(container.children.length, 2, 'mode swap must create a fresh <canvas>');
    assert.equal(container.children[0]!.removed, true, 'previous <canvas> must be removed');

    // Switch back to native 0-gap book -> must swap cleanly back to rust-wasm-gpu on a fresh canvas
    host.send({ kind: 'applyPayload', payload: nativeBook() });
    await flushMicrotasks();

    assert.equal(authoring.getActiveEngineMode?.(), 'rust-wasm-gpu');
    assert.equal(authoring.getNativeGaps?.().length, 0);
    assert.equal(container.children.length, 3, 'returning to native mode must create a fresh <canvas>');
    assert.equal(createdRunners, 2);

    host.dispose();
  });
});
