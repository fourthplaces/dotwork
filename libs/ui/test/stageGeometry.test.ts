import { describe, it } from 'node:test';
import assert from 'node:assert/strict';
import type { Box } from '@dotwork/stage-protocol';
import {
  computeBoxSnapDelta,
  computeEdgeAutoPan,
  computeUnionBox,
  toSurfacePoint,
} from '../src/views/stage/stageGeometry.ts';
import { wheelDeltaToZoomFactor } from '../src/views/stage/normalizeWheel.ts';

describe('Stage geometry utilities (single source of truth for Selectable, Marquee, GroupBox)', () => {
  it('converts screen coordinates into world surface coordinates', () => {
    assert.deepEqual(toSurfacePoint({ x: 300, y: 200 }, { x: 100, y: 50, z: 2 }), {
      x: 100,
      y: 75,
    });
  });

  it('computes smooth quadratic edge auto-pan deltas and zero in safe interior', () => {
    const stageRect: Box = { x: 100, y: 50, width: 800, height: 600 };
    assert.deepEqual(computeEdgeAutoPan({ x: 500, y: 350 }, stageRect), { x: 0, y: 0 });

    const rightEdge = computeEdgeAutoPan({ x: 895, y: 350 }, stageRect);
    assert.ok(rightEdge.x > 0 && rightEdge.x <= 22);
    assert.equal(rightEdge.y, 0);

    const topLeftOutside = computeEdgeAutoPan({ x: 50, y: 10 }, stageRect);
    assert.ok(topLeftOutside.x < 0 && topLeftOutside.x >= -22);
    assert.ok(topLeftOutside.y < 0 && topLeftOutside.y >= -22);
  });

  it('snaps moving boxes to sibling edges/centers and honors disableSnap (Alt)', () => {
    const snapped = computeBoxSnapDelta({
      box: { x: 100, y: 100, width: 200, height: 100 },
      dxWorld: 48,
      dyWorld: 20,
      zoom: 1,
      snapTargets: [{ x: 150, y: 300, width: 120, height: 80 }],
    });
    assert.equal(snapped.dxWorld, 50);
    assert.equal(snapped.guideX, 150);
    assert.equal(snapped.guideY, null);

    const unsnapped = computeBoxSnapDelta({
      box: { x: 100, y: 100, width: 200, height: 100 },
      dxWorld: 48,
      dyWorld: 20,
      zoom: 1,
      snapTargets: [{ x: 150, y: 300, width: 120, height: 80 }],
      disableSnap: true,
    });
    assert.equal(unsnapped.dxWorld, 48);
    assert.equal(unsnapped.guideX, null);
  });

  it('computes tight union bounds across multiple boxes', () => {
    assert.equal(computeUnionBox([]), null);
    assert.deepEqual(
      computeUnionBox([
        { x: 80, y: 80, width: 420, height: 240 },
        { x: 560, y: 100, width: 480, height: 320 },
      ]),
      { x: 80, y: 80, width: 960, height: 340 },
    );
  });

  it('smoothly compresses discrete mouse-wheel zoom notches while preserving fine trackpad pinch sensitivity', () => {
    // Zero / non-finite deltas are identity
    assert.equal(wheelDeltaToZoomFactor(0, 0), 1);
    assert.equal(wheelDeltaToZoomFactor(Number.NaN, 0), 1);

    // Fine trackpad pinch (e.g. -4px) stays virtually 1:1 with Math.exp(0.04)
    const finePinch = wheelDeltaToZoomFactor(-4, 0);
    assert.ok(Math.abs(finePinch - Math.exp(0.04)) < 0.002, `got ${finePinch}`);

    // Discrete 100-120px mouse wheel notch (pixel or line mode) stays smooth (~1.22-1.25x, never 2.23x+)
    const notchPixel = wheelDeltaToZoomFactor(-100, 0);
    assert.ok(notchPixel > 1.18 && notchPixel < 1.26, `pixel notch got ${notchPixel}`);
    const notchLine = wheelDeltaToZoomFactor(-120, 1);
    assert.ok(notchLine > 1.18 && notchLine < 1.26, `line notch got ${notchLine}`);

    // Zoom-in and zoom-out are symmetric reciprocals
    const zoomIn = wheelDeltaToZoomFactor(-100, 0);
    const zoomOut = wheelDeltaToZoomFactor(100, 0);
    assert.ok(Math.abs(zoomIn * zoomOut - 1) < 1e-12);
  });
});
