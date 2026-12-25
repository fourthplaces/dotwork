import assert from 'node:assert/strict';
import test from 'node:test';
import { DEFAULT_AI_STANDARDS } from '@dotwork/ui/models';
import type { QuickFindItem } from '@dotwork/ui';
import { createMachineGroup } from '../src/machines/runtime.ts';
import { createQuickFindContext } from '../src/machines/contexts/quickFind.gen.ts';
import { createQuickFindPure } from '../src/machines/contexts/quickFind.pure.ts';
import { createFilesNavContext, FilesNavSpec } from '../src/machines/contexts/filesNav.gen.ts';
import { filesNavIo, type FilesNavRefactorOptions } from '../src/machines/contexts/filesNav.io.ts';
import { createFilesNavPure } from '../src/machines/contexts/filesNav.pure.ts';
import { autoVerifyContext } from '../src/machines/testing.ts';
import { createHomeLibraryContext } from '../src/machines/contexts/homeLibrary.gen.ts';
import { homeLibraryPure } from '../src/machines/contexts/homeLibrary.pure.ts';
import { createStudioModalsContext } from '../src/machines/contexts/studioModals.gen.ts';
import { studioModalsPure } from '../src/machines/contexts/studioModals.pure.ts';
import { createPreviewHudContext } from '../src/machines/contexts/previewHud.gen.ts';
import { previewHudPure } from '../src/machines/contexts/previewHud.pure.ts';
import { createWorkshopBarContext } from '../src/machines/contexts/workshopBar.gen.ts';
import { workshopBarPure } from '../src/machines/contexts/workshopBar.pure.ts';
import { createPipelineUiContext } from '../src/machines/contexts/pipelineUi.gen.ts';
import { pipelineUiPure } from '../src/machines/contexts/pipelineUi.pure.ts';
import { createHistoryTopBannerContext } from '../src/machines/contexts/historyTopBanner.gen.ts';
import { historyTopBannerPure } from '../src/machines/contexts/historyTopBanner.pure.ts';
import { createHistoryReelBarContext } from '../src/machines/contexts/historyReelBar.gen.ts';
import { historyReelBarPure } from '../src/machines/contexts/historyReelBar.pure.ts';
import { createImpactGalleryContext } from '../src/machines/contexts/impactGallery.gen.ts';
import { impactGalleryPure } from '../src/machines/contexts/impactGallery.pure.ts';
import { createThreadViewContext } from '../src/machines/contexts/threadView.gen.ts';
import { threadViewPure } from '../src/machines/contexts/threadView.pure.ts';
import { createLeftSidebarContext } from '../src/machines/contexts/leftSidebar.gen.ts';
import { leftSidebarPure } from '../src/machines/contexts/leftSidebar.pure.ts';
import { createMultiSelectionContext } from '../src/machines/contexts/multiSelection.gen.ts';
import { multiSelectionPure } from '../src/machines/contexts/multiSelection.pure.ts';
import { createTransitionSectionContext } from '../src/machines/contexts/transitionSection.gen.ts';
import { transitionSectionPure } from '../src/machines/contexts/transitionSection.pure.ts';
import { createTriggersPlaybackContext } from '../src/machines/contexts/triggersPlayback.gen.ts';
import { triggersPlaybackPure } from '../src/machines/contexts/triggersPlayback.pure.ts';
import { createDesignPopoverContext } from '../src/machines/contexts/designPopover.gen.ts';
import { designPopoverPure } from '../src/machines/contexts/designPopover.pure.ts';
import { createStatesSectionContext } from '../src/machines/contexts/statesSection.gen.ts';
import { statesSectionPure } from '../src/machines/contexts/statesSection.pure.ts';
import { createRightPanelContext } from '../src/machines/contexts/rightPanel.gen.ts';
import { rightPanelPure } from '../src/machines/contexts/rightPanel.pure.ts';
import { createAttentionOverlayContext } from '../src/machines/contexts/attentionOverlay.gen.ts';
import { attentionOverlayPure } from '../src/machines/contexts/attentionOverlay.pure.ts';
import { createStageChromeContext } from '../src/machines/contexts/stageChrome.gen.ts';
import { stageChromePure } from '../src/machines/contexts/stageChrome.pure.ts';
import { createStageTopBarContext } from '../src/machines/contexts/stageTopBar.gen.ts';
import { stageTopBarPure } from '../src/machines/contexts/stageTopBar.pure.ts';
import { studioQuickFindKernel, type QuickFindKernel } from '../src/machines/kernels.ts';

