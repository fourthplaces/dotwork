import { defineStageContextMenuPure } from './stageContextMenu.gen.ts';

export const stageContextMenuPure = defineStageContextMenuPure({
  flow: {
    ready: {
      synced(_st, ev, data) {
        data.open = ev.open;
        data.menuX = ev.menuX;
        data.menuY = ev.menuY;
        data.entries = ev.entries;
      },
      itemClicked(_st, ev, next, data) {
        data.emitId = ev.id;
        return next.stay();
      },
      closed(_st, _ev, next, data) {
        data.open = false;
        return next.stay();
      },
    },
  },
  views: {
    ui(_st, data) {
      return {
        open: data.open,
        menuX: data.menuX,
        menuY: data.menuY,
        entries: data.open ? data.entries : [],
      };
    },
  },
});
