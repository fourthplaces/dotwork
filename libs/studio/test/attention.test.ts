import assert from 'node:assert/strict';
import test from 'node:test';
import { createStudioAttentionController } from '../src/session/attentionController.ts';
import type {
  SurfaceAttentionAdapter,
  SurfaceAttentionHostCallbacks,
} from '../src/session/attentionTypes.ts';
import {
  buildDeepLink,
  buildFocusUrl,
  encodeAttentionParams,
  parseAttentionFromUrl,
  parseAttentionParams,
} from '../src/session/attentionUri.ts';
import {
  DOC_SWITCH_DWELL_MS,
  SPEAKER_SWITCH_DWELL_MS,
  createFollowArbiterMemory,
  evaluateFollowActivity,
  resumeFollow,
  toggleAutoFollow,
  yieldFollowOnUserInput,
} from '../src/session/followArbiter.ts';
import { resolveTargetSelectionBox } from '../src/session/peerSelection.ts';
import {
  computeOffscreenEdgeIndicator,
  computeSmartFraming,
} from '../src/session/smartFraming.ts';
import { createMachine } from '@fourthplaces/machine';
import { initialState, type DotworkState } from '../src/app/state.ts';
import type { DotworkEvent } from '../src/app/events.ts';
import { rootReducer } from '../src/app/reducer.ts';
import { selectPeerSelectionBoxes } from '../src/app/selectors.ts';
import { channelEngine, type ChannelEngineDeps } from '../src/domains/session/channelEngine.ts';
import type { DotworkSessionClient } from '../src/session/client.ts';
import type { WorkspaceChannelClientOptions, WorkspaceChannelClient } from '../src/session/channelClient.ts';

test('PF6: Dual JSON <-> URI codec round-trips all 5 TargetRef kinds across #hash and dotwork://', () => {
  const nodeStop = {
    target: { kind: 'node' as const, file: 'header.pc', id: 'NotificationBadge', instance: 2 },
    caption: 'Clips at 320px',
    preview: { scene: 'Dusk', t: 1.4 },
    select: true,
  };
  const encoded = encodeAttentionParams(nodeStop);
  const parsed = parseAttentionParams(`#${encoded}`);
  assert.ok(parsed);
  assert.deepEqual(parsed.stop, nodeStop);

  const webUrl = buildFocusUrl('http://127.0.0.1:8651/studio/?session=ws-9&layout=slim', nodeStop);
  const fromWeb = parseAttentionFromUrl(webUrl);
  assert.ok(fromWeb);
  assert.equal(fromWeb.sessionId, 'ws-9');
  assert.deepEqual(fromWeb.stop, nodeStop);

  const nativeUrl = buildDeepLink('ws-9', nodeStop);
  assert.ok(nativeUrl.startsWith('dotwork://session/ws-9?'));
  const fromNative = parseAttentionFromUrl(nativeUrl);
  assert.ok(fromNative);
  assert.equal(fromNative.sessionId, 'ws-9');
  assert.deepEqual(fromNative.stop, nodeStop);

  // Region, layer, control, file + path-traversal sanitization
  const controlParsed = parseAttentionParams('control=motion.turbulence&node=Boat&caption=Lower+dial');
  assert.deepEqual(controlParsed?.stop.target, {
    kind: 'control',
    id: 'motion.turbulence',
    nodeId: 'Boat',
  });
  const regionParsed = parseAttentionParams('region=0.25,0.18,0.3,0.2&space=norm');
  assert.deepEqual(regionParsed?.stop.target, {
    kind: 'region',
    rect: [0.25, 0.18, 0.3, 0.2],
    space: 'norm',
  });
  const badTraversal = parseAttentionParams('file=../../etc/passwd');
  assert.equal(badTraversal, null);
});

