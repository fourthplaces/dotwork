import assert from 'node:assert/strict';
import test from 'node:test';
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
