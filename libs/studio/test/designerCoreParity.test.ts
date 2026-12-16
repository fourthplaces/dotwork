import { describe, it } from 'node:test';
import assert from 'node:assert/strict';
import fs from 'node:fs';
import { performance } from 'node:perf_hooks';
import { createStudioRuntime } from '../src/studio/studioRuntime.ts';
import {
  createInitialEditSessionState,
  decideEscapeCore,
  formatShortcutLabelCore,
  searchQuickFindCore,
  transitionEditSessionCore,
  transitionKeymapCore,
  transitionSelectionCore,
  transitionToolCore,
  validateHitFenceCore,
  type CoreCommandBindingDescriptor,
  type CoreCommandEnv,
  type CoreKeymapEvent,
  type CoreQuickFindItem,
  type CoreSelectionContext,
  type CoreSelectionEvent,
  type EditSessionEvent,
  type EscapeContext,
  type EscapeDecision,
  type HitFence,
} from '../src/app/designerCore.ts';
import {
  initialExplorationUiState,
  reduceExplorationUiState,
  selectActiveChatControls,
  selectBuildStartRequest,
  selectCandidateHasPendingUpgrade,
  selectFocusedCandidate,
  type ExplorationUiEvent,
} from '../src/domains/exploration/index.ts';
import { initialSelectionState } from '../src/domains/selection/state.ts';
import type { CanvasToolEvent, CanvasToolState } from '@dotwork/stage-protocol';

