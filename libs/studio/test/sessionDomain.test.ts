import assert from 'node:assert/strict';
import { describe, it } from 'node:test';
import { createMachine } from '@fourthplaces/machine';
import { initialState, type DotworkState } from '../src/app/state.ts';
import type { DotworkEvent } from '../src/app/events.ts';
import { rootReducer } from '../src/app/reducer.ts';
import { roomEngine, type RoomEngineDeps } from '../src/domains/notes/roomEngine.ts';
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

  it('reduces doodle mode, per-document stroke scoping, and filmstrip capture lifecycle', async () => {
    const { filterDoodleStrokesForDoc } = await import('../src/session/types.ts');
    const m = makeMachine();

    m.dispatch({ type: 'ui/doodleModeChanged', mode: 'arrow' });
    assert.equal(m.getState().session.doodleMode, 'arrow');
    m.dispatch({ type: 'ui/doodleColorChanged', color: '#fcd34d' });
    assert.equal(m.getState().session.doodleColor, '#fcd34d');
    m.dispatch({ type: 'ui/doodleModeChanged', mode: 'off' });
    assert.equal(m.getState().session.doodleMode, 'off');

    const scoped = filterDoodleStrokesForDoc(
      [
        {
          id: 'a',
          kind: 'stroke',
          authorId: 'u1',
          authorName: 'Designer',
          color: '#f472b6',
          width: 3,
          points: [[0, 0], [10, 10]],
          document: 'pc/scene.pc',
          createdAtMs: 1,
          updatedAtMs: 1,
        },
        {
          id: 'b',
          kind: 'stroke',
          authorId: 'u1',
          authorName: 'Designer',
          color: '#6ee7b7',
          width: 3,
          points: [[2, 2], [20, 20]],
          document: 'other.pc',
          createdAtMs: 2,
          updatedAtMs: 2,
        },
      ],
      'scene.pc',
    );
    assert.deepEqual(
      scoped.map((s) => s.id),
      ['a'],
    );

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

  it('purely reduces doodle pen toggle, Escape exit, synthesisProgress, and readCursors', () => {
    const m = makeMachine();

    m.dispatch({ type: 'ui/doodleModeChanged', mode: 'stroke' });
    assert.equal(m.getState().session.doodleMode, 'stroke');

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

    // Pressing Escape or receiving a workspace commit cleanly tucks the pen away.
    m.dispatch({ type: 'ui/escapePressed' });
    assert.equal(m.getState().session.doodleMode, 'off');

    m.dispatch({ type: 'ui/doodleModeChanged', mode: 'arrow' });
    assert.equal(m.getState().session.doodleMode, 'arrow');
    m.dispatch({ type: 'session/workspaceCommitted' });
    assert.equal(m.getState().session.doodleMode, 'off');

    // Synthesis progress & read cursors reduce purely.
    m.dispatch({
      type: 'session/synthesisProgressReceived',
      progress: {
        runId: 'r1',
        targetId: 'custom/watercolor',
        styleId: 'watercolor-dawn',
        styleLabel: 'Golden Dawn',
        stepIndex: 1,
        totalSteps: 4,
        steps: ['Read', 'Map', 'Verify', 'Publish'],
        label: 'Mapping Washes & GPU Wind Vector',
        fraction: 0.55,
      },
    });
    assert.equal(m.getState().session.synthesisProgress?.label, 'Mapping Washes & GPU Wind Vector');

    m.dispatch({
      type: 'session/readCursorsUpdated',
      threadId: 'main',
      cursors: { 'p:atelier': 'msg-42' },
    });
    assert.deepEqual(m.getState().session.readCursorsByThread.main, { 'p:atelier': 'msg-42' });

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
        onDoodleEraseStroke: async (strokeId: string) => {
          calls.push(`erase:${strokeId}`);
        },
        onDoodleClear: async () => {
          calls.push('clear');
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
      type: 'session/doodleStrokeUpserted',
      stroke: {
        id: 'st-2',
        kind: 'stroke',
        authorId: 'p:human',
        authorName: 'Designer',
        color: '#f472b6',
        width: 3,
        points: [
          [1, 2],
          [8, 9],
        ],
        createdAtMs: 1,
        updatedAtMs: 1,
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
    m.dispatch({ type: 'ui/doodleUndoRequested' });
    m.dispatch({ type: 'ui/doodleClearRequested' });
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
      'erase:st-2',
      'clear',
      'upload:main:mood.png',
      'read:main:msg-9',
    ]);
    m.dispose();
  });

  it('channelEngine owns WorkspaceChannel lifecycle headlessly without React', async () => {
    const { channelEngine } = await import('../src/domains/session/channelEngine.ts');
    let capturedOpts: any = null;
    let connected = false;
    let disposed = false;
    let boundCount = 0;
    let unboundCount = 0;
    const roomEntries: string[] = [];

    const fakeChannel: any = {
      currentSessionId: 'self-1',
      connect() {
        connected = true;
      },
      dispose() {
        disposed = true;
      },
    };
    const fakeSessionClient: any = {
      workspaceChannelUrl: () => 'ws://127.0.0.1:9999/api/dotwork/workspaces/w1/channel',
      workspaceId: () => 'w1',
      bindChannel: () => {
        boundCount += 1;
        return () => {
          unboundCount += 1;
        };
      },
    };

    const m = createMachine<DotworkState, DotworkEvent, any>({
      reducer: rootReducer,
      engines: [channelEngine],
      initialState,
      deps: {
        sessionClient: fakeSessionClient,
        createChannelClient: (opts: any) => {
          capturedOpts = opts;
          return fakeChannel;
        },
        onRoomEntryUpdated: (msg: { id: string }) => {
          roomEntries.push(msg.id);
        },
      },
    });

    assert.equal(connected, true);
    assert.equal(boundCount, 1);

    capturedOpts.onWelcome({
      roster: [
        { sessionId: 'self-1', name: 'Designer', principal: { id: 'p:local', badge: 'local' } },
        { sessionId: 'peer-2', name: 'Atelier', principal: { id: 'p:atelier', badge: 'delegated' } },
      ],
      doodleStrokes: [
        {
          id: 'st-init',
          kind: 'stroke',
          authorId: 'p:local',
          authorName: 'Designer',
          color: '#f472b6',
          width: 3,
          points: [[0, 0], [5, 5]],
          createdAtMs: 1,
          updatedAtMs: 1,
        },
      ],
    });
    assert.equal(m.getState().session.collaborators.length, 1);
    assert.equal(m.getState().session.collaborators[0]?.name, 'Atelier');
    assert.equal(m.getState().session.collaborators[0]?.principalId, 'p:atelier');
    assert.equal(m.getState().session.doodleStrokes.length, 1);

    capturedOpts.onDurableEvent({
      eventType: 'room_read_updated',
      payload: { threadId: 'main', readCursors: { 'p:atelier': 'm-1' } },
    });
    assert.equal(m.getState().session.readCursorsByThread.main?.['p:atelier'], 'm-1');

    capturedOpts.onDurableEvent({
      eventType: 'room_entry_updated',
      payload: { message: { id: 'm-prompt' } },
    });
    assert.deepEqual(roomEntries, ['m-prompt']);

    m.dispose();
    assert.equal(unboundCount, 1);
    assert.equal(disposed, true);
  });

  it('channelEngine never leaks self presence by sessionId, same windowId, or legacy HTTP fallback IDs', async () => {
    const { channelEngine } = await import('../src/domains/session/channelEngine.ts');
    let capturedOpts: any = null;
    const fakeChannel: any = {
      currentSessionId: 'sess-current',
      connect() {},
      dispose() {},
      follow: async () => ({}),
    };
    const fakeSessionClient: any = {
      workspaceChannelUrl: () => 'ws://127.0.0.1:18691/api/dotwork/workspaces/ws-1/channel',
      workspaceId: () => 'ws-1',
      bindChannel: () => () => {},
    };

    const m = createMachine<DotworkState, DotworkEvent, any>({
      reducer: rootReducer,
      engines: [channelEngine],
      initialState,
      deps: {
        sessionClient: fakeSessionClient,
        windowId: 'tab_self_abc',
        createChannelClient: (opts: any) => {
          capturedOpts = opts;
          return fakeChannel;
        },
      },
    });

    capturedOpts.onWelcome({
      roster: [
        { sessionId: 'sess-current', windowId: 'tab_self_abc', name: 'Designer', principal: { id: 'p:local', badge: 'local' } },
        { sessionId: 'sess-zombie-same-tab', windowId: 'tab_self_abc', name: 'Designer', principal: { id: 'p:local', badge: 'local' } },
        { sessionId: 'human:designer', name: 'Designer', principal: { id: 'human:designer', badge: 'local' } },
        { sessionId: 'human:local', name: 'Designer', principal: { id: 'human:local', badge: 'local' } },
        {
          sessionId: 'sess-peer-remote',
          windowId: 'tab_other_xyz',
          name: 'Maya',
          principal: { id: 'p:maya', badge: 'local' },
          presence: { cursor: { x: 120, y: 240, visible: true }, updatedAtMs: 10 },
        },
      ],
    });

    assert.deepEqual(
      m.getState().session.collaborators.map((c) => c.id),
      ['sess-peer-remote'],
    );
    assert.deepEqual(m.getState().session.collaborators[0]?.focus?.cursor, [120, 240]);

    // Volatile cursor updates from self, same-tab zombie, or legacy human:designer are ignored
    capturedOpts.onVolatileEvent({
      eventType: 'presence_volatile',
      payload: { frame: { sessionId: 'sess-zombie-same-tab', cursor: { x: 10, y: 20, visible: true } } },
    });
    capturedOpts.onVolatileEvent({
      eventType: 'presence_volatile',
      payload: { frame: { sessionId: 'human:designer', cursor: { x: 30, y: 40, visible: true } } },
    });
    assert.deepEqual(
      m.getState().session.collaborators.map((c) => c.id),
      ['sess-peer-remote'],
    );

    // Remote peer volatile cursor update applies cleanly
    capturedOpts.onVolatileEvent({
      eventType: 'presence_volatile',
      payload: { frame: { sessionId: 'sess-peer-remote', cursor: { x: 333, y: 444, visible: true }, updatedAtMs: 20 } },
    });
    assert.deepEqual(m.getState().session.collaborators[0]?.focus?.cursor, [333, 444]);

    m.dispose();
  });

  it('keeps doodle strokes across Comment/Pen mode switches, auto-dims after AI reply, and un-dims on draw or toggle', () => {
    const m = makeMachine();

    m.dispatch({ type: 'ui/doodleModeChanged', mode: 'stroke' });
    assert.equal(m.getState().session.doodleMode, 'stroke');
    assert.equal(m.getState().canvas.placingComment, false);

    m.dispatch({
      type: 'session/doodleStrokeUpserted',
      stroke: {
        id: 'st-arrow-1',
        kind: 'stroke',
        authorId: 'human:craig',
        authorName: 'Craig',
        color: '#f472b6',
        width: 3,
        points: [[100, 200], [300, 100]],
        createdAtMs: 1,
        updatedAtMs: 1,
      },
    });
    assert.equal(m.getState().session.doodleStrokes.length, 1);
    assert.equal(m.getState().session.doodlesDimmed, false);

    // Switching to Comment tool exits Pen mode while keeping strokes visible & crisp
    m.dispatch({ type: 'ui/commentModeToggled' });
    assert.equal(m.getState().canvas.placingComment, true);
    assert.equal(m.getState().session.doodleMode, 'off');
    assert.equal(m.getState().session.doodleStrokes.length, 1);
    assert.equal(m.getState().session.doodlesDimmed, false);

    // AI turn finishes -> automatically dims fulfilled sketch strokes
    m.dispatch({
      type: 'designer/turnFinished',
      callId: 'c-doodle',
      noteId: 'note-1',
      reply: {
        id: 'reply-c-doodle',
        author: 'designer',
        text: 'Updated drift along your arrow.',
        at: '2026-12-08T18:30:00.000Z',
      },
    });
    assert.equal(m.getState().session.doodlesDimmed, true);

    // Manual Show/Dim toggle works cleanly
    m.dispatch({ type: 'ui/doodlesDimmedToggled' });
    assert.equal(m.getState().session.doodlesDimmed, false);
    m.dispatch({ type: 'ui/doodlesDimmedToggled' });
    assert.equal(m.getState().session.doodlesDimmed, true);

    // Re-opening Pen tool exits Comment mode AND un-dims strokes back to full opacity
    m.dispatch({ type: 'ui/doodleModeChanged', mode: 'stroke' });
    assert.equal(m.getState().canvas.placingComment, false);
    assert.equal(m.getState().session.doodleMode, 'stroke');
    assert.equal(m.getState().session.doodlesDimmed, false);

    // Clearing strokes resets dimmed state
    m.dispatch({ type: 'ui/doodlesDimmedToggled', dimmed: true });
    m.dispatch({ type: 'session/doodleCleared' });
    assert.equal(m.getState().session.doodleStrokes.length, 0);
    assert.equal(m.getState().session.doodlesDimmed, false);
  });

  it('forwards stroke tempo pointTimesMs, durationMs, and selected layer target through roomEngine', () => {
    const committed: Array<Record<string, unknown>> = [];
    const m = createMachine<DotworkState, DotworkEvent, RoomEngineDeps>({
      reducer: rootReducer,
      engines: [roomEngine],
      initialState,
      deps: {
        onDoodleStrokeCommit: async (req) => {
          committed.push(req as unknown as Record<string, unknown>);
        },
      },
    });
    m.dispatch({
      type: 'ui/doodleStrokeCommitted',
      kind: 'stroke',
      color: '#f472b6',
      width: 3,
      points: [[10, 20], [110, 20], [180, 10]],
      pointTimesMs: [0, 80, 260],
      durationMs: 260,
      targetId: 'lagoon',
      targetLabel: 'Wash lagoon',
      docPath: 'scene.pc',
    });
    assert.equal(committed.length, 1);
    assert.deepEqual(committed[0]?.pointTimesMs, [0, 80, 260]);
    assert.equal(committed[0]?.durationMs, 260);
    assert.equal(committed[0]?.targetId, 'lagoon');
    assert.equal(committed[0]?.targetLabel, 'Wash lagoon');
  });
});