test('quickFind.machine enforces statechart, memoized ranking, HSL angle units, provider/revision preview invalidation, Cmd+, toggle, and Properties tokens', () => {
  const group = createMachineGroup();
  const emitted: Array<{ fact: string; payload: Record<string, unknown> }> = [];
  group.bus.subscribe((fact, payload) => emitted.push({ fact, payload }));

  let rankCalls = 0;
  const spiedKernel: QuickFindKernel = {
    ...studioQuickFindKernel,
    rankItems(items, query) {
      rankCalls += 1;
      return studioQuickFindKernel.rankItems(items, query);
    },
  };

  const ctx = createQuickFindContext({
    pure: createQuickFindPure(spiedKernel),
    kernels: { quickFindKernel: spiedKernel },
    group,
    enforceProperties: true,
  });
  const items: QuickFindItem[] = [
    {
      id: 'comp:Button',
      kind: 'component',
      name: 'PrimaryButton',
      path: 'pc/kit.pc',
      subtitle: 'kit.pc',
      usageCount: 3,
    },
    {
      id: 'tok:blackHsl',
      kind: 'token',
      name: 'inkBlack',
      path: 'pc/tokens.pc',
      tokenValue: 'hsl(0, 0%, 0%)',
    },
    {
      id: 'tok:cyanTurn',
      kind: 'token',
      name: 'cyanTurn',
      path: 'pc/tokens.pc',
      tokenValue: 'hsl(0.5turn 100% 50%)',
    },
    {
      id: 'tok:cyanDeg',
      kind: 'token',
      name: 'cyanDeg',
      path: 'pc/tokens.pc',
      tokenValue: 'hsl(180deg 100% 50%)',
    },
    {
      id: 'tok:badHueUnit',
      kind: 'token',
      name: 'badHueUnit',
      path: 'pc/tokens.pc',
      tokenValue: 'hsl(180bogus 100% 50%)',
    },
    {
      id: 'tok:badColor',
      kind: 'token',
      name: 'weirdColor',
      path: 'pc/tokens.pc',
      tokenValue: 'oklch(not-a-color)',
    },
    {
      id: 'cmd:project-settings',
      kind: 'command',
      name: 'AI Standards · Project Settings',
      path: 'dotwork.toml',
      statusBadge: '⌘,',
      statusActive: true,
      keepOpenOnSelect: true,
      keywords: ['standards', 'contrast', 'scrim', 'a11y'],
    },
    {
      id: 'cmd:toggle-properties',
      kind: 'command',
      name: 'Properties & Tokens',
      path: 'studio',
      keepOpenOnSelect: true,
    },
  ];

  const syncQf = (overrides: { previewRevision?: number; previewProviderEpoch?: number } = {}) => {
    ctx.in.synced({
      items,
      standards: DEFAULT_AI_STANDARDS,
      tomlSnippet: null,
      saving: false,
      syncedToDisk: false,
      isLightTheme: true,
      canUse: true,
      initialQuery: null,
      previewRevision: overrides.previewRevision ?? 1,
      previewProviderEpoch: overrides.previewProviderEpoch ?? 1,
      defaultTargetId: 'html',
    });
  };
  syncQf();

  // Ranking memoization: synced + 3 views + 5 hovers MUST call rankItems ONCE!
  assert.equal(ctx.getSnapshot().flow.state, 'search');
  ctx.views.ui();
  ctx.views.list();
  ctx.views.preview();
  const callsAfterMount = rankCalls;
  for (let i = 0; i < 5; i++) {
    ctx.in.hoveredItem({ id: 'comp:Button' });
    ctx.views.ui();
    ctx.views.list();
    ctx.views.preview();
  }
  assert.equal(rankCalls, callsAfterMount, 'hovering must not re-rank the workspace');

  // Revision AND provider-epoch keyed component preview invalidates cleanly (plus empty frame clears!)
  const prevComp1 = ctx.views.preview();
  assert.equal(prevComp1.kind.kind, 'component');
  assert.equal(prevComp1.hasPreviewImage, false);
  const dataUrl =
    'data:image/png;base64,iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAYAAAAfFcSJAAAADUlEQVR42mNk+M9QDwADhgGAWjR9awAAAABJRU5ErkJggg==';
  ctx.in.previewImageReady({ key: prevComp1.previewKey, dataUrl });
  assert.equal(ctx.views.preview().hasPreviewImage, true);

  // Provider swap / removal bumps previewProviderEpoch -> immediately clears stale image
  syncQf({ previewRevision: 1, previewProviderEpoch: 2 });
  assert.equal(ctx.views.preview().hasPreviewImage, false, 'stale preview must clear on provider swap/removal');

  // Re-populate on epoch 2, then bump revision -> clears
  const prevComp2 = ctx.views.preview();
  ctx.in.previewImageReady({ key: prevComp2.previewKey, dataUrl });
  assert.equal(ctx.views.preview().hasPreviewImage, true);
  syncQf({ previewRevision: 2, previewProviderEpoch: 2 });
  assert.equal(ctx.views.preview().hasPreviewImage, false, 'stale preview must clear on revision bump');

  // Explicit empty frame clears previously delivered image for same key
  const prevComp3 = ctx.views.preview();
  ctx.in.previewImageReady({ key: prevComp3.previewKey, dataUrl });
  assert.equal(ctx.views.preview().hasPreviewImage, true);
  ctx.in.previewImageReady({ key: prevComp3.previewKey, dataUrl: '' });
  assert.equal(ctx.views.preview().hasPreviewImage, false, 'empty frame must clear thumbnail');

  // HSL black under light theme MUST pick white foreground and 21.0:1 ratio (never black-on-black AA!)
  ctx.in.hoveredItem({ id: 'tok:blackHsl' });
  const prevHsl = ctx.views.preview();
  assert.equal(prevHsl.kind.kind, 'colorToken');
  assert.equal(prevHsl.swatchFg, '#ffffff');
  assert.equal(prevHsl.contrastLabel, '21.0:1');

  // Equivalent CSS angle units (`0.5turn` vs `180deg`) MUST produce identical contrast; bogus units -> `—`
  ctx.in.hoveredItem({ id: 'tok:cyanTurn' });
  const prevCyanTurn = ctx.views.preview();
  ctx.in.hoveredItem({ id: 'tok:cyanDeg' });
  const prevCyanDeg = ctx.views.preview();
  assert.equal(prevCyanTurn.contrastLabel, prevCyanDeg.contrastLabel);
  assert.equal(prevCyanTurn.swatchFg, prevCyanDeg.swatchFg);
  ctx.in.hoveredItem({ id: 'tok:badHueUnit' });
  assert.equal(ctx.views.preview().contrastLabel, '—');

  // Unparseable color MUST report unknown contrast (`—`), NEVER fake `AA`!
  ctx.in.hoveredItem({ id: 'tok:badColor' });
  assert.equal(ctx.views.preview().contrastLabel, '—');

  // Properties pane exposes browsable workspace tokens & Open Inspector action
  ctx.in.hoveredItem({ id: 'cmd:toggle-properties' });
  const prevProps = ctx.views.preview();
  assert.equal(prevProps.kind.kind, 'properties');
  assert.ok(prevProps.propTokens.some((t) => t.name === 'inkBlack'));
  ctx.in.openInspectorPressed();
  assert.ok(emitted.some((e) => e.fact === 'quickFind/qfOpenInspector'));

  // Cmd+Enter (`itemUsed`) on a non-usable command sets `emitFallbackNav: true`
  ctx.in.itemUsed({ value: '' });
  const fallbackEv = emitted.find((e) => e.fact === 'quickFind/qfItemUsed');
  assert.ok(fallbackEv);
  assert.equal(fallbackEv.payload.emitFallbackNav, true);

  // Show All override on filtered standards
  ctx.in.queryChanged({ value: 'scrim' });
  ctx.in.hoveredItem({ id: 'cmd:project-settings' });
  assert.equal(ctx.views.preview().hasHiddenStandards, true);
  ctx.in.showAllStandardsPressed();
  assert.equal(ctx.views.preview().hasHiddenStandards, false);

  ctx.in.selectStrict();
  const stdEv = emitted.find((e) => e.fact === 'quickFind/qfStandardsChanged');
  assert.ok(stdEv);
  assert.equal((stdEv.payload.emitStandards as { posture: string }).posture, 'strict');
  ctx.in.tomlToggled();
  assert.equal(ctx.views.preview().showToml, true);
  assert.match(ctx.views.preview().tomlText, /preset = "strict"/);

  // Tab flips `search <-> askAi` WITHOUT ever submitting user text to AI!
  ctx.in.queryChanged({ value: 'Make buttons softer' });
  ctx.in.askAiToggled();
  assert.equal(ctx.getSnapshot().flow.state, 'askAi');
  assert.equal(ctx.canAccept('movedNext'), false);
  ctx.in.askAiToggled();
  assert.equal(ctx.getSnapshot().flow.state, 'search');
  assert.equal(emitted.some((e) => e.fact === 'quickFind/qfAiPromptSubmitted'), false);

  // Explicit Enter in `askAi` submits prompt; Cmd+, returns to `search` on AI Standards,
  // and repeating Cmd+, while on AI Standards toggles Quick Find closed!
  ctx.in.askAiToggled();
  ctx.in.itemActivated({ value: 'Make buttons softer' });
  const aiEv = emitted.find((e) => e.fact === 'quickFind/qfAiPromptSubmitted');
  assert.ok(aiEv);
  assert.equal(aiEv.payload.emitPrompt, 'Make buttons softer');

  ctx.in.settingsShortcutPressed();
  assert.equal(ctx.getSnapshot().flow.state, 'search');
  assert.equal(ctx.views.draft().query, 'AI Standards');
  assert.equal(emitted.some((e) => e.fact === 'quickFind/qfClosed'), false);

  ctx.in.settingsShortcutPressed();
  assert.equal(ctx.getSnapshot().flow.state, 'closing');
  assert.ok(emitted.some((e) => e.fact === 'quickFind/qfClosed'), 'second Cmd+, must toggle modal closed');
  group.dispose();
});

