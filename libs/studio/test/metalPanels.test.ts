import assert from 'node:assert/strict';
import test from 'node:test';
import { DEFAULT_AI_STANDARDS } from '@dotwork/ui/models';
import type { QuickFindItem } from '@dotwork/ui';
import { createMachineGroup } from '../src/machines/runtime.ts';
import { createQuickFindContext } from '../src/machines/contexts/quickFind.gen.ts';
import { createQuickFindPure } from '../src/machines/contexts/quickFind.pure.ts';
import { createFilesNavContext } from '../src/machines/contexts/filesNav.gen.ts';
import { filesNavPure } from '../src/machines/contexts/filesNav.pure.ts';
import { studioQuickFindKernel } from '../src/machines/kernels.ts';

test('quickFind.machine is a real 2-state statechart (search | askAi) emitting typed pub facts', () => {
  const group = createMachineGroup();
  const emitted: Array<{ fact: string; payload: Record<string, unknown> }> = [];
  group.bus.subscribe((fact, payload) => emitted.push({ fact, payload }));

  const ctx = createQuickFindContext({
    pure: createQuickFindPure(studioQuickFindKernel),
    kernels: { quickFindKernel: studioQuickFindKernel },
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
      id: 'tok:accent',
      kind: 'token',
      name: 'accent',
      path: 'pc/tokens.pc',
      tokenValue: '#3b82f6',
    },
    {
      id: 'cmd:project-settings',
      kind: 'command',
      name: 'AI Standards · Project Settings',
      path: 'dotwork.toml',
      statusBadge: '⌘,',
      statusActive: true,
      keepOpenOnSelect: true,
    },
  ];

  ctx.in.synced({
    items,
    standards: DEFAULT_AI_STANDARDS,
    tomlSnippet: null,
    saving: false,
    syncedToDisk: false,
    isLightTheme: false,
    canUse: true,
    initialQuery: null,
  });

  // Starts in `search` state with polymorphic rows & live component thumbnail support
  assert.equal(ctx.getSnapshot().flow.state, 'search');
  const list0 = ctx.views.list();
  assert.ok(list0.rows.some((r) => r.kind.kind === 'section'));
  assert.ok(list0.rows.some((r) => r.id === 'comp:Button' && r.active));
  assert.equal(ctx.views.preview().kind.kind, 'component');
  assert.equal(ctx.views.preview().hasPreviewImage, false);

  const dataUrl =
    'data:image/png;base64,iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAYAAAAfFcSJAAAADUlEQVR42mNk+M9QDwADhgGAWjR9awAAAABJRU5ErkJggg==';
  ctx.in.previewImageReady({ id: 'comp:Button', dataUrl });
  assert.equal(ctx.views.preview().hasPreviewImage, true);
  assert.equal(ctx.views.preview().previewImageUrl, dataUrl);

  // ArrowDown moves selection to color token and computes WCAG contrast
  ctx.in.movedNext();
  const prevTok = ctx.views.preview();
  assert.equal(prevTok.kind.kind, 'colorToken');
  assert.equal(prevTok.swatchBg, '#3b82f6');
  assert.match(prevTok.contrastLabel, /:1$/);

  // ArrowDown moves selection to AI Standards interactive pane
  ctx.in.movedNext();
  assert.equal(ctx.views.preview().kind.kind, 'standards');

  // Clicking Strict emits typed pub fact `qfStandardsChanged` & updates TOML live
  ctx.in.selectStrict();
  const stdEv = emitted.find((e) => e.fact === 'quickFind/qfStandardsChanged');
  assert.ok(stdEv);
  assert.equal((stdEv.payload.emitStandards as { posture: string }).posture, 'strict');
  ctx.in.tomlToggled();
  assert.equal(ctx.views.preview().showToml, true);
  assert.match(ctx.views.preview().tomlText, /preset = "strict"/);

  // Tab transitions `search -> askAi` (real statechart state; search-only events rejected!)
  ctx.in.queryChanged({ value: 'Make buttons softer' });
  ctx.in.askAiToggled();
  assert.equal(ctx.getSnapshot().flow.state, 'askAi');
  assert.equal(ctx.canAccept('movedNext'), false);
  assert.equal(ctx.views.ui().aiMode, true);
  assert.equal(ctx.views.preview().kind.kind, 'ai');

  ctx.in.itemActivated({ value: 'Make buttons softer' });
  const aiEv = emitted.find((e) => e.fact === 'quickFind/qfAiPromptSubmitted');
  assert.ok(aiEv);
  assert.equal(aiEv.payload.emitPrompt, 'Make buttons softer');

  ctx.in.closed();
  assert.ok(emitted.some((e) => e.fact === 'quickFind/qfClosed'));
  group.dispose();
});

