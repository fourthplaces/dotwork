import { describe, it } from 'node:test';
import assert from 'node:assert/strict';
import {
  exploreControls,
  interpolateControlMaps,
  type InspectorSection,
} from '../src/index.ts';

const SAMPLE_SECTIONS: InspectorSection[] = [
  {
    id: 'oil',
    title: 'Oil Paint',
    scope: 'scene',
    role: 'dials',
    controls: [
      {
        kind: 'slider',
        id: 'style.brushScale',
        label: 'Brush scale',
        value: 1.2,
        min: 0.4,
        max: 2.5,
        step: 0.05,
        sweetRange: [0.9, 1.5],
        lockable: true,
      },
      {
        kind: 'slider',
        id: 'style.impasto',
        label: 'Impasto',
        value: 0.6,
        min: 0,
        max: 1,
        step: 0.02,
        sweetRange: [0.3, 0.8],
        lockable: true,
      },
      {
        kind: 'color',
        id: 'style.bg',
        label: 'Ground',
        value: '#121620',
        swatches: ['#121620', '#f6f2e8', '#1a2c38'],
        lockable: true,
      },
    ],
  },
  {
    id: 'transition',
    title: 'Transition',
    scope: 'scene',
    role: 'transition',
    controls: [
      {
        kind: 'slider',
        id: 'transition.duration',
        label: 'Duration',
        value: 0.55,
        min: 0.1,
        max: 5,
        step: 0.05,
      },
    ],
  },
];

describe('@dotwork/stage-protocol/sampler', () => {
  it('stays strictly within sweetRange and swatches in sweet_only mode and skips non-dials & locked controls', () => {
    const locked = new Set(['style.impasto']);
    const takes = exploreControls(SAMPLE_SECTIONS, locked, {
      count: 6,
      mode: 'sweet_only',
      seed: 'test-seed-1',
    });
    assert.equal(takes.length, 6);
    for (const take of takes) {
      assert.equal(take.exploredOutsideSweet, false);
      assert.equal('style.impasto' in take.values, false, 'locked control must never be rolled');
      assert.equal('transition.duration' in take.values, false, 'non-dials role must never be rolled');
      const bs = take.values['style.brushScale'] as number;
      assert.ok(bs >= 0.9 && bs <= 1.5, `brushScale ${bs} must stay inside [0.9, 1.5]`);
      const bg = take.values['style.bg'] as string;
      assert.ok(['#121620', '#f6f2e8', '#1a2c38'].includes(bg));
    }

    // Deterministic replay with identical seed
    const replay = exploreControls(SAMPLE_SECTIONS, locked, {
      count: 6,
      mode: 'sweet_only',
      seed: 'test-seed-1',
    });
    assert.deepEqual(replay, takes);
  });

  it('interpolates numeric and hex color control maps smoothly for A <-> B morphing', () => {
    const mid = interpolateControlMaps(
      { 'style.brushScale': 1.0, 'style.bg': '#000000' },
      { 'style.brushScale': 2.0, 'style.bg': '#ffffff' },
      0.5,
    );
    assert.equal(mid['style.brushScale'], 1.5);
    assert.equal(mid['style.bg'], '#808080');
  });
});
