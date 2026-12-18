import assert from 'node:assert/strict';
import test from 'node:test';
import { DEFAULT_AI_STANDARDS } from '@dotwork/ui/models';
import type { QuickFindItem } from '@dotwork/ui';
import { createQuickFindContext } from '../src/machines/contexts/quickFind.gen.ts';
import { createQuickFindPure } from '../src/machines/contexts/quickFind.pure.ts';
import { createFilesNavContext } from '../src/machines/contexts/filesNav.gen.ts';
import { filesNavPure } from '../src/machines/contexts/filesNav.pure.ts';
import { studioQuickFindKernel } from '../src/machines/kernels.ts';

test('quickFind.machine drives polymorphic rows, keyboard nav, contrast swatches, and AI Standards TOML', () => {
  const ctx = createQuickFindContext({
    pure: createQuickFindPure(studioQuickFindKernel),
    kernels: { quickFindKernel: studioQuickFindKernel },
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

  // Initial list renders polymorphic section headers + items
  const list0 = ctx.views.list();
  assert.ok(list0.rows.some((r) => r.kind.kind === 'section'));
  assert.ok(list0.rows.some((r) => r.id === 'comp:Button' && r.active));
  assert.equal(ctx.views.preview().kind.kind, 'component');
  assert.equal(ctx.views.preview().hasPreviewImage, false);

  // Live component preview lease updates thumbnail image cleanly and scopes to matching component id
  const dataUrl = 'data:image/png;base64,iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAYAAAAfFcSJAAAADUlEQVR42mNk+M9QDwADhgGAWjR9awAAAABJRU5ErkJggg==';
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

  // Clicking Strict emits standardsChanged action & updates TOML live
  ctx.in.selectStrict();
  assert.equal(ctx.views.action().kind, 'standardsChanged');
  assert.equal(ctx.views.action().standards?.posture, 'strict');
  ctx.in.tomlToggled();
  assert.equal(ctx.views.preview().showToml, true);
  assert.match(ctx.views.preview().tomlText, /preset = "strict"/);

  // Tab enters AI mode, Enter emits askAi prompt, Esc emits close
  ctx.in.queryChanged({ value: 'Make buttons softer' });
  ctx.in.askAiToggled();
  assert.equal(ctx.views.ui().aiMode, true);
  assert.equal(ctx.views.preview().kind.kind, 'ai');
  ctx.in.itemActivated({ value: 'Make buttons softer' });
  assert.equal(ctx.views.action().kind, 'askAi');
  assert.equal(ctx.views.action().prompt, 'Make buttons softer');

  ctx.in.closed();
  assert.equal(ctx.views.action().kind, 'close');
  ctx.dispose();
});

test('filesNav.machine drives collapsible folder tree, fuzzy symbol search, inline create/rename, and refactor confirmation', () => {
  const ctx = createFilesNavContext({ pure: filesNavPure });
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

  // Tree expands kit folder by default and flattens with depthPx indentation
  const rows0 = ctx.views.tree().rows;
  assert.equal(rows0[0]?.kind.kind, 'folder');
  assert.equal(rows0[0]?.name, 'kit');
  assert.equal(rows0[1]?.kind.kind, 'file');
  assert.equal(rows0[1]?.depthPx, '22px');

  // Collapsing folder hides children cleanly
  ctx.in.toggleFolder({ id: 'dir:kit' });
  const rowsCollapsed = ctx.views.tree().rows;
  assert.equal(rowsCollapsed.some((r) => r.id === 'pc/kit/button.pc'), false);

  // Expanding again + starting inline rename swaps file row to `renaming` polymorphic arm
  ctx.in.toggleFolder({ id: 'dir:kit' });
  ctx.in.startRename({ id: 'pc/kit/button.pc' });
  const renameRow = ctx.views.tree().rows.find((r) => r.id === 'pc/kit/button.pc');
  assert.equal(renameRow?.kind.kind, 'renaming');
  ctx.in.renameSubmitted({ id: 'pc/kit/button.pc', value: 'kit/cta-button' });
  assert.equal(ctx.views.action().kind, 'renameFile');
  assert.equal(ctx.views.action().targetPath, 'kit/cta-button.pc');

  // Refactor preview shows banner & confirms cleanly
  ctx.in.refactorPreviewResolved({
    kind: 'delete',
    fromFile: 'pc/kit/button.pc',
    toFile: '',
    impactCount: 4,
    affectedFiles: 2,
    error: null,
  });
  assert.equal(ctx.views.ui().hasRefactor, true);
  assert.equal(ctx.views.ui().refactorIsDelete, true);
  ctx.in.confirmRefactorCascade();
  assert.equal(ctx.views.ui().hasRefactor, false);
  assert.equal(ctx.views.action().kind, 'deleteFile');
  assert.equal(ctx.views.action().deletePolicy, 'cascadeDelete');

  // Symbol search switches list to `symbol` rows and Enter selects component
  ctx.in.queryChanged({ value: 'Primary' });
  const searchRows = ctx.views.tree().rows;
  assert.equal(searchRows[0]?.kind.kind, 'symbol');
  assert.equal(searchRows[0]?.name, 'PrimaryButton');
  ctx.in.searchActivated({ value: 'Primary' });
  assert.equal(ctx.views.action().kind, 'selectFile');
  assert.equal(ctx.views.action().focusComponent, 'PrimaryButton');

  ctx.dispose();
});
