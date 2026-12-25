import assert from 'node:assert/strict';
import test from 'node:test';
import {
  computeInlinePromptAnchor,
  computeUnionSelectionBox,
  isInlineSelectionPromptEligible,
} from '../src/domains/stage/inlinePromptAnchor.ts';
import { createInlineSelectionPromptContext } from '../src/machines/contexts/inlineSelectionPrompt.gen.ts';
import { inlineSelectionPromptPure } from '../src/machines/contexts/inlineSelectionPrompt.pure.ts';
import { createMachineGroup } from '../src/machines/runtime.ts';
import { createStudioRuntime } from '../src/studio/studioRuntime.ts';

test('computeUnionSelectionBox merges valid boxes and ignores degenerate ones', () => {
  assert.equal(computeUnionSelectionBox([]), null);
  assert.equal(
    computeUnionSelectionBox([{ x: 10, y: 20, width: 0, height: 40 }]),
    null,
  );
  assert.deepEqual(
    computeUnionSelectionBox([
      { x: 100, y: 50, width: 80, height: 40 },
      { x: 40, y: 120, width: 200, height: 60 },
    ]),
    { x: 40, y: 50, width: 200, height: 130 },
  );
});

test('computeInlinePromptAnchor places below, flips above near bottom dock, clamps edges, and hides offscreen', () => {
  // 1. Standard centered placement below selection
  const below = computeInlinePromptAnchor({
    box: { x: 200, y: 150, width: 200, height: 100 },
    transform: { x: 0, y: 0, z: 1 },
    viewportWidth: 1200,
    viewportHeight: 800,
    expanded: false,
  });
  assert.equal(below.visible, true);
  assert.equal(below.placement, 'below');
  assert.equal(below.x, 300 - 76); // centerX=300, compactWidth=152 -> 224
  assert.equal(below.y, 262); // bottom=250 + gap=12

  // 2. Near bottom dock -> flips above selection box (clearing selection badge)
  const above = computeInlinePromptAnchor({
    box: { x: 200, y: 650, width: 200, height: 80 },
    transform: { x: 0, y: 0, z: 1 },
    viewportWidth: 1200,
    viewportHeight: 800,
    expanded: false,
  });
  assert.equal(above.visible, true);
  assert.equal(above.placement, 'above');
  assert.equal(above.y, 650 - 32 - 28);

  // 3. Expanded composer near right edge clamps horizontally inside unobstructed canvas lane (respecting floating sidebars)
  const rightClamped = computeInlinePromptAnchor({
    box: { x: 820, y: 200, width: 140, height: 80 },
    transform: { x: 0, y: 0, z: 1 },
    viewportWidth: 1280,
    viewportHeight: 800,
    expanded: true,
    safeLeft: 306,
    safeRight: 306,
  });
  assert.equal(rightClamped.visible, true);
  assert.equal(rightClamped.x, 1280 - 384 - 306);

  // 3b. Expanded composer near left floating sidebar clamps clear of left panel
  const leftClamped = computeInlinePromptAnchor({
    box: { x: 338, y: 153, width: 190, height: 118 },
    transform: { x: 0, y: 0, z: 1 },
    viewportWidth: 1280,
    viewportHeight: 800,
    expanded: true,
    safeLeft: 306,
    safeRight: 306,
  });
  assert.equal(leftClamped.visible, true);
  assert.equal(leftClamped.x, 306);

  // 4. Zoomed into a huge artboard filling viewport -> clamps safely inside safeTop..safeBottom
  const zoomedIn = computeInlinePromptAnchor({
    box: { x: 0, y: 0, width: 1000, height: 1000 },
    transform: { x: -200, y: -200, z: 2 },
    viewportWidth: 1200,
    viewportHeight: 800,
    expanded: true,
  });
  assert.equal(zoomedIn.visible, true);
  assert.ok(zoomedIn.y >= 64 && zoomedIn.y <= 800 - 88 - 42);

  // 5. Completely panned off-screen -> hidden
  const offscreen = computeInlinePromptAnchor({
    box: { x: 200, y: 200, width: 100, height: 60 },
    transform: { x: 2000, y: 0, z: 1 },
    viewportWidth: 1200,
    viewportHeight: 800,
    expanded: false,
  });
  assert.equal(offscreen.visible, false);
});

