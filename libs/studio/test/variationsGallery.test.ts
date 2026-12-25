import assert from 'node:assert/strict';
import test from 'node:test';
import type { RendererCommand, StageHost } from '@dotwork/stage-protocol';
import { createStudioCommandRegistry } from '../src/commands/registry.ts';
import {
  buildVariationTilesFromExploration,
  buildVariationTilesFromStaging,
  parsePlayableThemePreviewSvg,
  resolveExplorationTargetId,
} from '../src/domains/variations/variationsCatalog.ts';
import { createVariationsGalleryContext } from '../src/machines/contexts/variationsGallery.gen.ts';
import { variationsGalleryPure } from '../src/machines/contexts/variationsGallery.pure.ts';
import { createMachineGroup } from '../src/machines/runtime.ts';
import type { DotworkSessionClient } from '../src/session/client.ts';
import { createCompiledPayloadHydrator } from '../src/session/compiledPayload.ts';
import { createVariationsGalleryController } from '../src/session/variationsGalleryController.ts';
import { createStudioRuntime } from '../src/studio/studioRuntime.ts';

test('variationsCatalog resolves targets, builds staging & exploration tiles, and renders theme SVG previews', () => {
  assert.equal(
    resolveExplorationTargetId('custom/lottie', [
      { targetId: 'html', availability: 'available' } as never,
      { targetId: 'custom/lottie', availability: 'available' } as never,
    ]),
    'custom/lottie',
  );
  assert.equal(
    resolveExplorationTargetId('unknown', [
      { targetId: 'dotwork/brushwork', availability: 'available' } as never,
    ]),
    'dotwork/brushwork',
  );

  // Theme SVG preview renders real token colors from playable Paperclip JSON and ignores `theme.*` refs
  const playable = JSON.stringify({
    'theme.pc': 'public token {\n  bg: #1e1a16\n  surface: #28231d\n  ink: #f5efe6\n  accent: #dfa066\n}',
    'screen.pc': 'public component Screen {\n  render div root { style { background: theme.bg } text "Atelier Hero" }\n}',
  });
  const svgUrl = parsePlayableThemePreviewSvg(playable, '1 · Warm Atelier (Split)');
  assert.ok(svgUrl?.startsWith('data:image/svg+xml;charset=utf-8,'));
  const decoded = decodeURIComponent(svgUrl!.slice('data:image/svg+xml;charset=utf-8,'.length));
  assert.ok(decoded.includes('#1e1a16'));
  assert.ok(decoded.includes('#dfa066'));
  assert.ok(!decoded.includes('theme.bg'));
  assert.ok(decoded.includes('Atelier Hero'));

  // Staging proposals -> normalized tiles (excluding private proposals)
  const stagingTiles = buildVariationTilesFromStaging({
    previewingId: 'v2',
    proposals: [
      { id: 'v1', label: 'Warmer Paper', rationale: 'Softer contrast', patch: {} },
      { id: 'v2', label: 'Compact Bento', rationale: 'Tighter grid', patch: {}, previewDataUrl: 'data:image/png;base64,AAA' },
      { id: 'v3', label: 'Hidden', private: true, patch: {} },
    ],
  });
  assert.equal(stagingTiles.length, 2);
  assert.equal(stagingTiles[1]?.previewing, true);
  assert.equal(stagingTiles[1]?.hasPreviewImage, true);
  assert.equal(stagingTiles[0]?.canDismiss, true);

  // Exploration snapshot -> normalized tiles with checkpoints & favorites
  const exp = buildVariationTilesFromExploration(
    {
      explorationId: 'exp-1',
      runs: [
        {
          runId: 'run-1',
          slots: [
            { slot: 0, attempt: 1, status: 'ready', candidateId: 'c1', latestRevision: 1 },
            { slot: 1, attempt: 1, status: 'running' },
          ],
        },
      ],
      candidates: {
        c1: [
          {
            id: 'c1',
            revision: 1,
            targetId: 'html',
            label: '1 · Editorial (Split)',
            readiness: 'ready',
            artifacts: [
              { digest: 'sha-poster', mediaType: 'image/png', byteLength: 100, role: 'poster', format: 'png', formatVersion: 1 },
            ],
            checkpoints: [
              { ref: 'ckpt:layout', label: 'Keep layout' },
              { ref: 'ckpt:style', label: 'Keep visual style' },
            ],
            continuation: 'ckpt:style',
          },
        ],
      },
      favorites: ['c1'],
    },
    {
      previewingId: null,
      resolvedPreviewUrls: new Map(),
      artifactUrl: (d) => `/artifacts/${d}`,
    },
  );
  assert.equal(exp.allSettled, false);
  assert.equal(exp.tiles.length, 2);
  assert.equal(exp.tiles[0]?.favorited, true);
  assert.equal(exp.tiles[0]?.previewUrl, '/artifacts/sha-poster');
  assert.equal(exp.tiles[0]?.checkpointA?.label, 'Keep layout');
  assert.equal(exp.tiles[1]?.status, 'running');
});

