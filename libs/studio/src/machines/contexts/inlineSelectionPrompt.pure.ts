import {
  defineInlineSelectionPromptPure,
  type InlineSelectionPromptFlowData,
} from './inlineSelectionPrompt.gen.ts';

function isShowable(data: InlineSelectionPromptFlowData): boolean {
  return data.eligible && !data.dragging && data.anchorVisible && data.targetKey.length > 0;
}

function isSubmittable(data: InlineSelectionPromptFlowData): boolean {
  return !data.busy && data.draft.trim().length > 0;
}

function isOpenState(state: string): boolean {
  return state === 'open.empty' || state === 'open.ready';
}

function applySynced(
  ev: {
    readonly eligible: boolean;
    readonly targetKey: string;
    readonly targetLabel: string;
    readonly anchorX: number;
    readonly anchorY: number;
    readonly busy: boolean;
    readonly shortcutHint: string;
  },
  data: InlineSelectionPromptFlowData,
): boolean {
  const targetChanged = ev.targetKey !== data.targetKey;
  data.eligible = ev.eligible;
  data.targetKey = ev.targetKey;
  data.targetLabel = ev.targetLabel;
  data.anchorX = ev.anchorX;
  data.anchorY = ev.anchorY;
  data.anchorVisible = ev.eligible;
  data.busy = ev.busy;
  data.shortcutHint = ev.shortcutHint || '⌘J';
  return targetChanged;
}

export const inlineSelectionPromptPure = defineInlineSelectionPromptPure({
  flow: {
    hidden: {
      synced(_st, ev, next, data) {
        applySynced(ev, data);
        return isShowable(data) ? next.pill() : next.hidden();
      },
      anchorUpdated(_st, ev, next, data) {
        data.anchorVisible = ev.visible;
        data.anchorX = ev.anchorX;
        data.anchorY = ev.anchorY;
        return isShowable(data) ? next.pill() : next.hidden();
      },
      draggingChanged(_st, ev, next, data) {
        data.dragging = ev.dragging;
        return isShowable(data) ? next.pill() : next.hidden();
      },
      openRequested(_st, _ev, next, data) {
        return isShowable(data) ? next.open() : next.stay();
      },
    },
    pill: {
      synced(_st, ev, next, data) {
        const targetChanged = applySynced(ev, data);
        if (targetChanged && data.draft.trim().length === 0) {
          data.draft = '';
        }
        return isShowable(data) ? next.pill() : next.hidden();
      },
      anchorUpdated(_st, ev, next, data) {
        data.anchorVisible = ev.visible;
        data.anchorX = ev.anchorX;
        data.anchorY = ev.anchorY;
        return isShowable(data) ? next.pill() : next.hidden();
      },
      draggingChanged(_st, ev, next, data) {
        data.dragging = ev.dragging;
        return isShowable(data) ? next.pill() : next.hidden();
      },
      expandClicked(_st, _ev, next) {
        return next.open();
      },
      openRequested(_st, _ev, next) {
        return next.open();
      },
    },
    open: {
      synced(_st, ev, next, data) {
        const targetChanged = applySynced(ev, data);
        if (!isShowable(data)) return next.hidden();
        if (targetChanged && data.draft.trim().length === 0) {
          data.draft = '';
          return next.pill();
        }
        return isSubmittable(data) ? next['open.ready']() : next['open.empty']();
      },
      anchorUpdated(_st, ev, next, data) {
        data.anchorVisible = ev.visible;
        data.anchorX = ev.anchorX;
        data.anchorY = ev.anchorY;
        return isShowable(data) ? next.stay() : next.hidden();
      },
      draggingChanged(_st, ev, next, data) {
        data.dragging = ev.dragging;
        return isShowable(data) ? next.stay() : next.hidden();
      },
      openRequested(_st, _ev, next) {
        return next.stay();
      },
      dismissed(_st, _ev, next, data) {
        data.draft = '';
        return next.pill();
      },
    },
    'open.empty': {
      draftChanged(_st, ev, next, data) {
        data.draft = ev.value;
        return isSubmittable(data) ? next.ready() : next.empty();
      },
    },
    'open.ready': {
      draftChanged(_st, ev, next, data) {
        data.draft = ev.value;
        return isSubmittable(data) ? next.ready() : next.empty();
      },
      submitted(_st, _ev, next, data) {
        data.emitText = data.draft.trim();
        data.draft = '';
        return next.pill();
      },
      submitClicked(_st, _ev, next, data) {
        data.emitText = data.draft.trim();
        data.draft = '';
        return next.pill();
      },
    },
    properties: {
      'hidden state always hides the inline prompt': (_before, after) =>
        after.flow.state === 'hidden'
          ? !isShowable(after.flowData)
          : isShowable(after.flowData),
      'open state always requires eligible non-dragging target': (_before, after) =>
        !isOpenState(after.flow.state) || isShowable(after.flowData),
    },
  },
  views: {
    ui(st, data) {
      const visible = st.state !== 'hidden';
      const expanded = isOpenState(st.state);
      const label = data.targetLabel.trim() || 'Selection';
      const canSubmit = st.state === 'open.ready';
      return {
        visible,
        expanded,
        busy: data.busy,
        submitDisabled: !canSubmit,
        anchorX: data.anchorX,
        anchorY: data.anchorY,
        targetLabel: label,
        draft: data.draft,
        placeholder: data.busy ? 'AI is working…' : `Direct "${label}"…`,
        shortcutHint: data.shortcutHint,
        pillLabel: data.busy ? 'Working…' : 'Ask AI',
      };
    },
  },
});
