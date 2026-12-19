import { definePreviewHudPure, type PreviewHudFlowData } from './previewHud.gen.ts';

function applySynced(
  ev: {
    readonly projectTitle: string;
    readonly canvases: ReadonlyArray<{ readonly id: string; readonly label: string; readonly sceneIndex: number }>;
    readonly activeSceneIndex: number;
    readonly viewport: 'fill' | '16:9' | 'desktop' | 'mobile';
    readonly placingComment: boolean;
    readonly canComment: boolean;
    readonly canRestart: boolean;
  },
  data: PreviewHudFlowData,
): void {
  data.projectTitle = ev.projectTitle;
  data.canvases = ev.canvases;
  data.activeSceneIndex = ev.activeSceneIndex;
  data.viewport = ev.viewport;
  data.placingComment = ev.placingComment;
  data.canComment = ev.canComment;
  data.canRestart = ev.canRestart;
}

function stepCanvas(data: PreviewHudFlowData, delta: -1 | 1): number {
  const count = data.canvases.length;
  if (count <= 1) return data.activeSceneIndex;
  const cur = Math.max(0, Math.min(count - 1, data.activeSceneIndex));
  const nextIdx = (cur + delta + count) % count;
  return data.canvases[nextIdx]?.sceneIndex ?? data.activeSceneIndex;
}

export const previewHudPure = definePreviewHudPure({
  flow: {
    active: {
      synced(_st, ev, data) {
        applySynced(ev, data);
      },
      pointerActivity(_st, _ev, next) {
        return next.active();
      },
      'after:2800ms'(_st, _ev, next, data) {
        return data.placingComment ? next.active() : next.dimmed();
      },
      prevCanvasClicked(_st, _ev, next, data) {
        data.emitSceneIndex = stepCanvas(data, -1);
        return next.active();
      },
      nextCanvasClicked(_st, _ev, next, data) {
        data.emitSceneIndex = stepCanvas(data, 1);
        return next.active();
      },
      menuToggled(_st, _ev, next, data) {
        return data.canvases.length > 1 ? next.menuOpen() : next.active();
      },
      menuDismissed() {},
      vpFillSelected(_st, _ev, next, data) {
        data.emitViewport = 'fill';
        return next.active();
      },
      vpWideSelected(_st, _ev, next, data) {
        data.emitViewport = '16:9';
        return next.active();
      },
      vpMobileSelected(_st, _ev, next, data) {
        data.emitViewport = 'mobile';
        return next.active();
      },
      commentClicked(_st, _ev, next) {
        return next.active();
      },
      restartClicked(_st, _ev, next) {
        return next.active();
      },
      exitClicked(_st, _ev, next) {
        return next.active();
      },
    },
    dimmed: {
      synced(_st, ev, next, data) {
        applySynced(ev, data);
        return ev.placingComment ? next.active() : next.dimmed();
      },
      pointerActivity(_st, _ev, next) {
        return next.active();
      },
      prevCanvasClicked(_st, _ev, next, data) {
        data.emitSceneIndex = stepCanvas(data, -1);
        return next.active();
      },
      nextCanvasClicked(_st, _ev, next, data) {
        data.emitSceneIndex = stepCanvas(data, 1);
        return next.active();
      },
      menuToggled(_st, _ev, next, data) {
        return data.canvases.length > 1 ? next.menuOpen() : next.active();
      },
      menuDismissed(_st, _ev, next) {
        return next.active();
      },
      vpFillSelected(_st, _ev, next, data) {
        data.emitViewport = 'fill';
        return next.active();
      },
      vpWideSelected(_st, _ev, next, data) {
        data.emitViewport = '16:9';
        return next.active();
      },
      vpMobileSelected(_st, _ev, next, data) {
        data.emitViewport = 'mobile';
        return next.active();
      },
      commentClicked(_st, _ev, next) {
        return next.active();
      },
      restartClicked(_st, _ev, next) {
        return next.active();
      },
      exitClicked(_st, _ev, next) {
        return next.active();
      },
    },
    menuOpen: {
      synced(_st, ev, next, data) {
        applySynced(ev, data);
        return ev.canvases.length > 1 ? next.menuOpen() : next.active();
      },
      pointerActivity() {},
      prevCanvasClicked(_st, _ev, next, data) {
        data.emitSceneIndex = stepCanvas(data, -1);
        return next.active();
      },
      nextCanvasClicked(_st, _ev, next, data) {
        data.emitSceneIndex = stepCanvas(data, 1);
        return next.active();
      },
      menuToggled(_st, _ev, next) {
        return next.active();
      },
      menuDismissed(_st, _ev, next) {
        return next.active();
      },
      canvasOptionSelected(_st, ev, next, data) {
        const found = data.canvases.find((c) => c.id === ev.id);
        data.emitSceneIndex = found ? found.sceneIndex : data.activeSceneIndex;
        return next.active();
      },
      vpFillSelected(_st, _ev, next, data) {
        data.emitViewport = 'fill';
        return next.active();
      },
      vpWideSelected(_st, _ev, next, data) {
        data.emitViewport = '16:9';
        return next.active();
      },
      vpMobileSelected(_st, _ev, next, data) {
        data.emitViewport = 'mobile';
        return next.active();
      },
      commentClicked(_st, _ev, next) {
        return next.active();
      },
      restartClicked(_st, _ev, next) {
        return next.active();
      },
      exitClicked(_st, _ev, next) {
        return next.active();
      },
    },
  },
  views: {
    ui(st, data) {
      const count = data.canvases.length;
      const curIdx = count > 0 ? Math.max(0, Math.min(count - 1, data.activeSceneIndex)) : 0;
      const current = count > 0 ? data.canvases[curIdx] ?? null : null;
      const menuOpen = st.state === 'menuOpen' && count > 1;
      return {
        currentLabel: current?.label ?? data.projectTitle,
        indexBadge: `${curIdx + 1}/${count}`,
        dimmed: st.state === 'dimmed' && !data.placingComment,
        hasCanvases: count > 0,
        hasMultipleCanvases: count > 1,
        menuOpen,
        vpFill: data.viewport === 'fill',
        vpWide: data.viewport === '16:9',
        vpMobile: data.viewport === 'mobile',
        showComment: data.canComment,
        placingComment: data.placingComment,
        showRestart: data.canRestart,
        canvasOptions: menuOpen
          ? data.canvases.map((c, idx) => ({
              id: c.id,
              indexLabel: String(idx + 1),
              label: c.label,
              active: idx === curIdx,
            }))
          : [],
      };
    },
  },
});