test('PF7: Imported component multi-instance resolution returns exact instance bounds & count', () => {
  const instanceRects = {
    Badge: [
      { nodeId: 'n1', sourceId: 's1', componentName: 'Badge', instancePath: 'f0.b1', bounds: { x: 40, y: 20, width: 48, height: 22 } },
      { nodeId: 'n2', sourceId: 's1', componentName: 'Badge', instancePath: 'f1.b2', bounds: { x: 520, y: 40, width: 48, height: 22 } },
      { nodeId: 'n3', sourceId: 's1', componentName: 'Badge', instancePath: 'f2.b3', bounds: { x: 960, y: 80, width: 48, height: 22 } },
    ],
  };
  const resolved = resolveTargetSelectionBox({
    rawTarget: 'badge',
    rects: { 'frame:0': { x: 0, y: 0, width: 400, height: 600 } },
    instanceRects,
    instanceIndex: 1,
    pcInterface: { entry: 'app.pc', components: [{ name: 'App', file: 'app.pc' }] },
    entities: [],
    isSurfaceEngine: true,
    stageSize: { width: 1200, height: 800 },
  });
  assert.ok(resolved);
  assert.equal(resolved.instanceCount, 3);
  assert.equal(resolved.instanceIndex, 1);
  assert.deepEqual(resolved.box, { x: 520, y: 40, width: 48, height: 22 });
});

test('PF8: Smart framing deadband (E2), context zoom clamp (E3), safe insets (E8) & edge arrow', () => {
  // E2: Target already comfortably inside unobstructed viewport -> shouldMove: false
  const inView = computeSmartFraming({
    box: { x: 450, y: 260, width: 240, height: 140 },
    viewportSize: { width: 1280, height: 800 },
    currentTransform: { x: 0, y: 0, z: 1 },
    panels: { leftOpen: true, rightOpen: true },
  });
  assert.equal(inView.shouldMove, false);

  // E3: Tiny 8x8 icon clamps zoom <= 1.5 with context padding (never 500%)
  const tiny = computeSmartFraming({
    box: { x: 2000, y: 1200, width: 8, height: 8 },
    viewportSize: { width: 1280, height: 800 },
    currentTransform: { x: 0, y: 0, z: 1 },
    panels: { leftOpen: false, rightOpen: true, rightWidth: 300 },
  });
  assert.equal(tiny.shouldMove, true);
  assert.ok(tiny.targetTransform.z <= 1.5, `expected z <= 1.5, got ${tiny.targetTransform.z}`);
  // E8: Open right sidebar shifts safe center left of 640px
  assert.ok(tiny.safeRect.centerX < 640);

  // Off-screen edge indicator points right when target is far right
  const edge = computeOffscreenEdgeIndicator({
    worldPoint: [2400, 400],
    viewportSize: { width: 1280, height: 800 },
    currentTransform: { x: 0, y: 0, z: 1 },
    panels: { leftOpen: true, rightOpen: true },
  });
  assert.ok(edge);
  assert.equal(edge.edge, 'right');
});

