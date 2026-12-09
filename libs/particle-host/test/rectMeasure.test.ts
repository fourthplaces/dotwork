import assert from 'node:assert/strict';
import test from 'node:test';

import { measureLiveParticleRects } from '../src/rectMeasure.ts';
import type { RenderedEntity } from '../src/protocol.ts';

test('measureLiveParticleRects tracks moving particle clusters across animated frames', () => {
  const entities: RenderedEntity[] = [
    {
      id: 'sky',
      name: 'Sky',
      color: '#0f172a',
      dots: 100,
      indent: 0,
      bodyShape: null,
      at: [0, 0],
      size: 1,
      isBackdrop: true,
      normRect: { x: 0, y: 0, width: 1, height: 1 },
    },
    {
      id: 'boat',
      name: 'Boat',
      color: '#52ffd8',
      dots: 40,
      indent: 0,
      bodyShape: null,
      at: [0, 0],
      size: 0.2,
      isBackdrop: false,
      normRect: { x: 0.4, y: 0.4, width: 0.2, height: 0.2 },
    },
  ];
  const built = {
    entityId: (name: string) => (name === 'boat' ? 2 : 1),
  };

  // Frame at t = 0: boat centered left of origin
  const n = 24;
  const entArr = new Uint16Array(n).fill(2);
  const xs0 = new Float32Array(n);
  const ys0 = new Float32Array(n);
  for (let i = 0; i < n; i++) {
    xs0[i] = -0.5 + (i % 6) * 0.04;
    ys0[i] = -0.1 + Math.floor(i / 6) * 0.04;
  }
  const r0 = measureLiveParticleRects(xs0, ys0, entArr, built, entities, 1000, 800);

  // Frame at t = 2s: boat sailed cleanly to the right
  const xs1 = new Float32Array(n);
  const ys1 = new Float32Array(n);
  for (let i = 0; i < n; i++) {
    xs1[i] = 0.4 + (i % 6) * 0.04;
    ys1[i] = 0.1 + Math.floor(i / 6) * 0.04;
  }
  const r1 = measureLiveParticleRects(xs1, ys1, entArr, built, entities, 1000, 800);

  assert.deepEqual(r0.sky, { x: 0, y: 0, width: 1, height: 1 }, 'backdrop keeps full-surface rect');
  assert.ok(r1.boat!.x > r0.boat!.x + 0.2, 'live animated boat rect tracks particle motion rightward');
  assert.ok(r1.boat!.y > r0.boat!.y + 0.05, 'live animated boat rect tracks particle motion downward');
});
