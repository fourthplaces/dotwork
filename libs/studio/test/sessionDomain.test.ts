import assert from 'node:assert/strict';
import { describe, it } from 'node:test';
import { createStudioRuntime } from '../src/studio/studioRuntime.ts';
import { peerAccentColor } from '../src/session/peerSelection.ts';

function makeMachine() {
  return createStudioRuntime({ autoStartHostEffects: false });
}

function makeChannelMachine(extraOpts: Parameters<typeof createStudioRuntime>[0] = {}) {
  let capturedOpts: any = null;
  const fakeChannel: any = {
    currentSessionId: 'self-1',
    connect() {},
    dispose() {},
    follow: async () => ({}),
  };
  const fakeSessionClient: any = {
    workspaceChannelUrl: () => 'ws://127.0.0.1:9999/api/dotwork/workspaces/w-test/channel',
    workspaceId: () => 'w-test',
    bindChannel: () => () => {},
  };
  const m = createStudioRuntime({
    autoStartHostEffects: false,
    sessionClient: fakeSessionClient,
    createChannelClient: (opts: any) => {
      capturedOpts = opts;
      return fakeChannel;
    },
    ...extraOpts,
  });
  m.contexts.session.in.started({
    hasClient: false,
    hasChannel: true,
    initialPcPath: null,
    enableInitialPresence: false,
  });
  return { m, channelOpts: capturedOpts };
}

