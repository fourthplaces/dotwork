import assert from 'node:assert/strict';
import test from 'node:test';
import { bookOf } from '@dotwork/particle-shapes';
import { createParticleBehaviorBridge } from '../src/behaviorBridge.ts';
import type { BookDocument, BookHold } from '../src/protocol.ts';

function entityCentroid(
  frame: { n: number; x?: Float32Array; y?: Float32Array },
  entity: Int32Array | undefined,
  targetEntityId: number,
): { count: number; cx: number; cy: number } {
  let sx = 0;
  let sy = 0;
  let count = 0;
  const { n, x, y } = frame;
  if (!x || !y || !entity) return { count: 0, cx: 0, cy: 0 };
  for (let i = 0; i < n; i += 1) {
    if (entity[i] === targetEntityId) {
      sx += x[i];
      sy += y[i];
      count += 1;
    }
  }
  return count > 0 ? { count, cx: sx / count, cy: sy / count } : { count: 0, cx: 0, cy: 0 };
}

test('ParticleBehaviorBridge moves live orb dot clouds, tethers Thread ribbons, and updates hitTest rects', () => {
  const book: BookDocument = {
    entities: {
      orb_a: {
        forms: {
          main: {
            painting: {
              shape: 'ball',
              count: 300,
              colours: ['#e8c47a', '#f7e5ad'],
            },
          },
        },
      },
      orb_b: {
        forms: {
          main: {
            painting: {
              shape: 'ball',
              count: 300,
              colours: ['#7abbe8', '#c0e4ff'],
            },
          },
        },
      },
      ribbon: {
        forms: {
          main: {
            thread: {
              palette: ['#e8c47a', '#f6df98'],
              width: 0.014,
            },
          },
        },
      },
    },
    scenes: [
      {
        name: 'floating',
        holds: {
          orb_a: { at: [-0.25, 0], size: 0.28 },
          orb_b: { at: [0.25, 0], size: 0.28 },
          ribbon: { follows: ['orb_a', 'orb_b'] } as unknown as BookHold,
        },
      },
    ],
  };

  const compiled = bookOf({ book: book as unknown as Record<string, unknown> }, { rate: 60 });
  const pic = compiled.picture(0);
  const baseFrame = pic.at(0);
  const orbAId = compiled.entityId('orb_a');
  const orbBId = compiled.entityId('orb_b');
  const ribbonId = compiled.entityId('ribbon');

  const baseA = entityCentroid(baseFrame, pic.entity, orbAId);
  const baseB = entityCentroid(baseFrame, pic.entity, orbBId);
  const baseRibbon = entityCentroid(baseFrame, pic.entity, ribbonId);
  assert.ok(baseA.count > 0 && baseB.count > 0 && baseRibbon.count > 0, `all 3 entities emit dots: A=${baseA.count} B=${baseB.count} R=${baseRibbon.count}`);

  const bridge = createParticleBehaviorBridge();
  bridge.setScene(book, 0);

  // Simulate an interactive behavior script that hit-tests `(pointerX, pointerY)` and drags `orb_a` right + down
  let lastHit: string | null = null;
  let actorsSnapshot: Array<{ id: string; x: number; y: number; width: number; height: number }> = [];
  const fakeRunner = {
    setActorSnapshot(actors: typeof actorsSnapshot) {
      actorsSnapshot = actors;
    },
    tick(_dt: number, input: { pointerX?: number; pointerY?: number; pointerDown?: boolean; keys?: string[] }) {
      const px = input.pointerX ?? 0;
      const py = input.pointerY ?? 0;
      lastHit = null;
      for (let i = actorsSnapshot.length - 1; i >= 0; i -= 1) {
        const r = actorsSnapshot[i];
        if (px >= r.x && px <= r.x + r.width && py >= r.y && py <= r.y + r.height) {
          lastHit = r.id;
          break;
        }
      }
      if (lastHit === 'orb_a' && input.pointerDown) {
        return [{ kind: 'setActorTransform' as const, id: 'orb_a', transform: { x: 0.505, y: 0.65 } }];
      }
      return [];
    },
  };

  // orb_a at [-0.25, 0] sits at normalized center (0.305, 0.5)
  bridge.step(fakeRunner, 0.016, { time: 0.1, pointerX: 0.305, pointerY: 0.5, pointerDown: true });
  assert.equal(lastHit, 'orb_a');

  const movedFrame = bridge.applyToFrame(baseFrame, compiled, pic.entity);
  const movedA = entityCentroid(movedFrame, pic.entity, orbAId);
  const movedB = entityCentroid(movedFrame, pic.entity, orbBId);
  const movedRibbon = entityCentroid(movedFrame, pic.entity, ribbonId);

  // orb_a shifted by (+0.20, +0.15)
  assert.ok(Math.abs((movedA.cx - baseA.cx) - 0.20) < 1e-4, `orb_a dx=${movedA.cx - baseA.cx}`);
  assert.ok(Math.abs((movedA.cy - baseA.cy) - 0.15) < 1e-4, `orb_a dy=${movedA.cy - baseA.cy}`);
  // orb_b remained stationary
  assert.ok(Math.abs(movedB.cx - baseB.cx) < 1e-6);
  assert.ok(Math.abs(movedB.cy - baseB.cy) < 1e-6);
  // Thread ribbon following [orb_a, orb_b] stretched toward orb_a's new location!
  assert.ok(movedRibbon.cx > baseRibbon.cx + 0.04, `ribbon should follow moved orb_a (dx=${movedRibbon.cx - baseRibbon.cx})`);
  assert.ok(movedRibbon.cy > baseRibbon.cy + 0.03, `ribbon should follow moved orb_a (dy=${movedRibbon.cy - baseRibbon.cy})`);

  // Next frame: hit-test at old location misses orb_a, while hit-test at new location (0.505, 0.65) hits orb_a!
  bridge.step(fakeRunner, 0.016, { time: 0.12, pointerX: 0.305, pointerY: 0.5, pointerDown: false });
  assert.notEqual(lastHit, 'orb_a');
  bridge.step(fakeRunner, 0.016, { time: 0.14, pointerX: 0.505, pointerY: 0.65, pointerDown: false });
  assert.equal(lastHit, 'orb_a');
});

