// Zero-React Metal controller for the Inline Studio Canvas Prompt Pill
// ("Cmd+J on what you clicked"). Anchors `InlineSelectionPromptView` beside
// any selected layer's bounding box across all Studio engines and routes
// submissions through the canonical `studio.actions.submitMessage` pipeline.

import type { Box } from '@dotwork/stage-protocol';
import { mountInlineSelectionPromptView } from '@dotwork/ui/metal';
import { selectActiveProject, selectNodeDisplayLabel } from '../app/selectors.ts';
import {
  computeInlinePromptAnchor,
  isInlineSelectionPromptEligible,
  resolveCanvasSafeInsets,
  resolveSelectionUnionBox,
} from '../domains/stage/inlinePromptAnchor.ts';
import {
  createInlineSelectionPromptContext,
  type InlineSelectionPromptContextHandle,
} from '../machines/contexts/inlineSelectionPrompt.gen.ts';
import { inlineSelectionPromptPure } from '../machines/contexts/inlineSelectionPrompt.pure.ts';
import type { StudioMountEnv } from './studioBindingsTypes.ts';

type StudioState = ReturnType<StudioMountEnv['studio']['getState']>;

export interface InlineSelectionPromptController {
  sync(st: StudioState, historyActive: boolean): void;
  syncCamera(): void;
  setDragging(dragging: boolean): void;
  dispose(): void;
}

