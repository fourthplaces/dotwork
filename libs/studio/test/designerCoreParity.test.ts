import { describe, it } from 'node:test';
import assert from 'node:assert/strict';
import fs from 'node:fs';
import { performance } from 'node:perf_hooks';
import { initialState, type DotworkState } from '../src/app/state.ts';
import { rootReducer } from '../src/app/reducer.ts';
import type { DotworkEvent } from '../src/app/events.ts';
import {
  decideEscapeCore,
  transitionSelectionCore,
  transitionToolCore,
  validateHitFenceCore,
  type CoreSelectionContext,
  type CoreSelectionEvent,
  type EscapeContext,
  type EscapeDecision,
  type HitFence,
} from '../src/app/designerCore.ts';
import { initialSelectionState } from '../src/domains/selection/state.ts';
import type { CanvasToolEvent, CanvasToolState } from '@dotwork/stage-protocol';

const FIXTURES_DIR = new URL('../../rust/dotwork-designer-core/tests/fixtures/', import.meta.url);

let seq = 0;
function dispatch(state: DotworkState, event: DotworkEvent): DotworkState {
  return rootReducer(state, { ...event, id: `dc-${++seq}`, at: '2026-12-11T00:00:00Z' } as never);
}

describe('Phase 1A/1C/1D — dotwork-designer-core WASM parity, corrected oracles & p99 gate', () => {
  it('replays all shared JSON escape_unwind fixtures with 100% parity', () => {
    const file = JSON.parse(
      fs.readFileSync(new URL('escape_unwind.json', FIXTURES_DIR), 'utf8'),
    ) as { cases: Array<{ name: string; ctx: EscapeContext; expected: EscapeDecision }> };

    for (const c of file.cases) {
      const actual = decideEscapeCore(c.ctx);
      assert.deepEqual(actual, c.expected, `escape fixture '${c.name}' mismatch`);
    }
  });

  it('replays all shared JSON selection_and_marquee fixtures with 100% parity', () => {
    const file = JSON.parse(
      fs.readFileSync(new URL('selection_and_marquee.json', FIXTURES_DIR), 'utf8'),
    ) as {
      traces: Array<{
        name: string;
        ctx?: CoreSelectionContext;
        steps: Array<{
          event: CoreSelectionEvent;
          expectEntityIds: string[];
          expectPrimary: string | null;
          expectScopeDepth?: number;
          expectMarqueeOriginEmpty?: boolean;
          expectSelectedRefMountPath?: string[];
        }>;
      }>;
    };

    for (const trace of file.traces) {
      let sel = structuredClone(initialSelectionState);
      for (let i = 0; i < trace.steps.length; i += 1) {
        const step = trace.steps[i]!;
        const res = transitionSelectionCore(sel, step.event, trace.ctx);
        sel = res.state;
        assert.deepEqual(sel.entityIds, step.expectEntityIds, `${trace.name}[${i}] entityIds`);
        assert.equal(sel.entityId, step.expectPrimary, `${trace.name}[${i}] primary`);
        if (step.expectScopeDepth !== undefined) {
          assert.equal(sel.scopeStack.length, step.expectScopeDepth, `${trace.name}[${i}] scopeDepth`);
        }
        if (step.expectMarqueeOriginEmpty) {
          assert.equal(sel.marqueeOrigin, null, `${trace.name}[${i}] marqueeOrigin empty`);
        }
        if (step.expectSelectedRefMountPath) {
          assert.deepEqual(
            sel.selectedRef?.mountPath,
            step.expectSelectedRefMountPath,
            `${trace.name}[${i}] mountPath`,
          );
        }
      }
    }
  });

  it('replays all shared JSON gesture_and_fence fixtures with 100% parity', () => {
    const file = JSON.parse(
      fs.readFileSync(new URL('gesture_and_fence.json', FIXTURES_DIR), 'utf8'),
    ) as {
      toolTraces: Array<{
        name: string;
        steps: Array<{ event: CanvasToolEvent; expectMode: string }>;
      }>;
      fenceCases: Array<{
        name: string;
        expected: HitFence;
        incoming: HitFence;
        accept: boolean;
      }>;
    };

    for (const trace of file.toolTraces) {
      let tool: CanvasToolState = { mode: 'idle' };
      for (let i = 0; i < trace.steps.length; i += 1) {
        const step = trace.steps[i]!;
        tool = transitionToolCore(tool, step.event);
        assert.equal(tool.mode, step.expectMode, `tool trace '${trace.name}'[${i}]`);
      }
    }

    for (const fc of file.fenceCases) {
      assert.equal(
        validateHitFenceCore(fc.expected, fc.incoming),
        fc.accept,
        `fence case '${fc.name}'`,
      );
    }
  });

  it('Corrected Oracle A (live rootReducer): single Escape closes designPopover ONLY without also closing activeDockLens', () => {
    let s = initialState;
    s = dispatch(s, { type: 'ui/entitySelected', entityId: 'hero-card' });
    s = dispatch(s, { type: 'ui/dockLensChanged', lens: 'animate' });
    s = dispatch(s, { type: 'ui/designPopoverToggled', popover: 'explore' });

    assert.equal(s.workspace.designPopover, 'explore');
    assert.equal(s.stage.activeDockLens, 'animate');
    assert.equal(s.selection.entityId, 'hero-card');

    // Esc 1: closes designPopover ONLY
    s = dispatch(s, { type: 'ui/escapePressed' });
    assert.equal(s.workspace.designPopover, null);
    assert.equal(s.stage.activeDockLens, 'animate', 'activeDockLens must survive Esc 1');
    assert.equal(s.selection.entityId, 'hero-card', 'selection must survive Esc 1');

    // Esc 2: closes activeDockLens ONLY
    s = dispatch(s, { type: 'ui/escapePressed' });
    assert.equal(s.stage.activeDockLens, null);
    assert.equal(s.selection.entityId, 'hero-card', 'selection must survive Esc 2');

    // Esc 3: clears selection
    s = dispatch(s, { type: 'ui/escapePressed' });
    assert.equal(s.selection.entityId, null);
  });

  it('Corrected Oracle B (live rootReducer): cancelling an additive marquee NEVER resurrects a concurrently deleted entity', () => {
    let s = initialState;
    s = dispatch(s, { type: 'ui/entitySelected', entityId: 'A' });
    s = dispatch(s, {
      type: 'ui/marqueeStarted',
      additive: true,
      deep: false,
      start: { x: 0, y: 0 },
      current: { x: 20, y: 20 },
      resolvedHits: [{ id: 'B' }],
    });
    assert.deepEqual(s.selection.entityIds, ['A', 'B']);

    // Entity A is deleted mid-marquee
    s = dispatch(s, { type: 'ui/entityDeleted', entityId: 'A' });
    assert.deepEqual(s.selection.entityIds, ['B']);
    assert.deepEqual(s.selection.marqueeOrigin?.entityIds, []);

    // Cancelling marquee must NOT resurrect A!
    s = dispatch(s, { type: 'ui/marqueeCancelled' });
    assert.deepEqual(s.selection.entityIds, []);
    assert.equal(s.selection.entityId, null);
    assert.equal(s.selection.marqueeOrigin, null);
  });

  it('Phase 1D diversity: Brushwork moving entities & live scopeRemapped preserve identity without resurrecting deleted nodes', () => {
    // 1. Brushwork scene with ambient sky backdrop + moving foreground entities
    let s = structuredClone(initialState);
    s.canvas.size = { width: 800, height: 600 };
    s.stage.entities = [
      { id: 'sky', name: 'Sky', isBackdrop: true, depth: 0.9, normRect: { x: 0, y: 0, width: 1, height: 1 } } as never,
      { id: 'boat', name: 'Boat', isBackdrop: false, depth: 0.2, normRect: { x: 0.2, y: 0.4, width: 0.2, height: 0.15 } } as never,
      { id: 'gull', name: 'Gull', isBackdrop: false, depth: 0.1, normRect: { x: 0.5, y: 0.2, width: 0.1, height: 0.08 } } as never,
    ];
    s = dispatch(s, {
      type: 'ui/marqueeStarted',
      additive: false,
      deep: false,
      start: { x: 100, y: 80 },
      current: { x: 520, y: 360 },
    });
    assert.deepEqual(s.selection.entityIds, ['boat', 'gull'], 'marquee excludes ambient backdrop sky');

    // 2. Live scopeRemapped mid-marquee remaps marqueeOrigin cleanly (fresh Paperclip doc state)
    let p = structuredClone(initialState);
    p = dispatch(p, { type: 'ui/entitySelected', entityId: 'frame::old_btn@0' });
    p = dispatch(p, {
      type: 'ui/marqueeStarted',
      additive: true,
      deep: false,
      start: { x: 0, y: 0 },
      current: { x: 50, y: 50 },
      resolvedHits: [{ id: 'frame::other@0' }],
    });
    p = dispatch(p, {
      type: 'ui/scopeRemapped',
      idRemap: { old_btn: 'new_btn' },
      validVirtIds: ['frame::new_btn@0'],
    });
    p = dispatch(p, { type: 'ui/marqueeCancelled' });
    assert.deepEqual(p.selection.entityIds, ['frame::new_btn@0']);
  });

  it('Performance gate: synchronous Rust WASM transitions stay well under 1ms and preserve camera-tick purity', () => {
    let s = initialState;
    // Warm up WASM + V8 JIT across 30 transitions before measuring
    for (let i = 0; i < 30; i += 1) {
      s = dispatch(s, { type: 'ui/entitySelected', entityId: `warmup-${i}` });
    }

    const wasmTimingsMs: number[] = [];
    let sel = s.selection;
    for (let i = 0; i < 500; i += 1) {
      const t0 = performance.now();
      sel = transitionSelectionCore(sel, {
        type: 'entitySelected',
        entityId: `node-${i % 12}`,
        mode: i % 3 === 0 ? 'toggle' : 'replace',
      }).state;
      wasmTimingsMs.push(performance.now() - t0);
    }
    wasmTimingsMs.sort((a, b) => a - b);
    const p50 = wasmTimingsMs[Math.floor(wasmTimingsMs.length * 0.5)]!;
    const p95 = wasmTimingsMs[Math.floor(wasmTimingsMs.length * 0.95)]!;
    assert.ok(p50 < 0.25, `expected p50 Rust WASM transition < 0.25ms, got ${p50.toFixed(4)}ms`);
    assert.ok(p95 < 1.0, `expected p95 Rust WASM transition < 1.0ms, got ${p95.toFixed(4)}ms`);

    // Verify 100 camera pan ticks preserve exact selection object identity
    const selBefore = s.selection;
    for (let i = 0; i < 100; i += 1) {
      s = dispatch(s, { type: 'ui/canvasPanned', delta: { x: 2, y: -1 } });
    }
    assert.equal(s.selection, selBefore, '100 camera ticks must preserve selection reference identity');
  });
});
