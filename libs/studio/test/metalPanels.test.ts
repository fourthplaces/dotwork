import assert from 'node:assert/strict';
import test from 'node:test';
import { DEFAULT_AI_STANDARDS } from '@dotwork/ui/models';
import type { QuickFindItem } from '@dotwork/ui';
import { createMachineGroup } from '../src/machines/runtime.ts';
import { createQuickFindContext } from '../src/machines/contexts/quickFind.gen.ts';
import { createQuickFindPure } from '../src/machines/contexts/quickFind.pure.ts';
import { createFilesNavContext } from '../src/machines/contexts/filesNav.gen.ts';
import { filesNavPure } from '../src/machines/contexts/filesNav.pure.ts';
import { studioQuickFindKernel, type QuickFindKernel } from '../src/machines/kernels.ts';

test('quickFind.machine enforces 2-state statechart, memoized ranking, HSL contrast, preview invalidation, Cmd+,, and Properties tokens', () => {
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

  ctx.in.synced({
    items,
    standards: DEFAULT_AI_STANDARDS,
    tomlSnippet: null,
    saving: false,
    syncedToDisk: false,
    isLightTheme: true,
    canUse: true,
    initialQuery: null,
    previewRevision: 1,
    defaultTargetId: 'html',
  });

  // Ranking memoization: synced + 3 views + 5 hovers + movedNext/Prev MUST call rankItems ONCE!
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

  // Revision-keyed component preview image invalidates cleanly when revision changes
  const prevComp1 = ctx.views.preview();
  assert.equal(prevComp1.kind.kind, 'component');
  assert.equal(prevComp1.hasPreviewImage, false);
  const dataUrl =
    'data:image/png;base64,iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAYAAAAfFcSJAAAADUlEQVR42mNk+M9QDwADhgGAWjR9awAAAABJRU5ErkJggg==';
  ctx.in.previewImageReady({ key: prevComp1.previewKey, dataUrl });
  assert.equal(ctx.views.preview().hasPreviewImage, true);

  ctx.in.synced({
    items,
    standards: DEFAULT_AI_STANDARDS,
    tomlSnippet: null,
    saving: false,
    syncedToDisk: false,
    isLightTheme: true,
    canUse: true,
    initialQuery: null,
    previewRevision: 2,
    defaultTargetId: 'html',
  });
  assert.equal(ctx.views.preview().hasPreviewImage, false, 'stale preview must clear on revision bump');

  // HSL black under light theme MUST pick white foreground and 21.0:1 ratio (never black-on-black AA!)
  ctx.in.hoveredItem({ id: 'tok:blackHsl' });
  const prevHsl = ctx.views.preview();
  assert.equal(prevHsl.kind.kind, 'colorToken');
  assert.equal(prevHsl.swatchFg, '#ffffff');
  assert.equal(prevHsl.contrastLabel, '21.0:1');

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

  // Cmd+, (`settingsShortcutPressed`) jumps straight to AI Standards; Show All override works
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

  // Explicit Enter in `askAi` submits prompt; Cmd+, returns to `search` on AI Standards
  ctx.in.askAiToggled();
  ctx.in.itemActivated({ value: 'Make buttons softer' });
  const aiEv = emitted.find((e) => e.fact === 'quickFind/qfAiPromptSubmitted');
  assert.ok(aiEv);
  assert.equal(aiEv.payload.emitPrompt, 'Make buttons softer');

  ctx.in.settingsShortcutPressed();
  assert.equal(ctx.getSnapshot().flow.state, 'search');
  assert.equal(ctx.views.draft().query, 'AI Standards');

  ctx.in.closed();
  assert.ok(emitted.some((e) => e.fact === 'quickFind/qfClosed'));
  group.dispose();
});