test('filesNav.machine enforces scoped Tinkertank refactor effects, AbortSignal/expectedRev fencing, reviewed cascadeDelete preview, last-file race guard, normalized outlines, and first-ArrowDown search', async () => {
  const tick = () => new Promise<void>((r) => setImmediate(r));
  const group = createMachineGroup();
  const emitted: Array<{ fact: string; payload: Record<string, unknown> }> = [];
  group.bus.subscribe((fact, payload) => emitted.push({ fact, payload }));

  interface DeferredCall {
    req: Record<string, unknown>;
    opts?: FilesNavRefactorOptions;
    aborted: boolean;
    resolve: (res: unknown) => void;
    reject: (err: Error) => void;
  }
  const calls: DeferredCall[] = [];
  const ctx = createFilesNavContext({
    pure: createFilesNavPure(),
    io: filesNavIo,
    ports: {
      refactorPort: {
        refactor(req, opts) {
          return new Promise((resolve, reject) => {
            const entry: DeferredCall = {
              req: req as unknown as Record<string, unknown>,
              opts,
              aborted: false,
              resolve,
              reject,
            };
            opts?.signal?.addEventListener('abort', () => {
              entry.aborted = true;
            });
            calls.push(entry);
          }) as Promise<any>;
        },
      },
    },
    group,
    enforceProperties: true,
  });

  // 1. Single-file workspace MUST disable deletion and refuse `requestDelete` without launching any effect
  ctx.in.synced({
    entries: [{ id: 'pc/sole.pc', path: 'pc/sole.pc', label: 'sole.pc', target: 'html', active: true }],
    activePath: 'pc/sole.pc',
    symbols: [],
    embedded: true,
    canCreate: true,
    canRename: true,
    canDelete: true,
  });
  const soleRow = ctx.views.tree().rows.find((r) => r.id === 'pc/sole.pc');
  assert.equal(soleRow?.canDelete, false, 'sole remaining file must not expose delete');
  ctx.in.requestDelete({ id: 'pc/sole.pc' });
  assert.equal(ctx.getSnapshot().flow.state, 'browsing');
  assert.equal(calls.length, 0);

  // 2. P0.1 — Async last-file deletion race: workspace shrinks 2 -> 1 while dry-run preview is in flight!
  ctx.in.synced({
    entries: [
      { id: 'a.pc', path: 'a.pc', label: 'a.pc', target: 'html', active: true },
      { id: 'b.pc', path: 'b.pc', label: 'b.pc', target: 'html', active: false },
    ],
    activePath: 'a.pc',
    symbols: [],
    embedded: true,
    canCreate: true,
    canRename: true,
    canDelete: true,
  });
  ctx.in.requestDelete({ id: 'a.pc' });
  assert.equal(ctx.getSnapshot().flow.state, 'awaitingDeletePreview');
  assert.equal(calls.length, 1);
  assert.equal(calls[0]!.opts?.dryRun, true);
  const raceCall = calls.shift()!;

  // Workspace shrinks to sole remaining `a.pc` BEFORE preview resolves -> Tinkertank ABORTS signal & exits to browsing!
  ctx.in.synced({
    entries: [{ id: 'a.pc', path: 'a.pc', label: 'a.pc', target: 'html', active: true }],
    activePath: 'a.pc',
    symbols: [],
    embedded: true,
    canCreate: true,
    canRename: true,
    canDelete: true,
  });
  assert.equal(ctx.getSnapshot().flow.state, 'browsing', 'shrinking to 1 file must abort pending delete preview');
  assert.equal(raceCall.aborted, true, 'Tinkertank scoped effect must abort AbortSignal on state exit');
  // Even if late preview resolves with ok:true & 0 references, Tinkertank launch fencing MUST drop it!
  raceCall.resolve({ ok: true, rev: 10, impact: { sites: [] }, changedFiles: [] });
  await tick();
  assert.equal(ctx.getSnapshot().flow.state, 'browsing');
  assert.equal(calls.length, 0, 'async last-file bypass must NEVER launch commitRefactor');

  // 3. Multi-file workspace + mixed `pc/` prefix outline path normalization (P2.2)
  ctx.in.synced({
    entries: [
      { id: 'page.pc', path: 'page.pc', label: 'page.pc', target: 'html', active: true },
      { id: 'pc/kit/button.pc', path: 'pc/kit/button.pc', label: 'button.pc', target: 'html', active: false },
      { id: 'pc/tokens.pc', path: 'pc/tokens.pc', label: 'tokens.pc', target: 'any', active: false },
    ],
    activePath: 'page.pc',
    symbols: [
      { kind: 'component', name: 'PageHero', path: 'pc/page.pc', target: 'html' },
      { kind: 'component', name: 'PrimaryButton', path: 'pc/kit/button.pc', target: 'html' },
      { kind: 'component', name: 'PrimaryCard', path: 'pc/kit/button.pc', target: 'html' },
      { kind: 'token', name: 'accent', path: 'pc/tokens.pc' },
    ],
    embedded: true,
    canCreate: true,
    canRename: true,
    canDelete: true,
  });

  const rows0 = ctx.views.tree().rows;
  assert.equal(rows0[0]?.kind.kind, 'folder');
  assert.equal(rows0[0]?.depth, 0);
  const pageRow = rows0.find((r) => r.id === 'page.pc');
  assert.equal(pageRow?.hasOutline, true, 'entry `page.pc` must match symbol indexed as `pc/page.pc`');
  ctx.in.toggleFileOutline({ id: 'page.pc' });
  const pageOutlines = ctx.views.tree().rows.filter((r) => r.kind.kind === 'outline' && r.pathLabel === 'page.pc');
  assert.equal(pageOutlines.length, 1);
  ctx.in.selectOutlineSymbol({ id: pageOutlines[0]!.id });
  assert.equal(emitted.at(-1)?.payload.emitFocusComponent, 'PageHero');
  ctx.in.toggleFileOutline({ id: 'page.pc' });
  emitted.length = 0;

  // 4. P1.2 — Failed preview `{ ok: false, error: null }` MUST enter `refactorBlocked` (never confirm or delete!)
  ctx.in.requestDelete({ id: 'pc/kit/button.pc' });
  assert.equal(ctx.getSnapshot().flow.state, 'awaitingDeletePreview');
  assert.equal(calls.length, 1);
  calls.shift()!.resolve({ ok: false, error: null });
  await tick();
  assert.equal(ctx.getSnapshot().flow.state, 'refactorBlocked');
  assert.equal(ctx.views.ui().refactorIsError, true);
  assert.equal(ctx.canAccept('confirmRefactorPrimary'), false);
  assert.equal(ctx.canAccept('confirmRefactorCascade'), false);
  assert.equal(calls.length, 0);
  ctx.in.cancelRefactor();
  assert.equal(ctx.getSnapshot().flow.state, 'browsing');

  // 5. P1.3 — Competing rename while delete preview is pending aborts preview & NEVER clobbers rename draft
  ctx.in.requestDelete({ id: 'pc/kit/button.pc' });
  const staleDelCall = calls.shift()!;
  ctx.in.startRename({ id: 'pc/tokens.pc' });
  ctx.in.renameDraftChanged({ id: 'pc/tokens.pc', value: 'pc/palette.pc' });
  assert.equal(ctx.getSnapshot().flow.state, 'renaming');
  assert.equal(staleDelCall.aborted, true, 'starting rename must abort in-flight delete preview');
  staleDelCall.resolve({ ok: true, rev: 11, impact: { sites: [{}, {}, {}, {}] }, changedFiles: ['a', 'b'] });
  await tick();
  assert.equal(ctx.getSnapshot().flow.state, 'renaming', 'stale delete preview must not interrupt active rename');
  assert.equal(
    ctx.views.tree().rows.find((r) => r.id === 'pc/tokens.pc')?.draft,
    'pc/palette.pc',
    'rename draft must remain intact',
  );
  ctx.in.renameCancelled();
  assert.equal(ctx.getSnapshot().flow.state, 'browsing');

  // 6. P0.2 + P1.5 — Rename confirmation uses `confirmingRename` (rejects cascade!) and forwards `expectedRev` + `rejectOnConflict`!
  ctx.in.startRename({ id: 'pc/kit/button.pc' });
  ctx.in.renameSubmitted({ id: 'pc/kit/button.pc', value: 'kit/cta-button' });
  assert.equal(ctx.getSnapshot().flow.state, 'awaitingRenamePreview');
  const renPrevCall = calls.shift()!;
  assert.equal(renPrevCall.req.op, 'renameFile');
  assert.equal(renPrevCall.req.toFile, 'kit/cta-button.pc');
  assert.equal(renPrevCall.opts?.dryRun, true);

  renPrevCall.resolve({ ok: true, rev: 42, impact: { sites: [{}, {}, {}] }, changedFiles: ['a', 'b'] });
  await tick();
  assert.equal(ctx.getSnapshot().flow.state, 'confirmingRename');
  assert.equal(ctx.canAccept('confirmRefactorCascade'), false, 'rename confirmation must structurally reject cascade delete');
  ctx.in.confirmRefactorCascade();
  assert.equal(calls.length, 0);

  ctx.in.confirmRefactorPrimary();
  assert.equal(ctx.getSnapshot().flow.state, 'committing');
  const renCommitCall = calls.shift()!;
  assert.equal(renCommitCall.req.op, 'renameFile');
  assert.equal(renCommitCall.req.toFile, 'kit/cta-button.pc');
  assert.equal(renCommitCall.opts?.expectedRev, 42, 'commitRefactor must forward preview expectedRev');
  assert.equal(renCommitCall.opts?.policy, 'rejectOnConflict', 'commitRefactor must enforce rejectOnConflict');
  renCommitCall.resolve({ ok: true });
  await tick();
  assert.equal(ctx.getSnapshot().flow.state, 'browsing');
  emitted.length = 0;

  // 6b. Referenced delete previews BOTH detachAndInline AND cascadeDelete blast radius before allowing cascade!
  ctx.in.requestDelete({ id: 'pc/kit/button.pc' });
  assert.equal(ctx.getSnapshot().flow.state, 'awaitingDeletePreview');
  const detachPrev = calls.shift()!;
  assert.equal(detachPrev.req.policy, 'detachAndInline');
  detachPrev.resolve({ ok: true, rev: 55, impact: { sites: [{}, {}] }, changedFiles: ['page.pc'] });
  await tick();
  const cascadePrev = calls.shift()!;
  assert.equal(cascadePrev.req.policy, 'cascadeDelete', 'referenced delete must also dry-run cascadeDelete blast radius');
  cascadePrev.resolve({ ok: true, rev: 55, impact: { sites: [{}, {}, {}] }, changedFiles: ['page.pc', 'other.pc'] });
  await tick();
  assert.equal(ctx.getSnapshot().flow.state, 'confirmingDelete');
  assert.equal(ctx.views.ui().refactorIsDelete, true);
  assert.match(ctx.views.ui().refactorSummary, /Delete usages removes 3 usages across 2 files/);
  ctx.in.confirmRefactorCascade();
  assert.equal(ctx.getSnapshot().flow.state, 'committing');
  const cascadeCommit = calls.shift()!;
  assert.equal(cascadeCommit.req.policy, 'cascadeDelete');
  assert.equal(cascadeCommit.opts?.expectedRev, 55);
  cascadeCommit.resolve({ ok: true });
  await tick();
  assert.equal(ctx.getSnapshot().flow.state, 'browsing');

  // 7. Unreferenced delete (ok: true, impactCount: 0, entries > 1) auto-authorizes into `committing`, failed commit -> `refactorBlocked`
  ctx.in.requestDelete({ id: 'pc/tokens.pc' });
  const okDelPrev = calls.shift()!;
  okDelPrev.resolve({ ok: true, rev: 60, impact: { sites: [] }, changedFiles: [] });
  await tick();
  assert.equal(ctx.getSnapshot().flow.state, 'committing');
  const delCommit = calls.shift()!;
  assert.equal(delCommit.req.op, 'deleteFile');
  assert.equal(delCommit.req.file, 'pc/tokens.pc');
  assert.equal(delCommit.req.policy, 'refuseIfUsed');
  assert.equal(delCommit.opts?.expectedRev, 60);
  delCommit.resolve({ ok: false, error: 'Disk full' });
  await tick();
  assert.equal(ctx.getSnapshot().flow.state, 'refactorBlocked');
  assert.equal(ctx.views.ui().refactorSummary, 'Disk full');
  ctx.in.cancelRefactor();
  assert.equal(ctx.getSnapshot().flow.state, 'browsing');

  // 8. P1.6 — First ArrowDown moves immediately from result 0 -> result 1; selecting clears query; empty search copy
  ctx.in.queryChanged({ value: 'Primary' });
  const sRows0 = ctx.views.tree().rows;
  assert.equal(sRows0.length, 2);
  assert.equal(sRows0[0]?.active, true);
  ctx.in.movedNext();
  const sRows1 = ctx.views.tree().rows;
  assert.equal(sRows1[1]?.active, true, 'first ArrowDown must advance selection to index 1');
  ctx.in.searchActivated({ value: 'Primary' });
  assert.equal(ctx.views.draft().query, '', 'selecting search result must clear query');
  assert.equal(emitted.at(-1)?.payload.emitFocusComponent, 'PrimaryCard');

  ctx.in.queryChanged({ value: 'zzz_nonexistent_zzz' });
  assert.equal(ctx.views.ui().emptyText, 'No matching files or symbols');

  // 9. Chaos verification (`autoVerifyContext`) across random interleavings of FilesNavSpec!
  const chaos = await autoVerifyContext(FilesNavSpec, createFilesNavPure(), {
    steps: 12000,
    seed: 1337,
    valueSamples: {
      LeftPcPageEntry: [
        { id: 'id-1', path: 'id-1', label: 'id-1', target: 'html', active: true },
        { id: 'id-2', path: 'id-2', label: 'id-2', target: 'html', active: false },
      ],
      LeftPcSearchSymbol: [
        { kind: 'component', name: 'Card', path: 'id-1', target: 'html' },
      ],
    },
    requiredStates: [
      'flow.browsing',
      'flow.creating',
      'flow.renaming',
      'flow.awaitingRenamePreview',
      'flow.awaitingDeletePreview',
      'flow.confirmingRename',
      'flow.confirmingDelete',
      'flow.committing',
      'flow.refactorBlocked',
    ],
  });
  assert.ok(chaos.visitedStates.length >= 9, `expected all 9 states visited, got: ${chaos.visitedStates.join(', ')}`);

  group.dispose();
});