test('variationsGallery.machine enforces properties, count bounds, checkpoint branching, and promotion lifecycle', () => {
  const group = createMachineGroup();
  const emitted: Array<{ fact: string; payload: Record<string, unknown> }> = [];
  group.bus.subscribe((fact, payload) => emitted.push({ fact, payload }));

  const ctx = createVariationsGalleryContext({
    pure: variationsGalleryPure,
    group,
    enforceProperties: true,
  });

  assert.equal(ctx.getSnapshot().flow.state, 'closed');

  // Opening with autoRoll=true enters open.running and emits vgRollRequested + vgPollTicked (on_enter)
  const scheduledTimers: Array<{ fn: () => void; ms: number; cancelled: boolean }> = [];
  const fakeClock = {
    now: () => 0,
    setTimeout(fn: () => void, ms: number) {
      const rec = { fn, ms, cancelled: false };
      scheduledTimers.push(rec);
      return () => {
        rec.cancelled = true;
      };
    },
  };
  const pollGroup = createMachineGroup({ clock: fakeClock });
  const pollFacts: string[] = [];
  pollGroup.bus.subscribe((fact) => pollFacts.push(fact));
  const pollCtx = createVariationsGalleryContext({
    pure: variationsGalleryPure,
    group: pollGroup,
    enforceProperties: true,
  });
  pollCtx.in.opened({ targetBadge: 'html', canRoll: true, tiles: [], autoRoll: true });
  assert.equal(pollCtx.getSnapshot().flow.state, 'open.starting');
  assert.ok(pollFacts.includes('variationsGallery/vgRollRequested'));
  assert.equal(pollFacts.filter((f) => f === 'variationsGallery/vgPollTicked').length, 0);
  // Polling begins only after `rollStarted` acks `startExploration` -> enters `open.running`
  pollCtx.in.rollStarted();
  assert.equal(pollCtx.getSnapshot().flow.state, 'open.running');
  assert.ok(scheduledTimers.some((t) => t.ms === 450 && !t.cancelled));
  const ticksBefore = pollFacts.filter((f) => f === 'variationsGallery/vgPollTicked').length;
  assert.equal(ticksBefore, 1);
  // Firing the 450ms timer MUST re-enter open.running and emit vgPollTicked!
  scheduledTimers.find((t) => t.ms === 450 && !t.cancelled)!.fn();
  assert.equal(
    pollFacts.filter((f) => f === 'variationsGallery/vgPollTicked').length,
    ticksBefore + 1,
  );
  // In-flight running tiles keep canFavorite=false until ready
  pollCtx.in.tilesSynced({
    allSettled: false,
    statusText: 'Synthesizing…',
    tiles: [
      {
        id: 'slot:0',
        slot: 0,
        origin: 'exploration',
        status: 'running',
        label: 'Direction 1',
        subtitle: 'Synthesizing direction…',
        previewUrl: '',
        hasPreviewImage: false,
        previewing: false,
        favorited: false,
        canRetry: false,
        canDismiss: false,
        errorText: '',
        checkpointARef: '',
        checkpointALabel: '',
        checkpointBRef: '',
        checkpointBLabel: '',
      },
    ],
  });
  assert.equal(pollCtx.views.ui().tiles[0]?.canFavorite, false);
  pollCtx.dispose();
  pollGroup.dispose();

  // Opening with autoRoll=true enters open.starting and emits vgRollRequested; rollStarted enters open.running
  ctx.in.opened({ targetBadge: 'html', canRoll: true, tiles: [], autoRoll: true });
  assert.equal(ctx.getSnapshot().flow.state, 'open.starting');
  assert.ok(emitted.some((e) => e.fact === 'variationsGallery/vgRollRequested' && e.payload.emitCount === 3));
  ctx.in.rollStarted();
  assert.equal(ctx.getSnapshot().flow.state, 'open.running');

  // Switching count to 4 updates view cleanly
  ctx.in.count4Clicked();
  assert.equal(ctx.views.ui().count4, true);
  assert.equal(ctx.views.ui().title, 'Try 4 Directions');

  // Settled tiles transition to open.ready
  ctx.in.tilesSynced({
    allSettled: true,
    statusText: '2 of 2 directions ready',
    tiles: [
      {
        id: 'c1@1',
        slot: 0,
        origin: 'exploration',
        status: 'ready',
        label: '1 · Warm Atelier',
        subtitle: 'html',
        previewUrl: 'data:image/svg+xml;charset=utf-8,x',
        hasPreviewImage: true,
        previewing: false,
        favorited: false,
        canRetry: false,
        canDismiss: false,
        errorText: '',
        checkpointARef: 'ckpt:layout',
        checkpointALabel: 'Keep layout',
        checkpointBRef: 'ckpt:style',
        checkpointBLabel: 'Keep visual style',
      },
    ],
  });
  assert.equal(ctx.getSnapshot().flow.state, 'open.ready');

  // Checkpoint A click emits vgRollRequested with lockCheckpoint -> open.starting -> rollStarted -> open.running
  ctx.in.tileCheckpointAClicked({ id: 'c1@1' });
  assert.equal(ctx.getSnapshot().flow.state, 'open.starting');
  ctx.in.rollStarted();
  assert.equal(ctx.getSnapshot().flow.state, 'open.running');
  const cpRoll = [...emitted].reverse().find((e) => e.fact === 'variationsGallery/vgRollRequested');
  assert.equal(cpRoll?.payload.emitLockCheckpoint, 'ckpt:layout');
  assert.equal(cpRoll?.payload.emitBaseTileId, 'c1@1');

  // Keep transitions to open.promoting, ignores late tilesSynced, and promotionSettled(ok=true) closes cleanly
  ctx.in.tileKeepClicked({ id: 'c1@1' });
  assert.equal(ctx.getSnapshot().flow.state, 'open.promoting');
  assert.equal(emitted.at(-1)?.fact, 'variationsGallery/vgKeepRequested');
  ctx.in.tilesSynced({ allSettled: true, statusText: 'late poll', tiles: [] });
  assert.equal(ctx.getSnapshot().flow.state, 'open.promoting', 'late tilesSynced MUST NOT abort open.promoting');
  ctx.in.promotionSettled({ ok: true, error: '' });
  assert.equal(ctx.getSnapshot().flow.state, 'closed');
  assert.equal(emitted.at(-1)?.fact, 'variationsGallery/vgClosed');

  ctx.dispose();
  group.dispose();
});