// One shared `gull` painting placed twice under stable ids `her` and `mate` via `of`.
function studyBook(): BookDocument {
  const her = { of: 'gull', at: [-0.2, 0] as [number, number], size: 0.24 };
  const mate = { of: 'gull', at: [0.25, 0.1] as [number, number], size: 0.2 };
  return {
    entities: {
      gull: { forms: { main: { painting: { shape: 'ball', count: 200, colours: ['#e8e4da'] } } } },
    },
    scenes: [
      { name: 'shore', holds: { her, mate } },
      { name: 'cliff', holds: { her: { ...her, at: [0.1, -0.1] }, mate } },
      { name: 'empty', holds: { mate } },
      { name: 'return', holds: { her, mate } },
    ],
  } as BookDocument;
}

/** Base (untransformed) rect centre for `id` in `scene`, from a throwaway bridge. */
function baseCx(book: BookDocument, scene: number, id: string): number | undefined {
  const probe = createParticleBehaviorBridge();
  probe.setScene(book, scene);
  return rectCx(probe, id);
}

/** Behavior runner owning its own state keyed by the stable actor id `her`. */
function herRunner() {
  const state = { herX: 0.4, sawHer: [] as boolean[] };
  let present = false;
  return {
    state,
    runner: {
      setActorSnapshot(actors: Array<{ id: string }>) {
        present = actors.some((a) => a.id === 'her');
      },
      tick() {
        state.sawHer.push(present);
        if (!present) return [];
        state.herX = Math.round((state.herX + 0.05) * 100) / 100;
        return [{ kind: 'setActorTransform' as const, id: 'her', transform: { x: state.herX, y: 0.5 } }];
      },
    },
  };
}

function rectCx(bridge: ReturnType<typeof createParticleBehaviorBridge>, id: string): number | undefined {
  const r = bridge.getActorRects().find((a) => a.id === id);
  return r ? r.x + r.width / 2 : undefined;
}