test('inlineSelectionPrompt.machine enforces statechart, properties, submit/dismiss/drag, and target switch behavior', () => {
  const group = createMachineGroup();
  const emitted: Array<{ fact: string; payload: Record<string, unknown> }> = [];
  group.bus.subscribe((fact, payload) => emitted.push({ fact, payload }));

  const ctx = createInlineSelectionPromptContext({
    pure: inlineSelectionPromptPure,
    group,
    enforceProperties: true,
  });

  // Initial state is hidden; openRequested when ineligible does NOT open or emit
  assert.equal(ctx.getSnapshot().flow.state, 'hidden');
  assert.equal(ctx.views.ui().visible, false);
  ctx.in.openRequested();
  assert.equal(ctx.getSnapshot().flow.state, 'hidden');
  assert.equal(emitted.length, 0);

  // Selecting an eligible layer transitions hidden -> pill
  ctx.in.synced({
    eligible: true,
    targetKey: 'hero-btn',
    targetLabel: 'HeroButton',
    anchorX: 240,
    anchorY: 310,
    busy: false,
    shortcutHint: '⌘J',
  });
  assert.equal(ctx.getSnapshot().flow.state, 'pill');
  assert.equal(ctx.views.ui().visible, true);
  assert.equal(ctx.views.ui().expanded, false);
  assert.equal(ctx.views.ui().pillLabel, 'Ask AI');

  // Clicking the pill opens composer in open.empty (submitClicked disabled by statechart!) & emits ispOpened
  ctx.in.expandClicked();
  assert.equal(ctx.getSnapshot().flow.state, 'open.empty');
  assert.equal(ctx.canAccept('submitClicked'), false);
  assert.equal(ctx.views.ui().expanded, true);
  assert.equal(ctx.views.ui().placeholder, 'Direct "HeroButton"…');
  assert.equal(ctx.views.ui().submitDisabled, true);
  assert.equal(emitted.at(-1)?.fact, 'inlineSelectionPrompt/ispOpened');

  // Whitespace-only draft remains in open.empty and keeps submitClicked disabled
  const countBeforeEmpty = emitted.length;
  ctx.in.draftChanged({ value: '   ' });
  assert.equal(ctx.getSnapshot().flow.state, 'open.empty');
  assert.equal(ctx.canAccept('submitClicked'), false);
  assert.equal(emitted.length, countBeforeEmpty);

  // Typing a draft transitions to open.ready (enabling submitClicked); Enter submits trimmed text, clears draft, collapses to pill
  ctx.in.draftChanged({ value: '  Make the button softer  ' });
  assert.equal(ctx.getSnapshot().flow.state, 'open.ready');
  assert.equal(ctx.canAccept('submitClicked'), true);
  assert.equal(ctx.views.ui().submitDisabled, false);
  ctx.in.submitted();
  assert.equal(ctx.getSnapshot().flow.state, 'pill');
  assert.equal(ctx.views.ui().draft, '');
  assert.equal(emitted.at(-1)?.fact, 'inlineSelectionPrompt/ispPromptSubmitted');
  assert.equal(emitted.at(-1)?.payload.emitText, 'Make the button softer');

  // Cmd+J (openRequested) opens from pill; busy state moves composer to open.empty (disabling submitClicked)
  ctx.in.openRequested();
  assert.equal(ctx.getSnapshot().flow.state, 'open.empty');
  ctx.in.synced({
    eligible: true,
    targetKey: 'hero-btn',
    targetLabel: 'HeroButton',
    anchorX: 240,
    anchorY: 310,
    busy: true,
    shortcutHint: '⌘J',
  });
  assert.equal(ctx.views.ui().busy, true);
  assert.equal(ctx.views.ui().pillLabel, 'Working…');
  ctx.in.draftChanged({ value: 'Queued edit' });
  assert.equal(ctx.getSnapshot().flow.state, 'open.empty');
  assert.equal(ctx.canAccept('submitClicked'), false);
  assert.equal(ctx.views.ui().submitDisabled, true);

  // Switching target while draft is non-empty and !busy transitions to open.ready and updates target label
  ctx.in.synced({
    eligible: true,
    targetKey: 'card-title',
    targetLabel: 'CardTitle',
    anchorX: 400,
    anchorY: 220,
    busy: false,
    shortcutHint: '⌘J',
  });
  assert.equal(ctx.getSnapshot().flow.state, 'open.ready');
  assert.equal(ctx.canAccept('submitClicked'), true);
  assert.equal(ctx.views.ui().targetLabel, 'CardTitle');
  assert.equal(ctx.views.ui().draft, 'Queued edit');

  // Dismissing collapses to pill, clears draft, and emits ispDismissed
  ctx.in.dismissed();
  assert.equal(ctx.getSnapshot().flow.state, 'pill');
  assert.equal(ctx.views.ui().draft, '');
  assert.equal(emitted.at(-1)?.fact, 'inlineSelectionPrompt/ispDismissed');

  // Switching target when open with empty draft collapses gracefully to pill
  ctx.in.expandClicked();
  assert.equal(ctx.getSnapshot().flow.state, 'open.empty');
  ctx.in.synced({
    eligible: true,
    targetKey: 'footer-cta',
    targetLabel: 'FooterCta',
    anchorX: 500,
    anchorY: 420,
    busy: false,
    shortcutHint: '⌘J',
  });
  assert.equal(ctx.getSnapshot().flow.state, 'pill');

  // Dragging temporarily hides the pill; releasing drag restores it
  ctx.in.draggingChanged({ dragging: true });
  assert.equal(ctx.getSnapshot().flow.state, 'hidden');
  assert.equal(ctx.views.ui().visible, false);
  ctx.in.draggingChanged({ dragging: false });
  assert.equal(ctx.getSnapshot().flow.state, 'pill');
  assert.equal(ctx.views.ui().visible, true);

  // Panning selection offscreen hides; panning back shows at new coordinates
  ctx.in.anchorUpdated({ visible: false, anchorX: 0, anchorY: 0 });
  assert.equal(ctx.getSnapshot().flow.state, 'hidden');
  ctx.in.anchorUpdated({ visible: true, anchorX: 120, anchorY: 180 });
  assert.equal(ctx.getSnapshot().flow.state, 'pill');
  assert.equal(ctx.views.ui().anchorX, 120);
  assert.equal(ctx.views.ui().anchorY, 180);

  ctx.dispose();
});

