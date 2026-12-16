// End-to-end tests for the unified Studio StageHost (`createMainStageHost` + `PortableBrushworkRenderer`):
// - Real `pkg-brushwork` WASM `native_gaps()` eligibility oracle (including arrow key checks)
// - Multi-scene (`calm` + `storm`) paused `goToScene` emitting `playtestSynced` + fresh `rectsUpdated`
//   + rendering exact destination scene (`stepBetween(i, i, 1)`) with zero scene-0 rebuild flash
// - Independent `playing` vs `calm`, `captureFrames` on native GPU, live 0-rebuild `previewControl`
//   (`style.*`, `entity.x/visible`) & atomic `clearPreviewControl()` restoration
// - Seamless backend swap (`rust-wasm-gpu` <-> `js-fallback`) preserving session state, plus
//   fresh-canvas WebGPU -> WebGL2 fallback proof (never reusing a WebGPU-claimed `<canvas>`)

import { describe, it, before, afterEach } from 'node:test';
import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import type { RendererFact } from '@dotwork/stage-protocol';
import type { BookDocument } from '../src/bookTypes.ts';
import { initBrushworkWasmSync } from '../src/brushworkWasm.ts';
import {
  buildPreviewPatchForControl,
  createPortableBrushworkRenderer,
  evaluateBrushworkNativeEligibility,
  formatNativeGapSummary,
  registerBrushworkPortableGpuRunnerFactory,
  type BrushworkPortableGpuDrawInput,
} from '../src/portableStageHost.ts';
import { createBrushworkEnginePlugin } from '../src/enginePlugin.ts';
import { computeRoleRemapPairsFromBook } from '../src/mainHostBackplates.ts';

