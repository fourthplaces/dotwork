import assert from 'node:assert/strict';
import { describe, it } from 'node:test';
import { createMachine } from '@fourthplaces/machine';
import { initialState, type DotworkState } from '../src/app/state.ts';
import type { DotworkEvent } from '../src/app/events.ts';
import { rootReducer } from '../src/app/reducer.ts';
import { peerAccentColor } from '../src/session/peerSelection.ts';

function makeMachine() {
  return createMachine<DotworkState, DotworkEvent>({
    reducer: rootReducer,
    engines: [],
    initialState,
    deps: {},
  });
}

describe('Studio session domain reducer (pure @fourthplaces/machine slice)', () => {
  it('reduces staging proposals, preview changes, and clear cleanly', () => {
    const m = makeMachine();
    assert.deepEqual(m.getState().session.staging, { proposals: [], previewingId: null });

    m.dispatch({
      type: 'session/stagingUpdated',
      staging: {
        proposals: [
          { id: 'v1', label: 'Warm Lantern', rationale: 'Softer golden rim', patch: {} },
          { id: 'v2', label: 'Deep Indigo', rationale: 'Cooler dusk', patch: {} },
        ],
        previewingId: null,
      },
    });
    assert.equal(m.getState().session.staging.proposals.length, 2);
    assert.equal(m.getState().session.staging.previewingId, null);

    m.dispatch({ type: 'session/stagingPreviewChanged', previewingId: 'v2' });
    assert.equal(m.getState().session.staging.previewingId, 'v2');

    m.dispatch({ type: 'session/stagingCleared' });
    assert.deepEqual(m.getState().session.staging, { proposals: [], previewingId: null });
  });

  it('reduces collaborator presence and deduplicated sorted agent steps', () => {
    const m = makeMachine();

    m.dispatch({
      type: 'session/collaboratorsUpdated',
      collaborators: [
        { id: 'agent:claude', name: 'Claude', kind: 'agent', activity: { status: 'proposing', label: 'Refining aura' } },
      ],
    });
    assert.equal(m.getState().session.collaborators.length, 1);
    assert.equal(m.getState().session.collaborators[0]?.name, 'Claude');

    // Unified Follow Collaborator toggle + pure canvas framing + automatic clear on peer disconnect
    m.dispatch({
      type: 'ui/canvasResized',
      size: { width: 1000, height: 700 },
    });
    m.dispatch({
      type: 'stage/rectsCaptured',
      rects: { 'frame:1': { x: 344, y: 32, width: 300, height: 396 } },
    });
    m.dispatch({
      type: 'session/collaboratorsUpdated',
      collaborators: [
        {
          id: 'agent:claude',
          name: 'Claude',
          kind: 'agent',
          focus: {
            selectedLayerId: 'frame:1',
            selectedLayerName: 'RightPanelCanvas',
            lockedParams: [],
            layers: [],
            controls: [],
          },
          activity: { status: 'proposing', label: 'Editing RightPanelCanvas', targetScope: 'frame:1' },
        },
      ],
    });
    m.dispatch({ type: 'session/followPeerToggled', peerId: 'agent:claude' });
    assert.equal(m.getState().session.followingPeerId, 'agent:claude');

    // When a brand-new artboard rect mounts while following, canvas automatically frames it
    m.dispatch({
      type: 'session/collaboratorsUpdated',
      collaborators: [
        {
          id: 'agent:claude',
          name: 'Claude',
          kind: 'agent',
          focus: {
            selectedLayerId: 'frame:2',
            selectedLayerName: 'StageChromeCanvas',
            lockedParams: [],
            layers: [],
            controls: [],
          },
          activity: { status: 'proposing', label: 'Streaming StageChromeCanvas', targetScope: 'frame:2' },
        },
      ],
    });
    m.dispatch({
      type: 'stage/rectsCaptured',
      rects: {
        'frame:1': { x: 344, y: 32, width: 300, height: 396 },
        'frame:2': { x: 680, y: 32, width: 472, height: 224 },
      },
    });
    const framedX = m.getState().canvas.transform.x;
    assert.notEqual(framedX, 0, 'following peer must re-frame when new artboard rect arrives');

    // Manual pan immediately disengages Follow mode so camera never fights the user
    m.dispatch({
      type: 'ui/canvasPanned',
      delta: { x: 20, y: 10 },
      mousePosition: { x: 500, y: 350 },
      metaKey: false,
      ctrlKey: false,
    });
    assert.equal(m.getState().session.followingPeerId, null);

    // Deterministic collaborator colors are stable for any peer ID (human or AI)
    assert.equal(peerAccentColor('ws:human-2').stroke, peerAccentColor('ws:human-2').stroke);
    assert.ok(peerAccentColor('mcp:agent-1').stroke.startsWith('#'));

    // Re-follow and verify peer disconnect clears followingPeerId cleanly
    m.dispatch({ type: 'session/followPeerToggled', peerId: 'agent:claude' });
    assert.equal(m.getState().session.followingPeerId, 'agent:claude');
    m.dispatch({ type: 'session/collaboratorsUpdated', collaborators: [] });
    assert.equal(m.getState().session.followingPeerId, null);

    m.dispatch({
      type: 'session/agentStepReceived',
      step: { step: 2, action: 'pc_mutate', label: 'Updated Paperclip', ok: true },
    });
    m.dispatch({
      type: 'session/agentStepReceived',
      step: { step: 1, action: 'observe', label: 'Captured canvas', ok: true },
    });
    m.dispatch({
      type: 'session/agentStepReceived',
      step: { step: 2, action: 'pc_mutate', label: 'Updated Paperclip', detail: '2 ops', ok: true },
    });
    assert.deepEqual(
      m.getState().session.liveAgentSteps.map((s) => [s.step, s.detail]),
      [
        [1, undefined],
        [2, '2 ops'],
      ],
    );

    m.dispatch({ type: 'session/agentStepsCleared' });
    assert.deepEqual(m.getState().session.liveAgentSteps, []);
  });

  it('reduces gesture path sketching and filmstrip capture lifecycle', () => {
    const m = makeMachine();

    m.dispatch({ type: 'ui/sketchPathToggled' });
    assert.equal(m.getState().session.sketchingPath, true);

    m.dispatch({
      type: 'ui/gesturePathSet',
      points: [
        [0.1, 0.2],
        [0.5, 0.6],
        [0.9, 0.3],
      ],
    });
    assert.equal(m.getState().session.sketchingPath, false);
    assert.equal(m.getState().session.gesturePath.length, 3);

    m.dispatch({ type: 'ui/gesturePathCleared' });
    assert.equal(m.getState().session.gesturePath.length, 0);

    m.dispatch({ type: 'ui/filmstripCaptureStarted' });
    assert.equal(m.getState().session.filmstripLoading, true);

    m.dispatch({
      type: 'session/filmstripCaptured',
      frames: [
        { time: 0, url: 'data:image/png;base64,AAA' },
        { time: 0.4, url: 'data:image/png;base64,BBB' },
      ],
    });
    assert.equal(m.getState().session.filmstripLoading, false);
    assert.equal(m.getState().session.filmstripFrames.length, 2);

    m.dispatch({ type: 'ui/filmstripCleared' });
    assert.deepEqual(m.getState().session.filmstripFrames, []);
    assert.equal(m.getState().session.filmstripLoading, false);
  });

  it('reduces Paperclip Layer Tree LiveView updates cleanly', () => {
    const m = makeMachine();
    assert.equal(m.getState().session.pcTree, null);

    m.dispatch({
      type: 'session/pcTreeUpdated',
      tree: {
        entry: 'scene.pc',
        target: 'dotwork/brushwork',
        nodes: [
          {
            virtId: 'c1',
            sourceId: 'c1',
            kind: 'component',
            label: 'GlowOrb',
            tagType: 'Entity',
            isPublic: true,
            children: [],
          },
        ],
      },
    });
    assert.equal(m.getState().session.pcTree?.entry, 'scene.pc');
    assert.equal(m.getState().session.pcTree?.nodes[0]?.kind, 'component');

    m.dispatch({ type: 'session/pcTreeUpdated', tree: null });
    assert.equal(m.getState().session.pcTree, null);
  });

  it('toggles Interactive Preview mode, restores panels on Escape, and switches viewport framing', () => {
    const m = makeMachine();
    assert.equal(m.getState().workspace.previewMode, false);
    assert.equal(m.getState().workspace.leftPanelOpen, true);
    assert.equal(m.getState().workspace.rightPanelOpen, true);

    m.dispatch({ type: 'ui/previewToggled', active: true });
    assert.equal(m.getState().workspace.previewMode, true);
    assert.equal(m.getState().workspace.leftPanelOpen, false);
    assert.equal(m.getState().workspace.rightPanelOpen, false);
    assert.equal(m.getState().stage.playing, true);

    m.dispatch({ type: 'ui/previewViewportChanged', viewport: '16:9' });
    assert.equal(m.getState().workspace.previewViewport, '16:9');

    m.dispatch({ type: 'ui/escapePressed' });
    assert.equal(m.getState().workspace.previewMode, false);
    assert.equal(m.getState().workspace.leftPanelOpen, true);
    assert.equal(m.getState().workspace.rightPanelOpen, true);
  });

  it('deduplicates and dismisses cross-file RefactorSuggestions cleanly', () => {
    const m = makeMachine();
    assert.deepEqual(m.getState().session.refactorSuggestions, []);

    m.dispatch({
      type: 'session/refactorSuggestionsReceived',
      suggestions: [
        {
          id: 'rename:Badge->Pill',
          title: 'Rename Badge → Pill across 2 files',
          confidence: 0.96,
          impact: {
            sites: [
              { file: 'a.pc', component: 'Page', nodeId: 'n1', kind: 'instance', detail: 'ui.Badge' },
            ],
          },
          suggestedOp: { op: 'renameComponent', file: 'ui.pc', oldName: 'Badge', newName: 'Pill' },
        },
      ],
    });
    assert.equal(m.getState().session.refactorSuggestions.length, 1);

    // Re-receiving the same suggestion ID updates in place without duplicating
    m.dispatch({
      type: 'session/refactorSuggestionsReceived',
      suggestions: [
        {
          id: 'rename:Badge->Pill',
          title: 'Rename Badge → Pill across 3 files',
          confidence: 0.99,
          suggestedOp: { op: 'renameComponent', file: 'ui.pc', oldName: 'Badge', newName: 'Pill' },
        },
      ],
    });
    assert.equal(m.getState().session.refactorSuggestions.length, 1);
    assert.equal(
      m.getState().session.refactorSuggestions[0]?.title,
      'Rename Badge → Pill across 3 files',
    );

    m.dispatch({ type: 'ui/refactorSuggestionDismissed', suggestionId: 'rename:Badge->Pill' });
    assert.deepEqual(m.getState().session.refactorSuggestions, []);
  });

  it('purely reduces doodle visibility auto-dim, synthesisProgress, and readCursors', () => {
    const m = makeMachine();

    // Drawing activates show visibility; committing a stroke records it cleanly.
    m.dispatch({ type: 'ui/doodleModeChanged', mode: 'arrow' });
    assert.equal(m.getState().session.doodleMode, 'arrow');
    assert.equal(m.getState().session.doodleVisibility, 'show');

    m.dispatch({
      type: 'session/doodleStrokeUpserted',
      stroke: {
        id: 'st-1',
        kind: 'arrow',
        authorId: 'p:human',
        authorName: 'Designer',
        color: '#7dd3fc',
        width: 3,
        points: [
          [10, 20],
          [80, 40],
        ],
        createdAtMs: 1,
        updatedAtMs: 1,
      },
    });
    assert.equal(m.getState().session.doodleStrokes.length, 1);

    // Committing doodle to thread purely exits draw mode.
    m.dispatch({
      type: 'ui/doodleCommitToThreadRequested',
      threadId: 'main',
      title: 'Flow arrow',
    });
    assert.equal(m.getState().session.doodleMode, 'off');

    // Mid-flight synthesisProgress keeps doodle visible; completion (fraction >= 1) auto-dims it!
    m.dispatch({
      type: 'session/synthesisProgressReceived',
      progress: {
        runId: 'r1',
        targetId: 'custom/comic-strip',
        styleId: 'noir',
        styleLabel: 'Noir',
        stepIndex: 1,
        totalSteps: 3,
        steps: ['Read', 'Ink', 'Polish'],
        label: 'Inking Panels',
        detail: 'Pass 1/2',
        fraction: 0.5,
      },
    });
    assert.equal(m.getState().session.doodleVisibility, 'show');
    assert.equal(m.getState().session.synthesisProgress?.label, 'Inking Panels');

    m.dispatch({
      type: 'session/synthesisProgressReceived',
      progress: {
        runId: 'r1',
        targetId: 'custom/comic-strip',
        styleId: 'noir',
        styleLabel: 'Noir',
        stepIndex: 2,
        totalSteps: 3,
        steps: ['Read', 'Ink', 'Polish'],
        label: 'Published',
        fraction: 1.0,
      },
    });
    assert.equal(m.getState().session.doodleVisibility, 'dim');

    // Re-entering doodle mode restores 'show'; workspaceCommitted auto-dims again.
    m.dispatch({ type: 'ui/doodleModeChanged', mode: 'stroke' });
    assert.equal(m.getState().session.doodleVisibility, 'show');
    m.dispatch({ type: 'session/workspaceCommitted' });
    assert.equal(m.getState().session.doodleVisibility, 'dim');

    // Read cursors track per-thread watermarks purely.
    m.dispatch({
      type: 'session/readCursorsUpdated',
      threadId: 'main',
      cursors: { 'p:nova': 'msg-42' },
    });
    assert.deepEqual(m.getState().session.readCursorsByThread.main, { 'p:nova': 'msg-42' });

    m.dispatch({ type: 'session/synthesisProgressCleared' });
    assert.equal(m.getState().session.synthesisProgress, null);
  });

  it('routes doodle, upload, and read side effects exclusively through roomEngine', async () => {
    const { roomEngine } = await import('../src/domains/notes/roomEngine.ts');
    const calls: string[] = [];
    const m = createMachine<DotworkState, DotworkEvent, any>({
      reducer: rootReducer,
      engines: [roomEngine],
      initialState,
      deps: {
        onDoodleLiveStroke: (st: unknown) => calls.push(`live:${Boolean(st)}`),
        onDoodleStrokeCommit: async (req: { kind: string }) => {
          calls.push(`commit:${req.kind}`);
        },
        onDoodleClear: async (doc?: string | null) => {
          calls.push(`clear:${doc ?? 'all'}`);
        },
        onDoodleCommitToThread: async (req: { threadId: string }) => {
          calls.push(`send:${req.threadId}`);
        },
        onThreadUploadFile: async (req: { threadId: string; file: File }) => {
          calls.push(`upload:${req.threadId}:${req.file.name}`);
        },
        onRoomMarkRead: async (req: { threadId: string; lastEntryId: string }) => {
          calls.push(`read:${req.threadId}:${req.lastEntryId}`);
        },
      },
    });

    m.dispatch({
      type: 'ui/doodleLiveStrokeUpdated',
      stroke: { strokeId: 's1', kind: 'stroke', color: '#6ee7b7', width: 3, points: [[0, 0]] },
    });
    m.dispatch({
      type: 'ui/doodleStrokeCommitted',
      kind: 'arrow',
      points: [
        [0, 0],
        [10, 10],
      ],
      docPath: 'scene.pc',
    });
    m.dispatch({ type: 'ui/doodleCommitToThreadRequested', threadId: 'main', docPath: 'scene.pc' });
    m.dispatch({ type: 'ui/doodleClearRequested', docPath: 'scene.pc' });
    m.dispatch({
      type: 'ui/threadFileUploadRequested',
      threadId: 'main',
      file: new File(['hello'], 'mood.png', { type: 'image/png' }),
    });
    m.dispatch({ type: 'ui/threadReadMarked', threadId: 'main', lastEntryId: 'msg-9' });

    await new Promise((r) => setTimeout(r, 15));
    assert.deepEqual(calls, [
      'live:true',
      'commit:arrow',
      'send:main',
      'clear:scene.pc',
      'upload:main:mood.png',
      'read:main:msg-9',
    ]);
    m.dispose();
  });
});
