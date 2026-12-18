import { defineStageChromePure } from './stageChrome.gen.ts';

const INK_SWATCHES = Object.freeze([
  Object.freeze({ id: '#85aed1', label: 'Slate blue ink' }),
  Object.freeze({ id: '#c2ade0', label: 'Violet ink' }),
  Object.freeze({ id: '#eef2f6', label: 'Chalk ink' }),
  Object.freeze({ id: '#6ec49c', label: 'Mint ink' }),
  Object.freeze({ id: '#d8b577', label: 'Ochre ink' }),
]);

export const stageChromePure = defineStageChromePure({
  flow: {
    active: {
      synced: (_st, ev, data) => {
        data.renderOnly = ev.renderOnly;
        data.playing = ev.playing;
        data.placingComment = ev.placingComment;
        data.doodleActive = ev.doodleActive;
        data.doodleMode = ev.doodleMode;
        data.doodleColor = ev.doodleColor || '#85aed1';
        data.doodleStrokeCount = ev.doodleStrokeCount;
        data.zoom = ev.zoom;
        data.fps = ev.fps;
        data.dotCount = ev.dotCount;
        data.loadingText = ev.loadingText;
        data.loadingDetail = ev.loadingDetail;
        data.directPromptTargetLabel = ev.directPromptTargetLabel ?? null;
        data.directPromptBusy = ev.directPromptBusy;
        data.canTogglePlay = ev.canTogglePlay;
        data.canResetSim = ev.canResetSim;
        data.canvasTools = ev.canvasTools;
        data.activeCanvasToolId = ev.activeCanvasToolId ?? null;
        data.timeline = ev.timeline ?? null;
        data.timelinePlaying = ev.timelinePlaying;
        data.dockLenses = ev.dockLenses;
        data.activeDockLens = ev.activeDockLens ?? null;
        data.autoKey = ev.autoKey;
        data.filmstripFrames = ev.filmstripFrames;
        data.playtestPills = ev.playtestPills;
      },
      lensClicked: (_st, ev, next, data) => {
        data.emitLensId = data.activeDockLens === ev.id ? null : ev.id;
        return next.stay();
      },
      canvasToolClicked: (_st, ev, next, data) => {
        data.emitToolId = ev.id;
        return next.stay();
      },
      inkSwatchClicked: (_st, ev, next, data) => {
        data.emitColor = ev.id;
        return next.stay();
      },
      filmstripClicked: (_st, ev, next, data) => {
        data.emitTimeSecs = ev.timeSecs;
        return next.stay();
      },
      playtestPillClicked: (_st, ev, next, data) => {
        data.emitPillId = ev.id;
        return next.stay();
      },
      directDraftChanged: (_st, ev, data) => {
        data.directDraft = ev.value;
      },
      directSubmitted: (_st, _ev, next, data) => {
        const clean = data.directDraft.trim();
        data.emitText = clean;
        if (clean) data.directDraft = '';
        return next.stay();
      },
      directSubmitClicked: (_st, _ev, next, data) => {
        const clean = data.directDraft.trim();
        data.emitText = clean;
        if (clean) data.directDraft = '';
        return next.stay();
      },
      toggleDoodleClicked: (_st, _ev, next, data) => {
        data.emitDoodleMode = data.doodleMode === 'off' ? 'stroke' : 'off';
        return next.stay();
      },
      toggleCommentClicked: (_st, _ev, next) => next.stay(),
      doodleUndoClicked: (_st, _ev, next) => next.stay(),
      doodleClearClicked: (_st, _ev, next) => next.stay(),
      doodleStrokeClicked: (_st, _ev, next, data) => {
        data.emitDoodleMode = 'stroke';
        return next.stay();
      },
      doodleArrowClicked: (_st, _ev, next, data) => {
        data.emitDoodleMode = 'arrow';
        return next.stay();
      },
      collapseDrawerClicked: (_st, _ev, next, data) => {
        data.emitLensId = null;
        return next.stay();
      },
      timelinePlayClicked: (_st, _ev, next) => next.stay(),
      timelineScrubbed: (_st, ev, next, data) => {
        data.emitTimeSecs = Number.parseFloat(ev.value) || 0;
        return next.stay();
      },
      timelineAutoKeyClicked: (_st, _ev, next) => next.stay(),
      transportPlayClicked: (_st, _ev, next) => next.stay(),
      transportResetClicked: (_st, _ev, next) => next.stay(),
      zoomOutClicked: (_st, _ev, next, data) => {
        data.emitZoomKind = 'out';
        return next.stay();
      },
      zoomResetClicked: (_st, _ev, next, data) => {
        data.emitZoomKind = 'reset';
        return next.stay();
      },
      zoomInClicked: (_st, _ev, next, data) => {
        data.emitZoomKind = 'in';
        return next.stay();
      },
      clearFilmstripClicked: (_st, _ev, next) => next.stay(),
    },
  },
  views: {
    ui: (_st, d) => {
      const showLoader = (d.renderOnly === 'all' || d.renderOnly === 'loader') && d.loadingText.length > 0;
      const showToolbar = d.renderOnly === 'all' || d.renderOnly === 'toolbar';
      const activeLens = d.activeDockLens;
      const tl = d.timeline;
      const curT = tl?.currentTimeSeconds ?? 0;
      const durT = Math.max(0.01, tl?.durationSeconds ?? 1);
      const curColor = (d.doodleColor || '#85aed1').toLowerCase();

      return {
        loadingText: d.loadingText,
        loadingDetail: d.loadingDetail,
        zoomText: `${Math.round(d.zoom * 100)}%`,
        directDraft: d.directDraft,
        directPlaceholder: d.directPromptTargetLabel
          ? `Edit ${d.directPromptTargetLabel}…`
          : 'Ask AI to edit or refine…',
        playBtnText: d.playing ? '❚❚' : '▶',
        timelinePlayText: d.timelinePlaying ? '❚❚' : '▶',
        timelineReadout: `${curT.toFixed(2)}s / ${durT.toFixed(2)}s`,
        timelineTimeStr: String(curT),
        timelineDurationStr: String(durT),
        telemetryText: d.fps > 0 ? `${d.fps} fps` : '',

        showLoader,
        showToolbar,
        showFilmstrip: d.filmstripFrames.length > 0,
        showPlaytestPills: d.playtestPills.length >= 2,
        showPinModePill: d.placingComment && activeLens !== 'direct',
        showDirectDrawer: activeLens === 'direct',
        showDoodleTools: d.doodleActive || d.doodleMode !== 'off' || d.doodleStrokeCount > 0,
        doodleActive: d.doodleActive || d.doodleMode !== 'off',
        doodleStrokeActive: d.doodleMode === 'stroke',
        doodleArrowActive: d.doodleMode === 'arrow',
        hasDoodleStrokes: d.doodleStrokeCount > 0,
        placingComment: d.placingComment,
        directBusy: d.directPromptBusy,
        showTimelineDrawer: activeLens === 'animate' && Boolean(tl),
        showCanvasDrawer: activeLens === 'canvas' && d.canvasTools.length > 0,
        showTransportPlay: d.canTogglePlay,
        showTransportReset: d.canResetSim,
        showTelemetry: d.fps > 0,
        autoKeyActive: d.autoKey,

        doodleColorSig: curColor,
        lenses: d.dockLenses.map((lens) => {
          const isDirect = lens.id === 'direct';
          const badge = isDirect && d.doodleStrokeCount > 0 ? String(d.doodleStrokeCount) : '';
          return {
            id: lens.id,
            label: lens.label,
            testId: isDirect ? 'stage-direct-toggle' : `dock-lens-${lens.id}`,
            badgeText: badge,
            badgeTestId: isDirect ? 'stage-doodle-badge' : `dock-lens-dot-${lens.id}`,
            active: activeLens === lens.id,
            hasBadge: badge.length > 0,
          };
        }),
        canvasTools: d.canvasTools.map((t) => ({
          id: t.id,
          label: t.label,
          titleText: t.shortcut ? `${t.label} (${t.shortcut})` : t.label,
          testId: `canvas-tool-${t.id}`,
          active: d.activeCanvasToolId === t.id,
        })),
        inkSwatches: INK_SWATCHES.map((sw) => ({
          id: sw.id,
          label: sw.label,
          bgColor: sw.id,
          selected: curColor === sw.id.toLowerCase(),
        })),
        filmstripFrames: d.filmstripFrames.map((f, idx) => ({
          id: `${idx}:${f.time}`,
          timeText: `${f.time.toFixed(1)}s`,
          url: f.url,
          timeSecs: f.time,
        })),
        playtestPills: d.playtestPills.map((p) => ({
          id: p.id,
          label: p.label,
          active: Boolean(p.active),
        })),
      };
    },
  },
});