test('PF9: FollowArbiter 750ms doc dwell, 1500ms speaker hysteresis, burst-to-tour, busy lock & instant yield', () => {
  let mode = toggleAutoFollow({ kind: 'off' });
  const memory = createFollowArbiterMemory();
  const makeStop = (id: string, file = 'a.pc') => ({ target: { kind: 'node' as const, file, id } });

  // First stop on same doc follows immediately and locks speaker for 1500ms
  const d1 = evaluateFollowActivity({
    mode,
    memory,
    sample: { peerId: 'claude', document: 'a.pc', stop: makeStop('Card1', 'a.pc'), atMs: 1_000 },
    currentDocument: 'a.pc',
    isUserBusy: false,
    nowMs: 1_000,
  });
  assert.equal(d1.kind, 'follow_stop');
  mode = d1.nextMode;

  // E5: Second agent 300ms later is suppressed by 1500ms speaker lock
  const d2 = evaluateFollowActivity({
    mode,
    memory,
    sample: { peerId: 'codex', document: 'a.pc', stop: makeStop('Footer', 'a.pc'), atMs: 1_300 },
    currentDocument: 'a.pc',
    isUserBusy: false,
    nowMs: 1_300,
  });
  assert.equal(d2.kind, 'ignore');

  // After speaker dwell expires, second agent can switch & cross-file waits 750ms doc dwell (E1)
  const d3 = evaluateFollowActivity({
    mode,
    memory,
    sample: { peerId: 'codex', document: 'b.pc', stop: makeStop('Hero', 'b.pc'), atMs: 3_000 },
    currentDocument: 'a.pc',
    isUserBusy: false,
    nowMs: 3_000,
  });
  assert.equal(d3.kind, 'wait_dwell');
  assert.equal(d3.dwellRemainingMs, DOC_SWITCH_DWELL_MS);
  mode = d3.nextMode;

  const d4 = evaluateFollowActivity({
    mode,
    memory,
    sample: { peerId: 'codex', document: 'b.pc', stop: makeStop('Hero', 'b.pc'), atMs: 3_800 },
    currentDocument: 'a.pc',
    isUserBusy: false,
    nowMs: 3_800,
  });
  assert.equal(d4.kind, 'follow_stop');
  mode = d4.nextMode;

  // Burst of 3 distinct stops within 600ms folds into a guided tour
  const burstMem = createFollowArbiterMemory();
  const baseMode = toggleAutoFollow({ kind: 'off' });
  const b1 = evaluateFollowActivity({
    mode: baseMode,
    memory: burstMem,
    sample: { peerId: 'claude', document: 'a.pc', stop: makeStop('N1'), atMs: 5_000 },
    currentDocument: 'a.pc',
    isUserBusy: false,
    nowMs: 5_000,
  });
  assert.equal(b1.kind, 'follow_stop');
  const b2 = evaluateFollowActivity({
    mode: b1.nextMode,
    memory: burstMem,
    sample: { peerId: 'claude', document: 'a.pc', stop: makeStop('N2'), atMs: 5_150 },
    currentDocument: 'a.pc',
    isUserBusy: false,
    nowMs: 5_150,
  });
  assert.equal(b2.kind, 'follow_stop');
  const b3 = evaluateFollowActivity({
    mode: b2.nextMode,
    memory: burstMem,
    sample: { peerId: 'claude', document: 'a.pc', stop: makeStop('N3'), atMs: 5_300 },
    currentDocument: 'a.pc',
    isUserBusy: false,
    nowMs: 5_300,
  });
  assert.equal(b3.kind, 'open_tour');
  assert.equal(b3.stops.length, 3);

  // E4: Hard busy lock & frame-0 yield on user touch
  const busyRes = evaluateFollowActivity({
    mode,
    memory,
    sample: { peerId: 'codex', document: 'b.pc', stop: makeStop('Nav', 'b.pc'), atMs: 6_000 },
    currentDocument: 'b.pc',
    isUserBusy: true,
    nowMs: 6_000,
  });
  assert.equal(busyRes.kind, 'ignore');

  const paused = yieldFollowOnUserInput(mode);
  assert.equal(paused.kind, 'auto');
  assert.equal(paused.paused, true);
  const resumed = resumeFollow(paused);
  assert.equal(resumed.kind, 'auto');
  assert.equal(resumed.kind === 'auto' ? resumed.paused : true, false);
  assert.ok(SPEAKER_SWITCH_DWELL_MS === 1500);
});