describe('Studio session domain reducer (pure .machine slice)', () => {
  it('reduces staging proposals, preview changes, and clear cleanly', () => {
    const m = makeMachine();
    assert.deepEqual(m.getState().session.staging, { proposals: [], previewingId: null });

    m.contexts.session.in.stagingUpdated({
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

    m.contexts.session.in.stagingPreviewChanged({ previewingId: 'v2' });
    assert.equal(m.getState().session.staging.previewingId, 'v2');

    m.contexts.session.in.stagingCleared();
    assert.deepEqual(m.getState().session.staging, { proposals: [], previewingId: null });
  });

  it('reduces collaborator presence and deduplicated sorted agent steps', () => {
    const m = makeMachine();

    m.contexts.session.in.collaboratorsUpdated({
      collaborators: [
        { id: 'agent:claude', name: 'Claude', kind: 'agent', activity: { status: 'proposing', label: 'Refining aura' } },
      ],
    });
    assert.equal(m.getState().session.collaborators.length, 1);
    assert.equal(m.getState().session.collaborators[0]?.name, 'Claude');

    // Unified Follow Collaborator toggle + pure canvas framing + automatic clear on peer disconnect
    m.actions.resizeCanvas({
      size: { width: 1000, height: 700 },
    });
    m.actions.captureRects({ 'frame:1': { x: 344, y: 32, width: 300, height: 396 } });
    m.contexts.session.in.collaboratorsUpdated({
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
    m.actions.toggleFollowPeer('agent:claude');
    assert.equal(m.getState().session.followingPeerId, 'agent:claude');

    // When a brand-new artboard rect mounts while following, canvas automatically frames it
    m.contexts.session.in.collaboratorsUpdated({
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
    m.actions.captureRects({
      'frame:1': { x: 344, y: 32, width: 300, height: 396 },
      'frame:2': { x: 680, y: 32, width: 472, height: 224 },
    });
    const framedX = m.getState().canvas.transform.x;
    assert.notEqual(framedX, 0, 'following peer must re-frame when new artboard rect arrives');

    // Manual pan immediately disengages Follow mode so camera never fights the user
    m.actions.panCanvas({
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
    m.actions.toggleFollowPeer('agent:claude');
    assert.equal(m.getState().session.followingPeerId, 'agent:claude');
    m.contexts.session.in.collaboratorsUpdated({ collaborators: [] });
    assert.equal(m.getState().session.followingPeerId, null);

    m.contexts.session.in.agentStepReceived({
      step: { step: 2, action: 'pc_mutate', label: 'Updated Paperclip', ok: true },
    });
    m.contexts.session.in.agentStepReceived({
      step: { step: 1, action: 'observe', label: 'Captured canvas', ok: true },
    });
    m.contexts.session.in.agentStepReceived({
      step: { step: 2, action: 'pc_mutate', label: 'Updated Paperclip', detail: '2 ops', ok: true },
    });
    assert.deepEqual(
      m.getState().session.liveAgentSteps.map((s) => [s.step, s.detail]),
      [
        [1, undefined],
        [2, '2 ops'],
      ],
    );

    m.contexts.session.in.agentStepsCleared();
    assert.deepEqual(m.getState().session.liveAgentSteps, []);
  });

  it('reduces doodle mode, per-document stroke scoping, and filmstrip capture lifecycle', async () => {
    const { filterDoodleStrokesForDoc } = await import('../src/session/types.ts');
    let capturedReqId: string | null = null;
    const stageListeners = new Set<(fact: any) => void>();
    const fakeStageHost: any = {
      subscribe(fn: (fact: any) => void) {
        stageListeners.add(fn);
        return () => stageListeners.delete(fn);
      },
      send(cmd: any) {
        if (cmd.kind === 'captureFrames') {
          capturedReqId = cmd.requestId;
        }
      },
    };
    const m = createStudioRuntime({
      autoStartHostEffects: false,
      getStageHost: () => fakeStageHost,
    });

    m.actions.setDoodleMode('arrow');
    assert.equal(m.getState().session.doodleMode, 'arrow');
    m.contexts.session.in.doodleColorChanged({ color: '#fcd34d' });
    assert.equal(m.getState().session.doodleColor, '#fcd34d');
    m.actions.setDoodleMode('off');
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

    m.contexts.session.in.filmstripCaptureStarted();
    assert.equal(m.getState().session.filmstripLoading, true);
    assert.ok(capturedReqId);

    for (const fn of stageListeners) {
      fn({
        kind: 'framesCaptured',
        requestId: capturedReqId,
        frames: ['data:image/png;base64,AAA', 'data:image/png;base64,BBB'],
      });
    }
    await new Promise((r) => setTimeout(r, 0));
    assert.equal(m.getState().session.filmstripLoading, false);
    assert.equal(m.getState().session.filmstripFrames.length, 2);

    m.contexts.session.in.filmstripCleared();
    assert.deepEqual(m.getState().session.filmstripFrames, []);
    assert.equal(m.getState().session.filmstripLoading, false);
    m.dispose();
  });

  it('reduces Paperclip Layer Tree LiveView updates cleanly', async () => {
    const queue: Array<{ type: 'replace'; cursor: string; value: any }> = [];
    let notify: (() => void) | null = null;
    const pushFrame = (cursor: string, value: any) => {
      queue.push({ type: 'replace', cursor, value });
      const fn = notify;
      notify = null;
      fn?.();
    };
    const fakeSessionClient: any = {
      pcTreeLiveView: () => ({
        async *watch(_query: unknown, opts?: { signal?: AbortSignal }) {
          while (!opts?.signal?.aborted) {
            if (queue.length === 0) {
              await new Promise<void>((resolve) => {
                notify = resolve;
                opts?.signal?.addEventListener('abort', () => resolve(), { once: true });
              });
            }
            while (queue.length > 0 && !opts?.signal?.aborted) {
              yield queue.shift()!;
            }
          }
        },
        read: async () => ({ cursor: '0', value: null }),
      }),
    };
    const m = createStudioRuntime({
      autoStartHostEffects: false,
      sessionClient: fakeSessionClient,
    });
    m.contexts.session.in.started({
      hasClient: true,
      hasChannel: false,
      initialPcPath: null,
      enableInitialPresence: false,
    });
    assert.equal(m.getState().session.pcTree, null);

    pushFrame('1', {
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
    });
    await new Promise((r) => setTimeout(r, 10));
    assert.equal(m.getState().session.pcTree?.entry, 'scene.pc');
    assert.equal(m.getState().session.pcTree?.nodes[0]?.kind, 'component');

    pushFrame('2', null);
    await new Promise((r) => setTimeout(r, 10));
    assert.equal(m.getState().session.pcTree, null);
    m.dispose();
  });

  it('toggles Interactive Preview mode, restores panels on Escape, and switches viewport framing', () => {
    const m = makeMachine();
    assert.equal(m.getState().workspace.previewMode, false);
    assert.equal(m.getState().workspace.leftPanelOpen, true);
    assert.equal(m.getState().workspace.rightPanelOpen, true);

    m.actions.togglePreview(true);
    assert.equal(m.getState().workspace.previewMode, true);
    assert.equal(m.getState().workspace.leftPanelOpen, false);
    assert.equal(m.getState().workspace.rightPanelOpen, false);
    assert.equal(m.getState().stage.playing, true);

    m.contexts.studioShell.in.previewViewportChanged({ viewport: '16:9' });
    assert.equal(m.getState().workspace.previewViewport, '16:9');

    m.actions.escapePressed();
    assert.equal(m.getState().workspace.previewMode, false);
    assert.equal(m.getState().workspace.leftPanelOpen, true);
    assert.equal(m.getState().workspace.rightPanelOpen, true);
  });

  it('purely reduces doodle pen toggle, Escape exit, synthesisProgress, and readCursors', () => {
    const { m, channelOpts } = makeChannelMachine();

    m.actions.setDoodleMode('stroke');
    assert.equal(m.getState().session.doodleMode, 'stroke');

    channelOpts.onDurableEvent({
      eventType: 'doodle_stroke_upserted',
      payload: {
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
      },
    });
    assert.equal(m.getState().session.doodleStrokes.length, 1);

    // Pressing Escape or receiving a workspace commit cleanly tucks the pen away.
    m.actions.escapePressed();
    assert.equal(m.getState().session.doodleMode, 'off');

    m.actions.setDoodleMode('arrow');
    assert.equal(m.getState().session.doodleMode, 'arrow');
    channelOpts.onDurableEvent({
      eventType: 'reconcile_committed',
      payload: {},
    });
    assert.equal(m.getState().session.doodleMode, 'off');

    // Synthesis progress & read cursors reduce purely.
    m.actions.setSynthesisProgress({
      runId: 'r1',
      targetId: 'custom/watercolor',
      styleId: 'watercolor-dawn',
      styleLabel: 'Golden Dawn',
      stepIndex: 1,
      totalSteps: 4,
      steps: ['Read', 'Map', 'Verify', 'Publish'],
      label: 'Mapping Washes & GPU Wind Vector',
      fraction: 0.55,
    });
    assert.equal(m.getState().session.synthesisProgress?.label, 'Mapping Washes & GPU Wind Vector');

    channelOpts.onDurableEvent({
      eventType: 'room_read_updated',
      payload: {
        threadId: 'main',
        readCursors: { 'p:atelier': 'msg-42' },
      },
    });
    assert.deepEqual(m.getState().session.readCursorsByThread.main, { 'p:atelier': 'msg-42' });

    m.actions.setSynthesisProgress(null);
    assert.equal(m.getState().session.synthesisProgress, null);
    m.dispose();
  });

  it('routes doodle, upload, and read side effects exclusively through StudioMachineGroup notes context', async () => {
    const calls: string[] = [];
    const { m, channelOpts } = makeChannelMachine({
      onDoodleLiveStroke: (st) => calls.push(`live:${Boolean(st)}`),
      onDoodleStrokeCommit: async (req) => {
        calls.push(`commit:${req.kind}`);
      },
      onDoodleEraseStroke: async (strokeId) => {
        calls.push(`erase:${strokeId}`);
      },
      onDoodleClear: async () => {
        calls.push('clear');
      },
      onThreadUploadFile: async (req) => {
        calls.push(`upload:${req.threadId}:${req.file.name}`);
      },
      onRoomMarkRead: async (req) => {
        calls.push(`read:${req.threadId}:${req.lastEntryId}`);
      },
    });

    channelOpts.onDurableEvent({
      eventType: 'doodle_stroke_upserted',
      payload: {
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
      },
    });
    m.contexts.notes.in.doodleLiveStrokeUpdated({
      stroke: { strokeId: 's1', kind: 'stroke', color: '#6ee7b7', width: 3, points: [[0, 0]] },
    });
    m.actions.commitDoodleStroke({
      kind: 'arrow',
      points: [
        [0, 0],
        [10, 10],
      ],
      docPath: 'scene.pc',
    });
    m.actions.undoDoodle();
    m.actions.clearDoodle();
    m.contexts.notes.in.threadUploadRequested({
      threadId: 'main',
      file: new File(['hello'], 'mood.png', { type: 'image/png' }),
    });
    m.contexts.notes.in.threadMarkReadRequested({ threadId: 'main', lastEntryId: 'msg-9' });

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

  it('StudioMachineGroup session context owns WorkspaceChannel lifecycle headlessly without React', async () => {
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

    const m = createStudioRuntime({
      storeEnabled: false,
      standardsEndpoint: null,
      sessionClient: fakeSessionClient,
      createChannelClient: (opts: any) => {
        capturedOpts = opts;
        return fakeChannel;
      },
      onRoomEntryUpdated: (msg: { id: string }) => {
        roomEntries.push(msg.id);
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

  it('StudioMachineGroup session context never leaks self presence by sessionId, same windowId, or legacy HTTP fallback IDs', async () => {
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

    const m = createStudioRuntime({
      storeEnabled: false,
      standardsEndpoint: null,
      sessionClient: fakeSessionClient,
      windowId: 'tab_self_abc',
      createChannelClient: (opts: any) => {
        capturedOpts = opts;
        return fakeChannel;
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
    const { m, channelOpts } = makeChannelMachine();

    m.actions.setDoodleMode('stroke');
    assert.equal(m.getState().session.doodleMode, 'stroke');
    assert.equal(m.getState().canvas.placingComment, false);

    channelOpts.onDurableEvent({
      eventType: 'doodle_stroke_upserted',
      payload: {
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
      },
    });
    assert.equal(m.getState().session.doodleStrokes.length, 1);
    assert.equal(m.getState().session.doodlesDimmed, false);

    // Switching to Comment tool exits Pen mode while keeping strokes visible & crisp
    m.actions.toggleCommentMode();
    assert.equal(m.getState().canvas.placingComment, true);
    assert.equal(m.getState().session.doodleMode, 'off');
    assert.equal(m.getState().session.doodleStrokes.length, 1);
    assert.equal(m.getState().session.doodlesDimmed, false);

    // AI turn finishes -> automatically dims fulfilled sketch strokes
    m.actions.finishTurn({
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
    m.contexts.session.in.doodlesDimmedToggled({ dimmed: null });
    assert.equal(m.getState().session.doodlesDimmed, false);
    m.contexts.session.in.doodlesDimmedToggled({ dimmed: null });
    assert.equal(m.getState().session.doodlesDimmed, true);

    // Re-opening Pen tool exits Comment mode AND un-dims strokes back to full opacity
    m.actions.setDoodleMode('stroke');
    assert.equal(m.getState().canvas.placingComment, false);
    assert.equal(m.getState().session.doodleMode, 'stroke');
    assert.equal(m.getState().session.doodlesDimmed, false);

    // Clearing strokes resets dimmed state
    m.contexts.session.in.doodlesDimmedToggled({ dimmed: true });
    channelOpts.onDurableEvent({
      eventType: 'doodle_cleared',
      payload: {},
    });
    assert.equal(m.getState().session.doodleStrokes.length, 0);
    assert.equal(m.getState().session.doodlesDimmed, false);
    m.dispose();
  });

  it('forwards stroke tempo pointTimesMs, durationMs, and selected layer target through StudioMachineGroup notes context', () => {
    const committed: Array<Record<string, unknown>> = [];
    const m = createStudioRuntime({
      autoStartHostEffects: false,
      onDoodleStrokeCommit: async (req) => {
        committed.push(req as unknown as Record<string, unknown>);
      },
    });
    m.actions.commitDoodleStroke({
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
    m.dispose();
  });
});