test('createVariationsGalleryController runs 3-direction exploration, renders previews, favorites, previews on canvas, and promotes', async () => {
  const studio = createStudioRuntime({
    autoStartHostEffects: false,
    seed: {
      projects: [
        {
          id: 'proj-var',
          title: 'Hero App',
          collectionTitle: 'Test',
          bookId: null,
          sceneIndex: 0,
          defaultLook: 'brushed',
          pipeline: {},
          targetId: 'html',
          surfaceKind: 'dom',
          pcPath: 'pc/screen.pc',
        },
      ],
      openProjectId: 'proj-var',
    },
  });
  const hydrator = createCompiledPayloadHydrator();
  const commands: RendererCommand[] = [];
  const host = {
    send(cmd: RendererCommand) {
      commands.push(cmd);
    },
    dispose() {},
  } as unknown as StageHost;
  hydrator.apply({
    compiled: { payload: { live: true } },
    pcPath: 'pc/screen.pc',
    projectId: 'proj-var',
    host,
    state: studio.getState(),
    studio,
  });
  commands.length = 0;

  let promotedId: string | null = null;
  let favoritedCalls = 0;
  const playableBytes = new TextEncoder().encode(
    JSON.stringify({
      'theme.pc': 'public token {\n  bg: #11161f\n  surface: #1b2230\n  ink: #eef2f6\n  accent: #6ec49c\n}',
      'screen.pc': 'public component Screen { render div root { text "Fresh Direction" } }',
    }),
  );

  const mockClient = {
    explorationArtifactUrl: (digest: string) => `/exp/${digest}`,
    async describeExplorations() {
      return {
        protocolVersion: 1,
        workspaceId: 'proj-var',
        rev: 1,
        activeTarget: 'html',
        taste: { version: 1, summary: '', keep: [], avoid: [], anchors: [] },
        engines: [{ targetId: 'html', availability: 'available' }],
      };
    },
    async startExploration(req: { count?: number }) {
      return {
        protocolVersion: 1,
        explorationId: 'exp-42',
        runId: 'run-1',
        generation: 1,
        targetId: 'html',
        intent: 'generate',
        fidelity: 'preview',
        slots: Array.from({ length: req.count ?? 3 }, (_, slot) => ({
          slot,
          attempt: 1,
          status: 'ready',
          candidateId: `cand-${slot}`,
          latestRevision: 1,
        })),
        baseEpoch: 1,
        baseRev: 1,
        baseTreeSha256: 'abc',
        idempotentReplay: false,
      };
    },
    async getExploration() {
      return {
        explorationId: 'exp-42',
        runs: [
          {
            runId: 'run-1',
            slots: [
              { slot: 0, attempt: 1, status: 'ready', candidateId: 'cand-0', latestRevision: 1 },
              { slot: 1, attempt: 1, status: 'ready', candidateId: 'cand-1', latestRevision: 1 },
              { slot: 2, attempt: 1, status: 'ready', candidateId: 'cand-2', latestRevision: 1 },
            ],
          },
        ],
        candidates: {
          'cand-0': [
            {
              id: 'cand-0',
              revision: 1,
              targetId: 'html',
              label: '1 · Warm Editorial (Split)',
              readiness: 'ready',
              artifacts: [
                { digest: 'd0', mediaType: 'application/json', byteLength: playableBytes.length, role: 'playable', format: 'dotwork.html.pc.v1', formatVersion: 1 },
              ],
              checkpoints: [{ ref: 'ckpt:0', label: 'Keep layout' }],
              continuation: 'ckpt:0',
              draftTakeRef: 'explore/exp-42/cand-0-r1',
            },
          ],
          'cand-1': [
            {
              id: 'cand-1',
              revision: 1,
              targetId: 'html',
              label: '2 · Midnight Bento',
              readiness: 'ready',
              artifacts: [],
              checkpoints: [],
              continuation: '',
            },
          ],
          'cand-2': [
            {
              id: 'cand-2',
              revision: 1,
              targetId: 'html',
              label: '3 · Daylight Minimal',
              readiness: 'ready',
              artifacts: [],
              checkpoints: [],
              continuation: '',
            },
          ],
        },
        favorites: [],
      };
    },
    async compileHistoryBeat() {
      return { payload: { previewedCandidate: 'cand-0' } };
    },
    async fetchExplorationArtifactBytes() {
      return playableBytes;
    },
    async favoriteExplorationCandidate(_expId: string, candId: string) {
      favoritedCalls += 1;
      return [candId];
    },
    async promoteExplorationCandidate(req: { candidateId: string }) {
      promotedId = req.candidateId;
      return {
        explorationId: 'exp-42',
        candidateId: req.candidateId,
        candidateRevision: 1,
        committedRev: 2,
        committedTreeSha256: 'def',
        promotedAtMs: Date.now(),
      };
    },
    async getSnapshot() {
      return null;
    },
  } as unknown as DotworkSessionClient;

  const gallery = createVariationsGalleryController({
    studio,
    payloadHydrator: hydrator,
    getSessionClient: () => mockClient,
    getHost: () => host,
    getActivePcPath: () => 'pc/screen.pc',
    onRecordRecentEdit: () => {},
    onPreviewVariation: () => {},
    onKeepVariation: () => {},
    onDismissVariations: () => {},
  });

  // Open auto-rolls 3 directions and renders live theme SVG preview for cand-0
  assert.equal(gallery.open(), true);
  await new Promise((r) => setTimeout(r, 25));
  assert.equal(gallery.getSnapshot().tiles.length, 3);
  assert.equal(gallery.getSnapshot().tiles[0]?.hasPreviewImage, true);

  // Favorite cand-0
  gallery.ctx.in.tileFavoriteClicked({ id: 'cand-0@1' });
  await new Promise((r) => setTimeout(r, 15));
  assert.equal(favoritedCalls, 1);
  assert.equal(gallery.getSnapshot().tiles[0]?.favorited, true);

  // Preview cand-0 on canvas, then toggle off -> restores live payload!
  gallery.ctx.in.tilePreviewClicked({ id: 'cand-0@1' });
  await new Promise((r) => setTimeout(r, 15));
  assert.equal((commands.at(-1) as { payload: { previewedCandidate?: string } }).payload.previewedCandidate, 'cand-0');
  gallery.ctx.in.tilePreviewClicked({ id: 'cand-0@1' });
  await new Promise((r) => setTimeout(r, 15));
  assert.equal((commands.at(-1) as { payload: { live?: boolean } }).payload.live, true);

  // Keep cand-0 -> promotes atomically and closes gallery
  gallery.ctx.in.tileKeepClicked({ id: 'cand-0@1' });
  await new Promise((r) => setTimeout(r, 20));
  assert.equal(promotedId, 'cand-0');
  assert.equal(gallery.isOpen(), false);

  // Verify `view.try_variations` (`Mod+Shift+V`) shortcut is registered
  const cmds = createStudioCommandRegistry();
  assert.equal(cmds.get('view.try_variations')?.shortcut, 'Mod+Shift+V');

  gallery.dispose();
  studio.dispose();
});