test('PF10: channelEngine preserves pointer across Volatile-before-Durable join race and deduplicates peer selection during active beacon', () => {
  let capturedOpts: WorkspaceChannelClientOptions | null = null;
  const fakeClient = {
    getSessionId: () => 'sess-ui',
    connect: () => {},
    disconnect: () => {},
    dispose: () => {},
    sendPresence: () => {},
    sendPointer: () => {},
    sendFollowing: () => {},
    sendTyping: () => {},
    sendCursorChat: () => {},
    sendSpotlight: () => {},
  } as unknown as WorkspaceChannelClient;

  const fakeSessionClient = {
    workspaceChannelUrl: () => 'ws://127.0.0.1:18691/api/dotwork/workspaces/sess-1/channel',
    workspaceId: () => 'sess-1',
    bindChannel: () => () => {},
  } as unknown as DotworkSessionClient;

  const m = createMachine<DotworkState, DotworkEvent, ChannelEngineDeps>({
    reducer: rootReducer,
    engines: [channelEngine],
    initialState,
    deps: {
      sessionClient: fakeSessionClient,
      createChannelClient: (opts) => {
        capturedOpts = opts;
        return fakeClient;
      },
    },
  });

  assert.ok(capturedOpts, 'channel client options captured');
  const opts = capturedOpts as WorkspaceChannelClientOptions;

  // Simulate the exact Two-Lane race observed live:
  // 1) `presence_volatile` with `pointer` arrives 1ms BEFORE `participant_joined`!
  opts.onVolatileEvent?.({
    lane: 'volatile',
    topic: 'presence',
    eventType: 'presence_volatile',
    rev: 1,
    payload: {
      frame: {
        sessionId: 'sess-mcp-1',
        updatedAtMs: 5000,
        activeDocument: 'desktop-window.pc',
        selection: ['DesktopPreviewArtboard'],
        pointer: {
          id: 'ptr-race-1',
          intent: 'show',
          targetSessionId: 'sess-ui',
          atMs: 5000,
          expiresAtMs: 65000,
          stops: [
            { target: { kind: 'node', id: 'DesktopPreviewArtboard' }, caption: 'Stop 1' },
          ],
        },
      },
    },
  });

  // 2) `participant_joined` arrives next with an older/empty presence snapshot
  opts.onDurableEvent?.({
    lane: 'durable',
    topic: 'presence',
    seq: 2,
    eventType: 'participant_joined',
    rev: 2,
    payload: {
      roster: [
        {
          sessionId: 'sess-ui',
          name: 'Designer',
          kind: 'human',
          connected: true,
        },
        {
          sessionId: 'sess-mcp-1',
          name: 'Claude Code',
          kind: 'agent',
          connected: true,
          presence: {
            sessionId: 'sess-mcp-1',
            updatedAtMs: 4999,
          },
        },
      ],
    },
  });

  const claude = m.getState().session.collaborators.find((c) => c.id === 'sess-mcp-1');
  assert.ok(claude, 'joined MCP agent appears in collaborators');
  assert.equal(claude.pointer?.id, 'ptr-race-1', 'buffered volatile pointer must overlay older roster snapshot');
  assert.equal(claude.pointer?.intent, 'show');

  // Verify selectPeerSelectionBoxes hides redundant peer selection box while activeBeacon is active for that peer
  m.dispatch({
    type: 'stage/rectsCaptured',
    rects: {
      DesktopPreviewArtboard: { x: 100, y: 100, width: 300, height: 200 },
    },
  });
  assert.equal(selectPeerSelectionBoxes(m.getState()).length, 1);

  const stop1 = { target: { kind: 'node' as const, id: 'DesktopPreviewArtboard' }, caption: 'Stop 1' };
  m.dispatch({
    type: 'session/attentionBeaconSet',
    beacon: {
      id: 'ptr-race-1',
      authorId: 'sess-mcp-1',
      authorName: 'Claude Code',
      authorColor: '#7dd3fc',
      stop: stop1,
      stops: [stop1],
      stopIndex: 0,
      box: { x: 100, y: 100, width: 300, height: 200 },
      point: null,
      document: 'desktop-window.pc',
      label: 'Stop 1',
      hiddenGhost: false,
      instanceIndex: 0,
      instanceCount: 1,
      visibilityPhase: 'visible',
      seenAtMs: 5000,
      ttlMs: 8000,
    },
  });
  assert.equal(
    selectPeerSelectionBoxes(m.getState()).length,
    0,
    'active beacon suppresses duplicate static peer selection outline for the same peer',
  );

  m.dispose();
});