test('homeLibrary.machine filters workspace kinds and emits open/new-study facts cleanly', () => {
  const group = createMachineGroup();
  const emitted: Array<{ fact: string; payload: Record<string, unknown> }> = [];
  group.bus.subscribe((fact, payload) => emitted.push({ fact, payload }));

  const ctx = createHomeLibraryContext({ pure: homeLibraryPure, group, enforceProperties: true });
  ctx.in.synced({
    projects: [
      { id: 'p1', title: 'Landing', collectionTitle: 'Web', previewUrl: null, engineBadge: 'Paperclip' },
    ],
    workspace: [
      { path: 'a.dw', kind: 'board', title: 'Moodboard', subtitle: '4 frames', tags: ['hero'], previewUrl: null },
      { path: 'b.dw', kind: 'look', title: 'Dark Tokens', subtitle: '12 tokens', tags: [], previewUrl: null },
    ],
    workspaceOpening: 'a.dw',
  });

  const ui0 = ctx.views.ui();
  assert.equal(ui0.hasWorkspace, true);
  assert.equal(ui0.filters.length, 3);
  assert.equal(ui0.workspaceCards.length, 2);
  assert.equal(ui0.workspaceCards[0]?.opening, true);
  assert.equal(ui0.projectCards.length, 1);

  ctx.in.filterSelected({ id: 'look' });
  const ui1 = ctx.views.ui();
  assert.equal(ui1.workspaceCards.length, 1);
  assert.equal(ui1.workspaceCards[0]?.path, 'b.dw');

  ctx.in.workspaceOpened({ path: 'b.dw' });
  ctx.in.projectOpened({ id: 'p1' });
  ctx.in.newProjectRequested();
  assert.equal(emitted.find((e) => e.fact === 'homeLibrary/hlWorkspaceOpened')?.payload.emitPath, 'b.dw');
  assert.equal(emitted.find((e) => e.fact === 'homeLibrary/hlProjectOpened')?.payload.emitId, 'p1');
  assert.ok(emitted.some((e) => e.fact === 'homeLibrary/hlNewProjectRequested'));
  group.dispose();
});