test('P0-01 + P1-03 + P1-04 + P1-05 + P1-06: staging sync converges, previews fence against close/missingInBeat/failed-keep, reopen resumes polling, and staged Keep awaits server', async () => {
  const studio = createStudioRuntime();
  studio.actions.appOpened({
    projectId: 'p-vg-hardening',
    projects: [
      {
        id: 'p-vg-hardening',
        title: 'Hardening Demo',
        collectionTitle: 'Test',
        bookId: null,
        sceneIndex: 0,
        engine: 'html',
        targetId: 'html',
        engineBadge: 'HTML',
        pcPath: 'screen.pc',
        defaultLook: 'brushed',
        pipeline: {},
      },
    ],
  });

  // 1. P0-01: Opening with staged proposals + mount-style subscribe -> syncFromStaging converges in <= 2 flushes (zero loop!)
  studio.contexts.session.in.stagingUpdated({
    staging: {
      previewingId: null,
      proposals: [
        {
          id: 'stage-1',
          label: 'Editorial Warm',
          rationale: 'Warmer palette',
          patch: {},
        },
      ],
    },
  });

  const commands: RendererCommand[] = [];
  const host = {
    send(cmd: RendererCommand) {
      commands.push(cmd);
    },
    dispose() {},
  } as unknown as StageHost;
  const payloadHydrator = createCompiledPayloadHydrator();
  payloadHydrator.apply({
    compiled: { payload: { live: 'v1' } },
    pcPath: 'screen.pc',
    projectId: 'p-vg-hardening',
    host,
    state: studio.getState(),
    studio,
  });

  let rejectStagedKeep = true;
  const recentEdits: string[] = [];
  let resolveDelayedCompile!: (val: unknown) => void;
  let pollPhase = 0;
  let pollCount = 0;
  let failPromote = true;

  const mockClient = {
    async describeExplorations() {
      return { engines: [{ targetId: 'html', availability: 'available' }] };
    },
    async startExploration() {
      return { explorationId: 'exp-h', runId: 'run-h', generation: 1 };
    },
    async getExploration() {
      pollCount += 1;
      if (pollPhase === 0) {
        return {
          explorationId: 'exp-h',
          runs: [{ runId: 'run-h', generation: 1, slots: [{ slot: 0, status: 'running' }] }],
          candidates: {},
          favorites: [],
        };
      }
      return {
        explorationId: 'exp-h',
        runs: [
          {
            runId: 'run-h',
            generation: 1,
            slots: [
              { slot: 0, status: 'ready', candidateId: 'c0' },
              { slot: 1, status: 'ready', candidateId: 'c1' },
            ],
          },
        ],
        candidates: {
          c0: [
            {
              id: 'c0',
              revision: 1,
              slot: 0,
              targetId: 'html',
              label: 'Delayed Tile',
              draftTakeRef: 'explore/exp-h/c0-r1',
              artifacts: [],
              checkpoints: [],
            },
          ],
          c1: [
            {
              id: 'c1',
              revision: 1,
              slot: 1,
              targetId: 'dotwork/brushwork',
              label: 'Missing Beat Tile',
              draftTakeRef: 'explore/exp-h/c1-r1',
              artifacts: [],
              checkpoints: [],
            },
          ],
        },
        favorites: [],
      };
    },
    async compileHistoryBeat(beatId: string) {
      if (beatId === 'explore/exp-h/c1-r1') {
        return {
          beatId,
          path: 'brushwork.pc',
          targetId: 'html',
          missingInBeat: true,
          payload: { frames: [], rules: [] },
        };
      }
      return await new Promise((resolve) => {
        resolveDelayedCompile = resolve;
      });
    },
    async promoteExplorationCandidate() {
      if (failPromote) throw new Error('Server conflict on promote');
      return { ok: true };
    },
    async getSnapshot() {
      return {};
    },
    async cancelExploration() {},
    explorationArtifactUrl: (d: string) => `/art/${d}`,
  } as unknown as DotworkSessionClient;

  const gallery = createVariationsGalleryController({
    studio,
    payloadHydrator,
    getSessionClient: () => mockClient,
    getHost: () => host,
    getActivePcPath: () => 'screen.pc',
    onRecordRecentEdit: (e) => recentEdits.push(`${e.kind}:${e.target}`),
    onPreviewVariation: async () => {},
    onKeepVariation: async () => {
      if (rejectStagedKeep) throw new Error('Stale staged proposal rejected');
    },
    onDismissVariations: async () => {},
  });

  let syncLoops = 0;
  const unsubLoop = gallery.subscribe(() => {
    syncLoops += 1;
    if (syncLoops < 20) {
      gallery.syncFromStaging();
    }
  });
  assert.equal(gallery.open(), true);
  gallery.syncFromStaging();
  assert.ok(syncLoops <= 2, `P0-01: staging sync must converge immediately, got ${syncLoops} loops`);
  unsubLoop();

  // 2. P1-06: Failed staged Keep MUST surface error and NEVER close or record recent edit
  gallery.ctx.in.tileKeepClicked({ id: 'stage-1' });
  await new Promise((r) => setTimeout(r, 15));
  assert.equal(gallery.isOpen(), true);
  assert.equal(gallery.getSnapshot().hasError, true);
  assert.match(gallery.getSnapshot().errorText, /Stale staged proposal rejected/);
  assert.equal(recentEdits.length, 0);

  // Successful staged Keep confirms & records recent edit
  rejectStagedKeep = false;
  gallery.ctx.in.tileKeepClicked({ id: 'stage-1' });
  await new Promise((r) => setTimeout(r, 15));
  assert.equal(gallery.isOpen(), false);
  assert.deepEqual(recentEdits, ['keep:1. Editorial Warm']);

  // Clear staging to test exploration lifecycle
  studio.contexts.session.in.stagingUpdated({ staging: { proposals: [], previewingId: null } });

  // 3. P1-05: Close while running, advance server to ready, reopen -> resumes polling & settles!
  assert.equal(gallery.open(), true);
  await new Promise((r) => setTimeout(r, 20));
  assert.equal(gallery.getSnapshot().running, true);
  assert.equal(pollCount, 1);
  gallery.close();
  pollPhase = 1;
  assert.equal(gallery.open({ autoRoll: false }), true);
  await new Promise((r) => setTimeout(r, 25));
  assert.ok(pollCount >= 2, 'P1-05: reopening unfinished exploration MUST resume polling');
  assert.equal(gallery.getSnapshot().running, false);
  assert.equal(gallery.getSnapshot().tiles.length, 2);

  // 4. P1-03: missingInBeat MUST NOT blank canvas or flip tile into previewing state
  const countBeforeMissing = commands.length;
  gallery.ctx.in.tilePreviewClicked({ id: 'c1@1' });
  await new Promise((r) => setTimeout(r, 15));
  assert.equal(commands.length, countBeforeMissing);
  assert.equal(gallery.getSnapshot().tiles[1]?.previewing, false);

  // 5. P1-04a: Delayed compile resolving AFTER close MUST NOT write to host
  const countBeforeDelayed = commands.length;
  gallery.ctx.in.tilePreviewClicked({ id: 'c0@1' });
  gallery.close();
  resolveDelayedCompile({
    beatId: 'explore/exp-h/c0-r1',
    path: 'screen.pc',
    targetId: 'html',
    payload: { candidate: 'late-ghost' },
  });
  await new Promise((r) => setTimeout(r, 15));
  assert.equal(commands.length, countBeforeDelayed, 'P1-04: closed gallery MUST NOT paint late preview');

  // 6. P1-04b: Preview -> failed Keep MUST restore original live payload!
  assert.equal(gallery.open({ autoRoll: false }), true);
  gallery.ctx.in.tilePreviewClicked({ id: 'c0@1' });
  await new Promise((r) => setTimeout(r, 5));
  resolveDelayedCompile({
    beatId: 'explore/exp-h/c0-r1',
    path: 'screen.pc',
    targetId: 'html',
    payload: { candidate: 'c0-preview' },
  });
  await new Promise((r) => setTimeout(r, 15));
  assert.equal((commands.at(-1) as { payload: { candidate?: string } }).payload.candidate, 'c0-preview');

  gallery.ctx.in.tileKeepClicked({ id: 'c0@1' });
  await new Promise((r) => setTimeout(r, 20));
  assert.equal(gallery.getSnapshot().hasError, true);
  assert.equal(
    (commands.at(-1) as { payload: { live?: string } }).payload.live,
    'v1',
    'P1-04: failed Keep MUST restore original live payload instead of stranding preview',
  );

  gallery.dispose();
  studio.dispose();
});
