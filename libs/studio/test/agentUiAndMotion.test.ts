import assert from 'node:assert/strict';
import { describe, it } from 'node:test';
import {
  formatAgentStepBadge,
  gesturePathToSvgD,
  simplifyGesturePath,
  summarizeVariationChanges,
} from '../src/session/agentUi.ts';
import {
  buildFilmstripTimes,
  buildInsertMotionFlowOp,
  MOTION_FEEL_PRESETS,
} from '../src/session/motionChoreography.ts';

describe('Studio Agent UI & Gesture Path helpers', () => {
  it('formats live tool steps with friendly labels and rich result details', () => {
    const paint = formatAgentStepBadge({
      step: 1,
      action: 'paint_asset',
      ok: true,
      result: { componentName: 'GoldenFirefly', dotCount: 640 },
    });
    assert.equal(paint.label, 'Painted illustration');
    assert.equal(paint.detail, 'GoldenFirefly · 640 dots');

    const sim = formatAgentStepBadge({
      step: 2,
      action: 'simulate_input',
      ok: true,
      result: { frameCount: 4 },
    });
    assert.equal(sim.label, 'Simulated live input');
    assert.equal(sim.detail, '4 frames captured');

    const failed = formatAgentStepBadge({
      step: 3,
      action: 'pc_mutate',
      ok: false,
      result: { error: 'Unknown element id' },
    });
    assert.equal(failed.ok, false);
    assert.equal(failed.detail, 'Unknown element id');
  });

  it('summarizes structural AST, behavior.js, dial, and scene/cue variation badges', () => {
    const badges = summarizeVariationChanges({
      id: 'var-1',
      label: 'Wide Hero',
      patch: {
        setParams: { 'style.vivid': 0.8, 'style.fat': 0.4 },
        setRoles: { accent: '#eba434' },
        setScene: 'night',
        fireCue: 'bloom',
      },
      pcOps: [{ op: 'setElementArg' }, { op: 'setElementStyleDecl' }],
      codeWrites: { 'behavior.js': 'export default {};' },
    });
    assert.deepEqual(badges, [
      '2 AST edits',
      'behavior.js',
      '3 dials',
      'scene:night',
      'cue:bloom',
    ]);
  });

  it('simplifies noisy gesture paths to bounded smooth waypoints and emits valid SVG path', () => {
    const dense: Array<[number, number]> = [];
    for (let i = 0; i <= 60; i += 1) {
      const t = i / 60;
      dense.push([t, 0.5 + Math.sin(t * Math.PI) * 0.25]);
    }
    const simplified = simplifyGesturePath(dense, 16);
    assert.equal(simplified.length, 16);
    assert.deepEqual(simplified[0], [0, 0.5]);
    assert.deepEqual(simplified[simplified.length - 1], [1, 0.5]);

    const d = gesturePathToSvgD(simplified, 800, 600);
    assert.ok(d.startsWith('M 0.0 300.0'));
    assert.ok(d.includes('Q '));
    assert.ok(d.endsWith('L 800.0 300.0'));
  });
});

describe('Motion & Choreography helpers', () => {
  it('computes evenly spaced filmstrip sample timestamps', () => {
    assert.deepEqual(buildFilmstripTimes(2.5, 6), [0, 0.5, 1, 1.5, 2, 2.5]);
  });

  it('builds valid invertible Paperclip Flow AST insertion ops for presets', () => {
    assert.ok(MOTION_FEEL_PRESETS.length >= 6);
    const swirl = MOTION_FEEL_PRESETS.find((p) => p.id === 'curl-swirl')!;
    const op = buildInsertMotionFlowOp('Lantern/root', swirl);
    assert.equal(op.op, 'insertChildElement');
    assert.equal(op.parentId, 'Lantern/root');
    assert.equal(op.element.tag, 'Flow');
  });
});