export function createInlineSelectionPromptController(
  hostEl: HTMLElement,
  viewportHost: HTMLElement,
  env: StudioMountEnv,
): InlineSelectionPromptController {
  const { studio, scheduler } = env;
  const ctx: InlineSelectionPromptContextHandle = createInlineSelectionPromptContext({
    pure: inlineSelectionPromptPure,
    group: studio.group,
  });

  let latestSelectionBox: Box | null = null;
  let lastFocusNonce = studio.contexts.studioShell.views.ui().directPromptFocusNonce;
  let lastAnchorKey = '';

  const readViewportDims = (st: StudioState) => ({
    width: viewportHost.clientWidth > 0 ? viewportHost.clientWidth : st.canvas.size.width,
    height: viewportHost.clientHeight > 0 ? viewportHost.clientHeight : st.canvas.size.height,
  });

  const recomputeAnchor = (expanded: boolean) => {
    const st = studio.getState();
    const box = latestSelectionBox;
    if (!box) {
      if (lastAnchorKey !== 'hidden') {
        lastAnchorKey = 'hidden';
        ctx.in.anchorUpdated({ visible: false, anchorX: 0, anchorY: 0 });
      }
      return;
    }
    const dims = readViewportDims(st);
    const insets = resolveCanvasSafeInsets(st);
    const anchor = computeInlinePromptAnchor({
      box,
      transform: st.canvas.transform,
      viewportWidth: dims.width,
      viewportHeight: dims.height,
      expanded,
      safeLeft: insets.safeLeft,
      safeRight: insets.safeRight,
    });
    const nextKey = anchor.visible ? `${anchor.x}:${anchor.y}` : 'hidden';
    if (nextKey !== lastAnchorKey) {
      lastAnchorKey = nextKey;
      ctx.in.anchorUpdated({
        visible: anchor.visible,
        anchorX: anchor.x,
        anchorY: anchor.y,
      });
    }
  };

  const focusInputSoon = () => {
    const tryFocus = () => {
      const input = hostEl.querySelector<HTMLInputElement>(
        '[data-testid="inline-selection-prompt-input"]',
      );
      if (input && !input.disabled) input.focus();
    };
    if (typeof requestAnimationFrame === 'function') {
      requestAnimationFrame(() => requestAnimationFrame(tryFocus));
    } else {
      queueMicrotask(tryFocus);
    }
  };

  const unsubBus = studio.bus.subscribe((fact, payload) => {
    if (fact === 'inlineSelectionPrompt/ispOpened') {
      recomputeAnchor(true);
      focusInputSoon();
    } else if (fact === 'inlineSelectionPrompt/ispDismissed') {
      recomputeAnchor(false);
    } else if (fact === 'inlineSelectionPrompt/ispPromptSubmitted') {
      const text = String((payload ?? {}).emitText ?? '').trim();
      recomputeAnchor(false);
      if (!text) return;
      const st = studio.getState();
      const project = selectActiveProject(st);
      const designerTurn = studio.contexts.designer.views.ui().turn;
      if (!project || designerTurn.status !== 'idle') return;
      studio.contexts.studioShell.in.rightTabSelected({ tab: 'chat' });
      studio.actions.submitMessage({
        projectId: project.id,
        text,
        isRule: false,
        entityId: st.selection.entityId ?? null,
        pinId: null,
        attachments: st.notes.attachments,
      });
    }
  });

  const onKeyDownCapture = (e: KeyboardEvent) => {
    if (e.key === 'Escape' && ctx.views.ui().expanded) {
      e.preventDefault();
      e.stopPropagation();
      ctx.in.dismissed();
    }
  };
  hostEl.addEventListener('keydown', onKeyDownCapture, true);

  const mounted = mountInlineSelectionPromptView(hostEl, ctx, { scheduler });

  const sync = (st: StudioState, historyActive: boolean) => {
    const dims = readViewportDims(st);
    const inlineTextEditing = Boolean(studio.contexts.canvas.views.ui().inlineTextEdit);
    const eligible =
      !env.compare.isComparing() &&
      isInlineSelectionPromptEligible(st, historyActive, dims, inlineTextEditing);
    const box = eligible ? resolveSelectionUnionBox(st) : null;
    latestSelectionBox = box;

    const selectedEntityId = st.selection.entityId;
    const selectedEntityIds = st.selection.entityIds;
    const targetKey = eligible
      ? selectedEntityIds.length > 1
        ? selectedEntityIds.join(',')
        : (selectedEntityId ?? '')
      : '';
    const targetLabel =
      selectedEntityIds.length > 1
        ? `${selectedEntityIds.length} selected`
        : (selectNodeDisplayLabel(st, selectedEntityId) ?? 'Selection');

    const currentExpanded = ctx.views.ui().expanded;
    const insets = resolveCanvasSafeInsets(st);
    const anchor =
      eligible && box
        ? computeInlinePromptAnchor({
            box,
            transform: st.canvas.transform,
            viewportWidth: dims.width,
            viewportHeight: dims.height,
            expanded: currentExpanded,
            safeLeft: insets.safeLeft,
            safeRight: insets.safeRight,
          })
        : { visible: false, x: 0, y: 0, placement: 'below' as const };

    lastAnchorKey = anchor.visible ? `${anchor.x}:${anchor.y}` : 'hidden';

    const designerTurn = studio.contexts.designer.views.ui().turn;
    const shortcutHint = env.isMacPlatform ? '⌘J' : 'Ctrl+J';

    ctx.in.synced({
      eligible: eligible && anchor.visible,
      targetKey,
      targetLabel,
      anchorX: anchor.x,
      anchorY: anchor.y,
      busy: designerTurn.status !== 'idle',
      shortcutHint,
    });

    const nextNonce = studio.contexts.studioShell.views.ui().directPromptFocusNonce;
    if (nextNonce > lastFocusNonce) {
      lastFocusNonce = nextNonce;
      if (eligible && anchor.visible) {
        ctx.in.openRequested();
      }
    }
  };

  return {
    sync,
    syncCamera() {
      if (!latestSelectionBox) return;
      recomputeAnchor(ctx.views.ui().expanded);
    },
    setDragging(dragging: boolean) {
      ctx.in.draggingChanged({ dragging });
    },
    dispose() {
      hostEl.removeEventListener('keydown', onKeyDownCapture, true);
      mounted.destroy();
      unsubBus();
      ctx.dispose();
      hostEl.replaceChildren();
    },
  };
}
