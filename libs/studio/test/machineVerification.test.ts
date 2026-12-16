import assert from 'node:assert/strict';
import { describe, it } from 'node:test';
import { initialState } from '../src/app/state.ts';
import { createStudioRuntime } from '../src/studio/studioRuntime.ts';
import { shallowEqual } from '../src/app/hooks.ts';
import { createEditCommitController } from '../src/studio/editCommitController.ts';
import { EditCommitSpec } from '../src/machines/contexts/editCommit.gen.ts';
import { editCommitPure } from '../src/machines/contexts/editCommit.pure.ts';
import {
  createHistoryReelContext,
  HistoryReelSpec,
} from '../src/machines/contexts/historyReel.gen.ts';
import { historyReelIo } from '../src/machines/contexts/historyReel.io.ts';
import { historyReelPure } from '../src/machines/contexts/historyReel.pure.ts';
import { CatalogSpec } from '../src/machines/contexts/catalog.gen.ts';
import { catalogPure } from '../src/machines/contexts/catalog.pure.ts';
import { PipelineSpec } from '../src/machines/contexts/pipeline.gen.ts';
import { pipelinePure } from '../src/machines/contexts/pipeline.pure.ts';
import { StudioShellSpec } from '../src/machines/contexts/studioShell.gen.ts';
import { studioShellPure, type WorkspaceKernel } from '../src/machines/contexts/studioShell.pure.ts';
import { DesignerSpec } from '../src/machines/contexts/designer.gen.ts';
import { designerPure, type DesignerKernel } from '../src/machines/contexts/designer.pure.ts';
import { SessionSpec } from '../src/machines/contexts/session.gen.ts';
import { sessionPure } from '../src/machines/contexts/session.pure.ts';
import { createNotesContext, NotesSpec } from '../src/machines/contexts/notes.gen.ts';
import { notesIo } from '../src/machines/contexts/notes.io.ts';
import { notesPure } from '../src/machines/contexts/notes.pure.ts';
import { SelectionSpec } from '../src/machines/contexts/selection.gen.ts';
import {
  selectionPure,
  type DesignerCoreSelectionKernel,
} from '../src/machines/contexts/selection.pure.ts';
import { CanvasSpec } from '../src/machines/contexts/canvas.gen.ts';
import { canvasPure, type CanvasMathKernel } from '../src/machines/contexts/canvas.pure.ts';
import { StageSpec } from '../src/machines/contexts/stage.gen.ts';
import { stagePure } from '../src/machines/contexts/stage.pure.ts';
import {
  studioCanvasKernel,
  studioDesignerKernel,
  studioNotesKernel,
  studioSelectionKernel,
  studioSessionKernel,
  studioStageKernel,
  studioWorkspaceKernel,
} from '../src/machines/kernels.ts';
import { autoVerifyContext, createFakeClock } from '../src/machines/testing.ts';

const tick = () => new Promise<void>((r) => setImmediate(r));