function multiSceneNativeBook(): BookDocument {
  return {
    name: 'Two Scene Study',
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
      bolt: {
        dots: 32,
        forms: {
          main: {
            painting: { shape: 'ring', colours: ['#93c5fd', '#ffffff'] },
          },
        },
      },
    },
    scenes: [
      {
        name: 'calm',
        holds: {
          orb: { at: [-0.2, 0], size: 0.4, depth: 0.0 },
        },
      },
      {
        name: 'storm',
        holds: {
          bolt: { at: [0.25, 0.1], size: 0.35, depth: 0.0 },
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
    parentElement: null as unknown,
    get removed() {
      return removed;
    },
    remove() {
      removed = true;
      this.parentElement = null;
    },
    getBoundingClientRect: () => ({ left: 0, top: 0, width: 640, height: 480 }),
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
      el.parentElement = this;
      if (!children.includes(el)) children.push(el);
      return el;
    },
  };
}

async function flushMicrotasks(): Promise<void> {
  for (let i = 0; i < 12; i++) {
    await new Promise((r) => setTimeout(r, 0));
  }
}

describe('Unified Studio Brushwork StageHost (Rust WASM + PortableGpu backend)', () => {
  before(() => {
    const wasmBytes = readFileSync(
      new URL('../wasm/pkg-brushwork/brushwork_wasm_bg.wasm', import.meta.url),
    );
    initBrushworkWasmSync(wasmBytes);
  });

  afterEach(() => {
    registerBrushworkPortableGpuRunnerFactory(null);
  });

  it('evaluates native eligibility against real Rust native_gaps() including arrow key checks', () => {
    const ok = evaluateBrushworkNativeEligibility(multiSceneNativeBook());
    assert.equal(ok.eligible, true);
    assert.deepEqual(ok.gaps, []);
    assert.equal(ok.reason, null);
    assert.match(formatNativeGapSummary(ok.gaps), /Native GPU/);

    const gapped = evaluateBrushworkNativeEligibility(gappedBook());
    assert.equal(gapped.eligible, false);
    assert.ok(gapped.gaps.some((g) => g.kind === 'unsupportedShape' && g.shape === 'earth'));
    assert.match(formatNativeGapSummary(gapped.gaps), /earth/);

    const badArrowBook = {
      name: 'Unknown Arrow Key',
      entities: {
        orb: {
          dots: 32,
          forms: {
            main: {
              painting: { shape: 'orb', colours: ['#ffffff'] },
              arrows: [{ path: [[-0.5, 0], [0.5, 0]], mysteryKey: true }],
            },
          },
        },
      },
      scenes: [{ name: 'S', holds: { orb: { at: [0, 0], size: 0.4 } } }],
    };
    const badArrow = evaluateBrushworkNativeEligibility(badArrowBook);
    assert.equal(badArrow.eligible, false);
    assert.ok(badArrow.gaps.some((g) => g.kind === 'unsupportedFormFeature' && g.feature === 'arrows'));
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

  it('renders multi-scene paused navigation, emits playtestSynced & fresh rects, captures frames, and previews transactionally', async () => {
    const draws: Array<{
      instanceCount: number;
      params: Float32Array;
      instances: Uint8Array;
    }> = [];
    let canvasesCreatedForGpu = 0;

    registerBrushworkPortableGpuRunnerFactory(async (createFreshCanvas) => {
      // Simulate WebGPU failing on canvas 1, removing it, and WebGL2 succeeding on fresh canvas 2.
      const rejectedWebGpuCanvas = createFreshCanvas();
      canvasesCreatedForGpu += 1;
      rejectedWebGpuCanvas.remove();

      const webglCanvas = createFreshCanvas();
      canvasesCreatedForGpu += 1;
      return {
        backend: 'webgl2',
        canvas: webglCanvas,
        draw(_w: number, _h: number, input: BrushworkPortableGpuDrawInput) {
          draws.push({
            instanceCount: input.instanceCount,
            params: new Float32Array(input.paramsUniformBytes.slice().buffer),
            instances: input.instanceBytes.slice(),
          });
        },
        dispose() {},
      };
    });

    const plugin = createBrushworkEnginePlugin();
    plugin.configureRuntime({
      portableGpu: { passes: [{ id: 'strokes' }], maxInstances: 4096 },
    });

    const host = plugin.createHost({
      surfaceId: 'main',
      initialPayload: multiSceneNativeBook(),
    } as unknown as Parameters<typeof plugin.createHost>[0]);

    const facts: RendererFact[] = [];
    host.subscribe((f) => facts.push(f));

    const container = createMockContainer();
    host.authoring?.attachSurfaceElement?.('main', container as unknown as HTMLElement);
    host.send({ kind: 'setPlaying', playing: false });
    await flushMicrotasks();

    const authoring = host.authoring as unknown as {
      getActiveEngineMode?: () => string | null;
      getNativeGaps?: () => Array<{ kind: string; shape?: string }>;
    };

    assert.equal(authoring.getActiveEngineMode?.(), 'rust-wasm-gpu');
    assert.equal(authoring.getNativeGaps?.().length, 0);
    assert.equal(canvasesCreatedForGpu, 2, 'WebGPU failure must allocate a fresh second canvas for WebGL2');
    assert.equal(container.children[1]!.removed, true, 'failed WebGPU canvas must be removed');
    assert.ok(draws.length >= 1);
    assert.equal(draws[draws.length - 1]!.instanceCount, 64, 'scene 0 (calm) draws 64 orb dots');

    // P0-1 & P0-2 proof: while PAUSED, tap scene 1 ("storm") -> must render 32 bolt dots,
    // emit playtestSynced with sceneIndex === 1, and emit fresh rectsUpdated for "bolt"!
    const factCountBeforeTap = facts.length;
    host.send({ kind: 'goToScene', sceneIndex: 1 });
    const afterTapFacts = facts.slice(factCountBeforeTap);
    const playtest = [...afterTapFacts].reverse().find((f) => f.kind === 'playtestSynced');
    assert.ok(playtest && playtest.kind === 'playtestSynced', 'goToScene must emit playtestSynced');
    assert.equal(playtest.playtest.activeSceneIndex, 1, 'playtestSynced must report activeSceneIndex 1');

    const rectsFact = [...afterTapFacts].reverse().find((f) => f.kind === 'rectsUpdated');
    assert.ok(rectsFact && rectsFact.kind === 'rectsUpdated', 'goToScene must emit fresh rectsUpdated');
    assert.ok(rectsFact.rects['bolt'], 'rectsUpdated must contain storm entity "bolt"');
    assert.equal(rectsFact.rects['orb'], undefined, 'rectsUpdated must not leak stale calm entity "orb"');
    assert.equal(draws[draws.length - 1]!.instanceCount, 32, 'paused goToScene must render storm (32 bolt dots)');

    // Rebuild on scene 1 via applyPayload (simulated .pc edit) -> must stay settled on scene 1 (ZERO scene-0 flash!)
    const drawsBeforeReload = draws.length;
    const editedNative = multiSceneNativeBook();
    (editedNative as unknown as { look: Record<string, unknown> }).look.paper = 0.35;
    host.send({ kind: 'applyPayload', payload: editedNative });
    await flushMicrotasks();
    const reloadDraws = draws.slice(drawsBeforeReload);
    assert.ok(reloadDraws.length >= 1, 'rebuild must redraw immediately');
    for (const d of reloadDraws) {
      assert.equal(d.instanceCount, 32, 'rebuilding while on scene 1 must never flash scene 0 (64 dots)');
    }

    // Independent playing & calm: toggling calm off while paused must NOT resume playing or trigger draws!
    const drawsBeforeCalm = draws.length;
    host.send({ kind: 'setCalm', calm: true });
    host.send({ kind: 'setCalm', calm: false });
    const latestPlayback = [...facts].reverse().find((f) => f.kind === 'playbackSynced');
    assert.ok(latestPlayback && latestPlayback.kind === 'playbackSynced');
    assert.equal(latestPlayback.playback.calm, false, 'calm flag toggled back to false cleanly');
    assert.equal(draws.length, drawsBeforeCalm, 'setCalm(false) while paused must not unpause Studio');

    // Live transactional previewControl + atomic clearPreviewControl on scene 1 ("bolt")
    const baseline = draws[draws.length - 1]!;
    assert.equal(host.authoring?.previewControl?.('style.paper', 0.9), true);
    assert.notDeepEqual(
      Array.from(draws[draws.length - 1]!.params),
      Array.from(baseline.params),
    );
    assert.equal(host.authoring?.previewControl?.('entity.visible', false, 'bolt'), true);
    assert.equal(draws[draws.length - 1]!.instanceCount, 0);
    host.authoring?.clearPreviewControl?.();
    assert.equal(draws[draws.length - 1]!.instanceCount, 32);
    assert.deepEqual(
      Array.from(draws[draws.length - 1]!.params),
      Array.from(baseline.params),
    );

    // captureFrames on native GPU must emit framesCaptured with matching frame count
    host.send({ kind: 'captureFrames', requestId: 'req-1', times: [0, 0.5, 1.0] });
    const captured = facts.find((f) => f.kind === 'framesCaptured' && f.requestId === 'req-1');
    assert.ok(captured && captured.kind === 'framesCaptured');
    assert.equal(captured.frames.length, 3);

    // P0-2 proof: captureFrame() captures from the live native canvas (not the hidden JS canvas)
    const snap = await host.captureFrame?.({ time: 0.25 });
    assert.ok(snap && snap.dataUrl.startsWith('data:image/png'), 'captureFrame must capture live native canvas');

    // P1-5 proof: setStyle updates native GPU params uniform immediately
    const paramsBeforeStyle = Array.from(draws[draws.length - 1]!.params);
    host.send({
      kind: 'setStyle',
      style: { look: 'brushed', knobs: { fat: 1, vivid: 1.8 }, overrides: { paper: 0.85 } },
    });
    assert.notDeepEqual(
      Array.from(draws[draws.length - 1]!.params),
      paramsBeforeStyle,
      'setStyle must reach native PortableGpu params',
    );

    // P1-7 proof: storyboard scrub + resetSim work natively without compiled JS show
    host.send({ kind: 'setDriver', driver: 'storyboard', value: 0.0 });
    assert.equal(draws[draws.length - 1]!.instanceCount, 64, 'storyboard 0.0 scrubs back to calm (64 dots)');
    host.send({ kind: 'resetSim' });
    assert.equal(authoring.getActiveEngineMode?.(), 'rust-wasm-gpu', 'resetSim stays native cleanly');

    // P1-4 proof: unknown highlight id does not blank the scene; isolate on known id renders only that entity
    host.send({ kind: 'setHighlight', entityIds: ['does_not_exist'], mode: 'isolate' });
    assert.ok(draws[draws.length - 1]!.instanceCount > 0, 'unknown highlight id must not blank native stage');
    host.send({ kind: 'setHighlight', entityIds: null });

    // Stage E2 proof: role override executes natively on `rust-wasm-gpu` (ZERO JS fallback!)
    const drawsBeforeRole = draws.length;
    host.send({ kind: 'applyControl', control: { kind: 'role', role: 'accent', colour: '#ff00aa' } });
    await flushMicrotasks();
    assert.equal(authoring.getActiveEngineMode?.(), 'rust-wasm-gpu', 'role override must stay on native rust-wasm-gpu');
    assert.ok(draws.length > drawsBeforeRole, 'role override must re-render native PortableGpu frame');

    // Switch to a gapped JS-only book -> stays in js-fallback with exact native_gaps()!
    host.send({ kind: 'applyPayload', payload: gappedBook() });
    await flushMicrotasks();
    assert.equal(authoring.getActiveEngineMode?.(), 'js-fallback');
    assert.ok(
      authoring.getNativeGaps?.().some((g) => g.kind === 'unsupportedShape' && g.shape === 'earth'),
    );

    host.dispose();
  });

  it('survives a native draw exception without throwing and isolates a nested child cleanly', async () => {
    let shouldThrowNextDraw = false;
    let drawCount = 0;
    let lastInstanceCount = -1;
    registerBrushworkPortableGpuRunnerFactory(async (createFreshCanvas) => {
      const canvas = createFreshCanvas();
      return {
        backend: 'webgpu',
        canvas,
        draw(_w: number, _h: number, input: BrushworkPortableGpuDrawInput) {
          drawCount += 1;
          if (shouldThrowNextDraw) {
            shouldThrowNextDraw = false;
            throw new Error('simulated GPU draw failure');
          }
          lastInstanceCount = input.instanceCount;
        },
        dispose() {},
      };
    });

    const nestedBook = {
      name: 'Nested Isolate Study',
      entities: {
        house: {
          dots: 40,
          forms: { main: { painting: { shape: 'orb', colours: ['#ffffff'] } } },
        },
        lamp: {
          dots: 32,
          forms: { main: { painting: { shape: 'orb', colours: ['#f6d365'] } } },
        },
      },
      scenes: [
        {
          name: 'Night',
          holds: {
            house: {
              at: [0, 0],
              size: 0.5,
              children: {
                lamp: { at: [0.1, 0], size: 0.4 },
              },
            },
          },
        },
      ],
    } as unknown as BookDocument;

    const plugin = createBrushworkEnginePlugin();
    plugin.configureRuntime({
      portableGpu: { passes: [{ id: 'strokes' }], maxInstances: 4096 },
    });
    const host = plugin.createHost({
      surfaceId: 'main',
      initialPayload: nestedBook,
    } as unknown as Parameters<typeof plugin.createHost>[0]);

    const container = createMockContainer();
    host.authoring?.attachSurfaceElement?.('main', container as unknown as HTMLElement);
    host.send({ kind: 'setPlaying', playing: false });
    await flushMicrotasks();

    const authoring = host.authoring as unknown as {
      getActiveEngineMode?: () => string | null;
    };
    assert.equal(authoring.getActiveEngineMode?.(), 'rust-wasm-gpu');
    assert.ok(drawCount >= 1);

    // P1-4 proof: isolating nested child "lamp" must draw ONLY lamp's 32 dots (not 0 via hidden parent!)
    assert.equal(lastInstanceCount, 72, 'unfiltered scene draws house (40) + lamp (32)');
    host.send({ kind: 'setHighlight', entityIds: ['lamp'], mode: 'isolate' });
    assert.equal(authoring.getActiveEngineMode?.(), 'rust-wasm-gpu');
    assert.equal(lastInstanceCount, 32, 'isolated nested child must draw exactly its own 32 dots');

    // P1-1 proof: draw exception must NOT crash host.send() — falls back cleanly to js-fallback!
    shouldThrowNextDraw = true;
    assert.doesNotThrow(() => {
      host.send({ kind: 'seek', timeSeconds: 1.0 });
    });
    await flushMicrotasks();
    assert.equal(authoring.getActiveEngineMode?.(), 'js-fallback');

    host.dispose();
  });

  it('reparents native canvas into visible board container, preserves hidden visibility on highlight, and resumes queued board spawn', async () => {
    let lastInstanceCount = -1;
    let nativeCanvasRef: ReturnType<typeof createMockCanvas> | null = null;
    registerBrushworkPortableGpuRunnerFactory(async (createFreshCanvas) => {
      const canvas = createFreshCanvas();
      nativeCanvasRef = canvas as unknown as ReturnType<typeof createMockCanvas>;
      return {
        backend: 'webgpu',
        canvas,
        draw(_w: number, _h: number, input: BrushworkPortableGpuDrawInput) {
          lastInstanceCount = input.instanceCount;
        },
        dispose() {},
      };
    });

    const bookWithHidden = {
      name: 'Board & Visibility Study',
      entities: {
        parent: {
          dots: 40,
          forms: { main: { painting: { shape: 'orb', colours: ['#ffffff'] } } },
        },
        childShown: {
          dots: 32,
          forms: { main: { painting: { shape: 'orb', colours: ['#f6d365'] } } },
        },
        childHidden: {
          dots: 32,
          forms: { main: { painting: { shape: 'orb', colours: ['#93c5fd'] } } },
        },
      },
      scenes: [
        {
          name: 'S1',
          holds: {
            parent: {
              at: [0, 0],
              size: 0.5,
              visible: false,
              children: {
                childShown: { at: [0.1, 0], size: 0.4 },
                childHidden: { at: [-0.1, 0], size: 0.4, visible: false },
              },
            },
          },
        },
        {
          name: 'S2',
          holds: {
            parent: { at: [0, 0], size: 0.5 },
          },
        },
      ],
    } as unknown as BookDocument;

    const plugin = createBrushworkEnginePlugin();
    plugin.configureRuntime({
      portableGpu: { passes: [{ id: 'strokes' }], maxInstances: 4096 },
    });
    const host = plugin.createHost({
      surfaceId: 'main',
      initialPayload: bookWithHidden,
    } as unknown as Parameters<typeof plugin.createHost>[0]);

    const facts: RendererFact[] = [];
    host.subscribe((f) => facts.push(f));

    const mainContainer = createMockContainer();
    host.authoring?.attachSurfaceElement?.('main', mainContainer as unknown as HTMLElement);
    host.send({ kind: 'setPlaying', playing: false });
    await flushMicrotasks();

    // P0-1 proof: Studio mounts CanvasBoardLayer for the first board (`surface-1`) and hides `main`.
    // Attaching `surface-1` container must re-parent the live native canvas directly inside `board1Container`!
    const boardFact = [...facts].reverse().find((f) => f.kind === 'boardSynced');
    assert.ok(boardFact && boardFact.kind === 'boardSynced' && boardFact.canvases.length === 1);
    const boardId = boardFact.canvases[0]!.id;
    const board1Container = createMockContainer();
    host.authoring?.attachSurfaceElement?.(boardId, board1Container as unknown as HTMLElement);

    assert.ok(nativeCanvasRef, 'native canvas must exist');
    assert.equal(
      (nativeCanvasRef as unknown as { parentElement: unknown }).parentElement,
      board1Container,
      'live native canvas must be mounted inside visible board container, not hidden main container',
    );
    assert.equal(
      board1Container.children[0]!.style.display,
      'none',
      'unused JS board canvas must be hidden while native GPU canvas is active',
    );

    // P1-1 proof: highlighting a hidden entity MUST NOT reveal it!
    assert.equal(lastInstanceCount, 0, 'all entities start hidden in S1');
    host.send({ kind: 'setHighlight', entityIds: ['childHidden'], mode: 'dim' });
    assert.equal(lastInstanceCount, 0, 'selecting a hidden entity must NOT reveal it');
    host.send({ kind: 'setHighlight', entityIds: null });

    // P1-2 proof: showing hidden parent reveals parent (40) + childShown (32) = 72, NOT childHidden!
    assert.equal(host.authoring?.previewControl?.('entity.visible', true, 'parent'), true);
    assert.equal(
      lastInstanceCount,
      72,
      'showing hidden parent must keep explicitly-hidden childHidden (32 dots) hidden',
    );
    // And hiding a selected entity still hides it!
    host.send({ kind: 'setHighlight', entityIds: ['parent'], mode: 'dim' });
    assert.equal(host.authoring?.previewControl?.('entity.visible', false, 'parent'), true);
    assert.equal(lastInstanceCount, 0, 'previewing visible:false on selected entity must hide it');
    host.authoring?.clearPreviewControl?.();
    host.send({ kind: 'setHighlight', entityIds: null });

    // P1-6 proof: real transition control IDs (`particle.transition.kind`, `windMode`) & preview work natively
    host.authoring?.setControl?.('particle.transition.windMode', 'still');
    host.authoring?.setControl?.('particle.transition.kind', 'river');
    host.authoring?.setControl?.('particle.transition.preview', true);
    assert.ok(facts.some((f) => f.kind === 'cueFired' && f.cueId.startsWith('preview:')));

    // P1-3 proof: double addCanvas() on native serializes fallback compile cleanly and spawns 3 boards!
    host.authoring?.addCanvas?.();
    host.authoring?.addCanvas?.();
    await flushMicrotasks();
    const afterAddBoard = [...facts].reverse().find((f) => f.kind === 'boardSynced');
    assert.ok(afterAddBoard && afterAddBoard.kind === 'boardSynced');
    assert.equal(afterAddBoard.canvases.length, 3, 'serialized double addCanvas must spawn 2 extra boards cleanly');

    host.dispose();
  });

  it('prevents fallback compile livelock, supports all procedural aliases, keeps capture playhead pure, and clears roleOverrides on setBook', async () => {
    const drawTimes: number[] = [];
    let resolveRunner!: (v: unknown) => void;
    let deferRunner = true;
    registerBrushworkPortableGpuRunnerFactory(async (createFreshCanvas) => {
      if (deferRunner) {
        await new Promise((r) => {
          resolveRunner = r;
        });
      }
      const canvas = createFreshCanvas();
      return {
        backend: 'webgpu',
        canvas,
        draw(_w: number, _h: number, input: BrushworkPortableGpuDrawInput) {
          const f32 = new Float32Array(
            input.frameUniformBytes.buffer,
            input.frameUniformBytes.byteOffset,
            4,
          );
          drawTimes.push(f32[2] ?? 0);
        },
        dispose() {},
      };
    });

    const aliasBook = {
      name: 'Alias & Capture Study',
      entities: {
        puff: { dots: 24, forms: { main: { painting: { shape: 'cloud', colours: ['#ffffff'] } } } },
        spark: { dots: 24, forms: { main: { painting: { shape: 'star', colours: ['#f6d365'] } } } },
      },
      scenes: [
        { name: 'S1', holds: { puff: { at: [0, 0], size: 0.4 } } },
        { name: 'S2', holds: { spark: { at: [0, 0], size: 0.4 } } },
      ],
    } as unknown as BookDocument;

    const plugin = createBrushworkEnginePlugin();
    plugin.configureRuntime({
      portableGpu: { passes: [{ id: 'strokes' }], maxInstances: 4096 },
    });
    const host = plugin.createHost({
      surfaceId: 'main',
      initialPayload: aliasBook,
    } as unknown as Parameters<typeof plugin.createHost>[0]);

    const facts: RendererFact[] = [];
    host.subscribe((f) => facts.push(f));
    const mainContainer = createMockContainer();
    host.authoring?.attachSurfaceElement?.('main', mainContainer as unknown as HTMLElement);
    host.send({ kind: 'setPlaying', playing: false });

    // 1. While native runner is still pending, captureFrame MUST return null (never scrape hidden JS canvas!)
    const unreadyCap = await host.captureFrame?.({ format: 'png' });
    assert.equal(unreadyCap, null, 'unready native captureFrame must return null instead of hidden JS canvas');

    // Now finish native GPU init
    deferRunner = false;
    resolveRunner(undefined);
    await flushMicrotasks();

    // 2. Timed captureFrame({ time: 9 }) must NOT permanently move live playhead `tick`!
    drawTimes.length = 0;
    const cap9 = await host.captureFrame?.({ format: 'png', time: 9 });
    assert.ok(cap9 && cap9.dataUrl.startsWith('data:image/png'));
    assert.ok(drawTimes.some((t) => Math.abs(t - 9) < 1e-3), 'timed capture must draw at t=9');
    assert.ok(
      Math.abs(drawTimes[drawTimes.length - 1]! - 0) < 1e-3,
      `restore after timed capture must return to t=0, got ${drawTimes[drawTimes.length - 1]}`,
    );

    // 3. Storyboard scrub capture must NOT snap away from storyboard 0.25!
    host.send({ kind: 'setDriver', driver: 'storyboard', value: 0.25 });
    const sbCap = await host.captureFrame?.({ format: 'png' });
    assert.ok(sbCap && sbCap.dataUrl.startsWith('data:image/png'));

    // 4. `role.*` executes natively on `rust-wasm-gpu` without falling back to JS, and JS-only
    //    transition fallback (`burst`) on `cloud`/`star` procedural aliases succeeds with ZERO `loadFailed`!
    drawTimes.length = 0;
    host.send({ kind: 'applyControl', control: { kind: 'role', role: 'puff', colour: '#ff0000' } });
    assert.ok(drawTimes.length > 0, 'role control must render natively on rust-wasm-gpu');
    host.authoring?.setControl?.('particle.transition.kind', 'burst');
    await flushMicrotasks();
    assert.equal(
      facts.filter((f) => f.kind === 'loadFailed').length,
      0,
      'JS fallback on cloud/star aliases must succeed without loadFailed',
    );

    // 5. `setDocument` clears `roleOverrides` & transition fallback and returns cleanly to `rust-wasm-gpu`!
    drawTimes.length = 0;
    host.send({ kind: 'setDocument', document: aliasBook, sceneIndex: 0 });
    await flushMicrotasks();
    assert.ok(drawTimes.length > 0, 'setDocument must clear overrides and resume native GPU rendering');

    // 6. Failed JS fallback compile on empty-scenes book MUST NOT livelock!
    const brokenBook = { name: 'Broken', entities: {}, scenes: [] } as unknown as BookDocument;
    host.send({ kind: 'setDocument', document: brokenBook, sceneIndex: 0 });
    host.authoring?.addCanvas?.();
    await flushMicrotasks();
    const failedCount = facts.filter((f) => f.kind === 'loadFailed').length;
    assert.ok(failedCount >= 1 && failedCount <= 3, `failed fallback must terminate immediately, got ${failedCount} loadFailed`);

    host.dispose();
  });

  it('isolates cross-generation fallback queues, samples paused native filmstrip transitions, animates paused replay, and falls back honestly on JS-only transition families', async () => {
    const drawnCounts: number[] = [];
    let rafCallbacks: Array<FrameRequestCallback> = [];
    const origRaf = globalThis.requestAnimationFrame;
    const origCaf = globalThis.cancelAnimationFrame;
    globalThis.requestAnimationFrame = ((cb: FrameRequestCallback) => {
      rafCallbacks.push(cb);
      return rafCallbacks.length;
    }) as typeof requestAnimationFrame;
    globalThis.cancelAnimationFrame = (() => {}) as typeof cancelAnimationFrame;

    try {
      let deferRunner = true;
      let resolveRunner!: (v: unknown) => void;
      registerBrushworkPortableGpuRunnerFactory(async (createFreshCanvas) => {
        if (deferRunner) {
          await new Promise((r) => {
            resolveRunner = r;
          });
        }
        const canvas = createFreshCanvas();
        return {
          backend: 'webgpu',
          canvas,
          draw(_w: number, _h: number, input: BrushworkPortableGpuDrawInput) {
            drawnCounts.push(input.instanceCount);
          },
          dispose() {},
        };
      });

      const twoSceneBook = {
        name: 'Filmstrip Transition Study',
        entities: {
          a: { dots: 32, forms: { main: { painting: { shape: 'orb', colours: ['#ffffff'] } } } },
          b: { dots: 64, forms: { main: { painting: { shape: 'orb', colours: ['#f6d365'] } } } },
        },
        scenes: [
          { name: 'S1', holds: { a: { at: [-0.3, 0], size: 0.3 } } },
          { name: 'S2', holds: { b: { at: [0.3, 0], size: 0.3 } } },
        ],
      } as unknown as BookDocument;

      const plugin = createBrushworkEnginePlugin();
      plugin.configureRuntime({
        portableGpu: { passes: [{ id: 'strokes' }], maxInstances: 4096 },
      });
      const host = plugin.createHost({
        surfaceId: 'main',
        initialPayload: twoSceneBook,
      } as unknown as Parameters<typeof plugin.createHost>[0]);

      const facts: RendererFact[] = [];
      host.subscribe((f) => facts.push(f));
      const mainContainer = createMockContainer();
      host.authoring?.attachSurfaceElement?.('main', mainContainer as unknown as HTMLElement);
      host.send({ kind: 'setPlaying', playing: false });

      // 1. Unready native `captureFrames` MUST emit `exportFailed` instead of silent empty `framesCaptured`!
      host.send({ kind: 'captureFrames', requestId: 'req-unready', times: [0, 0.5] });
      assert.ok(
        facts.some((f) => f.kind === 'exportFailed' && f.requestId === 'req-unready'),
        'unready native captureFrames must emit exportFailed',
      );

      // Finish native GPU init
      await Promise.resolve();
      deferRunner = false;
      resolveRunner?.(undefined);
      await flushMicrotasks();

      // 2. Paused filmstrip transition sampling (`S1 -> S2` then `seek(0)` vs `seek(2)` vs `seek(4)`)
      //    must sample intermediate `stepBetween(0, 1, p)` (showing `a` leaving & `b` entering = 96 dots mid-transition!)
      host.authoring?.setControl?.('render.scene', 'S2');
      // Interactive click while paused settles on S2 (64 dots)
      assert.equal(drawnCounts[drawnCounts.length - 1], 64, 'interactive paused click must show S2 settled');
      // Now seek t=0 -> start of transition S1 (32 dots), t=2 -> mid-transition (both a+b = 96 dots), t=4 -> S2 (64 dots)!
      host.send({ kind: 'seek', timeSeconds: 0 });
      assert.equal(drawnCounts[drawnCounts.length - 1], 32, 'filmstrip t=0 must show S1 start of transition');
      host.send({ kind: 'seek', timeSeconds: 2 });
      assert.equal(drawnCounts[drawnCounts.length - 1], 96, 'filmstrip t=2 must show mid-transition a+b');
      host.send({ kind: 'seek', timeSeconds: 4 });
      assert.equal(drawnCounts[drawnCounts.length - 1], 64, 'filmstrip t=4 must reach settled S2');

      // 3. Paused native `particle.transition.preview` schedules AND drives real 0->1 rAF progress + settlement!
      let fakeNow = 1000;
      const origPerfNow = performance.now.bind(performance);
      performance.now = () => fakeNow;
      try {
        rafCallbacks = [];
        host.authoring?.setControl?.('particle.transition.preview', true);
        assert.ok(rafCallbacks.length >= 1, 'paused native transition preview must schedule rAF animation');
        // Mid-transition at +2000ms (out of 4000ms default) must show both a+b (96 dots)!
        fakeNow = 3000;
        const midCb = rafCallbacks.shift()!;
        midCb(fakeNow);
        assert.equal(drawnCounts[drawnCounts.length - 1], 96, 'paused replay midpoint must render a+b transition');
        // End of transition at +4500ms must settle back on S2 (64 dots) and stop scheduling!
        fakeNow = 5500;
        const endCb = rafCallbacks.shift()!;
        endCb(fakeNow);
        assert.equal(drawnCounts[drawnCounts.length - 1], 64, 'paused replay end must settle on S2');
        assert.equal(rafCallbacks.length, 0, 'paused replay must stop rAF after settling');
      } finally {
        performance.now = origPerfNow;
      }

      // 4. Selecting JS-only transition (`burst` or non-native river `'wander'`) falls back honestly to JS,
      //    AND switching back to native `'wind'` recovers native GPU rendering cleanly!
      host.authoring?.setControl?.('particle.transition.kind', 'burst');
      await flushMicrotasks();
      assert.equal(
        facts.filter((f) => f.kind === 'loadFailed').length,
        0,
        'JS fallback on burst transition must succeed cleanly',
      );
      const countBeforeRecover = drawnCounts.length;
      host.authoring?.setControl?.('particle.transition.kind', 'wind');
      await flushMicrotasks();
      assert.ok(
        drawnCounts.length > countBeforeRecover,
        'switching back from burst to native wind must recover native GPU rendering',
      );
      host.authoring?.setControl?.('particle.transition.kind', 'river');
      host.authoring?.setControl?.('particle.transition.river', 'wander');
      await flushMicrotasks();
      assert.equal(
        facts.filter((f) => f.kind === 'loadFailed').length,
        0,
        'non-native river wander must fall back to JS cleanly',
      );
      // Recover native GPU via `applyPayload` (also resets `userEditedTransition`)
      host.send({ kind: 'setDocument', document: twoSceneBook, sceneIndex: 0 });
      await flushMicrotasks();

      // 5. Mid-loop renderer loss during `captureFrames` MUST emit `exportFailed` (never partial `framesCaptured`!)
      let drawThrowOnSecond = 0;
      registerBrushworkPortableGpuRunnerFactory(async (createFreshCanvas) => {
        const canvas = createFreshCanvas();
        return {
          backend: 'webgpu',
          canvas,
          draw(_w: number, _h: number, input: BrushworkPortableGpuDrawInput) {
            drawThrowOnSecond += 1;
            if (drawThrowOnSecond >= 3) throw new Error('device lost mid-capture');
            drawnCounts.push(input.instanceCount);
          },
          dispose() {},
        };
      });
      const hostMidLoss = plugin.createHost({
        surfaceId: 'main',
        initialPayload: twoSceneBook,
      } as unknown as Parameters<typeof plugin.createHost>[0]);
      const midFacts: RendererFact[] = [];
      hostMidLoss.subscribe((f) => midFacts.push(f));
      hostMidLoss.authoring?.attachSurfaceElement?.('main', createMockContainer() as unknown as HTMLElement);
      hostMidLoss.send({ kind: 'setPlaying', playing: false });
      await flushMicrotasks();
      hostMidLoss.send({ kind: 'captureFrames', requestId: 'req-mid-loss', times: [0, 0.5, 1.0] });
      assert.ok(
        midFacts.some((f) => f.kind === 'exportFailed' && f.requestId === 'req-mid-loss'),
        'mid-loop captureFrames failure must emit exportFailed',
      );
      assert.ok(
        !midFacts.some((f) => f.kind === 'framesCaptured' && f.requestId === 'req-mid-loss'),
        'mid-loop captureFrames failure must NEVER emit partial framesCaptured',
      );
      hostMidLoss.dispose();

      // Restore clean non-throwing native GPU runner factory after mid-loop failure test
      registerBrushworkPortableGpuRunnerFactory(async (createFreshCanvas) => {
        const canvas = createFreshCanvas();
        return {
          backend: 'webgpu',
          canvas,
          draw(_w: number, _h: number, input: BrushworkPortableGpuDrawInput) {
            drawnCounts.push(input.instanceCount);
          },
          dispose() {},
        };
      });

      // 6. Real-host transactional verification:
      //    (a) Paused restore `seek(0)` -> `render.scene('S1')` followed by `captureFrame({ time: 2 })`
      //        MUST capture settled S1 (32 dots), NOT a stale S2->S1 transition (96 dots)!
      host.authoring?.setControl?.('render.scene', 'S2');
      host.send({ kind: 'seek', timeSeconds: 2 });
      assert.equal(drawnCounts[drawnCounts.length - 1], 96);
      // Restore paused state: seek FIRST, then render.scene('S1')
      host.send({ kind: 'seek', timeSeconds: 0 });
      host.authoring?.setControl?.('render.scene', 'S1');
      assert.equal(drawnCounts[drawnCounts.length - 1], 32);
      // Subsequent explicit-time capture must NOT sample a latent S2->S1 transition!
      drawnCounts.length = 0;
      const capAfterRestore = await host.captureFrame?.({ format: 'png', time: 2 });
      assert.ok(capAfterRestore?.dataUrl.startsWith('data:image/png'));
      assert.equal(drawnCounts[0], 32, 'post-restore captureFrame({time:2}) must render settled S1 (32 dots), not stale S2->S1');

      //    (b) `setControl('role.a', '#00ff00')` installs a durable native role override (stays on
      //        `rust-wasm-gpu`!); a temporary `previewControl('role.a', '#ff0000')` ->
      //        `clearPreviewControl()` MUST preserve `#00ff00` natively, and `previewControl('style.grain', 0.99)`
      //        active during `setDocument` MUST NOT survive into the reloaded book!
      const drawsBeforeRole = drawnCounts.length;
      host.authoring?.setControl?.('role.a', '#00ff00');
      assert.ok(drawnCounts.length > drawsBeforeRole, 'role override must render natively on rust-wasm-gpu');
      assert.equal(host.authoring?.previewControl?.('role.a', '#ff0000'), true);
      host.authoring?.clearPreviewControl?.();
      assert.ok(drawnCounts.length > drawsBeforeRole + 1, 'clearing preview role must stay on native rust-wasm-gpu');
      // Style preview active during `setDocument` reload MUST be recomposed and never leak into native look!
      assert.equal(host.authoring?.previewControl?.('style.grain', 0.99), true);
      host.send({ kind: 'setDocument', document: twoSceneBook, sceneIndex: 0 });
      await flushMicrotasks();
      const afterReload = [...facts].reverse().find((f) => f.kind === 'inspectorUpdated');
      assert.ok(afterReload && afterReload.kind === 'inspectorUpdated');
      const reloadGrain = afterReload.sections.flatMap((s) => s.controls).find((c) => c.id === 'style.grain');
      assert.ok(reloadGrain && 'value' in reloadGrain);
      assert.notEqual(reloadGrain.value, 0.99, 'active style preview must NEVER leak across setDocument reload');

      //    (c) JS-only transition fallback (`burst`) captureFrame actually WAITS while `fallbackInFlight`
      //        is pending (does NOT settle immediately!), AND unchanged-signature `applyPayload` while a
      //        style preview is active restores style AND recovers native GPU automatically!
      host.authoring?.setControl?.('particle.transition.kind', 'burst');
      let capSettledImmediately = false;
      const fallbackCapPromise = host.captureFrame?.({ format: 'png' }).then((res) => {
        capSettledImmediately = true;
        return res;
      });
      // Immediately after triggering fallback (1 microtask tick), captureFrame MUST still be waiting
      // on `fallbackInFlight` rather than settling early with an unready canvas!
      await Promise.resolve();
      assert.equal(capSettledImmediately, false, 'captureFrame must await fallbackInFlight instead of settling early');
      const fallbackCap = await fallbackCapPromise;
      assert.equal(capSettledImmediately, true);
      assert.ok(fallbackCap === null || Boolean(fallbackCap?.dataUrl.startsWith('data:image/png')));

      // Now also activate a JS style preview while still in transition fallback, then send an UNCHANGED-SIGNATURE
      // `applyPayload` with the exact same `twoSceneBook`: MUST restore style, emit a NEW canonical
      // `inspectorUpdated` fact, AND recover native GPU!
      assert.equal(host.authoring?.previewControl?.('style.grain', 0.99), true);
      const drawsBeforeApplyPayload = drawnCounts.length;
      const factCountBeforeApply = facts.length;
      host.send({ kind: 'applyPayload', payload: twoSceneBook });
      await flushMicrotasks();
      const postApplyFacts = facts.slice(factCountBeforeApply);
      const afterApply = [...postApplyFacts].reverse().find((f) => f.kind === 'inspectorUpdated');
      assert.ok(
        afterApply && afterApply.kind === 'inspectorUpdated',
        'unchanged-signature applyPayload must emit a fresh post-applyPayload inspectorUpdated fact',
      );
      const applyGrain = afterApply.sections.flatMap((s) => s.controls).find((c) => c.id === 'style.grain');
      assert.ok(applyGrain && 'value' in applyGrain);
      assert.notEqual(applyGrain.value, 0.99, 'unchanged-signature applyPayload must restore style preview');
      assert.ok(
        drawnCounts.length > drawsBeforeApplyPayload,
        'unchanged-signature applyPayload must clear previewRoleOverrides and recover native GPU rendering',
      );

      //    (d) Mid-loop null-URL PNG failure on a READY native renderer repaints the live frame BEFORE `exportFailed`!
      let nullUrlDraws = 0;
      let throwToDataUrl = false;
      registerBrushworkPortableGpuRunnerFactory(async (createFreshCanvas) => {
        const canvas = createFreshCanvas();
        const origToDataUrl = canvas.toDataURL.bind(canvas);
        canvas.toDataURL = ((...a: Parameters<typeof canvas.toDataURL>) => {
          if (throwToDataUrl) throw new Error('tainted canvas');
          return origToDataUrl(...a);
        }) as typeof canvas.toDataURL;
        return {
          backend: 'webgpu',
          canvas,
          draw() {
            nullUrlDraws += 1;
          },
          dispose() {},
        };
      });
      const hostNullUrl = plugin.createHost({
        surfaceId: 'main',
        initialPayload: twoSceneBook,
      } as unknown as Parameters<typeof plugin.createHost>[0]);
      const nullUrlFacts: RendererFact[] = [];
      hostNullUrl.subscribe((f) => nullUrlFacts.push(f));
      hostNullUrl.authoring?.attachSurfaceElement?.('main', createMockContainer() as unknown as HTMLElement);
      hostNullUrl.send({ kind: 'setPlaying', playing: false });
      await flushMicrotasks();
      nullUrlDraws = 0;
      throwToDataUrl = true;
      hostNullUrl.send({ kind: 'captureFrames', requestId: 'req-null-url', times: [0, 0.5] });
      assert.ok(
        nullUrlFacts.some((f) => f.kind === 'exportFailed' && f.requestId === 'req-null-url'),
        'null-URL PNG encode failure must emit exportFailed',
      );
      assert.ok(
        nullUrlDraws >= 2,
        `ready renderer null-URL failure must repaint live frame before exportFailed (saw ${nullUrlDraws} draws)`,
      );
      hostNullUrl.dispose();

      // Restore clean runner factory for step 7
      registerBrushworkPortableGpuRunnerFactory(async (createFreshCanvas) => {
        const canvas = createFreshCanvas();
        return {
          backend: 'webgpu',
          canvas,
          draw(_w: number, _h: number, input: BrushworkPortableGpuDrawInput) {
            drawnCounts.push(input.instanceCount);
          },
          dispose() {},
        };
      });

      // 7. Cross-generation `setBook` interleaving between two `addCanvas()` fallbacks must preserve Book B's callback!
      const bookA = { ...twoSceneBook, name: 'Book A' } as unknown as BookDocument;
      const bookB = { ...twoSceneBook, name: 'Book B' } as unknown as BookDocument;
      host.send({ kind: 'setDocument', document: bookA, sceneIndex: 0 });
      await flushMicrotasks();
      // Start fallback F1 on Book A, immediately replace with Book B and start fallback F2!
      host.authoring?.addCanvas?.();
      host.send({ kind: 'setDocument', document: bookB, sceneIndex: 0 });
      host.authoring?.addCanvas?.();
      await flushMicrotasks();
      const finalBoard = [...facts].reverse().find((f) => f.kind === 'boardSynced');
      assert.ok(finalBoard && finalBoard.kind === 'boardSynced');
      assert.ok(
        finalBoard.canvases.length >= 2,
        `Book B's addCanvas callback must survive stale Book A fallback settlement (got ${finalBoard.canvases.length} boards)`,
      );

      host.dispose();
    } finally {
      globalThis.requestAnimationFrame = origRaf;
      globalThis.cancelAnimationFrame = origCaf;
    }
  });

  it('uses one canonicalStyle + ephemeralPreviewBaseline with zero host undoStack or styleBySceneKey resurrection', async () => {
    registerBrushworkPortableGpuRunnerFactory(async (createFreshCanvas) => {
      const canvas = createFreshCanvas();
      return {
        backend: 'webgpu',
        canvas,
        draw() {},
        dispose() {},
      };
    });

    const bookTwoScenes = {
      name: 'Stage C Authority Study',
      entities: {
        orb: { dots: 32, forms: { main: { painting: { shape: 'orb', colours: ['#ffffff'] } } } },
      },
      scenes: [
        { name: 'S1', holds: { orb: { at: [0, 0], size: 0.4 } } },
        { name: 'S2', holds: { orb: { at: [0.2, 0], size: 0.4 } } },
      ],
    } as unknown as BookDocument;

    const plugin = createBrushworkEnginePlugin();
    plugin.configureRuntime({
      portableGpu: { passes: [{ id: 'strokes' }], maxInstances: 4096 },
    });
    const host = plugin.createHost({
      surfaceId: 'main',
      initialPayload: bookTwoScenes,
    } as unknown as Parameters<typeof plugin.createHost>[0]);

    const facts: RendererFact[] = [];
    host.subscribe((f) => facts.push(f));
    host.authoring?.attachSurfaceElement?.('main', createMockContainer() as unknown as HTMLElement);
    host.send({ kind: 'setPlaying', playing: false });
    await flushMicrotasks();

    const readGrain = () => {
      const last = [...facts].reverse().find((f) => f.kind === 'inspectorUpdated');
      assert.ok(last && last.kind === 'inspectorUpdated');
      const ctrl = last.sections.flatMap((s) => s.controls).find((c) => c.id === 'style.grain');
      assert.ok(ctrl && 'value' in ctrl);
      return ctrl.value;
    };
    const readHistory = () => {
      const last = [...facts].reverse().find((f) => f.kind === 'historySynced');
      assert.ok(last && last.kind === 'historySynced');
      return { canUndo: last.canUndo, canRedo: last.canRedo };
    };

    // 1. Durable setControl('style.grain', 0.42) updates canonicalStyle WITHOUT pushing a parallel host undoStack!
    host.authoring?.setControl?.('style.grain', 0.42);
    assert.equal(readGrain(), 0.42);
    assert.deepEqual(readHistory(), { canUndo: false, canRedo: false });

    // 2. Switching scenes S1 -> S2 -> S1 keeps the single canonicalStyle (no stale styleBySceneKey!)
    host.authoring?.setControl?.('render.scene', 'S2');
    assert.equal(readGrain(), 0.42);
    host.authoring?.setControl?.('render.scene', 'S1');
    assert.equal(readGrain(), 0.42);

    // 3. Multiple Roll previews capture ONE ephemeralPreviewBaseline, expose canUndo=true/canRedo=false,
    //    and a single authoring.undo() cancels back to exact pre-roll grain=0.42!
    host.authoring?.rollParams?.('explore15');
    host.authoring?.rollParams?.('explore15');
    assert.deepEqual(readHistory(), { canUndo: true, canRedo: false });
    host.authoring?.undo?.();
    assert.equal(readGrain(), 0.42, 'authoring.undo() must cancel ephemeral Roll preview back to exact baseline');
    assert.deepEqual(readHistory(), { canUndo: false, canRedo: false });

    // 4. Loading a fresh book via setBook resets canonicalStyle cleanly (no bleed from previous book!)
    host.send({ kind: 'setDocument', document: bookTwoScenes, sceneIndex: 0 });
    await flushMicrotasks();
    assert.notEqual(readGrain(), 0.42, 'setBook without style must reset canonicalStyle cleanly');

    host.dispose();
  });

  it('recomputes canonical edits across multi-board surfaces, preserves variant identity on duplicate/spawn, persists applyCandidate on variants/combos, resets variants on setBook, reconciles goToScene/applyControl, and observes real Rust GPU uniforms & JS frames across preview/fallback/recovery/partial-clear', async () => {
    const drawnNativeParams: Float32Array[] = [];
    const drawnNativeFirstRgb: Array<[number, number, number]> = [];
    registerBrushworkPortableGpuRunnerFactory(async (createFreshCanvas) => {
      const canvas = createFreshCanvas();
      return {
        backend: 'webgpu',
        canvas,
        draw(_w, _h, frame) {
          const bytes = frame.paramsUniformBytes;
          drawnNativeParams.push(
            new Float32Array(bytes.buffer.slice(bytes.byteOffset, bytes.byteOffset + bytes.byteLength)),
          );
          if (frame.instanceCount > 0 && frame.instanceBytes.byteLength >= 28) {
            // 48-byte stroke instance layout: bytes [24..27] = remapped RGB.
            drawnNativeFirstRgb.push([
              frame.instanceBytes[24]!,
              frame.instanceBytes[25]!,
              frame.instanceBytes[26]!,
            ]);
          }
        },
        dispose() {},
      };
    });
    const lastNativeGrain = () => {
      assert.ok(drawnNativeParams.length > 0, 'expected native GPU draw calls');
      // Brushwork 24-float uniform layout: [0..3]=ground_rgb, [3..7]=depth, [7]=glow, [8]=relief, [9]=grain.
      return drawnNativeParams[drawnNativeParams.length - 1]![9]!;
    };
    const lastNativeRgb = () => {
      assert.ok(drawnNativeFirstRgb.length > 0, 'expected native GPU stroke instances');
      return drawnNativeFirstRgb[drawnNativeFirstRgb.length - 1]!;
    };

    const bookMulti = {
      name: 'Stage C2 Matrix',
      roleDefaults: { accent: '#ffaa00' },
      entities: {
        orb: {
          dots: 32,
          forms: { main: { painting: { shape: 'orb', colours: ['#ffaa00'] } } },
        },
      },
      scenes: [
        { name: 'S1', holds: { orb: { at: [0, 0], size: 0.4 } } },
        { name: 'S2', holds: { orb: { at: [0.2, 0], size: 0.4 } } },
      ],
    } as unknown as BookDocument;

    const plugin = createBrushworkEnginePlugin();
    plugin.configureRuntime({
      portableGpu: { passes: [{ id: 'strokes' }], maxInstances: 4096 },
    });
    const host = plugin.createHost({
      surfaceId: 'main',
      initialPayload: bookMulti,
    } as unknown as Parameters<typeof plugin.createHost>[0]);

    const facts: RendererFact[] = [];
    host.subscribe((f) => facts.push(f));
    host.authoring?.attachSurfaceElement?.('main', createMockContainer() as unknown as HTMLElement);
    host.send({ kind: 'setPlaying', playing: false });
    await flushMicrotasks();

    const readControl = (id: string) => {
      const last = [...facts].reverse().find((f) => f.kind === 'inspectorUpdated');
      assert.ok(last && last.kind === 'inspectorUpdated');
      const ctrl = last.sections.flatMap((s) => s.controls).find((c) => c.id === id);
      assert.ok(ctrl && 'value' in ctrl, `missing inspector control ${id}`);
      return ctrl.value;
    };
    const readBoard = () => {
      const last = [...facts].reverse().find((f) => f.kind === 'boardSynced');
      assert.ok(last && last.kind === 'boardSynced');
      return last;
    };
    const readAuthoring = () => {
      const last = [...facts].reverse().find((f) => f.kind === 'authoringSynced');
      assert.ok(last && last.kind === 'authoringSynced');
      return last.authoring;
    };
    const readOrbRect = () => {
      const last = [...facts]
        .reverse()
        .find((f) => f.kind === 'rectsUpdated' || f.kind === 'documentLoaded');
      assert.ok(last && (last.kind === 'rectsUpdated' || last.kind === 'documentLoaded'));
      const r = last.rects['orb'];
      assert.ok(r, 'expected orb rect');
      return r;
    };

    const rectCenter = (r: { x: number; y: number; width: number; height: number }) => ({
      cx: r.x + r.width / 2,
      cy: r.y + r.height / 2,
    });

    // 0. clearPreviewControl() with zero active previews is a clean no-op
    const baselineNativeGrain = lastNativeGrain();
    host.authoring?.clearPreviewControl?.();
    assert.ok(Math.abs(lastNativeGrain() - baselineNativeGrain) < 1e-4);

    // 1. Native `role.*` color remapping executes 100% natively on `rust-wasm-gpu` (ZERO JS fallback!)
    //    and mutates real Rust WASM stroke instance RGB bytes directly, preserving durable roles across preview clears!
    assert.equal(
      (host.authoring as unknown as { getActiveEngineMode: () => string }).getActiveEngineMode(),
      'rust-wasm-gpu',
    );
    const baselineRgb = lastNativeRgb();
    assert.ok(baselineRgb[0] > 180 && baselineRgb[2] < 40, `expected warm amber baseline, got ${baselineRgb}`);

    // Durable role override stays on rust-wasm-gpu and remaps real Rust instance RGB to emerald green:
    host.authoring?.setControl?.('role.accent', '#00dd66');
    assert.equal(
      (host.authoring as unknown as { getActiveEngineMode: () => string }).getActiveEngineMode(),
      'rust-wasm-gpu',
      'durable role.* override must stay on native rust-wasm-gpu',
    );
    const durableGreenRgb = lastNativeRgb();
    assert.ok(
      durableGreenRgb[1] > durableGreenRgb[0] + 60,
      `durable role.accent=#00dd66 must remap native Rust stroke RGB to green, got ${durableGreenRgb}`,
    );

    // Live preview role override overlays durable role natively, and clearPreviewControl restores durable green:
    assert.equal(host.authoring?.previewControl?.('role.accent', '#cc22ff'), true);
    assert.equal(
      (host.authoring as unknown as { getActiveEngineMode: () => string }).getActiveEngineMode(),
      'rust-wasm-gpu',
      'preview role.* override must stay on native rust-wasm-gpu',
    );
    const previewPurpleRgb = lastNativeRgb();
    assert.ok(
      previewPurpleRgb[2] > previewPurpleRgb[1] + 60,
      `preview role.accent=#cc22ff must remap native Rust stroke RGB to purple, got ${previewPurpleRgb}`,
    );
    host.authoring?.clearPreviewControl?.('role.accent');
    assert.deepEqual(
      lastNativeRgb(),
      durableGreenRgb,
      'clearing preview role must restore durable role remap natively on rust-wasm-gpu',
    );
    // Clear durable role override -> restores exact authored warm amber:
    host.authoring?.setControl?.('role.accent', '');
    assert.deepEqual(lastNativeRgb(), baselineRgb, 'clearing durable role must restore exact authored stroke RGB');

    // 1b. Native `style.*` + `entity.*` preview BEFORE JS-only transition fallback (`burst`):
    //     must survive native -> JS fallback AND survive JS -> native recovery with real Rust GPU uniforms!
    const baselineCenter = rectCenter(readOrbRect());
    assert.equal(host.authoring?.previewControl?.('style.grain', 0.91), true);
    assert.ok(Math.abs(lastNativeGrain() - 0.91) < 1e-3, 'native Rust GPU uniform must observe grain=0.91');
    assert.equal(host.authoring?.previewControl?.('entity.x', 0.35, 'orb'), true);
    assert.equal(host.authoring?.previewControl?.('entity.y', 0.25, 'orb'), true);
    host.authoring?.setControl?.('particle.transition.kind', 'burst');
    await flushMicrotasks();
    await flushMicrotasks();
    assert.equal(
      (host.authoring as unknown as { getActiveEngineMode: () => string }).getActiveEngineMode(),
      'js-fallback',
    );
    // JS fallback MUST retain grain=0.91 AND both entity.x and entity.y!
    host.authoring?.toggleParamLock?.('style.relief', false);
    assert.equal(readControl('style.grain'), 0.91, 'style preview applied before fallback must survive native -> JS fallback');
    const jsBothMoved = rectCenter(readOrbRect());
    assert.ok(Math.abs(jsBothMoved.cx - baselineCenter.cx) > 0.15, 'entity.x preview must survive native -> JS fallback');
    assert.ok(Math.abs(jsBothMoved.cy - baselineCenter.cy) > 0.15, 'entity.y preview must survive native -> JS fallback');

    // Partial entity clear on JS fallback: clearing ONLY entity.x restores X to baseline while keeping Y moved!
    host.authoring?.clearPreviewControl?.('entity.x', 'orb');
    const jsAfterClearX = rectCenter(readOrbRect());
    assert.ok(Math.abs(jsAfterClearX.cx - baselineCenter.cx) < 0.03, 'clearing entity.x must restore X even while entity.y remains active');
    assert.ok(Math.abs(jsAfterClearX.cy - jsBothMoved.cy) < 0.02, 'clearing entity.x must preserve active entity.y preview');

    // Scene navigation S1 -> S2 -> S1 restores compiled frames before clearing entity preview maps!
    host.send({ kind: 'goToScene', sceneIndex: 1 });
    host.send({ kind: 'goToScene', sceneIndex: 0 });
    const jsAfterSceneRoundTrip = rectCenter(readOrbRect());
    assert.ok(
      Math.abs(jsAfterSceneRoundTrip.cy - baselineCenter.cy) < 0.03,
      'scene navigation must restore compiled baseline frames so returning to S1 shows no stale entity transform',
    );

    // Re-apply style.grain=0.91 preview on JS fallback, then switch transition back to native `wind` ->
    // recovers native GPU AND real Rust GPU uniform MUST still observe grain=0.91!
    assert.equal(host.authoring?.previewControl?.('style.grain', 0.91), true);
    drawnNativeParams.length = 0;
    host.authoring?.setControl?.('particle.transition.kind', 'wind');
    await flushMicrotasks();
    assert.equal(
      (host.authoring as unknown as { getActiveEngineMode: () => string }).getActiveEngineMode(),
      'rust-wasm-gpu',
      'switching back to native wind transition should recover native GPU',
    );
    assert.ok(
      Math.abs(lastNativeGrain() - 0.91) < 1e-3,
      'recovered native Rust GPU renderer must actually replay active style.grain=0.91 uniform',
    );

    // Calling durable `setStyle` while a native style preview (0.91) is active MUST clear native previewLook
    // so Rust GPU renders the newly committed durable style (0.35), NOT the stale 0.91 preview!
    host.send({
      kind: 'setStyle',
      style: { look: 'brushed', knobs: { fat: 1, vivid: 1 }, overrides: { grain: 0.35 } },
    });
    assert.ok(
      Math.abs(lastNativeGrain() - 0.35) < 1e-3,
      'setStyle must clear native previewLook overlay so durable grain=0.35 takes effect in Rust GPU',
    );

    // 2. Multi-board canonical edits (via both setControl AND public applyControl(param) / setParam):
    host.authoring?.addCanvas?.();
    await flushMicrotasks();
    await flushMicrotasks();
    const board2 = readBoard();
    assert.equal(board2.canvases.length, 2);
    const [boardA, boardB] = board2.canvases;
    host.authoring?.selectCanvas?.(boardA.id);
    host.authoring?.setControl?.('style.grain', 0.77);
    host.authoring?.selectCanvas?.(boardB.id);
    assert.equal(readControl('style.grain'), 0.77, 'Board B must immediately see canonical edit made on Board A');
    host.authoring?.setControl?.('style.relief', 0.63);
    // Public `setParam` -> `applyControl(param)` must also update canonicalStyle & ALL boards!
    host.authoring?.setParam?.('vivid', 1.45);
    host.authoring?.setParam?.('grain', 0.77);
    host.authoring?.selectCanvas?.(boardA.id);
    assert.equal(readControl('style.grain'), 0.77, 'editing Board B must never clobber Board A canonical edit');
    assert.equal(readControl('style.relief'), 0.63, 'Board A must immediately see canonical edit made on Board B');
    assert.equal(readControl('style.vivid'), 1.45, 'applyControl(param) must propagate across all boards and survive switch');

    // 3. Duplicating & spawning saved variants + goToScene saved-variant navigation preserve `activeVariantIds`!
    host.authoring?.saveCurrentVariant?.('Storm');
    const v1 = readAuthoring().variants.find((v) => v.lifecycle === 'saved' && v.label === 'Storm');
    assert.ok(v1, 'saved variant Storm should exist');
    host.authoring?.setControl?.('style.grain', 0.21);
    host.authoring?.selectCanvas?.(boardB.id);
    assert.equal(readControl('style.grain'), 0.77, 'editing saved variant must not mutate canonicalStyle');

    // `goToScene` to saved variant index (builtInCount=2 -> index 2 = Storm) reconciles activeVariantIds=[v1.id]:
    host.send({ kind: 'goToScene', sceneIndex: 2 });
    assert.equal(readControl('style.grain'), 0.21, 'goToScene(savedVariant) must activate saved variant style');
    host.authoring?.setControl?.('style.relief', 0.28);
    // Returning to built-in scene 0 via goToScene reconciles activeVariantIds=[] (canonical base stays 0.63!):
    host.send({ kind: 'goToScene', sceneIndex: 0 });
    assert.equal(readControl('style.grain'), 0.77, 'goToScene(builtIn) must clear activeVariantIds back to canonical');
    assert.equal(readControl('style.relief'), 0.63, 'editing after goToScene(savedVariant) must edit the variant, not canonicalStyle');
    // Board A (still Storm) sees Storm's updated relief=0.28!
    host.authoring?.selectCanvas?.(boardA.id);
    assert.equal(readControl('style.relief'), 0.28, 'goToScene(savedVariant) edit must persist in Storm variant');

    // Duplicate Board A (which has Storm active) and edit relief on the duplicate:
    host.authoring?.duplicateCanvas?.(boardA.id);
    host.authoring?.setControl?.('style.relief', 0.19);
    host.authoring?.selectCanvas?.(boardB.id);
    assert.equal(readControl('style.relief'), 0.63, 'editing duplicated saved-variant board must edit the variant, not canonicalStyle');
    host.authoring?.selectCanvas?.(boardA.id);
    assert.equal(readControl('style.relief'), 0.19, 'sibling board with same saved variant must stay in sync');

    // 4. `applyCandidate` while a 2-way variant combo is active writes durably into `comboOverrides`
    //    and survives switching away and back!
    host.authoring?.selectCanvas?.(boardB.id);
    host.authoring?.saveCurrentVariant?.('Warm');
    const v2 = readAuthoring().variants.find((v) => v.lifecycle === 'saved' && v.label === 'Warm');
    assert.ok(v2, 'saved variant Warm should exist');
    host.send({ kind: 'setVariants', variants: { [v1.id]: true, [v2.id]: true } });
    host.authoring?.sweepCandidates?.(2, true, 'explore15');
    const playtestAfterSweep = [...facts].reverse().find((f) => f.kind === 'playtestSynced');
    assert.ok(playtestAfterSweep && playtestAfterSweep.kind === 'playtestSynced');
    const firstCand = playtestAfterSweep.playtest.candidates[0];
    assert.ok(firstCand);
    host.authoring?.applyCandidate?.(firstCand.id);
    const comboGrainAfterApply = readControl('style.grain');
    host.send({ kind: 'setVariants', variants: {} });
    assert.equal(readControl('style.grain'), 0.77, 'canonical base remains untouched after combo applyCandidate');
    host.send({ kind: 'setVariants', variants: { [v1.id]: true, [v2.id]: true } });
    assert.equal(
      readControl('style.grain'),
      comboGrainAfterApply,
      'applyCandidate under active variant combo must persist across recomposition',
    );

    // 5. `setBook` clears savedVariants, comboOverrides, and activeVariantIds on EVERY board:
    //    editing grain on boardB after setBook propagates to boardA (proving activeVariantIds=[]!).
    host.send({ kind: 'setDocument', document: bookMulti, sceneIndex: 0 });
    await flushMicrotasks();
    await flushMicrotasks();
    const authAfterSetBook = readAuthoring();
    assert.equal(
      authAfterSetBook.variants.filter((v) => v.lifecycle === 'saved').length,
      0,
      'setBook must clear savedVariants from previous book',
    );
    assert.equal(
      (authAfterSetBook.variantCombos ?? []).length,
      0,
      'setBook must clear comboOverrides from previous book',
    );
    assert.notEqual(readControl('style.grain'), 0.77, 'setBook must reset canonicalStyle and drop old variant deltas');
    host.authoring?.setControl?.('style.grain', 0.52);
    host.authoring?.selectCanvas?.(boardA.id);
    assert.equal(
      readControl('style.grain'),
      0.52,
      'after setBook clears activeVariantIds, canonical edits propagate across every surviving board',
    );

    host.dispose();
  });

  it('reloads active native Rust engine on applyPayload painting/roleDefaults edits, rolls back failed renderer previews atomically, and enforces lexicographic 8-role parity', async () => {
    const drawnRgbs: Array<[number, number, number]> = [];
    const drawnParams: Float32Array[] = [];
    registerBrushworkPortableGpuRunnerFactory(async (createFreshCanvas) => {
      const canvas = createFreshCanvas();
      return {
        backend: 'webgpu',
        canvas,
        draw(_w, _h, frame) {
          const p = frame.paramsUniformBytes;
          drawnParams.push(new Float32Array(p.buffer.slice(p.byteOffset, p.byteOffset + p.byteLength)));
          if (frame.instanceCount > 0 && frame.instanceBytes.byteLength >= 28) {
            drawnRgbs.push([
              frame.instanceBytes[24]!,
              frame.instanceBytes[25]!,
              frame.instanceBytes[26]!,
            ]);
          }
        },
        dispose() {},
      };
    });

    const makeBook = (paintHex: string, roleHex: string) =>
      ({
        name: 'Stage E2 Parity',
        roleDefaults: { accent: roleHex },
        paintings: {
          dot: { width: 100, height: 100, palette: [paintHex], x: [50], y: [50], c: [0] },
        },
        entities: {
          orb: { forms: { main: { painting: 'dot' } } },
        },
        scenes: [{ name: 'S0', holds: { orb: { at: [0, 0], size: 0.5 } } }],
      }) as unknown as BookDocument;

    const plugin = createBrushworkEnginePlugin();
    plugin.configureRuntime({
      portableGpu: { passes: [{ id: 'strokes' }], maxInstances: 4096 },
    });
    const host = plugin.createHost({
      surfaceId: 'main',
      initialPayload: makeBook('#ff0000', '#ff0000'),
    } as unknown as Parameters<typeof plugin.createHost>[0]);
    host.authoring?.attachSurfaceElement?.('main', createMockContainer() as unknown as HTMLElement);
    host.send({ kind: 'setPlaying', playing: false });
    await flushMicrotasks();

    // 1. Initial native red stroke
    assert.deepEqual(drawnRgbs[drawnRgbs.length - 1], [255, 0, 0]);

    // 2. applyPayload changing ONLY named painting palette (#ff0000 -> #0000ff) MUST reload native engine!
    host.send({ kind: 'applyPayload', payload: makeBook('#0000ff', '#ff0000') });
    await flushMicrotasks();
    assert.deepEqual(
      drawnRgbs[drawnRgbs.length - 1],
      [0, 0, 255],
      'applyPayload changing only painting color must reload active native Rust engine',
    );

    // 3. applyPayload changing ONLY roleDefaults.accent (#ff0000 -> #0000ff), palette, or transparent MUST reload!
    host.send({ kind: 'applyPayload', payload: makeBook('#0000ff', '#0000ff') });
    await flushMicrotasks();
    // 8-digit hex (#00dd6680) AND double-hash (##fff) must be rejected fail-closed identically on host & Rust!
    host.authoring?.setControl?.('role.accent', '#00dd6680');
    assert.deepEqual(drawnRgbs[drawnRgbs.length - 1], [0, 0, 255], '8-digit hex must be rejected fail-closed');
    host.authoring?.setControl?.('role.accent', '##fff');
    assert.deepEqual(drawnRgbs[drawnRgbs.length - 1], [0, 0, 255], 'double-hash ##fff must be rejected fail-closed');
    host.authoring?.setControl?.('role.accent', '#00dd66');
    const remapped = drawnRgbs[drawnRgbs.length - 1]!;
    assert.ok(
      remapped[1] > 180 && remapped[2] < 120,
      `role.accent after applyPayload roleDefaults update must remap blue anchor to green, got ${remapped}`,
    );
    // applyPayload changing ONLY `transparent` reloads native engine (`params[23]` flips 0 -> 1)
    const transBook = { ...makeBook('#0000ff', '#0000ff'), transparent: true } as unknown as BookDocument;
    host.send({ kind: 'applyPayload', payload: transBook });
    await flushMicrotasks();
    assert.equal(drawnParams[drawnParams.length - 1]![23], 1, 'applyPayload changing transparent must reload native engine');
    // applyPayload changing ONLY `palette.ground` reloads native engine (`params[0..3]` updates ground)
    const palBook = { ...makeBook('#0000ff', '#0000ff'), palette: { ground: '#00ff00' } } as unknown as BookDocument;
    host.send({ kind: 'applyPayload', payload: palBook });
    await flushMicrotasks();
    assert.ok(drawnParams[drawnParams.length - 1]![1]! > 0.9, 'applyPayload changing palette.ground must reload native engine');

    // 4. 9+ roles with supplementary Unicode (`😀` U+1F600 > `\uff00` U+FF00 in UTF-8/scalar order)
    //    AND `[r, g, b]` numeric array anchor vs rejected non-numeric array:
    //    first 8 in Unicode scalar order are `a..g` + `\uff00`; `😀` is 9th and excluded!
    const nineRoleBook = {
      name: 'Nine Roles',
      roleDefaults: {
        a: '#110000',
        b: '#220000',
        c: '#330000',
        d: '#440000',
        e: '#550000',
        f: '#660000',
        g: '#770000',
        badArr: ['255', 0, 0],
        '\uff00': [0, 0, 255],
        '\u{1f600}': '#00ff00',
      },
      paintings: {
        dot: { width: 100, height: 100, palette: ['#0000ff', '#00ff00'], x: [40, 60], y: [50, 50], c: [0, 1] },
      },
      entities: { orb: { forms: { main: { painting: 'dot' } } } },
      scenes: [{ name: 'S0', holds: { orb: { at: [0, 0], size: 0.5 } } }],
    } as unknown as BookDocument;
    host.send({ kind: 'setDocument', document: nineRoleBook, sceneIndex: 0 });
    await flushMicrotasks();
    // Apply 10 overrides in reverse order so insertion order differs from UTF-8 scalar order!
    // `badArr` has non-numeric `['255', 0, 0]` so it MUST be ignored and NOT consume one of the 8 slots!
    host.authoring?.setControl?.('role.badArr', '#ffffff');
    host.authoring?.setControl?.('role.\u{1f600}', '#ffffff');
    host.authoring?.setControl?.('role.\uff00', '#ff00ff');
    for (const r of ['g', 'f', 'e', 'd', 'c', 'b', 'a']) {
      host.authoring?.setControl?.(`role.${r}`, '#123456');
    }
    // Explicit 8-slot assertion on shared JS/Rust helper: `badArr` is rejected and does not consume a slot,
    // `\uff00` occupies slot #8, and `\u{1f600}` (9th valid role in Unicode scalar order) is excluded!
    const jsPairs = computeRoleRemapPairsFromBook(
      nineRoleBook,
      new Map([
        ['badArr', '#ffffff'],
        ['\u{1f600}', '#ffffff'],
        ['\uff00', '#ff00ff'],
        ['g', '#123456'],
        ['f', '#123456'],
        ['e', '#123456'],
        ['d', '#123456'],
        ['c', '#123456'],
        ['b', '#123456'],
        ['a', '#123456'],
      ]),
      new Map(),
    );
    assert.equal(jsPairs.length, 8, 'must emit exactly 8 valid role remap pairs (ignoring badArr, capping 9th)');
    assert.deepEqual(jsPairs[7], [[0, 0, 1], [1, 0, 1]], '8th slot must be \\uff00 ([0,0,255] -> #ff00ff)');

    // `\uff00` ([0, 0, 255] array anchor) is 8th valid role in UTF-8 scalar order -> MUST remap blue dot to magenta!
    const eighthRgb = drawnRgbs[drawnRgbs.length - 1]!;
    assert.ok(
      eighthRgb[0] > 180 && eighthRgb[2] > 180 && eighthRgb[1] < 80,
      `8th Unicode-scalar role (\\uff00 array anchor) must remap blue to magenta, got ${eighthRgb}`,
    );
    host.dispose();

    // 5. Direct createPortableBrushworkRenderer: previewControl, setBaseLookOverrides, and setBaseRoleOverrides
    //    all roll back internal caches atomically on Rust rejection!
    let rendererReady = false;
    const directParams: Float32Array[] = [];
    const renderer = createPortableBrushworkRenderer({
      createFreshCanvas: () => createMockCanvas() as unknown as HTMLCanvasElement,
      passes: [{ id: 'strokes' }],
      runnerFactory: async (createFreshCanvas) => ({
        backend: 'webgpu',
        canvas: createFreshCanvas(),
        draw(_w, _h, frame) {
          const p = frame.paramsUniformBytes;
          directParams.push(new Float32Array(p.buffer.slice(p.byteOffset, p.byteOffset + p.byteLength)));
        },
        dispose() {},
      }),
      onReady: () => {
        rendererReady = true;
      },
    });
    await flushMicrotasks();
    assert.equal(rendererReady, true);
    const b = makeBook('#ff0000', '#ff0000');
    assert.equal(renderer.loadBook(b, 0), true);
    // Reject bad role hex in both previewControl AND setBaseRoleOverrides, plus bad base look knob:
    assert.equal(renderer.previewControl(b, 0, 'role.accent', 'not-a-color'), false);
    assert.equal(renderer.setBaseRoleOverrides({ accent: '#ff000080' }), false);
    assert.equal(renderer.setBaseLookOverrides({ grain: 'bad' as unknown as number }), false);
    // Subsequent valid style preview MUST succeed cleanly (zero poisoned cache)!
    assert.equal(renderer.previewControl(b, 0, 'style.grain', 0.82), true);
    renderer.drawFrame({
      timeSecs: 0,
      dtSecs: 0,
      widthCss: 200,
      heightCss: 200,
      dpr: 1,
      sceneIndex: 0,
      playing: false,
      calm: true,
      snapToScene: true,
    });
    assert.ok(
      Math.abs(directParams[directParams.length - 1]![9]! - 0.82) < 1e-3,
      'valid preview after rejected role/base overrides must succeed without poisoned cache',
    );
    renderer.dispose();
  });

  it('keeps multi-board authoring (addCanvas, duplicateCanvas, saved variants, selectCanvas, removeCanvas) 100% native on rust-wasm-gpu with independent per-board Rust GPU uniforms and clean disposal', async () => {
    const sessions: Array<{
      id: number;
      canvas: HTMLCanvasElement;
      disposed: boolean;
      lastGrain: number;
      lastCount: number;
    }> = [];
    let nextSessionId = 1;
    registerBrushworkPortableGpuRunnerFactory(async (createFreshCanvas) => {
      const canvas = createFreshCanvas();
      const rec = { id: nextSessionId++, canvas, disposed: false, lastGrain: -1, lastCount: -1 };
      sessions.push(rec);
      return {
        backend: 'webgpu',
        canvas,
        draw(_w, _h, frame) {
          const p = new Float32Array(
            frame.paramsUniformBytes.buffer.slice(
              frame.paramsUniformBytes.byteOffset,
              frame.paramsUniformBytes.byteOffset + frame.paramsUniformBytes.byteLength,
            ),
          );
          rec.lastGrain = p[9]!;
          rec.lastCount = frame.instanceCount;
        },
        dispose() {
          rec.disposed = true;
        },
      };
    });

    const plugin = createBrushworkEnginePlugin();
    plugin.configureRuntime({
      portableGpu: { passes: [{ id: 'strokes' }], maxInstances: 4096 },
    });
    const host = plugin.createHost({
      surfaceId: 'main',
      initialPayload: multiSceneNativeBook(),
    } as unknown as Parameters<typeof plugin.createHost>[0]);
    const facts: RendererFact[] = [];
    host.subscribe((f) => facts.push(f));
    host.authoring?.attachSurfaceElement?.('main', createMockContainer() as unknown as HTMLElement);
    host.send({ kind: 'setPlaying', playing: false });
    await flushMicrotasks();

    const getMode = () =>
      (host.authoring as unknown as { getActiveEngineMode: () => string }).getActiveEngineMode();
    const getBoardCanvases = () => {
      const last = [...facts].reverse().find((f) => f.kind === 'boardSynced');
      assert.ok(last && last.kind === 'boardSynced');
      return last.canvases;
    };

    assert.equal(getMode(), 'rust-wasm-gpu');
    assert.equal(sessions.length, 1);

    // 1. Canonical edit on Board 1 (`grain = 0.40`), then save a variant and spawn Board 2 with that variant!
    host.authoring?.setControl?.('style.grain', 0.4);
    assert.ok(Math.abs(sessions[0]!.lastGrain - 0.4) < 1e-3);
    host.authoring?.saveCurrentVariant?.('Warm');
    const authFact = [...facts].reverse().find((f) => f.kind === 'authoringSynced');
    assert.ok(authFact && authFact.kind === 'authoringSynced');
    const warmVar = authFact.authoring.variants.find((v) => v.label === 'Warm');
    assert.ok(warmVar);
    // Return Board 1 to canonical base so Board 1 (canonical) and Board 2 (Warm variant) hold distinct styles!
    host.send({ kind: 'setVariants', variants: {} });

    // Spawning Board 2 (variant) MUST stay 100% on `rust-wasm-gpu` (ZERO JS fallback!)
    host.authoring?.addCanvas?.(warmVar.id);
    await flushMicrotasks();
    assert.equal(getMode(), 'rust-wasm-gpu', 'spawning Board 2 must stay 100% native on rust-wasm-gpu');
    assert.equal(sessions.length, 2, 'Board 2 must get its own dedicated PortableBrushworkRenderer GPU session');

    // Attach separate containers for Board 1 and Board 2 -> each native canvas mounts into its own board container!
    const boards = getBoardCanvases();
    assert.equal(boards.length, 2);
    const c1 = createMockContainer();
    const c2 = createMockContainer();
    host.authoring?.attachSurfaceElement?.(boards[0]!.id, c1 as unknown as HTMLElement);
    host.authoring?.attachSurfaceElement?.(boards[1]!.id, c2 as unknown as HTMLElement);
    assert.equal((sessions[0]!.canvas as unknown as { parentElement: unknown }).parentElement, c1);
    assert.equal((sessions[1]!.canvas as unknown as { parentElement: unknown }).parentElement, c2);

    // 2. Edit Board 2 (`Warm` variant) to `grain = 0.88` -> Board 2's Rust GPU uniform becomes 0.88
    //    while Board 1's Rust GPU uniform stays 0.40 simultaneously!
    host.authoring?.setControl?.('style.grain', 0.88);
    assert.ok(Math.abs(sessions[0]!.lastGrain - 0.4) < 1e-3, 'Board 1 canonical Rust GPU uniform must remain 0.40');
    assert.ok(Math.abs(sessions[1]!.lastGrain - 0.88) < 1e-3, 'Board 2 variant Rust GPU uniform must become 0.88');

    // 3. Select Board 1 and edit canonical `grain = 0.55` -> Board 1 updates to 0.55, Board 2 retains variant 0.88!
    host.authoring?.selectCanvas?.(boards[0]!.id);
    host.authoring?.setControl?.('style.grain', 0.55);
    assert.ok(Math.abs(sessions[0]!.lastGrain - 0.55) < 1e-3);
    assert.ok(Math.abs(sessions[1]!.lastGrain - 0.88) < 1e-3);

    // 4. Duplicate Board 1 -> spawns Board 3 natively on `rust-wasm-gpu` with canonical 0.55!
    host.authoring?.duplicateCanvas?.(boards[0]!.id);
    await flushMicrotasks();
    assert.equal(getMode(), 'rust-wasm-gpu');
    assert.equal(sessions.length, 3);
    assert.ok(Math.abs(sessions[2]!.lastGrain - 0.55) < 1e-3);

    // 5. Remove Board 2 -> disposes ONLY Board 2's GPU session; Board 1 & Board 3 remain alive natively!
    host.authoring?.removeCanvas?.(boards[1]!.id);
    assert.equal(sessions[1]!.disposed, true, 'removing Board 2 must dispose its PortableBrushworkRenderer');
    assert.equal(sessions[0]!.disposed, false, 'Board 1 GPU session must remain active');
    assert.equal(sessions[2]!.disposed, false, 'Board 3 GPU session must remain active');
    assert.equal(getMode(), 'rust-wasm-gpu');

    host.dispose();
    assert.equal(sessions[0]!.disposed, true);
    assert.equal(sessions[2]!.disposed, true);
  });

  it('isolates previews across selectCanvas/addCanvas/removeCanvas/resetSim, isolates per-slot state transitions, aborts cleanly on fatal loadBook, and recovers native GPU across 6->7->6 boards and same-signature applyPayload', async () => {
    interface SessionRec {
      id: number;
      canvas: HTMLCanvasElement;
      disposed: boolean;
      lastGrain: number;
      lastRgb: [number, number, number] | null;
      lastAlpha: number;
      lastDrawCount: number;
    }
    const sessions: SessionRec[] = [];
    let nextSessionId = 1;
    let failNextDrawSessionId: number | null = null;
    registerBrushworkPortableGpuRunnerFactory(async (createFreshCanvas) => {
      const canvas = createFreshCanvas();
      const rec: SessionRec = {
        id: nextSessionId++,
        canvas,
        disposed: false,
        lastGrain: -1,
        lastRgb: null,
        lastAlpha: -1,
        lastDrawCount: 0,
      };
      sessions.push(rec);
      return {
        backend: 'webgpu',
        canvas,
        draw(_w, _h, frame) {
          if (failNextDrawSessionId === rec.id) {
            failNextDrawSessionId = null;
            throw new Error('simulated transient GPU draw failure');
          }
          rec.lastDrawCount += 1;
          const p = new Float32Array(
            frame.paramsUniformBytes.buffer.slice(
              frame.paramsUniformBytes.byteOffset,
              frame.paramsUniformBytes.byteOffset + frame.paramsUniformBytes.byteLength,
            ),
          );
          rec.lastGrain = p[9]!;
          if (frame.instanceCount > 0) {
            const off = 24;
            rec.lastRgb = [
              frame.instanceBytes[off]!,
              frame.instanceBytes[off + 1]!,
              frame.instanceBytes[off + 2]!,
            ];
            rec.lastAlpha = frame.instanceBytes[off + 3]!;
          }
        },
        dispose() {
          rec.disposed = true;
        },
      };
    });

    const makeRoleTwoSceneBook = (): BookDocument =>
      ({
        name: 'MultiBoard Guard Book',
        roleDefaults: { accent: '#ff0000' },
        paintings: {
          redDot: { width: 100, height: 100, palette: ['#ff0000'], x: [50], y: [50], c: [0] },
        },
        entities: {
          orb: { forms: { main: { painting: 'redDot' } } },
          other: { forms: { main: { painting: 'redDot' } } },
        },
        scenes: [
          {
            name: 'Scene A',
            holds: {
              orb: { at: [0, 0], size: 0.5 },
              other: { at: [0.3, 0.3], size: 0.2 },
            },
          },
          {
            name: 'Scene B',
            holds: {
              orb: { at: [0.2, 0], size: 0.5 },
              other: { at: [-0.2, 0.3], size: 0.2 },
            },
          },
        ],
      }) as unknown as BookDocument;

    const plugin = createBrushworkEnginePlugin();
    plugin.configureRuntime({
      portableGpu: { passes: [{ id: 'strokes' }], maxInstances: 4096 },
    });
    const host = plugin.createHost({
      surfaceId: 'main',
      initialPayload: makeRoleTwoSceneBook(),
    } as unknown as Parameters<typeof plugin.createHost>[0]);
    const facts: RendererFact[] = [];
    host.subscribe((f) => facts.push(f));
    host.authoring?.attachSurfaceElement?.('main', createMockContainer() as unknown as HTMLElement);
    host.send({ kind: 'setPlaying', playing: false });
    await flushMicrotasks();

    const getMode = () =>
      (host.authoring as unknown as { getActiveEngineMode: () => string }).getActiveEngineMode();
    const getBoardCanvases = () => {
      const last = [...facts].reverse().find((f) => f.kind === 'boardSynced');
      assert.ok(last && last.kind === 'boardSynced');
      return last.canvases;
    };

    assert.equal(getMode(), 'rust-wasm-gpu');
    assert.deepEqual(sessions[0]!.lastRgb, [255, 0, 0]);

    // 1. P1-1a: Preview role override on Board A -> select Board B -> add Board C -> ZERO role preview leak onto A or C!
    host.authoring?.addCanvas?.();
    await flushMicrotasks();
    const boardsAB = getBoardCanvases();
    assert.equal(boardsAB.length, 2);
    host.authoring?.selectCanvas?.(boardsAB[0]!.id);
    host.authoring?.previewControl?.('role.accent', '#00ff00');
    assert.ok(sessions[0]!.lastRgb![1] > 180, 'Board A should show green role preview while active');

    host.authoring?.selectCanvas?.(boardsAB[1]!.id);
    assert.deepEqual(sessions[0]!.lastRgb, [255, 0, 0], 'selectCanvas must clear role preview on previously active Board A');

    host.authoring?.addCanvas?.();
    await flushMicrotasks();
    assert.equal(sessions.length, 3);
    assert.deepEqual(sessions[2]!.lastRgb, [255, 0, 0], 'newly spawned Board C must NOT inherit stale global role preview from Board A');

    // 1b. P1-1d + F3 P2-1: Cross-surface `goToVariant` targeting Board B while Board A holds an active
    //     dim highlight + role + style preview MUST restore/clear Board A AND repaint its paused highlight
    //     pixels (restoring full non-dimmed alpha) BEFORE switching activeSurfaceId to Board B!
    host.authoring?.selectCanvas?.(boardsAB[0]!.id);
    host.authoring?.setControl?.('style.grain', 0.25);
    host.authoring?.previewControl?.('style.grain', 0.94);
    host.authoring?.previewControl?.('role.accent', '#00ff00');
    const fullAlphaBeforeDim = sessions[0]!.lastAlpha;
    assert.ok(fullAlphaBeforeDim > 180, `expected bright baseline alpha > 180, got ${fullAlphaBeforeDim}`);
    // Highlight `other` so Board A's `orb` dot (instance 0) is genuinely dimmed on screen while paused.
    host.send({ kind: 'setHighlight', entityIds: ['other'], mode: 'dim' });
    assert.ok(
      sessions[0]!.lastAlpha < fullAlphaBeforeDim / 2,
      `dim highlight on Board A must lower orb alpha below ${fullAlphaBeforeDim / 2}, got ${sessions[0]!.lastAlpha}`,
    );
    assert.ok(Math.abs(sessions[0]!.lastGrain - 0.94) < 1e-3);
    assert.ok(sessions[0]!.lastRgb![1] > 180);
    const boardADrawsBeforeSwitch = sessions[0]!.lastDrawCount;
    host.send({ kind: 'goToVariant', variantId: '1', surfaceId: boardsAB[1]!.id });
    assert.ok(
      sessions[0]!.lastDrawCount >= boardADrawsBeforeSwitch + 2,
      'cross-surface goToVariant while paused must repaint former Board A after clearing highlight ownership',
    );
    assert.equal(
      sessions[0]!.lastAlpha,
      fullAlphaBeforeDim,
      `cross-surface goToVariant must restore Board A rendered orb alpha to ${fullAlphaBeforeDim} (clearing dimmed highlight pixels), got ${sessions[0]!.lastAlpha}`,
    );
    host.send({ kind: 'setHighlight', entityIds: null });
    assert.ok(
      Math.abs(sessions[0]!.lastGrain - 0.25) < 1e-3,
      `cross-surface goToVariant must restore Board A style grain to 0.25, got ${sessions[0]!.lastGrain}`,
    );
    assert.deepEqual(
      sessions[0]!.lastRgb,
      [255, 0, 0],
      'cross-surface goToVariant must clear Board A role preview before switching to Board B',
    );
    // Reset Board B back to scene 0 for the next checks
    host.send({ kind: 'goToScene', sceneIndex: 0 });
    host.authoring?.selectCanvas?.(boardsAB[0]!.id);

    // 2. P1-1b: Preview style on active variant Board C -> remove Board C -> undo() on surviving canonical Board A
    //    must NOT apply deleted Board C's ephemeralPreviewBaseline (0.72) to Board A (0.25)!
    const boardsABC = getBoardCanvases();
    host.authoring?.selectCanvas?.(boardsABC[0]!.id);
    host.authoring?.setControl?.('style.grain', 0.25);
    host.authoring?.saveCurrentVariant?.('VariantC');
    const varAuth = [...facts].reverse().find((f) => f.kind === 'authoringSynced');
    assert.ok(varAuth && varAuth.kind === 'authoringSynced');
    const varC = varAuth.authoring.variants.find((v) => v.label === 'VariantC');
    assert.ok(varC);
    host.send({ kind: 'setVariants', variants: {} });
    assert.ok(Math.abs(sessions[0]!.lastGrain - 0.25) < 1e-3);

    host.authoring?.selectCanvas?.(boardsABC[2]!.id);
    host.send({ kind: 'setVariants', variants: { [varC.id]: true } });
    host.authoring?.setControl?.('style.grain', 0.72);
    assert.ok(Math.abs(sessions[0]!.lastGrain - 0.25) < 1e-3, 'Board A canonical grain must stay 0.25');
    assert.ok(Math.abs(sessions[2]!.lastGrain - 0.72) < 1e-3, 'Board C variant grain must be 0.72');
    host.authoring?.previewControl?.('style.grain', 0.91);
    assert.ok(Math.abs(sessions[2]!.lastGrain - 0.91) < 1e-3);

    host.authoring?.removeCanvas?.(boardsABC[2]!.id);
    // Board A is now active; undo() must NOT apply deleted Board C's ephemeralPreviewBaseline (0.72) to Board A!
    host.authoring?.undo?.();
    assert.ok(
      Math.abs(sessions[0]!.lastGrain - 0.25) < 1e-3,
      `undo after removing previewing Board C must leave Board A grain at 0.25, got ${sessions[0]!.lastGrain}`,
    );

    // 3. P1-1c: Preview role on Board A -> resetSim -> host preview map cleared so subsequent addCanvas has zero leak!
    host.authoring?.previewControl?.('role.accent', '#0000ff');
    assert.ok(sessions[0]!.lastRgb![2] > 180);
    host.send({ kind: 'resetSim' });
    assert.deepEqual(sessions[0]!.lastRgb, [255, 0, 0], 'resetSim must clear active role preview');
    host.authoring?.addCanvas?.();
    await flushMicrotasks();
    assert.deepEqual(
      sessions[sessions.length - 1]!.lastRgb,
      [255, 0, 0],
      'resetSim must clear host previewRoleOverrides so future boards do not replay it',
    );
    // Remove extra board so we have 2 boards (A on scene 0, B on scene 1)
    const boardsNow = getBoardCanvases();
    host.authoring?.removeCanvas?.(boardsNow[boardsNow.length - 1]!.id);

    // 4. P2-2: Per-slot state-scoped transition isolation (Board A scene 0 vs Board B scene 1)
    const pairBoards = getBoardCanvases();
    host.authoring?.selectCanvas?.(pairBoards[1]!.id);
    host.send({ kind: 'goToScene', sceneIndex: 1 });
    host.authoring?.setControl?.('particle.transition.scope', 'state');
    host.authoring?.setControl?.('particle.transition.kind', 'river');
    // Switch to Board A (scene 0), set state-scoped wind; Board B's state-scoped transition must stay untouched!
    host.authoring?.selectCanvas?.(pairBoards[0]!.id);
    host.authoring?.setControl?.('particle.transition.scope', 'state');
    host.authoring?.setControl?.('particle.transition.kind', 'wind');
    assert.equal(getMode(), 'rust-wasm-gpu');
    // Switching back to Board B must still report its own 'river' transition!
    host.authoring?.selectCanvas?.(pairBoards[1]!.id);
    const boardBInsp = [...facts].reverse().find((f) => f.kind === 'inspectorUpdated');
    assert.ok(boardBInsp && boardBInsp.kind === 'inspectorUpdated');
    const bTransKind = boardBInsp.sections
      .flatMap((s) => s.controls)
      .find((c) => c.id === 'particle.transition.kind');
    assert.ok(bTransKind && 'value' in bTransKind);
    assert.equal(bTransKind.value, 'river', 'editing scene 0 state transition must NOT overwrite scene 1');

    // 5. P2-3a: 6 -> 7 board fallback -> remove 7th board -> automatic recovery to rust-wasm-gpu!
    // Currently 2 boards; add 4 more to reach 6 (all still native!)
    for (let i = 0; i < 4; i++) {
      host.authoring?.addCanvas?.();
      await flushMicrotasks();
    }
    assert.equal(getBoardCanvases().length, 6);
    assert.equal(getMode(), 'rust-wasm-gpu', '6 boards must remain 100% native on rust-wasm-gpu');

    // Adding a 7th board triggers graceful boardLimit fallback to js-fallback!
    host.authoring?.addCanvas?.();
    await flushMicrotasks();
    await new Promise((r) => setTimeout(r, 20));
    assert.equal(getBoardCanvases().length, 7);
    assert.equal(getMode(), 'js-fallback', '7th board must fall back cleanly to js-fallback');

    // Removing the 7th board drops back to 6 -> MUST automatically recover rust-wasm-gpu!
    const sevenBoards = getBoardCanvases();
    host.authoring?.removeCanvas?.(sevenBoards[sevenBoards.length - 1]!.id);
    await flushMicrotasks();
    assert.equal(getBoardCanvases().length, 6);
    assert.equal(getMode(), 'rust-wasm-gpu', 'removing 7th board back to 6 must auto-recover rust-wasm-gpu');

    // 5b. Compositional fallback predicates: boardLimit + unsupported transition ('burst') in BOTH orderings!
    // Ordering A: 7 boards -> select JS-only 'burst' -> remove 7th back to 6 -> MUST stay js-fallback -> switch back to 'wind' -> MUST recover rust-wasm-gpu!
    host.authoring?.addCanvas?.();
    await flushMicrotasks();
    await new Promise((r) => setTimeout(r, 20));
    assert.equal(getBoardCanvases().length, 7);
    assert.equal(getMode(), 'js-fallback');
    host.authoring?.setControl?.('particle.transition.kind', 'burst');
    const sevenA = getBoardCanvases();
    host.authoring?.removeCanvas?.(sevenA[sevenA.length - 1]!.id);
    await flushMicrotasks();
    assert.equal(getBoardCanvases().length, 6);
    assert.equal(
      getMode(),
      'js-fallback',
      'removing 7th board while JS-only burst transition is active must NOT prematurely recover rust-wasm-gpu',
    );
    host.authoring?.setControl?.('particle.transition.kind', 'wind');
    await flushMicrotasks();
    assert.equal(
      getMode(),
      'rust-wasm-gpu',
      'switching back to native wind transition at 6 boards must immediately recover rust-wasm-gpu',
    );

    // Ordering B: JS-only 'burst' at 6 boards -> add 7th board -> switch back to 'wind' -> MUST stay js-fallback -> remove 7th -> MUST recover rust-wasm-gpu!
    host.authoring?.setControl?.('particle.transition.kind', 'burst');
    await flushMicrotasks();
    await new Promise((r) => setTimeout(r, 20));
    assert.equal(getMode(), 'js-fallback');
    host.authoring?.addCanvas?.();
    await flushMicrotasks();
    assert.equal(getBoardCanvases().length, 7);
    host.authoring?.setControl?.('particle.transition.kind', 'wind');
    await flushMicrotasks();
    assert.equal(
      getMode(),
      'js-fallback',
      'clearing burst transition while still at 7 boards must stay js-fallback until board count <= 6',
    );
    const sevenB = getBoardCanvases();
    host.authoring?.removeCanvas?.(sevenB[sevenB.length - 1]!.id);
    await flushMicrotasks();
    assert.equal(getBoardCanvases().length, 6);
    assert.equal(
      getMode(),
      'rust-wasm-gpu',
      'removing 7th board after burst was cleared must immediately recover rust-wasm-gpu',
    );

    // Trim back to 2 boards for genuine synchronous loadBook fatal + same-signature applyPayload recovery checks!
    for (const b of getBoardCanvases().slice(2)) {
      host.authoring?.removeCanvas?.(b.id);
    }
    assert.equal(getBoardCanvases().length, 2);
    assert.equal(getMode(), 'rust-wasm-gpu');

    // 6. P1-2: GENUINE synchronous `renderer.loadBook()` failure on Board 1 during multi-board `syncNativeBackend`
    //    aborts the loop cleanly, tears down ALL native sessions, creates ZERO zombie sessions for Board 2,
    //    falls back to js-fallback, and recovers cleanly on the next same-signature applyPayload!
    const activeSessionsBeforeLoad = sessions.filter((s) => !s.disposed);
    assert.equal(activeSessionsBeforeLoad.length, 2);
    const totalSessionsBeforeLoad = sessions.length;
    const firstCanvas = activeSessionsBeforeLoad[0]!.canvas as unknown as { width: number };
    const origWidth = firstCanvas.width;
    let threwOnLoadBook = false;
    Object.defineProperty(firstCanvas, 'width', {
      configurable: true,
      get() {
        if (!threwOnLoadBook && new Error().stack?.includes('loadBook')) {
          threwOnLoadBook = true;
          throw new Error('simulated synchronous loadBook failure on slot 1');
        }
        return origWidth;
      },
      set(_v: number) {},
    });
    // Mutate book content (new scene name) so compileAndSwap enters `syncNativeBackend()` -> `loadBook()` on Board 1!
    const mutatedBook = makeRoleTwoSceneBook();
    mutatedBook.scenes[0]!.name = 'Scene A Reloaded';
    host.send({ kind: 'applyPayload', payload: mutatedBook });
    await flushMicrotasks();
    await new Promise((r) => setTimeout(r, 20));
    assert.equal(threwOnLoadBook, true, 'syncNativeBackend must have invoked loadBook on Board 1');
    assert.equal(getMode(), 'js-fallback', 'synchronous loadBook fatal on Board 1 must fall back to js-fallback');
    assert.equal(
      sessions.length,
      totalSessionsBeforeLoad,
      'syncNativeBackend loop must abort immediately after Board 1 loadBook fatal without creating zombie sessions for Board 2',
    );
    assert.equal(
      sessions.filter((s) => !s.disposed).length,
      0,
      'synchronous loadBook fatal must leave ZERO live native GPU sessions',
    );

    // Same-signature applyPayload (fresh book object, identical content to mutatedBook) MUST recover rust-wasm-gpu!
    const sameSigBook = makeRoleTwoSceneBook();
    sameSigBook.scenes[0]!.name = 'Scene A Reloaded';
    host.send({ kind: 'applyPayload', payload: sameSigBook });
    await flushMicrotasks();
    assert.equal(
      getMode(),
      'rust-wasm-gpu',
      'same-signature applyPayload with fresh book object must recover rust-wasm-gpu after loadBook fatal fallback',
    );
    assert.equal(
      sessions.filter((s) => !s.disposed).length,
      2,
      'recovered native mode must create exactly one GPU session per surviving board',
    );

    // 7. Transient draw() fatal error also tears down cleanly with zero zombies!
    const activeSessionsBefore = sessions.filter((s) => !s.disposed);
    failNextDrawSessionId = activeSessionsBefore[0]!.id;
    host.authoring?.selectCanvas?.(getBoardCanvases()[0]!.id);
    host.authoring?.setControl?.('style.grain', 0.33);
    await flushMicrotasks();
    await new Promise((r) => setTimeout(r, 20));
    assert.equal(getMode(), 'js-fallback', 'transient draw error must fall back cleanly to js-fallback');
    assert.equal(
      sessions.filter((s) => !s.disposed).length,
      0,
      'transient draw fatal fallback must leave ZERO zombie native GPU sessions',
    );

    host.dispose();
    assert.equal(sessions.filter((s) => !s.disposed).length, 0);
  });
});
