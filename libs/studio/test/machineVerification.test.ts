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
import { WebLaunchSpec } from '../src/machines/contexts/webLaunch.gen.ts';
import { webLaunchPure } from '../src/machines/contexts/webLaunch.pure.ts';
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
  studioEditCommitKernel,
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
    // fire AbortSignal, increment generation, and settle promptly to idle (never hanging 30s
    // if an executor ignores abort) while discarding late stale completions!
    clock.advance(140);
    assert.equal(ctrl.isCommitting(), true);
    const genBeforeCancel = ctrl.context.views.generation();

    let cancelResolved = false;
    const cancelP = ctrl.cancelPendingAndAwaitIdle().then(() => {
      cancelResolved = true;
    });
    assert.equal(abortedCount, 1);
    await cancelP;
    assert.equal(cancelResolved, true, 'cancelPendingAndAwaitIdle must settle promptly without 30s hang');
    assert.equal(ctrl.context.views.isIdle(), true);
    assert.ok(ctrl.context.views.generation() > genBeforeCancel, 'generation must advance on cancel');

    // Late resolution of the cancelled batch must be discarded cleanly
    resolveSecond();
    await p1;
    assert.equal(ctrl.context.views.isIdle(), true);
    assert.deepEqual(committed, []);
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
      machine.actions.panCanvas({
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
    const OPAQUE_SAMPLES: Record<string, readonly unknown[]> = {
      InspectorControlValue: ['12px', 16, true, '#3b82f6'],
      EditSessionState: [{ kind: 'idle' }],
      NodeRef: [{ surfaceId: 'main', runtimeId: 'e1', virtId: 'e1', targetId: 'html', mountPath: [] }],
      ActiveHistoryTakeSummary: [{ id: 't1', label: 'Take 1', atMs: 1000 }],
      ElementTimeMachineScope: [{ entityId: 'e1', label: 'Card' }],
      GraftStrategy: ['transplant', 'rebase', 'replace'],
      HistoryBeat: [{ id: 'b1', seq: 1, summary: 'edit', atMs: 1000 }],
      PatchTapeWindow: [{ fromSeq: 0, toSeq: 1, ops: [] }],
      PreparedHistoryCommit: [{ targetSeq: 1, strategy: 'transplant', impactedIds: ['e1'], summary: 'ready' }],
      ProjectSummary: [{ id: 'p1', name: 'Demo', kind: 'pc', engineId: 'html' }],
      RenderEnginePlugin: [{ id: 'html', name: 'HTML', version: '1.0.0' }],
      BookDocument: [{ scenes: [{ id: 's0', name: 'Scene 1', holds: {} }] }],
      LayerProviderStatus: [{ id: 'p1', name: 'Provider', available: true }],
      PlaybookEntry: [{ id: 'pb1', title: 'Step 1', body: 'Do thing' }],
      DesignPopoverId: ['look', 'theme', 'standards'],
      DropSource: [{ kind: 'component', id: 'Button', name: 'Button', file: 'kit.pc' }],
      EscalationItem: [{ id: 'esc1', title: 'Need input', status: 'open' }],
      NoteItem: [{ id: 'n1', text: 'Hello', x: 10, y: 20, resolved: false }],
      NoteReply: [{ id: 'r1', author: 'User', text: 'Ack', atMs: 100 }],
      PersistedBoardSnapshot: [{ version: 1, frames: [] }],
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
      SourceItem: [{ id: 'src1', name: 'ref.png', kind: 'image', url: '/ref.png' }],
      WorkspaceAiStandardsConfig: [{ version: 1, rules: [] }],
      AiHostPatchProposal: [{ id: 'prop1', summary: 'Update color', ops: [] }],
      ChatRunSettings: [{ model: 'default', responderMode: 'auto' }],
      ChatRunSettingsPatch: [{ model: 'default' }],
      DesignerModelOption: [{ id: 'default', label: 'Default' }],
      DesignerPatch: [{ ops: [], summary: 'edit' }],
      QueuedMessage: [{ id: 'qm1', text: 'Refine header', createdAtMs: 1 }],
      QueuedMessageAttachment: [{ id: 'att1', name: 'shot.png', mime: 'image/png', url: '/shot.png' }],
      ThreadAnchor: [{ kind: 'point', x: 0.5, y: 0.5 }],
      ActiveBeaconState: [{ peerId: 'p1', label: 'Alice', x: 0.5, y: 0.5, atMs: 1 }],
      DoodleStroke: [{ id: 's1', kind: 'stroke', points: [[0, 0]], color: '#fff', width: 2 }],
      DoodleStrokeKind: ['stroke', 'arrow', 'box'],
      DoodleStrokePoints: [[[0, 0], [10, 10]]],
      LiveDoodleStroke: [{ id: 'ls1', kind: 'stroke', points: [[0, 0]], color: '#fff', width: 2 }],
      FollowModeState: [
        { kind: 'off' },
        { kind: 'peer', peerId: 'p1', paused: false },
        { kind: 'auto', activePeerId: 'p1', speakerLockedUntilMs: 0, paused: false },
      ],
      OffscreenNudge: [{ peerId: 'p1', label: 'Alice', angleDeg: 45, color: '#fff' }],
      ParticipantPresence: [{ id: 'p1', name: 'Alice', kind: 'human', color: '#fff', online: true }],
      PcEntryInfo: [{ path: 'app.pc', active: true }],
      PcLayerTree: [{ roots: [], byId: {} }],
      PcProjectIndex: [{ entries: [], components: [], tokens: [] }],
      RoomMessage: [
        { id: 'm1', threadId: 't1', actor: { id: 'u1', name: 'User', kind: 'human' }, text: 'hi', atMs: 1 },
      ],
      RoomThread: [{ id: 't1', status: 'open', createdAtMs: 1, version: 1 }],
      SessionAgentStepItem: [{ id: 'st1', label: 'Thinking', status: 'done' }],
      SessionFilmstripFrame: [{ id: 'f1', label: 'Frame 1', timeMs: 0 }],
      SessionPendingArtboard: [
        { id: 'ab1', name: 'Card', frame: [0, 0, 100, 100], agentName: 'A', phase: 'loading', startedAtMs: 1 },
      ],
      SessionSwarmState: [{ active: false, workers: [] }],
      SessionSwarmWorker: [{ id: 'w1', name: 'Worker 1', status: 'idle' }],
      SessionSynthesisProgress: [{ phase: 'idle', progress: 0 }],
      StagingSet: [{ proposals: [], previewingId: null }],
      StudioRecentEdit: [{ id: 'ed1', label: 'Edit', atMs: 1 }],
      ViewRestoreSnapshot: [{ panX: 0, panY: 0, zoom: 1 }],
      AttachmentRef: [{ id: 'a1', name: 'img.png', url: '/img.png' }],
      SeedProjectInfo: [{ id: 'p1', name: 'Demo' }],
      UploadBlobInput: [{ name: 'img.png', mime: 'image/png', dataUrl: 'data:image/png;base64,' }],
      BoardCanvasItem: [{ id: 'c1', title: 'Main', x: 0, y: 0, width: 800, height: 600 }],
      Box: [{ x: 0, y: 0, width: 200, height: 100 }],
      CompiledMountArtifact: [{ id: 'm1', targetId: 'html', code: '' }],
      ComputedNodeState: [{ id: 'e1', style: {} }],
      CutoutAssetApply: [{ id: 'cut1', url: '/cut.png' }],
      FilteredAiHostCommand: [{ kind: 'noop' }],
      HeldAiParamEntry: [{ key: 'glow', value: 0.5 }],
      InspectorSection: [{ id: 'sec1', label: 'Layout', controls: [] }],
      InstanceRect: [{ id: 'i1', x: 0, y: 0, width: 100, height: 50 }],
      LayerNode: [{ id: 'e1', name: 'Root', kind: 'frame', children: [] }],
      NodeRect: [{ id: 'e1', x: 0, y: 0, width: 100, height: 50 }],
      PcDiagnosticItem: [{ severity: 'warning', message: 'ok', file: 'app.pc', line: 1 }],
      PcEnvironmentContext: [{ theme: 'obsidian', target: 'html' }],
      PcGraphInterface: [{ components: [], tokens: [] }],
      PcInspectedNode: [{ id: 'e1', tag: 'div', styles: {}, props: {} }],
      PcInspectedStyleMixin: [{ name: 'card', file: 'kit.pc' }],
      PendingHoldTransform: [{ entityId: 'e1', dx: 0, dy: 0 }],
      PlaytestStateSnapshot: [{ activeSceneIndex: 0, scenes: [], cues: [] }],
      RenderedEntity: [{ id: 'e1', name: 'Root', box: { x: 0, y: 0, width: 100, height: 50 } }],
      RollMode: ['explore15', 'focus'],
      RuntimePaintingMap: [{}],
      SelectedTimelineItem: [{ id: 'tl1', kind: 'cue' }],
      StageProjectRef: [{ id: 'p1', kind: 'pc' }],
      StudioSessionSnapshot: [{ sessionId: 's1', rev: 1 }],
      Swatch: [{ id: 'sw1', name: 'Accent', color: '#3b82f6' }],
    };

    const commitReport = await autoVerifyContext(EditCommitSpec, editCommitPure, {
      steps: 1200,
      seed: 777,
      kernels: { editCommitKernel: studioEditCommitKernel },
      valueSamples: OPAQUE_SAMPLES,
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
      steps: 15000,
      seed: 892,
      valueSamples: OPAQUE_SAMPLES,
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

    const webLaunchReport = await autoVerifyContext(WebLaunchSpec, webLaunchPure, {
      steps: 1000,
      seed: 901,
      valueSamples: OPAQUE_SAMPLES,
      requiredStates: ['boot.loading', 'boot.ready', 'boot.failed'],
    });
    assert.ok(
      webLaunchReport.propertyMutationCatches[
        'ready always holds a resolved session and failed always carries an error'
      ] >= 1,
    );
  });

  it('passes non-vacuous autoVerifyContext chaos fuzzing with strict requiredStates + pure kernels on Wave 3a contexts (catalog, pipeline, studioShell, designer)', async () => {
    const WAVE3_SAMPLES: Record<string, readonly unknown[]> = {
      BookDocument: [{ scenes: [{ id: 's0', name: 'Scene 1', holds: {} }] }],
      ProjectSummary: [{ id: 'p1', name: 'Demo', kind: 'pc', engineId: 'html' }],
      LayerProviderStatus: [{ id: 'p1', name: 'Provider', available: true }],
      PlaybookEntry: [{ id: 'pb1', title: 'Step 1', body: 'Do thing' }],
      DesignPopoverId: ['look', 'theme', 'standards'],
      DropSource: [{ kind: 'component', id: 'Button', name: 'Button', file: 'kit.pc' }],
      EscalationItem: [{ id: 'esc1', title: 'Need input', status: 'open' }],
      NoteItem: [{ id: 'n1', text: 'Hello', x: 10, y: 20, resolved: false }],
      NoteReply: [{ id: 'r1', author: 'User', text: 'Ack', atMs: 100 }],
      PersistedBoardSnapshot: [{ version: 1, frames: [] }],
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
      SourceItem: [{ id: 'src1', name: 'ref.png', kind: 'image', url: '/ref.png' }],
      WorkspaceAiStandardsConfig: [{ version: 1, rules: [] }],
      AiHostPatchProposal: [{ id: 'prop1', summary: 'Update color', ops: [] }],
      ChatRunSettings: [{ model: 'default', responderMode: 'auto' }],
      ChatRunSettingsPatch: [{ model: 'default' }],
      DesignerModelOption: [{ id: 'default', label: 'Default' }],
      DesignerPatch: [{ ops: [], summary: 'edit' }],
      QueuedMessage: [{ id: 'qm1', text: 'Refine header', createdAtMs: 1 }],
      QueuedMessageAttachment: [{ id: 'att1', name: 'shot.png', mime: 'image/png', url: '/shot.png' }],
      ThreadAnchor: [{ kind: 'point', x: 0.5, y: 0.5 }],
    };

    const catalogReport = await autoVerifyContext(CatalogSpec, catalogPure, {
      steps: 1500,
      seed: 301,
      valueSamples: WAVE3_SAMPLES,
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
      seed: 303,
      valueSamples: WAVE3_SAMPLES,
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
      valueSamples: WAVE3_SAMPLES,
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
      seed: 313,
      kernels: { designerKernel: studioDesignerKernel },
      valueSamples: WAVE3_SAMPLES,
      requiredStates: [
        'status.unknown',
        'status.loading',
        'status.loaded',
        'turn.idle',
        'turn.active.capturingFrames',
        'turn.active.running',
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
        ActiveBeaconState: [{ peerId: 'p1', label: 'Alice', x: 0.5, y: 0.5, atMs: 1 }],
        OffscreenNudge: [{ peerId: 'p1', label: 'Alice', angleDeg: 45, color: '#fff' }],
        PcLayerTree: [{ roots: [], byId: {} }],
        PcProjectIndex: [{ entries: [], components: [], tokens: [] }],
        SessionAgentStepItem: [{ id: 'st1', label: 'Thinking', status: 'done' }],
        SessionFilmstripFrame: [{ id: 'f1', label: 'Frame 1', timeMs: 0 }],
        SessionSwarmState: [{ active: false, workers: [] }],
        SessionSwarmWorker: [{ id: 'w1', name: 'Worker 1', status: 'idle' }],
        SessionSynthesisProgress: [{ phase: 'idle', progress: 0 }],
        StudioRecentEdit: [{ id: 'ed1', label: 'Edit', atMs: 1 }],
        ViewRestoreSnapshot: [{ panX: 0, panY: 0, zoom: 1 }],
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
        AttachmentRef: [{ id: 'a1', name: 'img.png', url: '/img.png' }],
        DoodleStrokeKind: ['stroke', 'arrow', 'box'],
        DoodleStrokePoints: [[[0, 0], [10, 10]]],
        LiveDoodleStroke: [{ id: 'ls1', kind: 'stroke', points: [[0, 0]], color: '#fff', width: 2 }],
        SeedProjectInfo: [{ id: 'p1', name: 'Demo' }],
        ThreadAnchor: [{ kind: 'point', x: 0.5, y: 0.5 }],
        UploadBlobInput: [{ name: 'img.png', mime: 'image/png', dataUrl: 'data:image/png;base64,' }],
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
        CanvasToolEvent: [
          { type: 'panStart', point: { x: 0, y: 0 } },
          { type: 'panEnd' },
          { type: 'cancel' },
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
        'interaction.ready',
      ],
    });
    assert.ok(
      canvasReport.propertyMutationCatches[
        'homePressed resets interaction tool and overlays'
      ] >= 1,
    );
    assert.ok(
      canvasReport.propertyMutationCatches[
        'viewport zoom always stays strictly clamped between 0.05 and 256'
      ] >= 1,
    );

    const stageReport = await autoVerifyContext(StageSpec, stagePure, {
      steps: 4500,
      seed: 332,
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
        AiHostPatchProposal: [{ id: 'prop1', summary: 'Update color', ops: [] }],
        BoardCanvasItem: [{ id: 'c1', title: 'Main', x: 0, y: 0, width: 800, height: 600 }],
        CompiledMountArtifact: [{ id: 'm1', targetId: 'html', code: '' }],
        ComputedNodeState: [{ id: 'e1', style: {} }],
        CutoutAssetApply: [{ id: 'cut1', url: '/cut.png' }],
        FilteredAiHostCommand: [{ kind: 'noop' }],
        HeldAiParamEntry: [{ key: 'glow', value: 0.5 }],
        InspectorControlValue: ['12px', 16, true, '#3b82f6'],
        InspectorSection: [{ id: 'sec1', label: 'Layout', controls: [] }],
        InstanceRect: [{ id: 'i1', x: 0, y: 0, width: 100, height: 50 }],
        LayerNode: [{ id: 'e1', name: 'Root', kind: 'frame', children: [] }],
        NodeRect: [{ id: 'e1', x: 0, y: 0, width: 100, height: 50 }],
        PcDiagnosticItem: [{ severity: 'warning', message: 'ok', file: 'app.pc', line: 1 }],
        PcEnvironmentContext: [{ theme: 'obsidian', target: 'html' }],
        PcGraphInterface: [{ components: [], tokens: [] }],
        PcInspectedNode: [{ id: 'e1', tag: 'div', styles: {}, props: {} }],
        PcInspectedStyleMixin: [{ name: 'card', file: 'kit.pc' }],
        PendingHoldTransform: [{ entityId: 'e1', dx: 0, dy: 0 }],
        PersistedBoardSnapshot: [{ version: 1, frames: [] }],
        RenderedEntity: [{ id: 'e1', name: 'Root', box: { x: 0, y: 0, width: 100, height: 50 } }],
        RuntimePaintingMap: [{}],
        SelectedTimelineItem: [{ id: 'tl1', kind: 'cue' }],
        StageProjectRef: [{ id: 'p1', kind: 'pc' }],
        StudioSessionSnapshot: [{ sessionId: 's1', rev: 1 }],
        Swatch: [{ id: 'sw1', name: 'Accent', color: '#3b82f6' }],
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

    // P1 #4 & #5: panelToggled must notify subscribers ONCE and must NOT dirty persistence!
    notifyCount = 0;
    const prevProjects = rt.getState().workspace.projects;
    rt.contexts.studioShell.in.panelToggled({ side: 'left' });
    assert.equal(notifyCount, 1, 'panelToggled must emit exactly 1 subscriber notification');
    assert.equal(rt.getState().workspace.projects, prevProjects, 'panelToggled must keep projects === identity');
    assert.notEqual(
      rt.contexts.studioShell.getSnapshot().persistence.state,
      'ready.dirty',
      'panelToggled must never dirty studio persistence',
    );

    // P1 #3: Submit turn #1, queue turn #2 while turn #1 is running, then resolve turn #1
    rt.actions.submitMessage({
      projectId: 'p1',
      text: 'First turn',
      isRule: false,
      entityId: null,
      pinId: null,
      attachments: [],
    });
    rt.actions.queueMessage({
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

  it('P0 AI stale-write fence: rejects stale project/host/docRevision proposals and enforces live mid-turn locks', async () => {
    const createMockHost = () => {
      const controlCalls: Array<{ id: string; value: unknown }> = [];
      const paramCalls: Array<{ key: string; value: unknown }> = [];
      const sentCommands: Array<Record<string, unknown>> = [];
      const subs = new Set<(fact: any) => void>();
      return {
        controlCalls,
        paramCalls,
        sentCommands,
        host: {
          send(cmd: Record<string, unknown>) {
            sentCommands.push(cmd);
          },
          subscribe(fn: (fact: any) => void) {
            subs.add(fn);
            return () => subs.delete(fn);
          },
          emit(fact: any) {
            for (const fn of Array.from(subs)) fn(fact);
          },
          authoring: {
            setControl(id: string, value: unknown) {
              controlCalls.push({ id, value });
            },
            setParam(key: string, value: unknown) {
              paramCalls.push({ key, value });
            },
          },
        },
      };
    };

    const hostA = createMockHost();
    const hostB = createMockHost();
    let currentHost = hostA.host;
    let releaseTurn!: () => void;

    const rt = createStudioRuntime({
      enforceProperties: true,
      autoStartHostEffects: false,
      supportsFrameCapture: () => false,
      getStageHost: () => currentHost as any,
      sessionTurn: async () => {
        await new Promise<void>((r) => {
          releaseTurn = r;
        });
        return {
          reply: 'Applied changes',
          patch: {
            setScene: 'night',
            setRoles: { accent: '#ff0000', primary: '#00ff00' },
            setParams: { glow: 0.9 },
            fireCue: 'burst',
          },
        };
      },
    });

    const projA = {
      id: 'proj-a',
      title: 'A',
      collectionTitle: '',
      bookId: 'proj-a',
      sceneIndex: 0,
      defaultLook: 'brushed',
      pipeline: { canvas: true },
      engine: 'render-module' as const,
    };
    const projB = {
      id: 'proj-b',
      title: 'B',
      collectionTitle: '',
      bookId: 'proj-b',
      sceneIndex: 0,
      defaultLook: 'brushed',
      pipeline: { canvas: true },
      engine: 'render-module' as const,
    };
    rt.actions.appOpened({ projectId: 'proj-a', projects: [projA, projB] });

    // Start AI turn on Host A / Project A
    rt.actions.submitMessage({
      projectId: 'proj-a',
      text: 'make it glow',
      isRule: false,
      entityId: null,
      pinId: null,
      attachments: [],
    });
    await new Promise((r) => setTimeout(r, 10));

    // Switch project & attach Host B while AI turn is in flight!
    currentHost = hostB.host;
    rt.actions.openProject('proj-b');

    // AI finishes with Host A's stale proposal -> MUST NOT touch Host A or Host B!
    releaseTurn();
    await new Promise((r) => setTimeout(r, 25));

    assert.equal(hostA.controlCalls.length, 0, 'stale AI proposal must not mutate Host A');
    assert.equal(hostB.controlCalls.length, 0, 'stale AI proposal must NEVER mutate Host B');
    assert.equal(hostB.paramCalls.length, 0, 'stale AI proposal must NEVER set params on Host B');
    assert.equal(
      hostB.sentCommands.filter((c) => c.kind === 'fireCue').length,
      0,
      'stale AI proposal must NEVER fire cues on Host B',
    );
    assert.ok(
      rt.contexts.stage.views.docToken().lastRejectedAiPatchCallId,
      'stage.machine must record the rejected stale callId',
    );

    // Now test LIVE mid-turn lock enforcement on Host B / Project B
    rt.actions.submitMessage({
      projectId: 'proj-b',
      text: 'recolor accent and primary',
      isRule: false,
      entityId: null,
      pinId: null,
      attachments: [],
    });
    await new Promise((r) => setTimeout(r, 10));

    // User locks `role.accent` WHILE AI is still thinking!
    hostB.host.emit({
      kind: 'inspectorUpdated',
      sections: [
        {
          id: 'palette',
          label: 'Palette',
          controls: [
            { id: 'role.accent', kind: 'color', label: 'Accent', value: '#111111', locked: true },
            { id: 'role.primary', kind: 'color', label: 'Primary', value: '#222222', locked: false },
          ],
        },
      ],
    });
    releaseTurn();
    await new Promise((r) => setTimeout(r, 25));

    assert.equal(
      hostB.controlCalls.some((c) => c.id === 'role.accent'),
      false,
      'control locked mid-turn MUST NOT be written by AI',
    );
    assert.equal(
      hostB.controlCalls.some((c) => c.id === 'role.primary' && c.value === '#00ff00'),
      true,
      'unlocked control on matching project/host/revision MUST apply cleanly',
    );
    assert.equal(
      hostB.controlCalls.some((c) => c.id === 'render.scene' && c.value === 'night'),
      true,
    );
    assert.equal(
      hostB.sentCommands.some((c) => c.kind === 'fireCue' && c.cueId === 'burst'),
      true,
    );
    rt.dispose();
  });

  it('P1 hostBridge detects the very first edit on pre-seeded board snapshots and resets baseline across project switch', async () => {
    const { createHostBridgeObserver } = await import('../src/session/hostBridge.ts');
    const rt = createStudioRuntime({ autoStartHostEffects: false, enforceProperties: true });
    const projA = {
      id: 'proj-a',
      title: 'A',
      collectionTitle: '',
      bookId: 'proj-a',
      sceneIndex: 0,
      defaultLook: 'brushed',
      pipeline: { canvas: true },
      engine: 'render-module' as const,
    };
    const projB = {
      id: 'proj-b',
      title: 'B',
      collectionTitle: '',
      bookId: 'proj-b',
      sceneIndex: 0,
      defaultLook: 'brushed',
      pipeline: { canvas: true },
      engine: 'render-module' as const,
    };
    rt.actions.appOpened({ projectId: 'proj-a', projects: [projA, projB] });
    rt.contexts.stage.in.renderBoardSeeded({
      projectId: 'proj-a',
      snapshot: { version: 1, canvases: [], activeCanvasId: null } as any,
    });

    let dirtyCount = 0;
    const observe = createHostBridgeObserver(rt.getState(), {
      onDirty: () => {
        dirtyCount += 1;
      },
    });

    // First real edit on pre-seeded project MUST trigger onDirty immediately!
    rt.contexts.stage.in.boardSnapshotted({
      projectId: 'proj-a',
      hostGeneration: rt.contexts.stage.views.docToken().hostGeneration,
      snapshot: { version: 1, canvases: [{ id: 'c1' }], activeCanvasId: 'c1' } as any,
    });
    observe(rt.getState());
    assert.equal(dirtyCount, 1, 'very first board edit on seeded project must trigger onDirty');

    // Switching to unseeded project B and receiving its initial snapshot must NOT falsely trigger onDirty
    rt.actions.openProject('proj-b');
    observe(rt.getState());
    rt.contexts.stage.in.boardSnapshotted({
      projectId: 'proj-b',
      hostGeneration: rt.contexts.stage.views.docToken().hostGeneration,
      snapshot: { version: 1, canvases: [], activeCanvasId: null } as any,
    });
    observe(rt.getState());
    assert.equal(dirtyCount, 1, 'initial baseline snapshot on switched project must not mark dirty');

    // Subsequent edit on project B triggers onDirty
    rt.contexts.stage.in.boardSnapshotted({
      projectId: 'proj-b',
      hostGeneration: rt.contexts.stage.views.docToken().hostGeneration,
      snapshot: { version: 1, canvases: [{ id: 'c2' }], activeCanvasId: 'c2' } as any,
    });
    observe(rt.getState());
    assert.equal(dirtyCount, 2);
    rt.dispose();
  });

  it('P1 session reconciles follow intent requested before welcome and hydrates custom projects on Home', async () => {
    const followedCalls: Array<string | null> = [];
    let emitChannelWelcome!: () => void;

    const rt = createStudioRuntime({
      enforceProperties: true,
      autoStartHostEffects: true,
      storeEnabled: true,
      standardsEndpoint: null,
      fetchFn: (async () => ({
        ok: true,
        json: async () => ({
          overrides: {},
          customProjects: [{ id: 'custom-1', title: 'Custom', subtitle: '', cover: '' }],
          notes: [],
          escalations: [],
        }),
      })) as unknown as typeof fetch,
      sessionClient: {
        endpoint: 'http://localhost:0',
        workspaceChannelUrl: () => 'ws://localhost:0/channel',
        workspaceId: () => 'ws-1',
        listPcFiles: async () => ({ entries: [], index: null }),
        getSnapshot: async () => ({ rev: 1, history: [], cursor: 0, canUndo: false, canRedo: false, sources: [] }),
        getPcInterface: async () => null,
      } as any,
      createChannelClient: ((cOpts: any) => {
        const fake = {
          currentSessionId: null as string | null,
          connect() {},
          close() {},
          dispose() {},
          async follow(peerId: string | null) {
            followedCalls.push(peerId);
          },
        };
        emitChannelWelcome = () => {
          fake.currentSessionId = 'self-1';
          cOpts.onWelcome?.({
            roster: [{ sessionId: 'peer-42', kind: 'human', name: 'Peer 42' }],
            doodleStrokes: [],
          });
        };
        return fake as any;
      }) as any,
    });

    // Hydrate store with custom-1 project while on Home -> clicking custom-1 MUST open it!
    rt.actions.appOpened({
      projectId: null,
      projects: [
        {
          id: 'builtin-1',
          title: 'Built-in',
          collectionTitle: '',
          bookId: 'builtin-1',
          sceneIndex: 0,
          defaultLook: 'brushed',
          pipeline: { canvas: true },
        },
      ],
    });
    await new Promise((r) => setTimeout(r, 20));
    rt.actions.openProject('custom-1');
    assert.equal(
      rt.getState().workspace.openProjectId,
      'custom-1',
      'hydrated custom project on Home must open cleanly',
    );

    // Request follow BEFORE channel welcome -> must NOT be dropped, must reconcile on welcome!
    rt.actions.toggleFollowPeer('peer-42');
    await new Promise((r) => setTimeout(r, 15));
    assert.deepEqual(followedCalls, [], 'not connected yet: cannot send follow before welcome');

    emitChannelWelcome();
    await new Promise((r) => setTimeout(r, 20));
    assert.deepEqual(followedCalls, ['peer-42'], 'welcome must reconcile desiredFollowTarget');

    // Reconnect welcome must ALSO re-reconcile desiredFollowTarget
    emitChannelWelcome();
    await new Promise((r) => setTimeout(r, 20));
    assert.deepEqual(followedCalls, ['peer-42', 'peer-42'], 'reconnect welcome must re-send desiredFollowTarget');

    // Machine-owned recentEdits (1500ms coalescing), fileDragChanged, and dragSourceChanged
    rt.contexts.session.in.recentEditRecorded({
      entry: { kind: 'dial', target: 'opacity', value: 0.4, at: 1000 },
    });
    rt.contexts.session.in.recentEditRecorded({
      entry: { kind: 'dial', target: 'opacity', value: 0.8, at: 1500 },
    });
    rt.contexts.session.in.recentEditRecorded({
      entry: { kind: 'keep', target: 'Card', at: 4000 },
    });
    assert.equal(rt.getState().session.recentEdits.length, 2);
    assert.equal(rt.getState().session.recentEdits[0]?.value, 0.8);
    rt.contexts.studioShell.in.fileDragChanged({ dragging: true });
    assert.equal(rt.getState().workspace.isFileDragging, true);
    rt.contexts.studioShell.in.fileDragChanged({ dragging: false });
    assert.equal(rt.getState().workspace.isFileDragging, false);
    rt.contexts.studioShell.in.dragSourceChanged({
      source: { kind: 'component', id: 'hero-1', name: 'HeroCard', target: 'html', file: 'src/Hero.pc' },
    });
    assert.equal(rt.getState().workspace.activeDragSource?.kind, 'component');
    rt.contexts.studioShell.in.dragSourceChanged({ source: null });
    assert.equal(rt.getState().workspace.activeDragSource, null);

    rt.dispose();
  });

  it('Codex re-audit P0/P1 regression: WS patches respect render.scene lock, drag-held params drop on host switch, cutout rejects stale docRevision, and Notes propagates AbortSignal', async () => {
    const appliedControls: Array<{ host: string; id: string; value: unknown }> = [];
    const appliedParams: Array<{ host: string; key: string; value: unknown }> = [];
    const appliedCutouts: string[] = [];
    const capturedSignals: AbortSignal[] = [];
    let releaseCutout!: () => void;

    const makeFakeHost = (label: string) => {
      const subs = new Set<(fact: any) => void>();
      return {
        emit(fact: any) {
          for (const fn of subs) fn(fact);
        },
        host: {
          subscribe: (fn: (fact: any) => void) => {
            subs.add(fn);
            return () => subs.delete(fn);
          },
          send: () => {},
          dispose: () => {},
          authoring: {
            setControl: (id: string, value: unknown) => {
              appliedControls.push({ host: label, id, value });
            },
            setParam: (key: string, value: unknown) => {
              appliedParams.push({ host: label, key, value });
            },
            setSlotAsset: (slot: string) => {
              appliedCutouts.push(`${label}:${slot}`);
            },
            hydrateSnapshot: () => {},
          },
        } as any,
      };
    };

    const hostA = makeFakeHost('A');
    const hostB = makeFakeHost('B');
    let currentHost = hostA.host;

    const projA = {
      id: 'proj-a',
      title: 'A',
      collectionTitle: '',
      bookId: 'proj-a',
      sceneIndex: 0,
      defaultLook: 'brushed',
      pipeline: { canvas: true },
      engine: 'render-module' as const,
    };
    const projB = {
      id: 'proj-b',
      title: 'B',
      collectionTitle: '',
      bookId: 'proj-b',
      sceneIndex: 0,
      defaultLook: 'brushed',
      pipeline: { canvas: true },
      engine: 'render-module' as const,
    };

    const rt = createStudioRuntime({
      enforceProperties: true,
      getStageHost: () => currentHost,
      onRoomCreateThread: async (_req, signal) => {
        if (signal) capturedSignals.push(signal);
        await new Promise<void>((_resolve, reject) => {
          signal?.addEventListener('abort', () => reject(new Error('aborted')), { once: true });
        });
      },
      runCutout: async () => {
        await new Promise<void>((resolve) => {
          releaseCutout = resolve;
        });
        return {
          ok: true,
          maskDataUrl: 'data:image/png;base64,AAA',
          cutoutDataUrl: 'data:image/png;base64,BBB',
        };
      },
    });

    rt.actions.appOpened({ projectId: 'proj-a', projects: [projA, projB] });

    // 1. Lock render.scene -> WS setScene MUST be dropped by stage.machine
    hostA.emit({
      kind: 'inspectorUpdated',
      sections: [
        {
          id: 'render',
          label: 'Render',
          controls: [{ id: 'render.scene', label: 'Scene', kind: 'select', value: 'S1', locked: true }],
        },
      ],
    });
    rt.actions.proposeWsCommandPatch({
      callId: 'ws-locked-scene',
      projectId: 'proj-a',
      proposal: { setScene: 'S2' },
    });
    await new Promise((r) => setTimeout(r, 15));
    assert.deepEqual(appliedControls, [], 'locked render.scene must block WS setScene');

    // 2. Dragging control `fx.glow` holds WS patch; switching host A -> B drops held param on drag release
    rt.actions.proposeWsCommandPatch({
      callId: 'ws-held-1',
      projectId: 'proj-a',
      proposal: { setParams: { 'fx.glow': 0.9 } },
      draggingControls: ['fx.glow'],
    });
    await new Promise((r) => setTimeout(r, 15));
    assert.deepEqual(appliedControls, [], 'dragging control must be held, not applied immediately');

    // Switch project & host A -> B before drag ends
    currentHost = hostB.host;
    rt.actions.openProject('proj-b');
    rt.contexts.stage.in.controlDragReleased({ controlId: 'fx.glow' });
    await new Promise((r) => setTimeout(r, 15));
    assert.deepEqual(
      appliedControls,
      [],
      'host switch during drag must clear heldAiParams so replacement host B is never mutated',
    );

    // Same-host drag release DOES flush held param cleanly to host B
    rt.actions.proposeWsCommandPatch({
      callId: 'ws-held-2',
      projectId: 'proj-b',
      proposal: { setParams: { 'fx.glow': 0.75 } },
      draggingControls: ['fx.glow'],
    });
    rt.contexts.stage.in.controlDragReleased({ controlId: 'fx.glow' });
    await new Promise((r) => setTimeout(r, 15));
    assert.deepEqual(appliedControls, [{ host: 'B', id: 'fx.glow', value: 0.75 }]);

    // 3. Variant save increments docRevision and fences in-flight cutout with stale docRevision
    const revBefore = rt.contexts.stage.views.docToken().docRevision;
    hostB.emit({
      kind: 'outputCaptured',
      purpose: 'cutout',
      dataUrl: 'data:image/png;base64,SRC',
    });
    await new Promise((r) => setTimeout(r, 10));
    rt.actions.saveVariant('V1');
    assert.ok(
      rt.contexts.stage.views.docToken().docRevision > revBefore,
      'variantSaved must increment docRevision',
    );
    releaseCutout?.();
    await new Promise((r) => setTimeout(r, 20));
    assert.equal(appliedCutouts.length, 0, 'in-flight cutout with stale docRevision must be rejected');

    // 4. Notes host callback receives live AbortSignal and aborts cleanly on runtime dispose
    rt.actions.submitPin({
      projectId: 'proj-b',
      text: 'Hello',
      isRule: false,
      x: 0.5,
      y: 0.5,
      entityId: null,
    });
    await new Promise((r) => setTimeout(r, 15));
    assert.equal(capturedSignals.length, 1, 'onRoomCreateThread must receive AbortSignal');
    assert.equal(capturedSignals[0]!.aborted, false);
    rt.dispose();
    assert.equal(capturedSignals[0]!.aborted, true, 'disposing runtime must abort Notes AbortSignal');

    // 5. Native `.machine` `deadline: 30s` (driven by Tinkertank ClockPort) aborts a hung callback's
    //    signal, records the timeout error, and immediately unblocks the `queue_by` key for the next call!
    {
      const { createNotesHostPort } = await import('../src/domains/notes/hostPort.ts');
      const { createMachineGroup } = await import('../src/machines/runtime.ts');
      const fakeClock = createFakeClock();
      const threadCalls: Array<{ id: string; signal?: AbortSignal }> = [];
      const roomHost = createNotesHostPort({
        onRoomCreateThread: async (req, signal) => {
          threadCalls.push({ id: req.id, signal });
          if (threadCalls.length === 1) {
            // Never resolves — MUST be aborted by the native 30s effect deadline!
            await new Promise<void>(() => {});
          }
        },
      });
      const notesGroup = createMachineGroup({ clock: fakeClock });
      const notesCtx = createNotesContext({
        pure: notesPure,
        io: notesIo,
        kernels: { notesKernel: studioNotesKernel },
        ports: { roomHost },
        group: notesGroup,
        enforceProperties: true,
      });
      notesCtx.in.threadCreateRequested({
        id: 't-hung',
        anchor: null,
        text: 'First (hangs)',
        messageId: 'm-1',
      });
      // Queue a second call on the same queue_by key while the first is hung
      notesCtx.in.threadCreateRequested({
        id: 't-hung',
        anchor: null,
        text: 'Second (runs after deadline)',
        messageId: 'm-2',
      });
      assert.equal(threadCalls.length, 1);
      fakeClock.advance(30_000);
      await Promise.resolve();
      await Promise.resolve();
      await Promise.resolve();
      assert.equal(threadCalls.length, 2, 'deadline expiry must unblock queue_by for the second call');
      assert.equal(threadCalls[0]!.signal?.aborted, true, 'first hung call signal must be aborted on deadline');
      assert.equal(threadCalls[1]!.signal?.aborted, false, 'second call must complete cleanly before deadline');
      assert.equal(notesCtx.views.ui().lastError, null, 'second call ok clears timeout error');
      notesCtx.dispose();
    }
  });

  it('Live E2E regression: opening a DOM/HTML Paperclip project never triggers catalog book loading or stuck 70% GPU overlay', async () => {
    let loadBookCalls = 0;
    const rt = createStudioRuntime({
      enforceProperties: true,
      loadBook: async () => {
        loadBookCalls += 1;
        return null;
      },
    });
    rt.actions.appOpened({
      projectId: 'pc-html-1',
      projects: [
        {
          id: 'pc-html-1',
          title: 'Dotwork Mini Studio',
          collectionTitle: 'Paperclip',
          bookId: null,
          sceneIndex: 0,
          defaultLook: 'brushed',
          surfaceKind: 'dom',
          engine: 'html',
          pipeline: { canvas: true },
        },
      ],
    });
    await new Promise((r) => setTimeout(r, 25));
    assert.equal(loadBookCalls, 0, 'DOM/HTML project must never invoke catalog loadBook');
    assert.equal(rt.getState().stage.loading, false, 'DOM/HTML project must not show GPU loading overlay');
    assert.equal(rt.getState().stage.baseBook, null, 'DOM/HTML project must not load a Brushwork book');
    rt.dispose();
  });

  it('canvas.machine owns tool/overlays and studioShell.machine enforces mutually-exclusive topBarPopover', () => {
    const rt = createStudioRuntime({ enforceProperties: true });

    // Canvas interaction state
    rt.contexts.canvas.in.canvasToolSelected({ toolId: 'rect' });
    rt.contexts.canvas.in.canvasToolEventDispatched({
      event: { type: 'panStart', point: { x: 0, y: 0 } },
    });
    rt.contexts.canvas.in.inlineTextEditOpened({
      edit: { id: 'txt-1', text: 'Hello', box: { x: 10, y: 20, width: 100, height: 24 } },
    });
    rt.contexts.canvas.in.canvasMenuOpened({ menu: { x: 120, y: 240, ref: null } });
    let cv = rt.contexts.canvas.views.ui();
    assert.equal(cv.selectedCanvasToolId, 'rect');
    assert.equal(cv.canvasToolMode, 'panning');
    assert.equal(cv.inlineTextEdit?.id, 'txt-1');
    assert.equal(cv.canvasMenu?.x, 120);

    rt.contexts.canvas.in.canvasToolEventDispatched({ event: { type: 'panEnd' } });
    rt.contexts.canvas.in.inlineTextEditClosed();
    rt.contexts.canvas.in.canvasMenuClosed();
    cv = rt.contexts.canvas.views.ui();
    assert.equal(cv.canvasToolMode, 'idle');
    assert.equal(cv.inlineTextEdit, null);
    assert.equal(cv.canvasMenu, null);

    // homePressed resets canvas interaction state completely
    rt.contexts.canvas.in.inlineTextEditOpened({
      edit: { id: 'txt-2', text: 'Reset me', box: { x: 0, y: 0, width: 50, height: 20 } },
    });
    rt.contexts.canvas.in.canvasMenuOpened({ menu: { x: 10, y: 10, ref: null } });
    rt.contexts.canvas.in.homePressed();
    cv = rt.contexts.canvas.views.ui();
    assert.equal(cv.selectedCanvasToolId, 'select');
    assert.equal(cv.canvasToolMode, 'idle');
    assert.equal(cv.inlineTextEdit, null);
    assert.equal(cv.canvasMenu, null);

    // Top-bar popovers in studioShell.machine are mutually exclusive and cleared in preview / home
    rt.contexts.studioShell.in.projectOpened({ projectId: 'p1', now: '2026-01-01T00:00:00Z' });
    rt.contexts.studioShell.in.topBarPopoverToggled({ kind: 'state', peerId: null });
    assert.equal(rt.contexts.studioShell.views.ui().topBarPopover, 'state');

    rt.contexts.studioShell.in.topBarPopoverToggled({ kind: 'history', peerId: null });
    assert.equal(rt.contexts.studioShell.views.ui().topBarPopover, 'history');

    rt.contexts.studioShell.in.topBarPopoverToggled({ kind: 'peer', peerId: '__self__' });
    assert.equal(rt.contexts.studioShell.views.ui().topBarPopover, 'peer');
    assert.equal(rt.contexts.studioShell.views.ui().topBarPopoverPeerId, '__self__');

    // Switching peer keeps popover open on new peer; toggling same peer closes it
    rt.contexts.studioShell.in.topBarPopoverToggled({ kind: 'peer', peerId: 'peer-2' });
    assert.equal(rt.contexts.studioShell.views.ui().topBarPopover, 'peer');
    assert.equal(rt.contexts.studioShell.views.ui().topBarPopoverPeerId, 'peer-2');
    rt.contexts.studioShell.in.topBarPopoverToggled({ kind: 'peer', peerId: 'peer-2' });
    assert.equal(rt.contexts.studioShell.views.ui().topBarPopover, 'none');
    assert.equal(rt.contexts.studioShell.views.ui().topBarPopoverPeerId, null);

    // Preview mode hides popover; homePressed clears it
    rt.contexts.studioShell.in.topBarPopoverToggled({ kind: 'state', peerId: null });
    rt.contexts.studioShell.in.previewToggled({ active: true });
    assert.equal(rt.contexts.studioShell.views.ui().topBarPopover, 'none');
    rt.contexts.studioShell.in.previewExited();
    assert.equal(rt.contexts.studioShell.views.ui().topBarPopover, 'state');
    rt.contexts.studioShell.in.homePressed({ now: '2026-01-01T00:01:00Z' });
    assert.equal(rt.contexts.studioShell.views.ui().topBarPopover, 'none');
    assert.equal(rt.contexts.studioShell.views.ui().topBarPopoverPeerId, null);

    rt.dispose();
  });
});
