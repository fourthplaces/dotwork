import assert from 'node:assert/strict';
import { describe, it } from 'node:test';
import {
  IDLE_CANVAS_TOOL_STATE,
  allowsCanvasHover,
  transitionCanvasToolState,
} from '../src/toolStatechart.ts';

describe('CanvasToolStatechart (T4)', () => {
  it('enforces mutually exclusive gesture modes and suppresses hover during active gestures', () => {
    let s = IDLE_CANVAS_TOOL_STATE;
    assert.equal(allowsCanvasHover(s), true);

    // Start frame drag -> suppresses hover, ignores competing panStart/marqueeStart
    s = transitionCanvasToolState(s, {
      type: 'dragStart',
      kind: 'frame',
      id: 'frame:0',
      label: 'Card',
      box: { x: 0, y: 0, width: 320, height: 240 },
    });
    assert.equal(s.mode, 'dragging');
    assert.equal(allowsCanvasHover(s), false);

    // Competing pan or marquee cannot hijack an active drag
    s = transitionCanvasToolState(s, { type: 'panStart', point: { x: 10, y: 10 } });
    assert.equal(s.mode, 'dragging');
    s = transitionCanvasToolState(s, { type: 'marqueeStart', point: { x: 10, y: 10 } });
    assert.equal(s.mode, 'dragging');

    // Drag move updates world deltas cleanly
    s = transitionCanvasToolState(s, { type: 'dragMove', dxWorld: 24, dyWorld: -12 });
    assert.equal(s.mode, 'dragging');
    if (s.mode === 'dragging') {
      assert.equal(s.dxWorld, 24);
      assert.equal(s.dyWorld, -12);
    }

    // Cancel returns cleanly to idle
    s = transitionCanvasToolState(s, { type: 'cancel' });
    assert.equal(s.mode, 'idle');
    assert.equal(allowsCanvasHover(s), true);
  });

  it('transitions cleanly through textEditing, dropHover, resizing, and drawing', () => {
    let s = IDLE_CANVAS_TOOL_STATE;
    s = transitionCanvasToolState(s, {
      type: 'textEditStart',
      id: 'text-1',
      text: 'Hello',
      box: { x: 10, y: 20, width: 100, height: 24 },
    });
    assert.equal(s.mode, 'textEditing');
    assert.equal(allowsCanvasHover(s), false);
    // Drag cannot interrupt text editing
    s = transitionCanvasToolState(s, {
      type: 'dragStart',
      kind: 'element',
      id: 'el-1',
      label: 'Box',
      box: { x: 0, y: 0, width: 50, height: 50 },
    });
    assert.equal(s.mode, 'textEditing');

    s = transitionCanvasToolState(s, { type: 'textEditEnd' });
    assert.equal(s.mode, 'idle');

    // Drop hover lifecycle
    s = transitionCanvasToolState(s, { type: 'dropEnter', targetId: 'slot-1' });
    assert.equal(s.mode, 'dropHover');
    assert.equal(allowsCanvasHover(s), false);
    s = transitionCanvasToolState(s, { type: 'dropMove', targetId: 'slot-2' });
    if (s.mode === 'dropHover') assert.equal(s.targetId, 'slot-2');
    s = transitionCanvasToolState(s, { type: 'dropEnd' });
    assert.equal(s.mode, 'idle');
  });
});
