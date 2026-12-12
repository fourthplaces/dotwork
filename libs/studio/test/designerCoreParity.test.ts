import { describe, it } from 'node:test';
import assert from 'node:assert/strict';
import fs from 'node:fs';
import { performance } from 'node:perf_hooks';
import { initialState, type DotworkState } from '../src/app/state.ts';
import { rootReducer } from '../src/app/reducer.ts';
import type { DotworkEvent } from '../src/app/events.ts';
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
  createInitialWorkspaceCoreState,
  transitionWorkspaceCore,
  type WorkspaceCoreEffect,
  type WorkspaceCoreEvent,
  type WorkspaceCoreState,
  type WorkspaceCoreStateInput,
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
import {
  bumpPreviewRevisionCore,
  createServerInvalidationFence,
  selectPcFileCore,
  stepZoomCore,
  syncHistoryCore,
  syncPcFilesActivePathCore,
  togglePanelCore,
} from '../src/app/designerWorkspace.ts';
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
      s = dispatch(s, {
        type: 'ui/canvasPanned',
        delta: { x: 2, y: -1 },
        mousePosition: { x: 400, y: 300 },
        metaKey: false,
        ctrlKey: false,
      });
    }
    assert.equal(s.selection, selBefore, '100 camera ticks must preserve selection reference identity');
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

// --- Seam 2: Workspace shell (`workspace_session.json`) ---

type WorkspaceFixture = {
  traces: Array<{
    name: string;
    initial: WorkspaceCoreStateInput;
    steps: Array<{
      event: WorkspaceCoreEvent;
      expectedState: WorkspaceCoreState;
      expectedEffects: WorkspaceCoreEffect[];
      expectedKeyHandled?: boolean;
    }>;
  }>;
};

/** Mirrors the fixture generator: `initial` is a delta over `WorkspaceState::default()`. */
function hydrateWorkspaceState(initial: WorkspaceCoreStateInput): WorkspaceCoreState {
  const base = createInitialWorkspaceCoreState();
  return {
    ...base,
    ...structuredClone(initial),
    inflight: { ...base.inflight, ...(initial.inflight ?? {}) },
  } as WorkspaceCoreState;
}

describe('Seam 2 — workspace shell WASM parity & Web projections', () => {
  it('replays all shared JSON workspace_session traces (full state + effects) via WASM', () => {
    const file = JSON.parse(
      fs.readFileSync(new URL('workspace_session.json', FIXTURES_DIR), 'utf8'),
    ) as WorkspaceFixture;
    assert.ok(file.traces.length > 0, 'workspace_session.json must declare traces');

    for (const trace of file.traces) {
      let state = hydrateWorkspaceState(trace.initial);
      trace.steps.forEach((step, i) => {
        const label = `workspace trace '${trace.name}' step ${i} (${step.event.type})`;
        const res = transitionWorkspaceCore(state, step.event);
        assert.deepEqual(res.state, step.expectedState, `${label}: state mismatch`);
        assert.deepEqual(res.effects, step.expectedEffects, `${label}: effects mismatch`);
        if (step.expectedKeyHandled !== undefined) {
          assert.equal(res.keyHandled, step.expectedKeyHandled, `${label}: keyHandled mismatch`);
        }
        let differs = false;
        try {
          assert.deepEqual(res.state, state);
        } catch {
          differs = true;
        }
        assert.equal(res.changed, differs, `${label}: changed flag mismatch`);
        state = res.state;
      });
    }
  });

  it('Web projections delegate panels, zoom, file selection/sync, history & preview revision', () => {
    assert.equal(togglePanelCore('left', true), false);
    assert.equal(togglePanelCore('right', false), true);

    // Same discrete ladder as the legacy Web reducer (1.25x < 2x, 1.5x < 8x, 2x above).
    const legacy = (z: number, dir: 'in' | 'out') => {
      const step =
        dir === 'in' ? (z >= 8 ? 2 : z >= 2 ? 1.5 : 1.25) : z > 8 ? 2 : z > 2 ? 1.5 : 1.25;
      return Math.min(256, Math.max(0.05, +(dir === 'in' ? z * step : z / step).toFixed(3)));
    };
    const size = { width: 800, height: 600 };
    for (const z of [0.05, 0.5, 1, 1.5, 2, 3, 8, 12, 256]) {
      for (const dir of ['in', 'out'] as const) {
        const next = stepZoomCore({ x: 10, y: -20, z }, size, dir);
        assert.equal(next.z, legacy(z, dir), `zoom ${z} ${dir}`);
        // Center anchor: the world point under the viewport center stays fixed (3-dp pan).
        const wx = (400 - 10) / z;
        assert.ok(Math.abs(wx * next.z + next.x - 400) < 0.01, `center anchor ${z} ${dir}`);
      }
    }

    assert.equal(selectPcFileCore(null, 'ui/a.pc'), 'ui/a.pc');
    assert.equal(selectPcFileCore('ui/a.pc', 'ui/b.pc'), 'ui/b.pc');

    const entries = [
      { id: 'a', path: 'ui/a.pc', label: 'A', target: 'html', active: false },
      { id: 'b', path: 'ui/b.pc', label: 'B', target: 'swiftui', active: true },
    ];
    assert.equal(syncPcFilesActivePathCore(null, entries), 'ui/b.pc', 'Web active page wins');
    assert.equal(
      syncPcFilesActivePathCore(
        null,
        entries.map((e) => ({ ...e, active: false })),
      ),
      'ui/a.pc',
      'core first-file fallback',
    );
    assert.equal(syncPcFilesActivePathCore('ui/x.pc', entries), 'ui/x.pc');

    assert.deepEqual(syncHistoryCore(true, false), { canUndo: true, canRedo: false });
    assert.equal(bumpPreviewRevisionCore(0), 1);
    assert.equal(bumpPreviewRevisionCore(41), 42);

    const fence = createServerInvalidationFence();
    assert.equal(fence.accept('s1', 'pc_updated'), true, 'rev-less invalidations always refresh');
    assert.equal(fence.accept('s1', 'pc_updated', 5), true);
    assert.equal(fence.accept('s1', 'pc_updated', 5), false, 'stale/duplicate rev is fenced');
    assert.equal(fence.accept('s1', 'pc_updated', 6), true);
    assert.equal(fence.accept('s1', 'presence_updated'), false, 'unknown reasons never invalidate');
  });
});
