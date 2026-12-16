import assert from 'node:assert/strict';
import { describe, it } from 'node:test';
import {
  boxIntersectsPoint,
  centerTransformZoom,
  createFakeStageHost,
  getScaledBox,
  getScaledPoint,
  mergeBoxes,
  normalizedBoxToStage,
  stageBoxToNormalized,
} from '../src/protocol-entry.ts';

describe('@dotwork/particle-host/protocol', () => {
  it('converts between normalized [0..1] rects and stage pixel boxes', () => {
    const stage = { width: 1000, height: 500 };
    const norm = { x: 0.2, y: 0.1, width: 0.4, height: 0.5 };
    const px = normalizedBoxToStage(norm, stage);
    assert.deepEqual(px, { x: 200, y: 50, width: 400, height: 250 });
    assert.deepEqual(stageBoxToNormalized(px, stage), norm);
  });

  it('scales points and boxes consistently under pan and zoom', () => {
    const transform = { x: 100, y: 50, z: 2 };
    const stageBox = { x: 10, y: 20, width: 30, height: 40 };
    const screenBox = getScaledBox(stageBox, transform);
    assert.deepEqual(screenBox, { x: 120, y: 90, width: 60, height: 80 });

    // Point at center of screenBox maps back to center of stageBox
    const back = getScaledPoint({ x: 150, y: 130 }, transform);
    assert.deepEqual(back, { x: 25, y: 40 });
    assert.equal(boxIntersectsPoint(stageBox, back), true);
    assert.equal(boxIntersectsPoint(stageBox, { x: 5, y: 40 }), false);
  });

  it('merges multiple boxes and centers zoom around cursor point', () => {
    const merged = mergeBoxes([
      { x: 10, y: 20, width: 30, height: 40 },
      { x: 50, y: 10, width: 20, height: 80 },
    ]);
    assert.deepEqual(merged, { x: 10, y: 10, width: 60, height: 80 });

    const zoomed = centerTransformZoom({ x: 0, y: 0, z: 1 }, { width: 800, height: 600 }, 2, { x: 400, y: 300 });
    assert.deepEqual(zoomed, { x: -400, y: -300, z: 2 });
  });

  it('supports swapping StageHost with FakeStageHost cleanly', () => {
    const host = createFakeStageHost();
    const facts: string[] = [];
    host.subscribe((f) => facts.push(f.kind));

    host.send({ kind: 'setPlaying', playing: true });
    host.emit({ kind: 'statsSampled', fps: 60, instanceCount: 42000 });

    assert.equal(host.commands.length, 1);
    assert.deepEqual(facts, ['statsSampled']);
    host.dispose();
    assert.equal(host.disposed, true);
  });
});