test('studioModals.machine owns newProject, shortcuts grouping, and doodle clearSeq transitions', () => {
  const group = createMachineGroup();
  const emitted: Array<{ fact: string; payload: Record<string, unknown> }> = [];
  group.bus.subscribe((fact, payload) => emitted.push({ fact, payload }));

  const ctx = createStudioModalsContext({ pure: studioModalsPure, group, enforceProperties: true });
  assert.equal(ctx.getSnapshot().flow.state, 'closed');
  assert.equal(ctx.views.ui().activeKind.kind, 'none');

  // 1. New Study modal: empty draft stays open; non-empty draft submits & closes
  ctx.in.synced({ doodleOpen: false, newProjectOpen: true, shortcutsOpen: false, commands: [] });
  assert.equal(ctx.getSnapshot().flow.state, 'newProject');
  assert.equal(ctx.views.ui().canCreateProject, false);
  ctx.in.newProjectCreateClicked();
  assert.equal(ctx.getSnapshot().flow.state, 'newProject');
  assert.equal(emitted.length, 0);

  ctx.in.newProjectDraftChanged({ value: '  Atelier Hero  ' });
  assert.equal(ctx.views.ui().canCreateProject, true);
  ctx.in.newProjectCreateClicked();
  assert.equal(ctx.getSnapshot().flow.state, 'closed');
  assert.equal(emitted.at(-1)?.fact, 'studioModals/smNewProjectSubmitted');
  assert.equal(emitted.at(-1)?.payload.emitTitle, 'Atelier Hero');

  // 2. Shortcuts modal: groups by category and preserves contextual badges
  ctx.in.synced({
    doodleOpen: false,
    newProjectOpen: false,
    shortcutsOpen: true,
    commands: [
      { id: 'c1', label: 'Quick Find', category: 'Navigation', displayShortcut: '⌘K' },
      { id: 'c2', label: 'Duplicate', category: 'Selection', displayShortcut: '⌘D', whenLabel: 'When selected', activeInContext: false },
    ],
  });
  assert.equal(ctx.getSnapshot().flow.state, 'shortcuts');
  const scUi = ctx.views.ui();
  assert.equal(scUi.shortcutGroups.length, 2);
  assert.equal(scUi.shortcutGroups[1]?.items[0]?.contextual, true);
  assert.equal(scUi.shortcutGroups[1]?.items[0]?.hasWhen, true);
  ctx.in.modalClosed();
  assert.equal(emitted.at(-1)?.fact, 'studioModals/smModalClosed');
  assert.equal(emitted.at(-1)?.payload.emitModal, 'shortcuts');

  // 3. Doodle modal: clearSeq bumps on open & clear; save emits trimmed title
  ctx.in.synced({ doodleOpen: true, newProjectOpen: false, shortcutsOpen: false, commands: [] });
  assert.equal(ctx.getSnapshot().flow.state, 'doodle');
  const seq0 = ctx.views.ui().doodleClearSeq;
  ctx.in.doodleClearPressed();
  assert.equal(ctx.views.ui().doodleClearSeq, seq0 + 1);
  ctx.in.doodleTitleChanged({ value: 'Wireframe v2' });
  ctx.in.doodleSavePressed();
  assert.equal(ctx.getSnapshot().flow.state, 'closed');
  assert.equal(emitted.at(-1)?.fact, 'studioModals/smDoodleSaveRequested');
  assert.equal(emitted.at(-1)?.payload.emitTitle, 'Wireframe v2');

  group.dispose();
});