test('filesNav.machine is a real 4-state statechart (browsing | creating | renaming | confirmingRefactor) with pure depth & pub facts', () => {
  const group = createMachineGroup();
  const emitted: Array<{ fact: string; payload: Record<string, unknown> }> = [];
  group.bus.subscribe((fact, payload) => emitted.push({ fact, payload }));

  const ctx = createFilesNavContext({
    pure: filesNavPure,
    group,
    enforceProperties: true,
  });
  ctx.in.synced({
    entries: [
      { id: 'pc/page.pc', path: 'pc/page.pc', label: 'page.pc', target: 'html', active: true },
      { id: 'pc/kit/button.pc', path: 'pc/kit/button.pc', label: 'button.pc', target: 'html', active: false },
      { id: 'pc/tokens.pc', path: 'pc/tokens.pc', label: 'tokens.pc', target: 'any', active: false },
    ],
    activePath: 'pc/page.pc',
    symbols: [
      { kind: 'component', name: 'PrimaryButton', path: 'pc/kit/button.pc', target: 'html' },
      { kind: 'token', name: 'accent', path: 'pc/tokens.pc' },
    ],
    embedded: true,
    canCreate: true,
    canRename: true,
    canDelete: true,
  });

  // Starts in `browsing`; illegal transitions (create/rename/refactor submits) are structurally rejected!
  assert.equal(ctx.getSnapshot().flow.state, 'browsing');
  assert.equal(ctx.canAccept('newFileSubmitted'), false);
  assert.equal(ctx.canAccept('renameSubmitted'), false);
  assert.equal(ctx.canAccept('confirmRefactorCascade'), false);

  // Pure domain integer `depth` (zero CSS pixel strings in `.machine`)
  const rows0 = ctx.views.tree().rows;
  assert.equal(rows0[0]?.kind.kind, 'folder');
  assert.equal(rows0[0]?.name, 'kit');
  assert.equal(rows0[0]?.depth, 0);
  assert.equal(rows0[1]?.kind.kind, 'file');
  assert.equal(rows0[1]?.depth, 1);

  // Declarative `focusSearchRequested` increments `focusSearchSeq`
  assert.equal(ctx.views.ui().focusSearchSeq, 0);
  ctx.in.focusSearchRequested();
  assert.equal(ctx.views.ui().focusSearchSeq, 1);

  // Collapsing folder hides children cleanly
  ctx.in.toggleFolder({ id: 'dir:kit' });
  assert.equal(ctx.views.tree().rows.some((r) => r.id === 'pc/kit/button.pc'), false);
  ctx.in.toggleFolder({ id: 'dir:kit' });

  // Entering `renaming` state swaps file row to `renaming` arm and blocks unrelated transitions
  ctx.in.startRename({ id: 'pc/kit/button.pc' });
  assert.equal(ctx.getSnapshot().flow.state, 'renaming');
  assert.equal(ctx.canAccept('startCreate'), false);
  const renameRow = ctx.views.tree().rows.find((r) => r.id === 'pc/kit/button.pc');
  assert.equal(renameRow?.kind.kind, 'renaming');

  ctx.in.renameSubmitted({ id: 'pc/kit/button.pc', value: 'kit/cta-button' });
  assert.equal(ctx.getSnapshot().flow.state, 'browsing');
  const renEv = emitted.find((e) => e.fact === 'filesNav/fnRenameRequested');
  assert.ok(renEv);
  assert.equal(renEv.payload.emitTargetPath, 'kit/cta-button.pc');

  // Entering `confirmingRefactor` state shows banner & confirms via typed pub fact
  ctx.in.refactorPreviewResolved({
    kind: 'delete',
    fromFile: 'pc/kit/button.pc',
    toFile: '',
    impactCount: 4,
    affectedFiles: 2,
    error: null,
  });
  assert.equal(ctx.getSnapshot().flow.state, 'confirmingRefactor');
  assert.equal(ctx.views.ui().hasRefactor, true);
  assert.equal(ctx.views.ui().refactorIsDelete, true);
  ctx.in.confirmRefactorCascade();
  assert.equal(ctx.getSnapshot().flow.state, 'browsing');
  assert.equal(ctx.views.ui().hasRefactor, false);
  const confEv = emitted.find((e) => e.fact === 'filesNav/fnRefactorConfirmed');
  assert.ok(confEv);
  assert.equal(confEv.payload.emitDeletePolicy, 'cascadeDelete');

  // Symbol search switches list to `symbol` rows and Enter emits `fnSearchSelected`
  ctx.in.queryChanged({ value: 'Primary' });
  const searchRows = ctx.views.tree().rows;
  assert.equal(searchRows[0]?.kind.kind, 'symbol');
  assert.equal(searchRows[0]?.name, 'PrimaryButton');
  ctx.in.searchActivated({ value: 'Primary' });
  const searchEv = emitted.find((e) => e.fact === 'filesNav/fnSearchSelected');
  assert.ok(searchEv);
  assert.equal(searchEv.payload.emitFocusComponent, 'PrimaryButton');

  group.dispose();
});
