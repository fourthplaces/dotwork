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