test('filesNav.machine enforces last-file guard, non-confirmable refactorBlocked state, file outlines, and first-ArrowDown search', () => {
  const group = createMachineGroup();
  const emitted: Array<{ fact: string; payload: Record<string, unknown> }> = [];
  group.bus.subscribe((fact, payload) => emitted.push({ fact, payload }));

  const ctx = createFilesNavContext({
    pure: filesNavPure,
    group,
    enforceProperties: true,
  });

  // P0.3a — Single-file workspace MUST disable deletion and refuse `requestDelete`!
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
  const blockedDel = emitted.find((e) => e.fact === 'filesNav/fnDeleteRequested');
  assert.equal(blockedDel?.payload.emitPath, '', 'sole file delete must emit empty no-op path');
  emitted.length = 0;

  // Multi-file workspace enables delete, pure depth, and per-file export outlines
  ctx.in.synced({
    entries: [
      { id: 'pc/page.pc', path: 'pc/page.pc', label: 'page.pc', target: 'html', active: true },
      { id: 'pc/kit/button.pc', path: 'pc/kit/button.pc', label: 'button.pc', target: 'html', active: false },
      { id: 'pc/tokens.pc', path: 'pc/tokens.pc', label: 'tokens.pc', target: 'any', active: false },
    ],
    activePath: 'pc/page.pc',
    symbols: [
      { kind: 'component', name: 'PrimaryButton', path: 'pc/kit/button.pc', target: 'html' },
      { kind: 'component', name: 'PrimaryCard', path: 'pc/kit/button.pc', target: 'html' },
      { kind: 'token', name: 'accent', path: 'pc/tokens.pc' },
    ],
    embedded: true,
    canCreate: true,
    canRename: true,
    canDelete: true,
  });

  assert.equal(ctx.getSnapshot().flow.state, 'browsing');
  assert.equal(ctx.canAccept('newFileSubmitted'), false);
  assert.equal(ctx.canAccept('renameSubmitted'), false);
  assert.equal(ctx.canAccept('confirmRefactorCascade'), false);

  const rows0 = ctx.views.tree().rows;
  assert.equal(rows0[0]?.kind.kind, 'folder');
  assert.equal(rows0[0]?.depth, 0);
  const btnFileRow = rows0.find((r) => r.id === 'pc/kit/button.pc');
  assert.equal(btnFileRow?.depth, 1);
  assert.equal(btnFileRow?.canDelete, true);
  assert.equal(btnFileRow?.hasOutline, true);
  assert.equal(btnFileRow?.outlineExpanded, false);

  // Expanding per-file export outline reveals nested `outline` rows at depth + 1
  ctx.in.toggleFileOutline({ id: 'pc/kit/button.pc' });
  const outlineRows = ctx.views.tree().rows.filter((r) => r.kind.kind === 'outline');
  assert.equal(outlineRows.length, 2);
  assert.equal(outlineRows[0]?.depth, 2);
  ctx.in.selectOutlineSymbol({ id: outlineRows[0]!.id });
  const outlineEv = emitted.find((e) => e.fact === 'filesNav/fnSearchSelected');
  assert.equal(outlineEv?.payload.emitFocusComponent, 'PrimaryButton');
  emitted.length = 0;

  // P0.3b — Failed preview enters `refactorBlocked` where confirm transitions are structurally IMPOSSIBLE!
  ctx.in.refactorPreviewResolved({
    kind: 'delete',
    fromFile: 'pc/kit/button.pc',
    toFile: '',
    impactCount: 0,
    affectedFiles: 0,
    error: 'Cannot delete file with circular import',
  });
  assert.equal(ctx.getSnapshot().flow.state, 'refactorBlocked');
  assert.equal(ctx.views.ui().refactorIsError, true);
  assert.equal(ctx.canAccept('confirmRefactorPrimary'), false);
  assert.equal(ctx.canAccept('confirmRefactorCascade'), false);
  ctx.in.cancelRefactor();
  assert.equal(ctx.getSnapshot().flow.state, 'browsing');

  // P0.2 — Rename submission (`fnRenameRequested`) and confirmation (`fnRefactorConfirmed`) are distinct facts (no loop!)
  ctx.in.startRename({ id: 'pc/kit/button.pc' });
  assert.equal(ctx.getSnapshot().flow.state, 'renaming');
  ctx.in.renameSubmitted({ id: 'pc/kit/button.pc', value: 'kit/cta-button' });
  assert.equal(ctx.getSnapshot().flow.state, 'browsing');
  assert.equal(emitted.find((e) => e.fact === 'filesNav/fnRenameRequested')?.payload.emitTargetPath, 'kit/cta-button.pc');

  ctx.in.refactorPreviewResolved({
    kind: 'rename',
    fromFile: 'pc/kit/button.pc',
    toFile: 'kit/cta-button.pc',
    impactCount: 3,
    affectedFiles: 2,
    error: null,
  });
  assert.equal(ctx.getSnapshot().flow.state, 'confirmingRefactor');
  ctx.in.confirmRefactorPrimary();
  assert.equal(ctx.getSnapshot().flow.state, 'browsing');
  const confEv = emitted.find((e) => e.fact === 'filesNav/fnRefactorConfirmed');
  assert.equal(confEv?.payload.emitRefactorKind, 'rename');
  assert.equal(confEv?.payload.emitTargetPath, 'kit/cta-button.pc');

  // P1.6 — First ArrowDown moves immediately from result 0 -> result 1; selecting clears query; empty search shows accurate copy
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
  assert.equal(ctx.views.tree().rows.length, 0);
  assert.equal(ctx.views.ui().emptyText, 'No matching files or symbols');

  group.dispose();
});