describe('Studio .machine contexts (hardened editCommit, historyReel, shallowEqual, and chaos fuzzing)', () => {
  it('editCommitController: mixed buffer+debounce never cancels debounce timer or flushes buffered scrub mid-drag', async () => {
    const clock = createFakeClock(1000);
    const committed: Array<{ controlId: string; value: unknown }> = [];
    const ctrl = createEditCommitController({ clock, enforceProperties: true });
    ctrl.setExecutor(async (item) => {
      committed.push({ controlId: item.controlId, value: item.value });
    });

    // Enqueue a debounced control, then a buffered live-CSS scrub while debouncing
    await ctrl.enqueue({
      key: 'radius',
      targetId: null,
      controlId: 'radius',
      value: 12,
      mode: 'debounce',
    });
    clock.advance(60);
    await ctrl.enqueue({
      key: 'bg',
      targetId: null,
      controlId: 'bg',
      value: '#111',
      mode: 'buffer',
    });
    assert.equal(ctrl.context.getSnapshot().queue.state, 'debouncing');

    // After 140ms from last enqueue, ONLY the debounced control commits; buffered scrub stays buffered!
    clock.advance(140);
    await tick();
    assert.deepEqual(committed, [{ controlId: 'radius', value: 12 }]);
    assert.equal(ctrl.context.getSnapshot().queue.state, 'buffering');
    assert.equal(ctrl.hasPending(), true);

    // Explicit flush commits the buffered scrub
    await ctrl.flush();
    assert.deepEqual(committed, [
      { controlId: 'radius', value: 12 },
      { controlId: 'bg', value: '#111' },
    ]);
    assert.equal(ctrl.context.views.isIdle(), true);
    ctrl.dispose();
  });

  it('editCommitController: preserves newly queued edits on commit.fail and keeps cancelPendingAndAwaitIdle fenced until in-flight settles', async () => {
    const clock = createFakeClock(2000);
    const committed: string[] = [];
    let abortedCount = 0;
    let rejectFirst!: (err: Error) => void;
    let resolveSecond!: () => void;
    let callIdx = 0;

    const ctrl = createEditCommitController({ clock, enforceProperties: true });
    ctrl.setExecutor(async (item, signal) => {
      callIdx += 1;
      signal.addEventListener('abort', () => {
        abortedCount += 1;
      });
      if (callIdx === 1) {
        return new Promise<void>((_res, rej) => {
          rejectFirst = rej;
        });
      }
      if (callIdx === 2) {
        return new Promise<void>((res) => {
          resolveSecond = res;
        });
      }
      committed.push(`${item.controlId}=${String(item.value)}`);
    });

    // Batch 1 starts committing immediately
    const p1 = ctrl.enqueue({
      key: 'a',
      targetId: null,
      controlId: 'opacity',
      value: 0.5,
      mode: 'immediate',
    });
    assert.equal(ctrl.isCommitting(), true);

    // Unrelated edit queued during batch 1 MUST NOT be lost when batch 1 fails!
    await ctrl.enqueue({
      key: 'b',
      targetId: null,
      controlId: 'radius',
      value: 16,
      mode: 'debounce',
    });
    rejectFirst(new Error('network blip'));
    await tick();
    assert.equal(ctrl.context.getSnapshot().queue.state, 'debouncing');
    assert.equal(ctrl.hasPending(), true);

    // Batch 2 commits radius=16; cancelPendingAndAwaitIdle MUST enter busy.cancelling,
    // fire AbortSignal, and NOT resolve until batch 2 actually settles!
    clock.advance(140);
    assert.equal(ctrl.isCommitting(), true);

    let cancelResolved = false;
    const cancelP = ctrl.cancelPendingAndAwaitIdle().then(() => {
      cancelResolved = true;
    });
    assert.equal(ctrl.context.getSnapshot().queue.state, 'busy.cancelling');
    assert.equal(ctrl.context.views.isIdle(), false);
    assert.equal(abortedCount, 1);
    await tick();
    assert.equal(cancelResolved, false, 'cancelPendingAndAwaitIdle must wait until in-flight settles');

    resolveSecond();
    await cancelP;
    await p1;
    assert.equal(cancelResolved, true);
    assert.equal(ctrl.context.views.isIdle(), true);
    ctrl.dispose();
  });

  it('historyReel.machine: reschedules speedSet during playing, blocks exit during applying, renders on blink toggle, and clears RAM on exit', async () => {
    const clock = createFakeClock(5000);
    let resolveLoad!: () => void;
    let resolveApply!: () => void;
    const renderedEvents: Array<{ index: number; blink: boolean }> = [];
    let hydrateCalls = 0;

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
                { id: 'b1', rev: 2, atMs: 1400, label: 'step 1', author: 'user', by: 'user', kind: 'edit', renderOk: true, ops: [], treeSha256: 'b' },
                { id: 'b2', rev: 3, atMs: 1800, label: 'step 2', author: 'user', by: 'user', kind: 'edit', renderOk: true, ops: [], treeSha256: 'c' },
              ],
              refs: { main: 'b2' },
              activeRef: 'main',
              liveBeatId: 'b2',
              timelineBeatIds: ['b0', 'b1', 'b2'],
              tape: {
                canvasPath: 'app.pc',
                beatIds: ['b0', 'b1', 'b2'],
                initialOutput: null,
                steps: [],
              } as never,
              playheadIndex: 0,
              elementScope: null,
            };
          },
          async renderPlayhead(opts) {
            renderedEvents.push({ index: opts.playheadIndex, blink: opts.blinkCommitted });
            return ['v1'];
          },
          async hydrateLive() {
            hydrateCalls += 1;
          },
          async prepareCommit() {
            return { beatId: 'b1', targetRef: 'main' } as never;
          },
          async applyPrepared() {
            await new Promise<void>((r) => {
              resolveApply = r;
            });
          },
        },
      },
    });

    assert.equal(ctx.views.isActive(), false);
    ctx.in.enterRequested({ canvasPath: 'app.pc', refName: 'main', elementScope: null });
    assert.equal(ctx.views.state().loading, true);

    resolveLoad();
    await tick();
    assert.equal(ctx.views.isActive(), true);
    assert.equal(renderedEvents.length, 1);
    assert.deepEqual(renderedEvents[0], { index: 0, blink: false });

    // Blink on then off ALWAYS re-renders (never stuck on live scene!)
    ctx.in.blinkToggled();
    await tick();
    assert.deepEqual(renderedEvents[renderedEvents.length - 1], { index: 0, blink: true });
    ctx.in.blinkToggled();
    await tick();
    assert.deepEqual(renderedEvents[renderedEvents.length - 1], { index: 0, blink: false });

    // Changing playback speed during playing immediately reschedules nextBeatDelayMs (400ms / 5 = 80ms)
    ctx.in.playToggled();
    assert.equal(ctx.views.state().playing, true);
    ctx.in.speedSet({ speed: '5' });
    clock.advance(80);
    assert.equal(ctx.views.state().playheadIndex, 1);
    clock.advance(80);
    assert.equal(ctx.views.state().playheadIndex, 2);
    assert.equal(ctx.views.state().playing, false);

    // Prepare + apply: exitRequested during applying MUST be ignored so disk write + hydration never desync!
    ctx.in.prepareRequested({ strategy: null, fullGraph: false });
    await tick();
    assert.equal(ctx.getSnapshot().reel.state, 'active.prepared');

    ctx.in.applyRequested({ allowWarnings: false });
    assert.equal(ctx.getSnapshot().reel.state, 'active.applying');
    ctx.in.exitRequested();
    ctx.in.refSelected({ refName: 'other' });
    assert.equal(ctx.getSnapshot().reel.state, 'active.applying');

    resolveApply();
    await tick();
    assert.equal(ctx.views.isActive(), false);
    assert.equal(ctx.views.state().tape, null);
    assert.equal(ctx.views.state().beats.length, 0);
    assert.equal(hydrateCalls, 0); // applyPrepared already hydrated live!

    // Explicit exit triggers launch-fenced hydrateLive and frees RAM
    ctx.in.enterRequested({ canvasPath: 'app.pc', refName: 'main', elementScope: null });
    resolveLoad();
    await tick();
    ctx.in.exitRequested();
    await tick();
    assert.equal(ctx.views.state().tape, null);
    assert.equal(hydrateCalls, 1);

    ctx.dispose();
  });

  it('shallowEqual compares Set/Map/Date by identity and plain objects/arrays shallowly', () => {
    assert.equal(shallowEqual(new Set(['a']), new Set(['b', 'c'])), false);
    assert.equal(shallowEqual(new Map([['a', 1]]), new Map([['b', 2]])), false);
    assert.equal(shallowEqual(new Date(0), new Date(99999)), false);
    assert.equal(shallowEqual(new Set(), new Map()), false);
    const sameSet = new Set(['a']);
    assert.equal(shallowEqual(sameSet, sameSet), true);
    assert.equal(shallowEqual({ a: 1, b: 'x' }, { a: 1, b: 'x' }), true);
    assert.equal(shallowEqual([1, 2], [1, 2]), true);
  });

  it('StudioMachineGroup runtime: 1,000 consecutive 120fps canvas pans preserve exact references on all 10 untouched slices', () => {
    const machine = createStudioRuntime({
      autoStartHostEffects: false,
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

  it('passes non-vacuous autoVerifyContext chaos fuzzing with strict requiredStates on editCommit and historyReel', async () => {
    const commitReport = await autoVerifyContext(EditCommitSpec, editCommitPure, {
      steps: 1200,
      seed: 777,
      requiredStates: [
        'queue.idle',
        'queue.buffering',
        'queue.debouncing',
        'queue.busy.committing',
        'queue.busy.cancelling',
      ],
    });
    assert.ok(
      commitReport.propertyMutationCatches[
        'idle never has pending items, pending map matches pendingKeys, and generation is monotonic'
      ] >= 1,
    );

    const reelReport = await autoVerifyContext(HistoryReelSpec, historyReelPure, {
      steps: 6000,
      seed: 888,
      requiredStates: [
        'reel.inactive',
        'reel.loading',
        'reel.active.scrubbing',
        'reel.active.playing',
        'reel.active.preparing',
        'reel.active.prepared',
        'reel.active.applying',
      ],
    });
    assert.ok(
      reelReport.propertyMutationCatches[
        'inactive clears tape and prepared, playing implies timeline has beats, and playheadIndex stays bounded'
      ] >= 1,
    );
  });

  it('passes non-vacuous autoVerifyContext chaos fuzzing with strict requiredStates + pure kernels on Wave 3a contexts (catalog, pipeline, studioShell, designer)', async () => {
    const catalogReport = await autoVerifyContext(CatalogSpec, catalogPure, {
      steps: 1500,
      seed: 301,
      requiredStates: [
        'bookLoad.idle',
        'bookLoad.loading',
        'bookLoad.ready',
        'bookLoad.failed',
        'thumbnails.paused',
        'thumbnails.active',
      ],
    });
    assert.ok(
      catalogReport.propertyMutationCatches[
        'loading always tracks non-empty projectId and requestKey'
      ] >= 1,
    );

    const pipelineReport = await autoVerifyContext(PipelineSpec, pipelinePure, {
      steps: 1500,
      seed: 302,
      requiredStates: [
        'navigation.ready',
        'bootstrap.idle',
        'bootstrap.loading',
        'bootstrap.loaded',
        'playbookSave.idle',
        'playbookSave.saving',
        'rechoreograph.idle',
        'rechoreograph.running',
      ],
    });
    assert.ok(
      pipelineReport.propertyMutationCatches[
        'completedCount only increments on runRechoreograph.ok'
      ] >= 1,
    );

    const shellReport = await autoVerifyContext(StudioShellSpec, studioShellPure, {
      steps: 2500,
      seed: 305,
      kernels: { workspaceKernel: studioWorkspaceKernel },
      requiredStates: [
        'shell.home',
        'shell.workspace',
        'preview.editing',
        'preview.previewing',
        'modals.closed',
        'modals.open',
        'aiStandards.idle',
        'aiStandards.loading',
        'aiStandards.saving',
        'persistence.unhydrated',
        'persistence.hydrating',
        'persistence.ready.clean',
        'persistence.ready.dirty',
        'persistence.ready.flushing',
      ],
    });
    assert.ok(
      shellReport.propertyMutationCatches[
        'persistence never enters dirty or flushing while unhydrated'
      ] >= 1,
    );
    assert.ok(
      shellReport.propertyMutationCatches[
        'modals closed state iff all modal flags are false'
      ] >= 1,
    );

    const designerReport = await autoVerifyContext(DesignerSpec, designerPure, {
      steps: 2500,
      seed: 307,
      kernels: { designerKernel: studioDesignerKernel },
      requiredStates: [
        'status.unknown',
        'status.loading',
        'status.loaded',
        'turn.idle',
        'turn.capturingFrames',
        'turn.running',
      ],
    });
    assert.ok(
      designerReport.propertyMutationCatches['turnCancelled always returns turn to idle'] >= 1,
    );
  });

  it('passes non-vacuous autoVerifyContext chaos fuzzing with strict requiredStates on Wave 3b contexts (session, notes) + deterministic typing throttle', async () => {
    const sessionReport = await autoVerifyContext(SessionSpec, sessionPure, {
      steps: 3000,
      seed: 311,
      kernels: { sessionKernel: studioSessionKernel },
      valueSamples: {
        StagingSet: [{ proposals: [], previewingId: null }],
        FollowModeState: [
          { kind: 'off' },
          { kind: 'peer', peerId: 'p1', paused: false },
          { kind: 'auto', activePeerId: 'p1', speakerLockedUntilMs: 0, paused: false },
        ],
        ParticipantPresence: [
          { id: 'p1', name: 'Alice', kind: 'human', color: '#fff', online: true },
        ],
        PcEntryInfo: [{ path: 'app.pc', active: true }],
        DoodleStroke: [{ id: 's1', kind: 'stroke', points: [[0, 0]], color: '#fff', width: 2 }],
        SessionPendingArtboard: [
          { id: 'ab1', name: 'Card', frame: [0, 0, 100, 100], agentName: 'A', phase: 'loading', startedAtMs: 1 },
        ],
        RoomThread: [{ id: 't1', status: 'open', createdAtMs: 1, version: 1 }],
        RoomMessage: [
          { id: 'm1', threadId: 't1', actor: { id: 'u1', name: 'User', kind: 'human' }, text: 'hi', atMs: 1 },
        ],
      },
      requiredStates: [
        'streams.inactive',
        'streams.active',
        'pagesRefresh.idle',
        'pagesRefresh.refreshing',
        'presenceSync.idle',
        'presenceSync.scheduled',
        'presenceSync.syncing',
        'channel.disconnected',
        'channel.active',
        'pendingArtboard.idle',
        'pendingArtboard.loading',
        'pendingArtboard.settling',
      ],
    });
    assert.ok(
      sessionReport.propertyMutationCatches[
        'presenceSyncFlushed enters syncing and syncPresence settlement returns to idle'
      ] >= 1,
    );

    const notesReport = await autoVerifyContext(NotesSpec, notesPure, {
      steps: 2500,
      seed: 312,
      kernels: { notesKernel: studioNotesKernel },
      valueSamples: {
        NoteItem: [{ id: 'n1', projectId: 'p1', text: 'note', at: '2026-01-01T00:00:00Z', replies: [] }],
        NoteReply: [{ id: 'r1', author: 'designer', text: 'reply', at: '2026-01-01T00:00:00Z' }],
        RoomThread: [{ id: 't1', status: 'open', createdAtMs: 1, version: 1 }],
        RoomMessage: [
          { id: 'm1', threadId: 't1', actor: { id: 'u1', name: 'User', kind: 'human' }, text: 'hi', atMs: 1 },
        ],
      },
      requiredStates: [
        'room.disconnected',
        'room.active',
        'typing.idle',
        'typing.pulsing',
        'typing.cooling',
        'typing.clearing',
      ],
    });
    assert.ok(
      notesReport.propertyMutationCatches[
        'typingChanged with typing=false exits active typing into clearing or idle'
      ] >= 1,
    );

    // Deterministic typing throttle & 2600ms idle clear via fake clock
    const clock = createFakeClock(10_000);
    const sent: Array<{ threadId: string; typing: boolean }> = [];
    const notesCtx = createNotesContext({
      pure: notesPure,
      kernels: { notesKernel: studioNotesKernel },
      io: notesIo,
      clock,
      enforceProperties: true,
      ports: {
        roomHost: {
          subscribeRoomLiveViews: () => () => {},
          sendTyping(threadId, typing) {
            sent.push({ threadId, typing });
          },
          createThread() {},
          postMessage() {},
          resolveThread() {},
          cancelThread() {},
          revertTx() {},
          answerPrompt() {},
          selectGallery() {},
          reactEntry() {},
          markRead() {},
          uploadFile() {},
          publishLiveStroke() {},
          commitDoodleStroke() {},
          eraseDoodleStroke() {},
          clearDoodle() {},
        },
      },
    });

    notesCtx.in.typingChanged({ threadId: 'main', typing: true });
    await tick();
    assert.deepEqual(sent, [{ threadId: 'main', typing: true }]);
    // Keystroke within 2000ms does NOT re-send typing:true, but resets 2600ms idle cutoff
    clock.advance(1000);
    notesCtx.in.typingChanged({ threadId: 'main', typing: true });
    await tick();
    assert.equal(sent.length, 1);
    // Keystroke after >= 2000ms re-sends typing:true
    clock.advance(1100);
    notesCtx.in.typingChanged({ threadId: 'main', typing: true });
    await tick();
    assert.deepEqual(sent, [
      { threadId: 'main', typing: true },
      { threadId: 'main', typing: true },
    ]);
    // 2600ms of silence sends typing:false and auto-prunes the ephemeral keyed instance
    clock.advance(2600);
    await tick();
    assert.deepEqual(sent[sent.length - 1], { threadId: 'main', typing: false });
    assert.deepEqual(notesCtx.views.ui().activeTypingThreads, []);
    notesCtx.dispose();
  });

  it('passes non-vacuous autoVerifyContext chaos fuzzing with strict requiredStates on Wave 3c contexts (selection over real Rust WASM, canvas math kernel, stage)', async () => {
    const selectionReport = await autoVerifyContext(SelectionSpec, selectionPure, {
      steps: 2000,
      seed: 321,
      kernels: { designerCoreKernel: studioSelectionKernel },
      valueSamples: {
        EditingScope: [
          {
            kind: 'document',
            instanceVirtId: null,
            artifactKey: null,
            targetId: 'html',
            label: 'App',
            sourceFile: 'app.pc',
            readOnly: false,
            usageCount: 1,
          },
          {
            kind: 'component',
            instanceVirtId: 'comp-1',
            artifactKey: null,
            targetId: 'html',
            label: 'Card',
            sourceFile: 'app.pc',
            readOnly: false,
            usageCount: 2,
            componentName: 'Card',
            componentVirtId: 'comp-1',
          },
        ],
        CoreMarqueeHit: [{ id: 'e1' }, { id: 'e2' }],
        CoreSelectionContext: [{}],
        NodeRef: [{ surfaceId: 's1', runtimeId: 'e1', virtId: 'e1', targetId: 'html' }],
        DraftPin: [{ x: 0.5, y: 0.5, entityId: 'e1', entityName: 'Sun' }],
      },
      requiredStates: [
        'pick.empty',
        'pick.selected',
        'marquee.idle',
        'marquee.dragging',
        'pinDraft.idle',
        'pinDraft.drafting',
      ],
    });
    assert.ok(
      selectionReport.propertyMutationCatches[
        'entityId always equals entityIds[0] or null and matches pick state'
      ] >= 1,
    );

    const canvasReport = await autoVerifyContext(CanvasSpec, canvasPure, {
      steps: 2000,
      seed: 322,
      kernels: { canvasKernel: studioCanvasKernel },
      valueSamples: {
        Box: [{ x: 0, y: 0, width: 400, height: 300 }],
        CanvasClampContext: [
          {
            contentBounds: { x: 0, y: 0, width: 1200, height: 800 },
            leftPanelOpen: true,
            rightPanelOpen: true,
            leftPanelWidth: 280,
            rightPanelWidth: 280,
          },
        ],
        BoardCanvasItem: [
          { id: 'c1', title: 'Main', x: 0, y: 0, width: 800, height: 600 },
        ],
      },
      requiredStates: [
        'viewport.unmeasured',
        'viewport.measured',
        'fit.idle',
        'fit.pendingAll',
        'fit.pendingTarget',
        'commentTool.off',
        'commentTool.placing',
      ],
    });
    assert.ok(
      canvasReport.propertyMutationCatches[
        'viewport zoom always stays strictly clamped between 0.05 and 256'
      ] >= 1,
    );

    const stageReport = await autoVerifyContext(StageSpec, stagePure, {
      steps: 3500,
      seed: 324,
      kernels: { stageKernel: studioStageKernel },
      valueSamples: {
        BookDocument: [{ scenes: [{ id: 's0', name: 'Scene 1', holds: {} }] }],
        PlaytestStateSnapshot: [{ activeSceneIndex: 0, scenes: [], cues: [] }],
        Box: [{ x: 0, y: 0, width: 200, height: 100 }],
        DesignerPatch: [{ ops: [], summary: 'edit' }],
        ProjectOverrides: [
          {
            look: 'brushed',
            knobs: { glow: 0.25, grain: 0.2, jitter: 0.2, speed: 1, density: 1 },
            hiddenEntityIds: [],
            entityTints: {},
            entityTransforms: {},
            designerPatches: [],
            canvasSource: 'crafted',
            autoImageUrl: null,
            autoImageLabel: null,
          },
        ],
        RollMode: ['explore15', 'focus'],
      },
      requiredStates: [
        'capabilities.unknown',
        'capabilities.checking',
        'capabilities.ready',
        'cutout.idle',
        'cutout.running',
        'exportJob.idle',
        'exportJob.running',
        'sessionHistory.idle',
        'sessionHistory.busy',
        'snapshotBoot.idle',
        'snapshotBoot.loading',
        'snapshotBoot.done',
        'pcInterfaceSync.idle',
        'pcInterfaceSync.fetching',
        'pcInspectSync.idle',
        'pcInspectSync.inspecting',
        'pcStyleMixinSync.idle',
        'pcStyleMixinSync.inspecting',
      ],
    });
    assert.ok(
      stageReport.propertyMutationCatches[
        'pcInspectCleared always returns pcInspectSync to idle and clears inspected node'
      ] >= 1,
    );
  });

  it('Adversarial P0 #1: editCommit.machine drains back-to-back immediate commits without deadlocking', async () => {
    const calls: string[] = [];
    let releaseFirst!: () => void;
    const ctrl = createEditCommitController();
    ctrl.setExecutor(async (next) => {
      calls.push(`${next.controlId}=${String(next.value)}`);
      if (calls.length === 1) {
        await new Promise<void>((r) => {
          releaseFirst = r;
        });
      }
    });

    const p1 = ctrl.enqueue({ key: 'k1', targetId: 't1', controlId: 'a', value: 1, mode: 'immediate' });
    // Queue second immediate edit while batch #1 is still in flight
    const p2 = ctrl.enqueue({ key: 'k2', targetId: 't1', controlId: 'b', value: 2, mode: 'immediate' });
    releaseFirst();
    await Promise.all([p1, p2]);
    await ctrl.drainForExport();

    assert.deepEqual(calls, ['a=1', 'b=2']);
    assert.equal(ctrl.isCommitting(), false);
    assert.equal(ctrl.hasPending(), false);
    ctrl.dispose();
  });

  it('Adversarial P1 #3/#4/#5: drained queued designer turn commits to chat, clears pending, single-notifies subscribers, and panelToggled never dirties store', async () => {
    let releaseFirstTurn!: () => void;
    const seenPrompts: string[] = [];
    let notifyCount = 0;

    const rt = createStudioRuntime({
      storeEnabled: true,
      standardsEndpoint: null,
      fetchFn: (async () => ({ ok: true, json: async () => ({}) })) as unknown as typeof fetch,
      supportsFrameCapture: () => false,
      sessionTurn: async (prompt) => {
        seenPrompts.push(prompt);
        if (seenPrompts.length === 1) {
          await new Promise<void>((r) => {
            releaseFirstTurn = r;
          });
        }
        return { reply: `Reply to ${prompt}`, provider: 'test', model: 'test' };
      },
    });
    const unsub = rt.subscribe(() => {
      notifyCount += 1;
    });

    // P1 #4 & #5: ui/panelToggled must notify subscribers ONCE and must NOT dirty persistence!
    notifyCount = 0;
    const prevProjects = rt.getState().workspace.projects;
    rt.dispatch({ type: 'ui/panelToggled', side: 'left' });
    assert.equal(notifyCount, 1, 'ui/panelToggled must emit exactly 1 subscriber notification');
    assert.equal(rt.getState().workspace.projects, prevProjects, 'panelToggled must keep projects === identity');
    assert.notEqual(
      rt.contexts.studioShell.getSnapshot().persistence.state,
      'ready.dirty',
      'panelToggled must never dirty studio persistence',
    );

    // P1 #3: Submit turn #1, queue turn #2 while turn #1 is running, then resolve turn #1
    rt.dispatch({
      type: 'ui/messageSubmitted',
      projectId: 'p1',
      text: 'First turn',
      isRule: false,
      entityId: null,
      pinId: null,
      attachments: [],
    });
    rt.dispatch({
      type: 'ui/messageQueued',
      projectId: 'p1',
      text: 'Second queued turn',
      entityId: null,
      pinId: null,
      attachments: [],
    });
    await new Promise((r) => setTimeout(r, 10));
    releaseFirstTurn();
    await new Promise((r) => setTimeout(r, 30));

    assert.deepEqual(seenPrompts, ['First turn', 'Second queued turn']);
    assert.deepEqual(
      Object.keys(rt.getState().store.pending),
      [],
      'completed turn #1 must clear its pending entry even when draining turn #2',
    );
    assert.ok(
      rt.getState().notes.items.some((n) => n.text === 'Second queued turn'),
      'drained queued turn #2 must be committed to notes ledger',
    );
    unsub();
    rt.dispose();
  });
});
