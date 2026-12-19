import { defineStageChromePure } from './stageChrome.gen.ts';

const INK_SWATCHES = Object.freeze([
  Object.freeze({ id: '#85aed1', label: 'Slate blue ink' }),
  Object.freeze({ id: '#c2ade0', label: 'Violet ink' }),
  Object.freeze({ id: '#eef2f6', label: 'Chalk ink' }),
  Object.freeze({ id: '#6ec49c', label: 'Mint ink' }),
  Object.freeze({ id: '#d8b577', label: 'Ochre ink' }),
]);

function resolveToolIconKey(icon?: string | null, id?: string): string {
  const raw = (icon ?? id ?? '').toLowerCase();
  if (raw === 'select' || raw === 'pointer' || raw === 'cursor') return 'select';
  if (raw === 'frame' || raw === 'artboard') return 'frame';
  if (raw === 'card') return 'card';
  if (raw === 'row' || raw === 'stack' || raw === 'columns') return 'row';
  if (raw === 'box' || raw === 'rect' || raw === 'container') return 'box';
  if (raw === 'text' || raw === 'type') return 'text';
  if (raw === 'image' || raw === 'photo') return 'image';
  if (raw === 'icon' || raw === 'symbol' || raw === 'star') return 'symbol';
  if (raw === 'brush' || raw === 'paint') return 'brush';
  if (raw === 'flow' || raw === 'wind' || raw === 'stream') return 'flow';
  if (raw === 'emitter' || raw === 'particles' || raw === 'spark') return 'particles';
  if (raw === 'hand' || raw === 'pan') return 'hand';
  if (raw === 'roll' || raw === 'dice' || raw === 'random') return 'dice';
  if (raw === 'shape' || raw === 'polygon') return 'shape';
  if (raw === 'pen' || raw === 'path' || raw === 'vector') return 'pen';
  return 'default';
}