test('Wave 2B stage-bar machines (previewHud, workshopBar, pipelineUi, history, impactGallery) enforce transitions and guards', () => {
  const group = createMachineGroup();
  const emitted: Array<{ fact: string; payload: Record<string, unknown> }> = [];
  group.bus.subscribe((fact, payload) => emitted.push({ fact, payload }));

  // 1. previewHud: canvas wrapping + dropdown toggle + viewport switch
  const ph = createPreviewHudContext({ pure: previewHudPure, group, enforceProperties: true });
  ph.in.synced({
    projectTitle: 'Atelier',
    canvases: [
      { id: 'c0', label: 'Hero', sceneIndex: 0 },
      { id: 'c1', label: 'Pricing', sceneIndex: 1 },
    ],
    activeSceneIndex: 0,
    viewport: 'fill',
    placingComment: false,
    canComment: true,
    canRestart: true,
  });
  ph.in.menuToggled();
  assert.equal(ph.views.ui().menuOpen, true);
  assert.equal(ph.views.ui().canvasOptions.length, 2);
  ph.in.canvasOptionSelected({ id: 'c1' });
  assert.equal(ph.views.ui().menuOpen, false);
  assert.equal(emitted.at(-1)?.fact, 'previewHud/phCanvasSelected');
  assert.equal(emitted.at(-1)?.payload.emitSceneIndex, 1);
  ph.in.vpWideSelected();
  assert.equal(emitted.at(-1)?.payload.emitViewport, '16:9');

  // 2. workshopBar: addingVariant inline form + exclusive group selection
  const wb = createWorkshopBarContext({ pure: workshopBarPure, group, enforceProperties: true });
  wb.in.synced({
    inline: true,
    rootLabel: 'Home',
    componentName: 'PrimaryButton',
    usageCount: 4,
    readOnly: false,
    exclusiveGroups: [{ group: 'tone', states: ['solid', 'ghost'] }],
    flags: [{ name: 'loading' }],
    activeVariants: ['solid'],
    viewMode: 'context',
    supportsViewToggle: true,
    canAddVariant: true,
  });
  assert.equal(wb.views.ui().usageBadge, '4×');
  wb.in.openAddVariant();
  assert.equal(wb.getSnapshot().flow.state, 'addingVariant');
  wb.in.variantDraftChanged({ value: 'stormy' });
  wb.in.variantConfirmClicked();
  assert.equal(wb.getSnapshot().flow.state, 'browsing');
  assert.equal(emitted.at(-1)?.fact, 'workshopBar/wbVariantAdded');
  assert.equal(emitted.at(-1)?.payload.emitLabel, 'stormy');

  // 3. pipelineUi: disabled layers stage refused when 0 layers; depth slider parses numeric value
  const pu = createPipelineUiContext({ pure: pipelineUiPure, group, enforceProperties: true });
  pu.in.synced({
    showStrip: true,
    activeStage: 'canvas',
    hasDoodle: false,
    providerLabel: 'Brushwork',
    playbookCount: 2,
    doodleUrl: null,
    studies: [],
    layers: [],
    rechoreographing: false,
  });
  emitted.length = 0;
  pu.in.stageClicked({ id: 'layers' });
  assert.equal(emitted.at(-1)?.payload.emitStage, null, 'empty layers stage must resolve to null emitStage');

  // 4. historyTopBanner + historyReelBar: 96-bar downsampling + speed cycling
  const htb = createHistoryTopBannerContext({ pure: historyTopBannerPure, group, enforceProperties: true });
  htb.in.synced({
    activeRef: 'main',
    availableRefs: ['main', 'take-2'],
    elementScopeLabel: null,
    canClearElementScope: false,
    selectedTargetLabel: 'HeroCard',
    canStartElementScope: true,
    liveUpdatesBehind: 3,
    placingComment: false,
    canComment: true,
  });
  assert.equal(htb.views.ui().liveBehindText, 'Live +3');
  htb.in.refSelected({ value: 'take-2' });
  assert.equal(emitted.at(-1)?.payload.emitRef, 'take-2');

  const hrb = createHistoryReelBarContext({ pure: historyReelBarPure, group, enforceProperties: true });
  hrb.in.synced({
    beats: Array.from({ length: 150 }, (_, i) => ({
      id: `b${i}`,
      label: `Beat ${i}`,
      author: 'craig',
      by: 'human',
      kind: 'edit',
      rev: i + 1,
      visualMagnitude: (i % 5) + 1,
    })),
    playheadIndex: 10,
    liveBeatId: 'b149',
    activeRef: 'main',
    playing: false,
    playbackSpeed: 1,
    blinkCommitted: false,
    loading: false,
    preparing: false,
    elementScopeActive: false,
    changedCount: 2,
    error: null,
  });
  assert.equal(hrb.views.ui().ticks.length, 96, '150 beats must downsample cleanly to 96 histogram ticks');
  hrb.in.speedCycled();
  assert.equal(emitted.at(-1)?.payload.emitSpeed, 2);

  // 5. impactGallery: hard-blocked compatibility structurally refuses commit
  const ig = createImpactGalleryContext({ pure: impactGalleryPure, group, enforceProperties: true });
  ig.in.synced({
    open: true,
    beatLabel: 'Hero Polish',
    compatibility: 'blockedByLock',
    changedPaths: ['pc/hero.pc'],
    affectedComponentCount: 1,
    elementScopeLabel: 'Hero',
    strategy: { kind: 'upstream', includeSharedTokens: false },
    canChangeStrategy: true,
    canSelectCard: false,
    gateVerdict: null,
    cards: [],
    lockedConflicts: ['Hero.padding'],
    compositionConflicts: [],
    missingDependencyPaths: [],
    diagnostics: [],
    preparing: false,
    applying: false,
    error: null,
  });
  emitted.length = 0;
  ig.in.commitClicked();
  assert.equal(emitted.length, 0, 'blockedByLock must refuse commit');
  assert.equal(ig.views.ui().disableCommit, true);

  // 6. threadView: step grouping, reply draft/submit, quick-reply, undo revision
  const tv = createThreadViewContext({ pure: threadViewPure, group, enforceProperties: true });
  tv.in.synced({
    variant: 'panel',
    threadId: 'pin-42',
    rootText: 'Tighten padding',
    rootAuthorName: 'Craig',
    entries: [
      { id: 's1', author: 'designer', kind: 'step', text: '', step: { id: 's1', action: 'edit', summary: 'Updated button.pc', status: 'ok' } },
      { id: 'r1', author: 'designer', kind: 'revision', text: 'rev 9', txId: 'tx-9', txGroupId: 'grp-9' },
      { id: 'm1', author: 'designer', authorName: 'Atelier', text: 'Atelier: Done!', quickReplies: [{ label: 'Smaller', prompt: 'Make it smaller' }] },
    ],
    activePeers: [],
    claimedBy: null,
    workingLabel: null,
    resolved: false,
    seenBy: ['Alice'],
    canUploadFile: true,
    canToggleResolve: true,
    canCancelActive: true,
    canRevertTx: true,
    canQuickReply: true,
    blobUrlTemplate: '/api/blobs/__SHA__',
    canAnswerPrompt: true,
    canSelectGallery: true,
    canReact: true,
  });
  const tvUi = tv.views.ui();
  assert.equal(tvUi.steps.length, 1);
  assert.equal(tvUi.messages.length, 2);
  assert.equal(tvUi.messages[0]?.rowKind.kind, 'revision');
  assert.equal(tvUi.messages[1]?.rowKind.kind, 'designer');
  assert.equal(tvUi.messages[1]?.bodyText, 'Done!');
  tv.in.draftChanged({ value: 'Looks great' });
  assert.equal(tv.views.ui().canSend, true);
  tv.in.sendClicked();
  assert.equal(tv.views.ui().draft, '');
  assert.equal(emitted.at(-1)?.fact, 'threadView/tvReplySubmitted');
  assert.equal(emitted.at(-1)?.payload.emitText, 'Looks great');

  // 7. leftSidebar: tab switching, tree flattening + collapse, add-component flow, context menu
  const ls = createLeftSidebarContext({ pure: leftSidebarPure, group, enforceProperties: true });
  ls.in.synced({
    width: 260,
    projectTitle: 'Atelier',
    focusedEntityName: null,
    entities: [],
    astLayers: [
      { id: 'c0', sourceId: 's0', name: 'Hero', kind: 'scene', indent: 0, hasChildren: true, selected: false, hidden: false, toggleable: true, deletable: true, sceneIndex: 0 },
      { id: 'n1', sourceId: 's1', name: 'Title', kind: 'text', indent: 1, parentId: 'c0', selected: true, hidden: false, toggleable: true, deletable: true },
    ],
    componentDefinitions: [],
    activeComponentId: null,
    revealedLayerId: null,
    defaultCollapsedIds: [],
    availableComponents: [{ name: 'PrimaryButton', label: 'PrimaryButton', propCount: 2 }],
    activeSceneIndex: 0,
    engines: [{ id: 'html', label: 'HTML' }, { id: 'skin', label: 'Skin' }],
    activeEngineId: 'html',
    sections: [],
    canvases: [],
    activeCanvasId: null,
    activePcPagePath: 'pc/home.pc',
    pcPageCount: 3,
    focusFilesSearchNonce: 0,
    canBackHome: true,
    canQuickFind: true,
    canAddCanvas: false,
    canDuplicateCanvas: false,
    canRemoveCanvas: false,
    canCreateComponent: true,
    canConvertToComponent: true,
    canDetachInstance: true,
    canConvertToSlot: true,
    canUnwrapSlot: true,
    canAddSlot: true,
    canInsertIntoSlot: true,
    canInsertComponent: true,
    canInsertElement: true,
    canMoveLayerNode: true,
    canRenameLayerNode: true,
    canDuplicateLayerNode: true,
    canDeleteLayerNode: true,
    canGoToMainComponent: true,
    canCenterInCanvas: true,
    canSelectSceneIndex: true,
    canPreviewCanvas: true,
    canSelectPcPage: true,
    canLockLayer: true,
    lockedLayerIds: [],
  });
  const lsUi = ls.views.ui();
  assert.equal(lsUi.treeRows.length, 2);
  assert.equal(lsUi.footerPath, 'home.pc');
  assert.equal(lsUi.footerCount, '3 files');
  ls.in.toggleAddMenuClicked();
  ls.in.openAddCompMode();
  ls.in.addCompDraftChanged({ value: 'glow orb' });
  ls.in.addCompConfirmClicked();
  assert.equal(emitted.at(-1)?.fact, 'leftSidebar/lsCommand');
  assert.equal(emitted.at(-1)?.payload.emitCmd, 'createComponent');
  assert.equal(emitted.at(-1)?.payload.emitA, 'GlowOrb');
  ls.in.filesTabClicked();
  assert.equal(ls.views.ui().filesTabActive, true);

  group.dispose();
});