test('bridge keeps stable-id behavior state across scenes, absence, return, and reset', () => {
  const book = studyBook();
  const compiled = bookOf({ book: book as unknown as Record<string, unknown> }, { rate: 60 });
  const herId = compiled.entityId('her');
  const mateId = compiled.entityId('mate');
  assert.notEqual(herId, mateId, 'her and mate are distinct actors sharing gull');
  const bridge = createParticleBehaviorBridge();
  const { runner, state } = herRunner();
  const input = { time: 0 };

  bridge.setScene(book, 0);
  bridge.step(runner, 0.016, input);
  bridge.step(runner, 0.016, input);
  assert.ok(Math.abs(rectCx(bridge, 'her')! - 0.5) < 1e-6);
  assert.ok(Math.abs(rectCx(bridge, 'mate')! - baseCx(book, 0, 'mate')!) < 1e-6, 'mate untouched');

  // Scene 1: same stable id, different base placement; absolute transform persists.
  bridge.setScene(book, 1);
  bridge.step(runner, 0.016, input);
  assert.ok(Math.abs(rectCx(bridge, 'her')! - 0.55) < 1e-6);
  const pic1 = compiled.picture(1);
  const f1 = pic1.at(0);
  const out1 = bridge.applyToFrame(f1, compiled, pic1.entity);
  const base1 = entityCentroid(f1, pic1.entity, herId);
  const moved1 = entityCentroid(out1, pic1.entity, herId);
  const expectDx = 0.55 - baseCx(book, 1, 'her')!;
  assert.ok(moved1.count > 0);
  assert.ok(Math.abs(moved1.cx - base1.cx - expectDx) < 1e-3, `her particles follow (dx=${moved1.cx - base1.cx}, want ${expectDx})`);
  const mate1 = entityCentroid(f1, pic1.entity, mateId);
  const mateOut1 = entityCentroid(out1, pic1.entity, mateId);
  assert.ok(mate1.count > 0 && Math.abs(mateOut1.cx - mate1.cx) < 1e-6, 'shared-gull mate particles stay put');

  // Scene 2: her absent; no rect, runner emits nothing, transform retained.
  bridge.setScene(book, 2);
  bridge.step(runner, 0.016, input);
  assert.equal(rectCx(bridge, 'her'), undefined);
  assert.equal(state.herX, 0.55);
  assert.ok(bridge.getActorTransforms().her);

  // Scene 3: her returns and resumes from runner-owned state.
  bridge.setScene(book, 3);
  bridge.step(runner, 0.016, input);
  assert.ok(Math.abs(rectCx(bridge, 'her')! - 0.6) < 1e-6);
  assert.deepEqual(state.sawHer, [true, true, true, false, true]);

  bridge.reset();
  assert.deepEqual(bridge.getActorTransforms(), {});
  assert.equal(bridge.hasActiveTransforms(), false);
  const pic3 = compiled.picture(3);
  const f3 = pic3.at(0);
  assert.equal(bridge.applyToFrame(f3, compiled, pic3.entity), f3);
  assert.ok(Math.abs(rectCx(bridge, 'her')! - baseCx(book, 3, 'her')!) < 1e-6);
});

test('concurrent bridge instances do not share state', () => {
  const book = studyBook();
  const a = createParticleBehaviorBridge();
  const b = createParticleBehaviorBridge();
  a.setScene(book, 0);
  b.setScene(book, 1);
  a.applyCommands([
    { kind: 'setActorTransform', id: 'her', transform: { x: 0.9 } },
    { kind: 'snapThread', id: 'mate', x: 0.1, y: 0.1 },
  ]);
  assert.equal(b.hasActiveTransforms(), false);
  assert.deepEqual(b.getActorTransforms(), {});
  assert.ok(Math.abs(rectCx(b, 'her')! - baseCx(book, 1, 'her')!) < 1e-6);
  b.reset();
  assert.equal(a.getActorTransforms().her?.x, 0.9);
  assert.equal(a.hasActiveTransforms(), true);
});
