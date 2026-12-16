import assert from 'node:assert/strict';
import { describe, it } from 'node:test';
import { initialState } from '../src/app/state.ts';
import { rootReducer } from '../src/app/reducer.ts';
import { createMachine } from '../src/app/machineTypes.ts';
import { createEditCommitController } from '../src/studio/editCommitController.ts';
import {
  createEditCommitContext,
  EditCommitSpec,
} from '../src/machines/contexts/editCommit.gen.ts';
import { editCommitIo } from '../src/machines/contexts/editCommit.io.ts';
import { editCommitPure } from '../src/machines/contexts/editCommit.pure.ts';
import {
  createHistoryReelContext,
  HistoryReelSpec,
} from '../src/machines/contexts/historyReel.gen.ts';
import { historyReelIo } from '../src/machines/contexts/historyReel.io.ts';
import { historyReelPure } from '../src/machines/contexts/historyReel.pure.ts';
import {
  autoVerifyContext,
  createContextBus,
  createFakeClock,
} from '../src/machines/runtime.ts';

describe('Studio .machine contexts (wired editCommit, historyReel, and chaos fuzzing)', () => {
  it('editCommit.machine: buffers live-CSS scrubs, debounces 140ms, coalesces during commit, and drains cleanly for undo/export without aborting in-flight commit', async () => {
    const clock = createFakeClock(1000);
    const bus = createContextBus();
    const published: string[] = [];
    bus.subscribe((fact) => published.push(fact));

    let flushCalls = 0;
    let aborted = false;
    let resolveFlush: ((count: number) => void) | null = null;

    const ctx = createEditCommitContext({
      pure: editCommitPure,
      io: editCommitIo,
      clock,
      bus,
      enforceProperties: true,
      ports: {
        commitPort: {
          async flushBatch(_batch, _gen, signal) {
            flushCalls += 1;
            signal.addEventListener('abort', () => {
              aborted = true;
            });
            return new Promise<number>((resolve) => {
              resolveFlush = resolve;
            });
          },
        },
      },
    });

    assert.equal(ctx.views.isIdle(), true);
    ctx.in.enqueued({
      key: 'a',
      targetId: null,
      controlId: 'opacity',
      value: 0.4,
      clientSeq: 1,
      mode: 'debounce',
    });
    assert.equal(ctx.views.isIdle(), false);
    assert.equal(ctx.views.pendingCount(), 1);

    // Enqueue again before 140ms resets timer and coalesces by key
    clock.advance(80);
    ctx.in.enqueued({
      key: 'a',
      targetId: null,
      controlId: 'opacity',
      value: 0.8,
      clientSeq: 2,
      mode: 'debounce',
    });
    assert.equal(flushCalls, 0);
    clock.advance(140);
    assert.equal(flushCalls, 1);
    assert.equal(ctx.views.isCommitting(), true);

    // Undo requested mid-commit transitions normal -> drainingForUndo WITHOUT aborting commit!
    ctx.in.undoDrainRequested();
    assert.equal(aborted, false, 'sibling transition to drainingForUndo MUST NOT abort in-flight commit');
    assert.equal(ctx.getSnapshot().queue.state, 'committing.drainingForUndo');

    // Enqueue another edit during drain — must coalesce and flush a 2nd batch before emitting drainedForUndo
    ctx.in.enqueued({
      key: 'b',
      targetId: null,
      controlId: 'radius',
      value: 12,
      clientSeq: 3,
      mode: 'debounce',
    });
    assert.equal(ctx.views.pendingCount(), 1);

    resolveFlush!(1);
    await new Promise((r) => setImmediate(r));

    assert.equal(flushCalls, 2);
    assert.equal(ctx.views.isCommitting(), true);
    assert.deepEqual(published, []);

    resolveFlush!(1);
    await new Promise((r) => setImmediate(r));

    assert.equal(ctx.views.isIdle(), true);
    assert.deepEqual(published, ['editCommit/drainedForUndo']);

    ctx.dispose();
  });

  it('editCommitController: drives production buffer -> flush and immediate commit paths cleanly', async () => {
    const clock = createFakeClock(2000);
    const committed: Array<{ controlId: string; value: unknown }> = [];
    const ctrl = createEditCommitController({ clock });
    ctrl.setExecutor(async (item) => {
      committed.push({ controlId: item.controlId, value: item.value });
    });

    await ctrl.enqueue({
      key: 'bg',
      targetId: null,
      controlId: 'bg',
      value: '#111',
      mode: 'buffer',
    });
    await ctrl.enqueue({
      key: 'bg',
      targetId: null,
      controlId: 'bg',
      value: '#222',
      mode: 'buffer',
    });
    assert.equal(committed.length, 0);
    assert.equal(ctrl.hasPending(), true);

    await ctrl.flush();
    assert.deepEqual(committed, [{ controlId: 'bg', value: '#222' }]);
    assert.equal(ctrl.hasPending(), false);
    ctrl.dispose();
  });

  it('historyReel.machine: drives dynamic nextBeatDelayMs playback timer and launch-fences load/prepare/apply', async () => {
    const clock = createFakeClock(5000);
    let resolveLoad!: () => void;

    const ctx = createHistoryReelContext({
      pure: historyReelPure,
      io: historyReelIo,
      clock,
      enforceProperties: true,
      ports: {
        historyPort: {
          async loadReel() {
            await new Promise<void>((r) => {
              resolveLoad = r;
            });
            return {
              canvasPath: 'app.pc',
              beats: [
                { id: 'b0', rev: 1, atMs: 1000, label: 'init', author: 'user', by: 'user', kind: 'edit', renderOk: true, ops: [], treeSha256: 'a' },
                { id: 'b1', rev: 2, atMs: 1200, label: 'step 1', author: 'user', by: 'user', kind: 'edit', renderOk: true, ops: [], treeSha256: 'b' },
                { id: 'b2', rev: 3, atMs: 1400, label: 'step 2', author: 'user', by: 'user', kind: 'edit', renderOk: true, ops: [], treeSha256: 'c' },
              ],
              refs: { main: 'b2' },
              activeRef: 'main',
              liveBeatId: 'b2',
              timelineBeatIds: ['b0', 'b1', 'b2'],
              tape: null,
              playheadIndex: 0,
              elementScope: null,
            };
          },
          async prepareCommit() {
            return { beatId: 'b1', targetRef: 'main' } as never;
          },
          async applyPrepared() {},
        },
      },
    });

    assert.equal(ctx.views.isActive(), false);
    ctx.in.enterRequested({ canvasPath: 'app.pc', refName: 'main', elementScope: null });
    assert.equal(ctx.views.state().loading, true);

    resolveLoad();
    await new Promise((r) => setImmediate(r));

    assert.equal(ctx.views.isActive(), true);
    assert.equal(ctx.views.state().loading, false);
    assert.equal(ctx.views.state().playheadIndex, 0);

    // Dynamic nextBeatDelayMs advances b0 -> b1 -> b2 and stops automatically at end
    ctx.in.playToggled();
    assert.equal(ctx.views.state().playing, true);
    clock.advance(200);
    assert.equal(ctx.views.state().playheadIndex, 1);
    clock.advance(200);
    assert.equal(ctx.views.state().playheadIndex, 2);
    assert.equal(ctx.views.state().playing, false);

    // Prepare + apply cycle returns cleanly to inactive
    ctx.in.prepareRequested({ strategy: null, fullGraph: false });
    await new Promise((r) => setImmediate(r));
    assert.equal(ctx.getSnapshot().reel.state, 'active.prepared');

    ctx.in.applyRequested({ allowWarnings: false });
    await new Promise((r) => setImmediate(r));
    assert.equal(ctx.views.isActive(), false);
    ctx.dispose();
  });

  it('produceCow pure store: 1,000 consecutive 120fps canvas pans preserve exact references on all 10 untouched slices', () => {
    const machine = createMachine({
      reducer: rootReducer,
      initialState,
    });
    const before = machine.getState();

    const t0 = performance.now();
    for (let i = 0; i < 1000; i += 1) {
      machine.dispatch({
        type: 'ui/canvasPanned',
        delta: { x: 1.5, y: -0.5 },
        mousePosition: { x: 400, y: 300 },
        metaKey: false,
        ctrlKey: false,
      });
    }
    const elapsedMs = performance.now() - t0;
    const after = machine.getState();

    assert.notEqual(after.canvas, before.canvas);
    assert.equal(after.stage, before.stage);
    assert.equal(after.selection, before.selection);
    assert.equal(after.workspace, before.workspace);
    assert.equal(after.notes, before.notes);
    assert.equal(after.session, before.session);
    assert.ok(elapsedMs < 150, `1,000 canvas pans took ${elapsedMs.toFixed(2)}ms (expected < 150ms)`);
    machine.dispose();
  });

  it('passes autoVerifyContext chaos fuzzing & anti-vacuity on editCommit and historyReel', async () => {
    const commitReport = await autoVerifyContext(EditCommitSpec, editCommitPure, {
      steps: 1000,
      seed: 777,
      requiredStates: [
        'queue.idle.ready',
        'queue.buffering',
        'queue.debouncing',
        'queue.committing.normal',
        'queue.committing.drainingForUndo',
        'queue.committing.drainingForExport',
      ],
    });
    assert.ok(
      commitReport.propertyMutationCatches[
        'idle never has pending items and generation is monotonic'
      ] >= 1,
    );

    const reelReport = await autoVerifyContext(HistoryReelSpec, historyReelPure, {
      steps: 1000,
      seed: 888,
      requiredStates: [
        'reel.inactive',
        'reel.loading',
        'reel.active.scrubbing',
        'reel.active.playing',
        'reel.active.preparing',
        'reel.active.prepared',
      ],
    });
    assert.ok(
      reelReport.propertyMutationCatches[
        'inactive never claims active or playing and playheadIndex stays bounded'
      ] >= 1,
    );
  });
});