test('isInlineSelectionPromptEligible respects selection, preview, doodle, comment, modal, history, and viewport visibility', () => {
  const studio = createStudioRuntime({
    autoStartHostEffects: false,
    seed: {
      projects: [
        {
          id: 'proj-inline',
          title: 'Inline Test',
          collectionTitle: 'Test',
          bookId: null,
          sceneIndex: 0,
          defaultLook: 'brushed',
          pipeline: {},
          targetId: 'html',
          surfaceKind: 'dom',
          pcPath: 'pc/main.pc',
        },
      ],
      openProjectId: 'proj-inline',
    },
  });

  // Seed viewport size and a known stage rect for entity `hero`
  studio.contexts.canvas.in.canvasResized({
    width: 1200,
    height: 800,
    fitBox: null,
    preserveLowerZoom: false,
    leftOpen: false,
    rightOpen: false,
    leftWidth: 0,
    rightWidth: 0,
  });
  studio.contexts.stage.in.rectsCaptured({
    rects: { hero: { x: 100, y: 100, width: 240, height: 120 } },
  });

  // Nothing selected -> ineligible
  assert.equal(isInlineSelectionPromptEligible(studio.getState(), false), false);

  // Select `hero` -> eligible!
  studio.actions.selectEntity('hero');
  assert.equal(isInlineSelectionPromptEligible(studio.getState(), false), true);

  // History Reel active -> ineligible
  assert.equal(isInlineSelectionPromptEligible(studio.getState(), true), false);

  // Preview mode -> ineligible
  studio.actions.togglePreview(true);
  assert.equal(isInlineSelectionPromptEligible(studio.getState(), false), false);
  studio.actions.togglePreview(false);
  assert.equal(isInlineSelectionPromptEligible(studio.getState(), false), true);

  // Placing comment pin -> ineligible
  studio.actions.toggleCommentMode();
  assert.equal(isInlineSelectionPromptEligible(studio.getState(), false), false);
  studio.actions.toggleCommentMode();
  assert.equal(isInlineSelectionPromptEligible(studio.getState(), false), true);

  // Doodle mode -> ineligible
  studio.actions.setDoodleMode('stroke');
  assert.equal(isInlineSelectionPromptEligible(studio.getState(), false), false);
  studio.actions.setDoodleMode('off');
  assert.equal(isInlineSelectionPromptEligible(studio.getState(), false), true);

  // Quick Find modal open -> ineligible
  studio.contexts.studioShell.in.quickFindOpened({ initialQuery: '' });
  assert.equal(isInlineSelectionPromptEligible(studio.getState(), false), false);
  studio.contexts.studioShell.in.quickFindClosed();
  assert.equal(isInlineSelectionPromptEligible(studio.getState(), false), true);

  // Panning entity completely off-screen -> ineligible (so Cmd+J falls back to bottom dock)
  studio.contexts.canvas.in.transformSet({ x: 3000, y: 0, z: 1, clampCtx: null });
  assert.equal(isInlineSelectionPromptEligible(studio.getState(), false), false);

  studio.dispose();
});