function resolveDirectSubmission(draft: string, doodleCount: number, hasGesturePath: boolean): string {
  const trimmed = draft.trim();
  if (trimmed) return trimmed;
  if (doodleCount > 0) {
    return hasGesturePath
      ? 'Follow the motion arrows sketched on the canvas.'
      : 'Apply the sketch annotations drawn on the canvas.';
  }
  return '';
}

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
        data.hasGesturePath = ev.hasGesturePath;
        data.zoom = ev.zoom;
        data.fps = ev.fps;
        data.dotCount = ev.dotCount;
        data.loadingText = ev.loadingText;
        data.loadingDetail = ev.loadingDetail;
        data.loadingProgress = ev.loadingProgress ?? null;
        data.directPromptTargetLabel = ev.directPromptTargetLabel ?? null;
        data.directPromptBusy = ev.directPromptBusy;
        data.canTogglePlay = ev.canTogglePlay;
        data.canResetSim = ev.canResetSim;
        data.canCaptureFilmstrip = ev.canCaptureFilmstrip;
        data.filmstripLoading = ev.filmstripLoading;
        data.canvasTools = ev.canvasTools;
        data.activeCanvasToolId = ev.activeCanvasToolId ?? null;
        data.timeline = ev.timeline ?? null;
        data.timelinePlaying = ev.timelinePlaying;
        data.timelineScopeLabel = ev.timelineScopeLabel || 'Scene';
        data.timelineChoices = ev.timelineChoices;
        data.activeTimelineId = ev.activeTimelineId;
        data.editableKeyframes = ev.editableKeyframes;
        data.editableTiming = ev.editableTiming;
        data.selectedKeyframeId = ev.selectedKeyframeId ?? null;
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
      filmstripHovered: (_st, ev, next, data) => {
        data.emitTimeSecs = ev.timeSecs;
        return next.stay();
      },
      playtestPillClicked: (_st, ev, next, data) => {
        data.emitPillId = ev.id;
        return next.stay();
      },
      timelineMarkerClicked: (_st, ev, next, data) => {
        data.emitMarkerId = ev.id;
        data.emitTimeSecs = ev.timeSecs;
        return next.stay();
      },
      timelineKeyframeClicked: (_st, ev, next, data) => {
        data.emitKeyframeId = ev.id;
        data.emitNodeId = ev.nodeId;
        data.emitTimeSecs = ev.timeSecs;
        return next.stay();
      },
      directDraftChanged: (_st, ev, data) => {
        data.directDraft = ev.value;
      },
      directSubmitted: (_st, _ev, next, data) => {
        const text = resolveDirectSubmission(
          data.directDraft,
          data.doodleStrokeCount,
          data.hasGesturePath,
        );
        data.emitText = data.directPromptBusy ? '' : text;
        if (data.emitText) data.directDraft = '';
        return next.stay();
      },
      directSubmitClicked: (_st, _ev, next, data) => {
        const text = resolveDirectSubmission(
          data.directDraft,
          data.doodleStrokeCount,
          data.hasGesturePath,
        );
        data.emitText = data.directPromptBusy ? '' : text;
        if (data.emitText) data.directDraft = '';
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
        data.emitMarkerId = null;
        data.emitTimeSecs = Number.parseFloat(ev.value) || 0;
        return next.stay();
      },
      timelineAutoKeyClicked: (_st, _ev, next) => next.stay(),
      timelineChoiceSelected: (_st, ev, next, data) => {
        data.emitTimelineId = ev.value;
        return next.stay();
      },
      timelineLoopCycled: (_st, _ev, next, data) => {
        const cur = data.timeline?.loopMode ?? 'loop';
        data.emitLoopMode = cur === 'loop' ? 'pingpong' : cur === 'pingpong' ? 'once' : 'loop';
        return next.stay();
      },
      timelineKeyframeToggled: (_st, _ev, next, data) => {
        const tl = data.timeline;
        const curT = tl?.currentTimeSeconds ?? 0;
        const existing = (tl?.keyframes ?? []).find(
          (kf) => Math.abs(kf.timeSeconds - curT) < 0.025,
        );
        data.emitHasKeyframe = Boolean(existing);
        data.emitKeyframeId = existing?.id ?? null;
        data.emitTimeSecs = curT;
        return next.stay();
      },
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
      refreshFilmstripClicked: (_st, _ev, next) => next.stay(),
      clearFilmstripClicked: (_st, _ev, next) => next.stay(),
    },
  },
  views: {
    ui: (_st, d) => {
      const showLoader =
        (d.renderOnly === 'all' || d.renderOnly === 'loader') && d.loadingText.length > 0;
      const showToolbar = d.renderOnly === 'all' || d.renderOnly === 'toolbar';
      const activeLens = d.activeDockLens;
      const tl = d.timeline;
      const curT = tl?.currentTimeSeconds ?? 0;
      const durT = Math.max(0.01, tl?.durationSeconds ?? 1);
      const timelinePct = Math.max(0, Math.min(100, (curT / durT) * 100));
      const curColor = (d.doodleColor || '#85aed1').toLowerCase();

      const progressPct =
        typeof d.loadingProgress === 'number' && Number.isFinite(d.loadingProgress)
          ? Math.max(4, Math.min(100, Math.round(d.loadingProgress * 100)))
          : null;

      const dotsLabel =
        d.dotCount >= 1000 ? `${(d.dotCount / 1000).toFixed(1)}k` : String(d.dotCount);
      const telemetryText =
        d.fps > 0
          ? d.dotCount > 0
            ? `${d.fps} fps · ${dotsLabel}`
            : `${d.fps} fps`
          : '';

      const loopMode = tl?.loopMode ?? 'loop';
      const timelineLoopLabel =
        loopMode === 'pingpong' ? 'Bounce' : loopMode === 'once' ? 'Once' : 'Loop';
      const timelineLoopTitle = `Playback mode: ${timelineLoopLabel} (click to cycle)`;

      const fps = tl?.fps && tl.fps > 0 ? tl.fps : 0;
      const timelineFrameReadout =
        fps > 0 ? `f${Math.round(curT * fps)} / ${Math.round(durT * fps)}` : '';

      const rawKeyframes = tl?.keyframes ?? [];
      const dedupedKeyframes: Array<{ id: string; nodeId: string; timeSeconds: number; property?: string }> = [];
      for (const kf of rawKeyframes) {
        if (!dedupedKeyframes.some((ex) => Math.abs(ex.timeSeconds - kf.timeSeconds) < 0.005)) {
          dedupedKeyframes.push(kf);
        }
      }
      const keyframeAtTime = dedupedKeyframes.some((kf) => Math.abs(kf.timeSeconds - curT) < 0.025);

      const hasDirectLens = d.dockLenses.some((l) => l.id === 'direct');
      const hasDoodleStrokes = d.doodleStrokeCount > 0;
      const directPlaceholder = hasDoodleStrokes
        ? d.directPromptTargetLabel
          ? `Annotate your doodle for "${d.directPromptTargetLabel}"…`
          : 'Annotate your doodle…'
        : d.directPromptTargetLabel
          ? `Direct "${d.directPromptTargetLabel}"…`
          : 'Direct this canvas…';

      return {
        loadingText: d.loadingText,
        loadingDetail: d.loadingDetail,
        loadingPctText: progressPct !== null ? `${progressPct}%` : '',
        loadingProgressPct: progressPct ?? 35,
        zoomText: `${Math.round(d.zoom * 100)}%`,
        directDraft: d.directDraft,
        directPlaceholder,
        directTargetText: d.directPromptTargetLabel ?? 'Canvas',
        doodleCountText:
          d.doodleStrokeCount === 1 ? '1 stroke' : `${d.doodleStrokeCount} strokes`,
        directSubmitDisabled:
          d.directPromptBusy || (d.directDraft.trim().length === 0 && !hasDoodleStrokes),
        filmstripRefreshLabel: d.filmstripLoading ? 'Capturing…' : 'Refresh',
        filmstripRefreshDisabled: d.filmstripLoading,
        timelineScopeLabel: d.timelineScopeLabel || 'Scene',
        timelineSelectedId: d.activeTimelineId,
        timelineReadout: `${curT.toFixed(2)}s / ${durT.toFixed(2)}s`,
        timelineFrameReadout,
        timelineTimeStr: String(curT),
        timelineDurationStr: String(durT),
        timelinePct,
        timelineLoopLabel,
        timelineLoopTitle,
        timelineKeyframeLabel: keyframeAtTime ? '◆ Key' : '+ ◆',
        timelineKeyframeTitle: keyframeAtTime
          ? 'Remove keyframe at current time'
          : 'Add keyframe at current time',
        telemetryText,
        directCollapseTestId: activeLens === 'direct' ? 'dock-collapse-btn' : '',
        timelineCollapseTestId: activeLens === 'animate' && Boolean(tl) ? 'dock-collapse-btn' : '',
        canvasCollapseTestId: activeLens === 'canvas' && d.canvasTools.length > 0 ? 'dock-collapse-btn' : '',

        showLoader,
        hasLoadingPct: progressPct !== null,
        hasLoadingProgress: progressPct !== null,
        showToolbar,
        showFilmstrip: d.filmstripFrames.length > 0,
        showFilmstripRefresh: d.canCaptureFilmstrip,
        showPlaytestPills: d.playtestPills.length >= 2,
        showPinModePill: d.placingComment && activeLens !== 'direct',
        showDirectDrawer: activeLens === 'direct',
        hasDirectTarget: Boolean(d.directPromptTargetLabel),
        showDoodleTools: d.doodleActive || d.doodleMode !== 'off' || hasDoodleStrokes,
        doodleActive: d.doodleActive || d.doodleMode !== 'off',
        doodleStrokeActive: d.doodleMode === 'stroke',
        doodleArrowActive: d.doodleMode === 'arrow',
        hasDoodleStrokes,
        placingComment: d.placingComment,
        directBusy: d.directPromptBusy,
        showTimelineDrawer: activeLens === 'animate' && Boolean(tl),
        hasTimelineChoices: d.timelineChoices.length > 1,
        hasTimelineMarkers: (tl?.markers?.length ?? 0) > 0,
        hasTimelineFrames: timelineFrameReadout.length > 0,
        canEditKeyframes: d.editableKeyframes,
        canEditTiming: d.editableTiming,
        hasKeyframeAtTime: keyframeAtTime,
        timelinePlaying: d.timelinePlaying,
        showCanvasDrawer: activeLens === 'canvas' && d.canvasTools.length > 0,
        showTransportPlay: d.canTogglePlay,
        transportPlaying: d.playing,
        showTransportReset: d.canResetSim,
        showFallbackPin: !hasDirectLens,
        showTelemetry: telemetryText.length > 0,
        autoKeyActive: d.autoKey,

        doodleColorSig: curColor,
        lenses: d.dockLenses.map((lens) => {
          const isDirect = lens.id === 'direct';
          const isCanvas = lens.id === 'canvas' || lens.icon === 'canvas';
          const isAnimate = lens.id === 'animate' || lens.icon === 'animate';
          const badge = isDirect && hasDoodleStrokes ? String(d.doodleStrokeCount) : '';
          const isActive = activeLens === lens.id;
          const titleText = isActive
            ? `Collapse ${lens.label} (Esc)`
            : isDirect && d.directPromptTargetLabel
              ? `Direct "${d.directPromptTargetLabel}" with AI (⌘J)`
              : lens.shortcut
                ? `${lens.label} (${lens.shortcut})`
                : lens.label;
          return {
            id: lens.id,
            label: lens.label,
            titleText,
            testId: isDirect ? 'stage-direct-toggle' : `dock-lens-${lens.id}`,
            badgeText: badge,
            badgeTestId: isDirect ? 'stage-doodle-badge' : `dock-lens-dot-${lens.id}`,
            active: isActive,
            isCanvas,
            isAnimate,
            isDirect: !isCanvas && !isAnimate,
            hasDot: Boolean(lens.activeDot) && badge.length === 0,
            hasBadge: badge.length > 0,
          };
        }),
        canvasTools: d.canvasTools.map((t) => {
          const k = resolveToolIconKey(t.icon, t.id);
          return {
            id: t.id,
            label: t.label,
            titleText: t.shortcut ? `${t.label} (${t.shortcut})` : t.label,
            testId: `canvas-tool-${t.id}`,
            active: d.activeCanvasToolId === t.id,
            iconSelect: k === 'select',
            iconFrame: k === 'frame',
            iconCard: k === 'card',
            iconRow: k === 'row',
            iconBox: k === 'box',
            iconText: k === 'text',
            iconImage: k === 'image',
            iconSymbol: k === 'symbol',
            iconBrush: k === 'brush',
            iconFlow: k === 'flow',
            iconParticles: k === 'particles',
            iconHand: k === 'hand',
            iconDice: k === 'dice',
            iconShape: k === 'shape',
            iconPen: k === 'pen',
            iconDefault: k === 'default',
          };
        }),
        inkSwatches: INK_SWATCHES.map((sw) => ({
          id: sw.id,
          label: sw.label,
          bgColor: sw.id,
          selected: curColor === sw.id.toLowerCase(),
        })),
        filmstripFrames: d.filmstripFrames.map((f, idx) => ({
          id: `${idx}:${f.time}`,
          timeText: `${f.time.toFixed(1)}s`,
          titleText: `Seek to ${f.time.toFixed(2)}s`,
          url: f.url,
          timeSecs: f.time,
        })),
        playtestPills: d.playtestPills.map((p) => ({
          id: p.id,
          label: p.label,
          active: Boolean(p.active),
        })),
        timelineChoices: d.timelineChoices,
        timelineMarkers: (tl?.markers ?? []).map((m) => ({
          id: m.id,
          label: m.label,
          titleText: `Jump to ${m.label} (${m.timeSeconds.toFixed(2)}s)`,
          timeSecs: m.timeSeconds,
          active: Math.abs(m.timeSeconds - curT) < 0.04,
        })),
        timelineKeyframes: dedupedKeyframes.map((kf) => ({
          id: kf.id,
          nodeId: kf.nodeId,
          leftPct: Math.max(0, Math.min(100, (kf.timeSeconds / durT) * 100)),
          timeSecs: kf.timeSeconds,
          titleText: `Keyframe at ${kf.timeSeconds.toFixed(2)}s`,
          selected: d.selectedKeyframeId === kf.id,
        })),
      };
    },
  },
});