const FIXTURES_DIR = new URL('../../rust/dotwork-designer-core/tests/fixtures/', import.meta.url);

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

  it('Corrected Oracle A (live StudioMachineGroup): single Escape closes designPopover ONLY without also closing activeDockLens', () => {
    const m = createStudioRuntime({
      autoStartHostEffects: false,
      seed: { projects: [], openProjectId: 'test-proj' },
    });
    m.dispatch({ type: 'ui/entitySelected', entityId: 'hero-card' });
    m.dispatch({ type: 'ui/dockLensChanged', lens: 'animate' });
    m.dispatch({ type: 'ui/designPopoverToggled', popover: 'explore' });

    assert.equal(m.getState().workspace.designPopover, 'explore');
    assert.equal(m.getState().stage.activeDockLens, 'animate');
    assert.equal(m.getState().selection.entityId, 'hero-card');

    // Esc 1: closes designPopover ONLY
    m.dispatch({ type: 'ui/escapePressed' });
    assert.equal(m.getState().workspace.designPopover, null);
    assert.equal(m.getState().stage.activeDockLens, 'animate', 'activeDockLens must survive Esc 1');
    assert.equal(m.getState().selection.entityId, 'hero-card', 'selection must survive Esc 1');

    // Esc 2: closes activeDockLens ONLY
    m.dispatch({ type: 'ui/escapePressed' });
    assert.equal(m.getState().stage.activeDockLens, null);
    assert.equal(m.getState().selection.entityId, 'hero-card', 'selection must survive Esc 2');

    // Esc 3: clears selection
    m.dispatch({ type: 'ui/escapePressed' });
    assert.equal(m.getState().selection.entityId, null);
    m.dispose();
  });

  it('Corrected Oracle B (live StudioMachineGroup): cancelling an additive marquee NEVER resurrects a concurrently deleted entity', () => {
    const m = createStudioRuntime({ autoStartHostEffects: false });
    m.dispatch({ type: 'ui/entitySelected', entityId: 'A' });
    m.dispatch({
      type: 'ui/marqueeStarted',
      additive: true,
      deep: false,
      start: { x: 0, y: 0 },
      current: { x: 20, y: 20 },
      resolvedHits: [{ id: 'B' }],
    });
    assert.deepEqual(m.getState().selection.entityIds, ['A', 'B']);

    // Entity A is deleted mid-marquee
    m.dispatch({ type: 'ui/entityDeleted', entityId: 'A' });
    assert.deepEqual(m.getState().selection.entityIds, ['B']);
    assert.deepEqual(m.getState().selection.marqueeOrigin?.entityIds, []);

    // Cancelling marquee must NOT resurrect A!
    m.dispatch({ type: 'ui/marqueeCancelled' });
    assert.deepEqual(m.getState().selection.entityIds, []);
    assert.equal(m.getState().selection.entityId, null);
    assert.equal(m.getState().selection.marqueeOrigin, null);
    m.dispose();
  });

  it('Phase 1D diversity: Brushwork moving entities & live scopeRemapped preserve identity without resurrecting deleted nodes', () => {
    // 1. Brushwork scene with ambient sky backdrop + moving foreground entities
    const m = createStudioRuntime({ autoStartHostEffects: false });
    m.dispatch({ type: 'ui/canvasResized', size: { width: 800, height: 600 } });
    m.dispatch({
      type: 'stage/loaded',
      sceneIndex: 0,
      entities: [
        { id: 'sky', name: 'Sky', isBackdrop: true, depth: 0.9, normRect: { x: 0, y: 0, width: 1, height: 1 } } as never,
        { id: 'boat', name: 'Boat', isBackdrop: false, depth: 0.2, normRect: { x: 0.2, y: 0.4, width: 0.2, height: 0.15 } } as never,
        { id: 'gull', name: 'Gull', isBackdrop: false, depth: 0.1, normRect: { x: 0.5, y: 0.2, width: 0.1, height: 0.08 } } as never,
      ],
      rects: {},
      palette: [],
      dotCount: 0,
    });
    m.dispatch({
      type: 'ui/marqueeStarted',
      additive: false,
      deep: false,
      start: { x: 100, y: 80 },
      current: { x: 520, y: 360 },
    });
    assert.deepEqual(m.getState().selection.entityIds, ['boat', 'gull'], 'marquee excludes ambient backdrop sky');
    m.dispose();

    // 2. Live scopeRemapped mid-marquee remaps marqueeOrigin cleanly (fresh Paperclip doc state)
    const p = createStudioRuntime({ autoStartHostEffects: false });
    p.dispatch({ type: 'ui/entitySelected', entityId: 'frame::old_btn@0' });
    p.dispatch({
      type: 'ui/marqueeStarted',
      additive: true,
      deep: false,
      start: { x: 0, y: 0 },
      current: { x: 50, y: 50 },
      resolvedHits: [{ id: 'frame::other@0' }],
    });
    p.dispatch({
      type: 'ui/scopeRemapped',
      idRemap: { old_btn: 'new_btn' },
      validVirtIds: ['frame::new_btn@0'],
    });
    p.dispatch({ type: 'ui/marqueeCancelled' });
    assert.deepEqual(p.getState().selection.entityIds, ['frame::new_btn@0']);
    p.dispose();
  });

  it('Performance gate: synchronous Rust WASM transitions stay well under 1ms and preserve camera-tick purity', () => {
    const m = createStudioRuntime({ autoStartHostEffects: false });
    // Warm up WASM + V8 JIT across 30 transitions before measuring
    for (let i = 0; i < 30; i += 1) {
      m.dispatch({ type: 'ui/entitySelected', entityId: `warmup-${i}` });
    }

    const wasmTimingsMs: number[] = [];
    let sel = m.getState().selection;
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
    const selBefore = m.getState().selection;
    for (let i = 0; i < 100; i += 1) {
      m.dispatch({
        type: 'ui/canvasPanned',
        delta: { x: 2, y: -1 },
        mousePosition: { x: 400, y: 300 },
        metaKey: false,
        ctrlKey: false,
      });
    }
    assert.equal(m.getState().selection, selBefore, '100 camera ticks must preserve selection reference identity');
    m.dispose();
  });

  it('Phase 2A: replays all shared JSON edit_session fixtures via WASM with exact transaction & rollback semantics', () => {
    const file = JSON.parse(
      fs.readFileSync(new URL('edit_session.json', FIXTURES_DIR), 'utf8'),
    ) as {
      traces: Array<{
        name: string;
        steps: Array<{
          event: EditSessionEvent;
          expectActiveEditId: string | null;
          expectDirty?: boolean;
          expectEffectKinds: string[];
        }>;
      }>;
    };

    for (const trace of file.traces) {
      let state = createInitialEditSessionState();
      for (let i = 0; i < trace.steps.length; i += 1) {
        const step = trace.steps[i]!;
        const res = transitionEditSessionCore(state, step.event);
        state = res.state;
        assert.equal(
          state.active?.editId ?? null,
          step.expectActiveEditId,
          `edit trace '${trace.name}'[${i}] active editId mismatch`,
        );
        if (step.expectDirty !== undefined) {
          assert.equal(state.active?.dirty, step.expectDirty, `edit trace '${trace.name}'[${i}] dirty mismatch`);
        }
        assert.deepEqual(
          res.effects.map((e) => e.kind),
          step.expectEffectKinds,
          `edit trace '${trace.name}'[${i}] effects mismatch`,
        );
      }
    }
  });

  it('Phase 2B: replays all shared JSON commands_and_quickfind fixtures via WASM with 100% parity', () => {
    const file = JSON.parse(
      fs.readFileSync(new URL('commands_and_quickfind.json', FIXTURES_DIR), 'utf8'),
    ) as {
      formatCases: Array<{ shortcut: string; isMac: boolean; hold: boolean; expected: string }>;
      commands: CoreCommandBindingDescriptor[];
      keymapTraces: Array<{
        name: string;
        steps: Array<{
          env: CoreCommandEnv;
          event: CoreKeymapEvent;
          expectDecisionKind: string;
          expectCommandId?: string;
          expectActiveHolds: string[];
        }>;
      }>;
      quickFindItems: CoreQuickFindItem[];
      quickFindQueries: Array<{
        query: string;
        expectTopId: string;
        expectCount?: number;
        expectMinCount?: number;
      }>;
    };

    for (const fc of file.formatCases) {
      assert.equal(formatShortcutLabelCore(fc.shortcut, fc.isMac, fc.hold), fc.expected);
    }

    for (const trace of file.keymapTraces) {
      let holds: string[] = [];
      for (let i = 0; i < trace.steps.length; i += 1) {
        const step = trace.steps[i]!;
        const res = transitionKeymapCore(holds, file.commands, step.env, step.event);
        holds = res.activeHolds;
        assert.equal(res.decision.kind, step.expectDecisionKind, `keymap '${trace.name}'[${i}]`);
        if (step.expectCommandId !== undefined) {
          assert.equal((res.decision as { commandId?: string }).commandId, step.expectCommandId);
        }
        assert.deepEqual(holds, step.expectActiveHolds);
      }
    }

    for (const q of file.quickFindQueries) {
      const hits = searchQuickFindCore(file.quickFindItems, q.query);
      assert.ok(hits.length > 0, `quickfind '${q.query}' returned no results`);
      assert.equal(hits[0]!.id, q.expectTopId, `quickfind '${q.query}' top hit mismatch`);
      if (q.expectCount !== undefined) {
        assert.equal(hits.length, q.expectCount);
      }
      if (q.expectMinCount !== undefined) {
        assert.ok(hits.length >= q.expectMinCount);
      }
    }
  });

  it('Creative Exploration: replays shared JSON exploration_session fixtures via WASM with 100% Rust parity and < 1ms p95', () => {
    const file = JSON.parse(
      fs.readFileSync(new URL('exploration_session.json', FIXTURES_DIR), 'utf8'),
    ) as {
      traces: Array<{
        name: string;
        steps: Array<{
          event: ExplorationUiEvent;
          expectSelectedTargetId?: string;
          expectActiveGeneration?: number;
          expectSlot0Status?: string;
          expectFocusedRevision?: number;
          expectPendingUpgrade?: boolean;
          expectLiveControlIds?: string[];
          expectRerollControlIds?: string[];
          buildRequestOptions?: Record<string, unknown>;
          expectRequestLockCheckpoint?: string;
          expectRequestRerollControlKeys?: string[];
          expectRequestInterpretationOverride?: string;
        }>;
      }>;
    };

    const timingsMs: number[] = [];
    for (const trace of file.traces) {
      let state = structuredClone(initialExplorationUiState);
      for (let i = 0; i < trace.steps.length; i += 1) {
        const step = trace.steps[i]!;
        const t0 = performance.now();
        state = reduceExplorationUiState(state, step.event);
        timingsMs.push(performance.now() - t0);

        if (step.expectSelectedTargetId !== undefined) {
          assert.equal(state.selectedTargetId, step.expectSelectedTargetId);
        }
        if (step.expectActiveGeneration !== undefined) {
          assert.equal(state.activeGeneration, step.expectActiveGeneration);
        }
        if (step.expectSlot0Status !== undefined) {
          assert.equal(state.slots[0]?.status, step.expectSlot0Status);
        }
        if (step.expectFocusedRevision !== undefined) {
          assert.equal(selectFocusedCandidate(state)?.revision, step.expectFocusedRevision);
        }
        if (step.expectPendingUpgrade !== undefined) {
          assert.equal(
            selectCandidateHasPendingUpgrade(state, state.focusedCandidateId!),
            step.expectPendingUpgrade,
          );
        }
        if (step.expectLiveControlIds !== undefined) {
          assert.deepEqual(
            selectActiveChatControls(state).live.map((c) => c.id),
            step.expectLiveControlIds,
          );
        }
        if (step.expectRerollControlIds !== undefined) {
          assert.deepEqual(
            selectActiveChatControls(state).reroll.map((c) => c.id),
            step.expectRerollControlIds,
          );
        }
        if (step.buildRequestOptions) {
          const req = selectBuildStartRequest(state, step.buildRequestOptions as never);
          assert.ok(req);
          if (step.expectRequestLockCheckpoint !== undefined) {
            assert.equal(req.steering?.lockCheckpoint, step.expectRequestLockCheckpoint);
          }
          if (step.expectRequestRerollControlKeys !== undefined) {
            assert.deepEqual(Object.keys(req.controls ?? {}), step.expectRequestRerollControlKeys);
          }
          if (step.expectRequestInterpretationOverride !== undefined) {
            assert.equal(req.interpretationOverride, step.expectRequestInterpretationOverride);
          }
        }
      }
    }

    // Warm micro-benchmark for snappy UI responsiveness (< 1 ms p95)
    let benchState = structuredClone(initialExplorationUiState);
    const benchTimings: number[] = [];
    for (let i = 0; i < 60; i += 1) {
      const t0 = performance.now();
      benchState = reduceExplorationUiState(benchState, {
        type: 'exploration/controlChanged',
        controlId: 'turntableSpeed',
        value: (i % 20) * 0.1,
      });
      benchTimings.push(performance.now() - t0);
    }
    benchTimings.sort((a, b) => a - b);
    const p95 = benchTimings[Math.floor(benchTimings.length * 0.95)]!;
    assert.ok(p95 < 1.0, `expected exploration WASM p95 < 1.0ms, got ${p95.toFixed(4)}ms`);
  });
});