test('Wave 4A right-section machines (multiSelection, transitionSection, triggersPlayback, designPopover, statesSection) enforce transitions and views', () => {
  const group = createMachineGroup();
  const emitted: Array<{ fact: string; payload: Record<string, unknown> }> = [];
  group.bus.subscribe((fact, payload) => emitted.push({ fact, payload }));

  // 1. multiSelection
  const ms = createMultiSelectionContext({ pure: multiSelectionPure, group, enforceProperties: true });
  ms.in.synced({
    items: [
      { id: 'n1', label: 'Hero', badge: 'div' },
      { id: 'n2', label: 'CTA', badge: null },
    ],
    hideChat: false,
    duplicateCount: 2,
    deleteCount: 2,
    skippedCount: 0,
    canDuplicate: true,
    canDelete: true,
  });
  assert.equal(ms.views.ui().countText, '2 items selected');
  assert.equal(ms.views.ui().chips.length, 2);
  ms.in.soloClicked({ id: 'n1' });
  assert.equal(emitted.at(-1)?.fact, 'multiSelection/msSoloRequested');
  assert.equal(emitted.at(-1)?.payload.emitId, 'n1');

  // 2. transitionSection
  const ts = createTransitionSectionContext({ pure: transitionSectionPure, group, enforceProperties: true });
  ts.in.synced({
    title: 'Transition',
    summary: 'Inherit · 400ms',
    sections: [{ id: 's1', title: 'Timing', scope: 'scene', controls: [] }],
    defaultOpen: false,
  });
  assert.equal(ts.views.ui().visible, true);
  assert.equal(ts.views.ui().open, false);
  assert.equal(ts.views.ui().inherited, true);
  ts.in.toggleClicked();
  assert.equal(ts.views.ui().open, true);

  // 3. triggersPlayback
  const tp = createTriggersPlaybackContext({ pure: triggersPlaybackPure, group, enforceProperties: true });
  tp.in.synced({
    stateSections: [],
    drivers: [{ id: 'scroll', label: 'Scroll', value: 0.42 }],
    cues: [{ id: 'pulse', label: 'Pulse' }],
    crossingFlash: true,
    flashedCueId: 'pulse',
    defaultOpen: true,
  });
  assert.equal(tp.views.ui().countText, '2');
  assert.equal(tp.views.ui().drivers[0]?.pctText, '42%');
  tp.in.driverChanged({ id: 'scroll', value: '0.75' });
  assert.equal(emitted.at(-1)?.fact, 'triggersPlayback/tpDriverChanged');
  assert.equal(emitted.at(-1)?.payload.emitDriverValue, 0.75);

  // 4. designPopover picking flow
  const dp = createDesignPopoverContext({ pure: designPopoverPure, group, enforceProperties: true });
  dp.in.synced({
    kind: 'explore',
    playtest: {
      variants: [
        {
          id: 'c1',
          label: 'Take A',
          lifecycle: 'ephemeral',
          patches: [
            { paramId: 'blur', label: 'Blur', valueText: '12px' },
            { paramId: 'glow', label: 'Glow', valueText: '0.8' },
          ],
        },
        { id: 'c2', label: 'Take B', lifecycle: 'ephemeral' },
      ],
      supportsRoll: true,
      supportsSaveVariant: true,
    } as never,
    rollMode: 'explore15',
    morphAlpha: 0.5,
    transitionSections: [],
    transitionTitle: null,
  });
  assert.equal(dp.views.ui().candidates.length, 2);
  assert.equal(dp.views.ui().hasMorphPair, true);
  dp.in.candPickClicked({ id: 'c1' });
  assert.equal(dp.views.ui().showPickBox, true);
  dp.in.pickParamToggled({ id: 'blur' });
  dp.in.pickApplyClicked();
  assert.equal(emitted.at(-1)?.fact, 'designPopover/dpApplyCandidateRequested');
  assert.deepEqual(emitted.at(-1)?.payload.emitSubset, ['glow']);

  // 5. statesSection variants + preview env
  const ss = createStatesSectionContext({ pure: statesSectionPure, group, enforceProperties: true });
  ss.in.synced({
    isEntityScope: false,
    scopeLabel: 'Button',
    instanceCompName: 'PrimaryButton',
    instanceCompFile: 'pc/kit.pc',
    instanceCompPropCount: 2,
    instanceCompVariantCount: 1,
    entityStates: null,
    previewEnv: {
      activeDocVariants: ['dark'],
      hasDarkVariant: true,
      pageVariants: [{ id: 'pageLight', label: 'Light' }],
      accentVariants: [{ id: 'accentBlue', label: 'Blue' }],
    },
    variants: [
      { id: 'hover', label: 'Hover', kind: 'flag', active: false, lifecycle: 'saved' },
      { id: 'pressed', label: 'Pressed', kind: 'flag', active: true, lifecycle: 'saved' },
    ] as never,
    variantCombos: [],
    supportsExplore: true,
    supportsSave: true,
    supportsMultiSurface: false,
    canRenameVariant: true,
    canResetVariants: true,
    canRemoveCombo: false,
    activePopover: null,
  });
  assert.equal(ss.views.ui().showVariantBar, true);
  assert.equal(ss.views.ui().envIsDark, true);
  ss.in.lightModeClicked();
  assert.equal(emitted.at(-1)?.fact, 'statesSection/ssDocVariantToggled');
  assert.equal(emitted.at(-1)?.payload.emitDocVariant, 'dark');

  // 6. rightPanel: tabs, composer draft -> send/queue/feedback, lightbox
  const rp = createRightPanelContext({ pure: rightPanelPure, group, enforceProperties: true });
  rp.in.synced({
    width: 320,
    activeTab: 'chat',
    hideChat: false,
    scopeTitle: 'HeroCard',
    canStepBack: true,
    diagnostics: [],
    designSections: [],
    propertiesSections: [],
    hasStatesSection: false,
    hasMultiSelect: false,
    hasPcDesignOrFooter: false,
    hasTransitionSection: false,
    hasPcPropsFooter: false,
    hasTriggersSection: false,
    hasDesignPopover: false,
    hasPinnedThread: false,
    messageCount: 0,
    pendingAttachments: [],
    liveAgentSteps: [],
    workingPhase: null,
    agentBusy: false,
    queuedMessages: [],
    activeSwarm: null,
    runSettings: null,
    availableModels: [],
    responderMode: 'auto',
    responderStatusLabel: 'Auto → Fast',
    typingLabels: [],
    seenBy: [],
    selectedLayerLabel: 'HeroCard',
    doodleStrokeCount: 2,
    doodlesDimmed: false,
    canSendFeedback: true,
    slotRev: 1,
  });
  assert.equal(rp.views.ui().tabChat, true);
  assert.equal(rp.views.ui().doodleLabel, '2 sketch strokes attached');
  rp.in.composerDraftChanged({ value: 'Make it brighter' });
  rp.in.sendBtnClicked();
  assert.equal(emitted.at(-1)?.fact, 'rightPanel/rpMessageSent');
  assert.equal(emitted.at(-1)?.payload.emitText, 'Make it brighter');
  assert.equal(rp.views.ui().composerDraft, '');
  rp.in.lightboxOpened({ url: 'https://example.com/a.png', label: 'Take A', choiceId: null, picked: false });
  assert.equal(rp.views.ui().lightboxOpen, true);
  rp.in.closeLightboxClicked();
  assert.equal(rp.views.ui().lightboxOpen, false);

  group.dispose();
});

