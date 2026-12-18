import { defineMultiSelectionPure } from './multiSelection.gen.ts';

export const multiSelectionPure = defineMultiSelectionPure({
  flow: {
    active: {
          synced: (_st, ev, data) => {
            data.items = ev.items;
            data.hideChat = ev.hideChat;
            data.duplicateCount = ev.duplicateCount;
            data.deleteCount = ev.deleteCount;
            data.skippedCount = ev.skippedCount;
            data.canDuplicate = ev.canDuplicate;
            data.canDelete = ev.canDelete;
          },
          clearClicked: (_st, _ev, next) => next.stay(),
          soloClicked: (_st, ev, next, data) => {
            data.emitId = ev.id;
            return next.stay();
          },
          removeClicked: (_st, ev, next, data) => {
            data.emitId = ev.id;
            return next.stay();
          },
          askAiClicked: (_st, _ev, next) => next.stay(),
          duplicateClicked: (_st, _ev, next) => next.stay(),
          deleteClicked: (_st, _ev, next) => next.stay(),
    },
  },
  views: {
    ui: (_st, d) => {
      const n = d.items.length;
      const showDuplicate = d.duplicateCount > 0 && d.canDuplicate;
      const showDelete = d.deleteCount > 0 && d.canDelete;
      return {
        countText: `${n} items selected`,
        askAiLabel: `✦ Ask AI about these ${n}`,
        duplicateLabel: `Duplicate (${d.duplicateCount})`,
        deleteLabel: `Delete (${d.deleteCount})`,
        hintText:
          d.skippedCount > 0
            ? `${d.skippedCount} read-only/slot item(s) excluded from batch edits. Click any chip to inspect individually.`
            : 'Shift-click canvas or layers to add/remove. Click a chip to solo-inspect.',
        showAskAi: !d.hideChat,
        showBatchRow: showDuplicate || showDelete,
        showDuplicate,
        showDelete,
        chips: d.items.map((item) => ({
          id: item.id,
          label: item.label,
          badge: item.badge ?? '',
          hasBadge: Boolean(item.badge),
          soloTitle: `Solo select ${item.label}`,
          removeAria: `Remove ${item.label} from selection`,
        })),
      };
    },
  },
});