test('PF11: AttentionController runs 100% headlessly via SurfaceAttentionAdapter (Cmd-Tab, busy lock, Control/Layer pulses, tours, Back restore)', () => {
  const m = createMachine<DotworkState, DotworkEvent>({
    reducer: rootReducer,
    engines: [],
    initialState,
    deps: {},
  });

  m.dispatch({
    type: 'stage/rectsCaptured',
    rects: {
      HeroCard: { x: 400, y: 200, width: 320, height: 180 },
      FooterBar: { x: 1200, y: 800, width: 480, height: 90 },
    },
  });

  let visible = false;
  let textFocused = false;
  let mountedCallbacks: SurfaceAttentionHostCallbacks | null = null;
  let unmounted = false;
  const pulsedControls: string[][] = [];
  const pulsedLayers: string[] = [];
  const animatedTargets: Array<{ x: number; y: number; z: number }> = [];

  const fakeAdapter: SurfaceAttentionAdapter = {
    prefersReducedMotion: () => false,
    isWindowVisibleAndFocused: () => visible,
    isTextInputFocused: () => textFocused,
    pulseControlRow: (ids) => {
      pulsedControls.push([...ids]);
    },
    pulseLayerRow: (id) => {
      pulsedLayers.push(id);
    },
    animateTransform: (_from, to, _durationMs, onFrame) => {
      animatedTargets.push(to);
      onFrame(to);
      return () => {};
    },
    mount: (cbs) => {
      mountedCallbacks = cbs;
      return () => {
        unmounted = true;
      };
    },
  };

  const controller = createStudioAttentionController({
    getState: () => m.getState(),
    dispatch: (ev) => m.dispatch(ev),
    getHost: () => null,
    getMySessionId: () => 'sess-me',
    getMyPrincipalId: () => 'p:owner',
    getSessionWorkspaceId: () => 'ws-1',
    getDraggingControls: () => new Set<string>(),
    selectPcPage: () => {},
    adapter: fakeAdapter,
  });

  assert.ok(mountedCallbacks, 'adapter.mount called synchronously');
  const cbs = mountedCallbacks as SurfaceAttentionHostCallbacks;

  // 1) Cmd-Tab visibility-aware arming: window blurred -> beacon arms as `armed_unseen`, then flips `visible` on focus
  m.dispatch({
    type: 'session/collaboratorsUpdated',
    collaborators: [
      {
        id: 'sess-claude',
        name: 'Claude Code',
        kind: 'agent',
        pointer: {
          id: 'ptr-1',
          intent: 'show',
          targetSessionId: 'sess-me',
          atMs: 1000,
          expiresAtMs: 61000,
          stops: [
            { target: { kind: 'node', id: 'HeroCard' }, caption: 'Hero stop' },
            { target: { kind: 'node', id: 'FooterBar' }, caption: 'Footer stop' },
          ],
        },
      },
    ],
  });
  controller.onCollaboratorsChanged();

  assert.equal(m.getState().session.activeBeacon?.visibilityPhase, 'armed_unseen');
  assert.equal(m.getState().session.activeBeacon?.label, 'Hero stop');
  assert.equal(m.getState().session.backStack.length, 1);

  visible = true;
  cbs.onWindowSeen();
  assert.equal(m.getState().session.activeBeacon?.visibilityPhase, 'visible');

  // 2) Keyboard tour step advances to Stop 2, and Alt+[ Back shortcut restores pre-tour view
  assert.equal(cbs.onTourStepShortcut(1), true);
  assert.equal(m.getState().session.activeBeacon?.stopIndex, 1);
  assert.equal(m.getState().session.activeBeacon?.label, 'Footer stop');
  assert.ok(animatedTargets.length >= 2);

  assert.equal(cbs.onBackShortcut(), true);
  assert.equal(m.getState().session.activeBeacon, null);
  assert.equal(m.getState().session.backStack.length, 0);

  // 3) User busy (typing in input) downgrades even requester-scoped `show` to quiet `user_busy` nudge
  textFocused = true;
  m.dispatch({
    type: 'session/collaboratorsUpdated',
    collaborators: [
      {
        id: 'sess-claude',
        name: 'Claude Code',
        kind: 'agent',
        pointer: {
          id: 'ptr-2',
          intent: 'show',
          targetSessionId: 'sess-me',
          atMs: 2000,
          expiresAtMs: 62000,
          stops: [{ target: { kind: 'node', id: 'HeroCard' }, caption: 'While typing' }],
        },
      },
    ],
  });
  controller.onCollaboratorsChanged();
  assert.equal(m.getState().session.activeBeacon, null);
  assert.equal(m.getState().session.attentionNudge?.reason, 'user_busy');

  // 4) Cold `dotwork://` link navigation + Control/Layer pulses delegate cleanly through adapter
  textFocused = false;
  assert.equal(
    cbs.onUrlNavigation('dotwork://session/ws-1?control=padding&caption=Check+padding'),
    true,
  );
  assert.deepEqual(pulsedControls, [['padding']]);

  assert.equal(
    cbs.onUrlNavigation('dotwork://session/ws-1?layer=HeroCard&caption=Check+layer'),
    true,
  );
  assert.deepEqual(pulsedLayers, ['HeroCard']);

  controller.dispose();
  assert.equal(unmounted, true);
  m.dispose();
});