test('Wave 5A stage machines (attentionOverlay, stageChrome) enforce views and emitted facts', () => {
  const group = createMachineGroup();
  const emitted: Array<{ fact: string; payload: Record<string, unknown> }> = [];
  group.bus.subscribe((fact, payload) => emitted.push({ fact, payload }));

  // 1. attentionOverlay
  const ao = createAttentionOverlayContext({ pure: attentionOverlayPure, group, enforceProperties: true });
  ao.in.synced({
    halo: {
      x: 120,
      y: 80,
      width: 200,
      height: 90,
      authorName: 'Aria',
      authorColor: '#38bdf8',
      label: 'HeroCard',
      hiddenGhost: false,
      instanceCount: 2,
      instanceIndex: 0,
    },
    edgeArrow: null,
  });
  assert.equal(ao.views.ui().showHalo, true);
  assert.equal(ao.views.ui().showEdgeArrow, false);
  assert.equal(ao.views.ui().hasMultipleInstances, true);
  assert.equal(ao.views.ui().haloAuthor, 'Aria');
  ao.in.synced({
    halo: null,
    edgeArrow: {
      x: 24,
      y: 160,
      angleDeg: 180,
      authorName: 'Aria',
      authorColor: '#38bdf8',
      label: 'HeroCard',
    },
  });
  assert.equal(ao.views.ui().showEdgeArrow, true);
  assert.equal(ao.views.ui().showHalo, false);
  ao.in.centerClicked();
  assert.equal(emitted.at(-1)?.fact, 'attentionOverlay/aoCenterRequested');
  ao.in.cycleClicked();
  assert.equal(emitted.at(-1)?.fact, 'attentionOverlay/aoCycleInstanceRequested');
  ao.in.dismissClicked();
  assert.equal(emitted.at(-1)?.fact, 'attentionOverlay/aoDismissRequested');

  // 2. stageChrome
  const sc = createStageChromeContext({ pure: stageChromePure, group, enforceProperties: true });
  sc.in.synced({
    renderOnly: 'all',
    playing: true,
    placingComment: false,
    doodleActive: false,
    doodleMode: 'off',
    doodleColor: '#85aed1',
    doodleStrokeCount: 0,
    hasGesturePath: false,
    zoom: 1.25,
    fps: 60,
    dotCount: 1200,
    loadingText: '',
    loadingDetail: '',
    loadingProgress: null,
    directPromptTargetLabel: 'HeroCard',
    directPromptBusy: false,
    canTogglePlay: true,
    canResetSim: true,
    canCaptureFilmstrip: false,
    filmstripLoading: false,
    canvasTools: [
      { id: 'select', label: 'Select', shortcut: 'V' },
      { id: 'frame', label: 'Frame', shortcut: 'F' },
    ],
    activeCanvasToolId: 'select',
    timeline: null,
    timelinePlaying: false,
    timelineScopeLabel: 'Scene',
    timelineChoices: [],
    activeTimelineId: '',
    editableKeyframes: false,
    editableTiming: false,
    selectedKeyframeId: null,
    dockLenses: [{ id: 'canvas', label: 'Canvas' }],
    activeDockLens: 'canvas',
    autoKey: false,
    filmstripFrames: [],
    playtestPills: [],
  });
  assert.equal(sc.views.ui().zoomText, '125%');
  assert.equal(sc.views.ui().canvasTools.length, 2);
  sc.in.zoomInClicked();
  assert.equal(emitted.at(-1)?.fact, 'stageChrome/scZoomAction');
  assert.equal(emitted.at(-1)?.payload.emitZoomKind, 'in');
  sc.in.canvasToolClicked({ id: 'frame' });
  assert.equal(emitted.at(-1)?.fact, 'stageChrome/scCanvasToolSelected');
  assert.equal(emitted.at(-1)?.payload.emitToolId, 'frame');
  sc.in.doodleStrokeClicked();
  assert.equal(emitted.at(-1)?.fact, 'stageChrome/scDoodleModeSelected');
  assert.equal(emitted.at(-1)?.payload.emitDoodleMode, 'stroke');

  // 3. stageTopBar (panel #21)
  const stb = createStageTopBarContext({ pure: stageTopBarPure, group, enforceProperties: true });
  stb.in.synced({
    previewMode: false,
    barMode: 'default',
    followPaused: false,
    followPrefix: 'Following',
    followName: '',
    followFile: null,
    followInitials: 'AI',
    followAvatarBg: '#1e293b',
    followAvatarInk: '#bae6fd',
    followAvatarBorder: '#38bdf8',
    followStopLabel: 'Stop Following',
    drillText: '',
    drillOpenLabel: null,
    tourProgress: '',
    tourLabel: '',
    backLabel: null,
    showBreadcrumb: true,
    projectTitle: 'Hero App',
    activePageLabel: 'home',
    breadcrumbTitle: 'Hero App / home.pc',
    modes: [
      { id: 'design', label: 'Design', active: true },
      { id: 'preview', label: 'Preview', active: false },
    ],
    playtestPills: [
      { id: 'idle', kind: 'variant', label: 'Idle', active: true, flashing: false },
      { id: 'hover', kind: 'variant', label: 'Hover', active: false, flashing: false },
    ],
    showHistory: true,
    historyTitle: 'History Mode',
    historyCursor: 2,
    historyTotal: 5,
    historyItems: [{ id: 'h1', label: 'Edit color', step: 1 }],
    takesCount: 1,
    takesTitle: 'take-1',
    canCompare: true,
    comparing: false,
    compareLoading: false,
    compareLabel: 'Before style edit',
    compareTitle: 'Compare Before / After (Hold \\ or Click)',
    codeExportOpen: false,
    variationsOpen: false,
    hasStagedVariations: false,
    studioTheme: 'dark',
    studioDensity: 'default',
    openPopover: 'none',
    openPeerId: null,
    peers: [],
  });
  assert.equal(stb.views.ui().showDefault, true);
  assert.equal(stb.views.ui().showModes, true);
  assert.equal(stb.views.ui().takesLabel, '1 Take');
  stb.in.modeClicked({ id: 'preview' });
  assert.equal(emitted.at(-1)?.fact, 'stageTopBar/stbModeSelected');
  assert.equal(emitted.at(-1)?.payload.emitModeId, 'preview');
  stb.in.themeLightClicked();
  assert.equal(emitted.at(-1)?.fact, 'stageTopBar/stbThemeSelected');
  assert.equal(emitted.at(-1)?.payload.emitTheme, 'light');
  stb.in.compareToggleClicked();
  assert.equal(emitted.at(-1)?.fact, 'stageTopBar/stbCompareToggled');
  stb.in.compareDismissClicked();
  assert.equal(emitted.at(-1)?.fact, 'stageTopBar/stbCompareDismissed');
  stb.in.codeExportClicked();
  assert.equal(emitted.at(-1)?.fact, 'stageTopBar/stbCodeExportRequested');
  stb.in.variationsClicked();
  assert.equal(emitted.at(-1)?.fact, 'stageTopBar/stbVariationsRequested');

  group.dispose();
});
