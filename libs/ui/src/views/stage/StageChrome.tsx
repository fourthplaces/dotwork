import { memo, useCallback, useEffect, useRef, useState, type MutableRefObject, type ReactNode } from 'react';
import type {
  CanvasToolSpec,
  ControlBarLensSpec,
  InspectorTokenSwatch,
  NodeTimelineCapability,
  PlaytestTimelineSnapshot,
  TimelineEditCommand,
} from '@dotwork/stage-protocol';
import {
  IconCanvasTool,
  IconDockLens,
} from '../../primitives/Icons.tsx';
import {
  IconCheck,
  IconClose,
  IconComment,
  IconMinus,
  IconPause,
  IconPencil,
  IconPlay,
  IconPlus,
  IconRepeat,
  IconSend,
  IconTrash,
  IconUndo,
} from '../../studio-ui.dotproj/pc/kit-icons.pc.tsx';
import {
  StageToolBtn,
  StageToolSep,
} from '../../studio-ui.dotproj/pc/stage-chrome.pc.tsx';
import { MetalMount } from '../../primitives/MetalMount.tsx';
import {
  mountColorPickerStandalone,
  type ColorPickerStandaloneCtx,
  type ColorPickerWidgetOptions,
} from '../../widgets/colorPicker.ts';

function DoodleColorPickerMetal(props: { options: ColorPickerWidgetOptions }) {
  const propsRef = useRef(props);
  propsRef.current = props;
  const listenersRef = useRef(new Set<() => void>());
  const ctxRef = useRef<ColorPickerStandaloneCtx | null>(null);
  if (!ctxRef.current) {
    ctxRef.current = {
      getOptions: () => propsRef.current.options,
      subscribe: (fn) => {
        listenersRef.current.add(fn);
        return () => listenersRef.current.delete(fn);
      },
    };
  }
  const sync = useCallback(() => {
    for (const fn of listenersRef.current) fn();
  }, []);
  const mountFn = useCallback(
    (rootEl: Element, ctx: ColorPickerStandaloneCtx) => mountColorPickerStandalone(rootEl, ctx),
    [],
  );
  return <MetalMount ctx={ctxRef.current} mount={mountFn} onSync={sync} />;
}

export type HistoryStepItem = {
  id: string;
  label: string;
  by: 'user' | 'ai';
};

export type StageFilmstripFrame = {
  time: number;
  url: string;
};

export type StagePlaytestPill = {
  id: string;
  label: string;
  kind: 'cue' | 'variant' | 'scene';
  active?: boolean;
  flashing?: boolean;
};

export type StageChromeProps = {
  /** Selectively render only the stage loader overlay, only the bottom toolbar, or both (default). */
  renderOnly?: 'all' | 'loader' | 'toolbar';
  playing: boolean;
  placingComment: boolean;
  doodleActive?: boolean;
  doodleMode?: 'off' | 'stroke' | 'arrow';
  onDoodleModeChange?: (mode: 'off' | 'stroke' | 'arrow') => void;
  doodleColor?: string;
  doodleTokenSwatches?: InspectorTokenSwatch[];
  hasDoodleStrokes?: boolean;
  doodleStrokeCount?: number;
  onDoodleColorChange?: (color: string) => void;
  onUndoDoodle?: () => void;
  onClearDoodles?: () => void;
  sketchingPath?: boolean;
  hasGesturePath?: boolean;
  filmstripFrames?: StageFilmstripFrame[];
  filmstripLoading?: boolean;
  zoom: number;
  fps: number;
  dotCount: number;
  loadingText: string;
  loadingDetail?: string;
  loadingProgress?: number | null;
  history: HistoryStepItem[];
  historyCursor: number;
  canUndoOverride?: boolean;
  canRedoOverride?: boolean;
  onTogglePlay?: () => void;
  onResetSim?: () => void;
  onToggleCommentMode: () => void;
  onToggleSketchPath?: () => void;
  onCaptureFilmstrip?: () => void;
  onScrubFilmstripTime?: (timeSecs: number) => void;
  onClearFilmstrip?: () => void;
  onOpenDoodle: () => void;
  onZoomIn: () => void;
  onZoomOut: () => void;
  onZoomReset: () => void;
  onUndo: () => void;
  onRedo: () => void;
  onScrubHistory: (cursor: number) => void;
  /** Floating one-click state/marker/variant playtest pills (rendered when >= 2 items exist). */
  playtestPills?: StagePlaytestPill[];
  onSelectPlaytestPill?: (pill: StagePlaytestPill) => void;
  /** Target label shown inside the inline Direct AI prompt pill (e.g. selected layer name). */
  directPromptTargetLabel?: string | null;
  directPromptBusy?: boolean;
  directPromptFocusNonce?: number;
  onSubmitDirectPrompt?: (text: string) => void;
  /** Optional declarative canvas drawing/insertion tools provided by the active engine plugin. */
  canvasTools?: readonly CanvasToolSpec[];
  activeCanvasToolId?: string;
  onSelectCanvasTool?: (toolId: string) => void;
  /** Optional scrubbable timeline snapshot (shown when active scope declares timeline capability). */
  timeline?: PlaytestTimelineSnapshot | null;
  timelinePlaying?: boolean;
  onToggleTimelinePlay?: () => void;
  onSeekTimeline?: (timeSeconds: number) => void;
  onSelectTimelineMarker?: (markerId: string, timeSeconds: number) => void;
  /** Capability-gated lenses resolved for the active scope (Document -> Mounted Child -> Selected Node). */
  dockLenses?: readonly ControlBarLensSpec[];
  /** Currently expanded lower control bar lens (`null` = quiet resting pill). */
  activeDockLens?: string | null;
  onSelectDockLens?: (lens: string | null) => void;
  /** Resolved timeline capability for the active node/scope (gates editable keyframe/marker/timing chrome). */
  timelineCapability?: NodeTimelineCapability | null;
  /** Currently selected node ID for scoping per-layer keyframes in the Animation Bar. */
  selectedNodeId?: string | null;
  autoKey?: boolean;
  onToggleAutoKey?: () => void;
  selectedTimelineItem?:
    | { kind: 'keyframe'; scopeId: string; nodeId: string; id: string }
    | { kind: 'marker'; scopeId: string; id: string }
    | null;
  onSelectTimelineItem?: (
    item:
      | { kind: 'keyframe'; scopeId: string; nodeId: string; id: string }
      | { kind: 'marker'; scopeId: string; id: string }
      | null,
  ) => void;
  onTimelineEdit?: (command: TimelineEditCommand) => void;
  /** Switch between multiple named timelines on the active component/scope (e.g. parallel blends). */
  onSelectTimeline?: (timelineId: string) => void;
  /** Optional pre-rendered zoom pill slot so high-frequency zoom readouts stay isolated from StageChrome. */
  zoomControlsSlot?: ReactNode;
  telemetrySlot?: ReactNode;
  /** Optional contextual tray (e.g. AI Variations or live synthesis progress) docked natively inside the bottom bar shell. */
  trayContent?: ReactNode;
};

export function StageZoomGroup(props: {
  zoomPercent: number;
  onZoomIn: () => void;
  onZoomOut: () => void;
  onZoomReset: () => void;
}) {
  return (
    <div className="dw-zoom-group" role="group" aria-label="Zoom">
      <button
        type="button"
        className="dw-zoom-step"
        title="Zoom out (⌘-)"
        data-testid="zoom-out"
        onClick={props.onZoomOut}
      >
        <IconMinus />
      </button>
      <button
        type="button"
        className="dw-zoom-pct"
        title="Reset zoom (⌘0)"
        data-testid="zoom-pct"
        onClick={props.onZoomReset}
      >
        {`${props.zoomPercent}%`}
      </button>
      <button
        type="button"
        className="dw-zoom-step"
        title="Zoom in (⌘+)"
        data-testid="zoom-in"
        onClick={props.onZoomIn}
      >
        <IconPlus />
      </button>
    </div>
  );
}

const DirectPromptMainRow = memo(function DirectPromptMainRow(props: {
  inputRef: MutableRefObject<HTMLInputElement | null>;
  draftRef: MutableRefObject<string>;
  clearDraftRef: MutableRefObject<(() => void) | null>;
  busy?: boolean;
  hasDoodleStrokes?: boolean;
  doodleActive?: boolean;
  doodleColor?: string;
  targetLabel?: string | null;
  onOpenDoodle: () => void;
  onCollapseAndPin: () => void;
  onEscapeClose: () => void;
}) {
  const [directDraft, setDirectDraft] = useState('');
  props.draftRef.current = directDraft;
  props.clearDraftRef.current = () => {
    props.draftRef.current = '';
    setDirectDraft('');
  };

  return (
    <div className="dw-morph-island-main">
      <input
        ref={props.inputRef}
        type="text"
        className="dw-direct-input"
        value={directDraft}
        disabled={props.busy}
        placeholder={
          props.hasDoodleStrokes
            ? props.targetLabel
              ? `Annotate your doodle for "${props.targetLabel}"…`
              : 'Annotate your doodle…'
            : props.targetLabel
              ? `Direct "${props.targetLabel}"…`
              : 'Direct this canvas…'
        }
        aria-label="Direct selection with AI"
        data-testid="stage-direct-input"
        onChange={(e) => {
          props.draftRef.current = e.target.value;
          setDirectDraft(e.target.value);
        }}
        onKeyDown={(e) => {
          if (e.key === 'Escape') {
            e.stopPropagation();
            props.onEscapeClose();
          }
        }}
      />
      <button
        type="button"
        className={`dw-direct-pin-btn${props.doodleActive ? ' dw-direct-pin-btn--active' : ''}`}
        style={props.doodleActive && props.doodleColor ? { color: props.doodleColor } : undefined}
        title={props.doodleActive ? 'Stop sketching' : 'Sketch on canvas for AI'}
        aria-label="Sketch on canvas"
        aria-pressed={Boolean(props.doodleActive)}
        data-testid="stage-direct-doodle-btn"
        onClick={props.onOpenDoodle}
      >
        <IconPencil />
      </button>
      <button
        type="button"
        className="dw-direct-pin-btn"
        title="Drop a spatial pin on canvas (C)"
        aria-label="Drop comment pin"
        data-testid="stage-direct-pin-btn"
        onClick={props.onCollapseAndPin}
      >
        <IconComment />
      </button>
      <button
        type="submit"
        className="dw-direct-send"
        disabled={props.busy || (!directDraft.trim() && !props.hasDoodleStrokes)}
        title="Send to AI Designer (Enter)"
        data-testid="stage-direct-submit"
      >
        {props.busy ? '…' : <IconSend size="xs" />}
      </button>
    </div>
  );
});

function StageChromeInner(props: StageChromeProps) {
  const [elapsedSec, setElapsedSec] = useState(0);
  const [localDockLens, setLocalDockLens] = useState<string | null>(null);
  const directDraftRef = useRef('');
  const clearDirectDraftRef = useRef<(() => void) | null>(null);
  const directInputRef = useRef<HTMLInputElement | null>(null);
  const lastFocusNonceRef = useRef(props.directPromptFocusNonce ?? 0);
  const prevDoodleCountRef = useRef(props.doodleStrokeCount ?? 0);
  const timelineDur = props.timeline?.durationSeconds ?? 0;
  const activeTimelineTime = props.timeline?.currentTimeSeconds ?? 0;

  const isControlledDock = props.onSelectDockLens !== undefined;
  const rawActiveLens = isControlledDock ? (props.activeDockLens ?? null) : localDockLens;
  const setDockLens = (next: string | null) => {
    if (isControlledDock) {
      props.onSelectDockLens?.(next);
    } else {
      setLocalDockLens(next);
    }
  };

  // Derive fallback lenses when StageChrome is rendered standalone without pre-resolved `dockLenses`.
  const effectiveLenses: ControlBarLensSpec[] = (() => {
    if (props.dockLenses) return [...props.dockLenses];
    const fallback: ControlBarLensSpec[] = [];
    if (props.canvasTools && props.canvasTools.length > 1 && props.onSelectCanvasTool) {
      fallback.push({
        id: 'canvas',
        label: 'Canvas tools',
        icon: 'canvas',
        activeDot: Boolean(props.activeCanvasToolId && props.activeCanvasToolId !== 'select'),
      });
    }
    if (props.timeline && props.onSeekTimeline && timelineDur > 0) {
      fallback.push({
        id: 'animate',
        label: props.timelineCapability?.editableKeyframes ? 'Animate' : 'Timeline',
        icon: 'animate',
        activeDot: Boolean(props.timelinePlaying || props.autoKey),
      });
    }
    if (props.onSubmitDirectPrompt) {
      fallback.push({
        id: 'direct',
        label: 'Direct with AI',
        icon: 'direct',
        shortcut: '⌘J',
        badgeCount: (props.doodleStrokeCount ?? 0) > 0 ? props.doodleStrokeCount : undefined,
        activeDot: (props.doodleStrokeCount ?? 0) > 0,
      });
    }
    return fallback;
  })();

  const activeLens = (() => {
    if (props.placingComment) return 'pin';
    if (props.doodleActive && props.onSubmitDirectPrompt) return 'direct';
    if (!rawActiveLens) return null;
    if (rawActiveLens === 'direct' && !props.onSubmitDirectPrompt) return null;
    if (rawActiveLens === 'canvas' && !(props.canvasTools && props.canvasTools.length > 1)) return null;
    if (
      rawActiveLens === 'animate' &&
      !(props.timeline && timelineDur > 0) &&
      !props.timelineCapability?.editableKeyframes
    ) {
      return null;
    }
    if (
      rawActiveLens !== 'direct' &&
      rawActiveLens !== 'canvas' &&
      rawActiveLens !== 'animate' &&
      !effectiveLenses.some((l) => l.id === rawActiveLens)
    ) {
      return null;
    }
    return rawActiveLens;
  })();

  const directOpen = activeLens === 'direct';
  const markerDragRef = useRef<{
    pointerId: number;
    markerId: string;
    startX: number;
    wellLeft: number;
    wellWidth: number;
    moved: boolean;
    lastTime: number;
  } | null>(null);

  const selectLens = (lensId: string | null) => {
    const next = lensId && lensId === activeLens ? null : lensId;
    if (props.doodleActive && next !== 'direct') {
      props.onOpenDoodle();
    }
    if (props.placingComment && next !== 'pin') {
      props.onToggleCommentMode();
    }
    setDockLens(next);
    if (next === 'direct') {
      setTimeout(() => directInputRef.current?.focus(), 0);
    }
  };

  useEffect(() => {
    const nextNonce = props.directPromptFocusNonce ?? 0;
    if (nextNonce > lastFocusNonceRef.current) {
      lastFocusNonceRef.current = nextNonce;
      setDockLens('direct');
      setTimeout(() => directInputRef.current?.focus(), 0);
    }
  }, [props.directPromptFocusNonce]);

  // As soon as the user finishes sketching a doodle stroke, surface & focus the AI Director input
  // so sketching + typing an annotation feels like one continuous gesture (while pen stays active).
  useEffect(() => {
    const count = props.doodleStrokeCount ?? 0;
    if (props.doodleActive && count > prevDoodleCountRef.current && props.onSubmitDirectPrompt) {
      setDockLens('direct');
      setTimeout(() => directInputRef.current?.focus(), 0);
    }
    prevDoodleCountRef.current = count;
  }, [props.doodleActive, props.doodleStrokeCount, props.onSubmitDirectPrompt]);

  // Stabilize callback/prop refs so the global capture keydown listener never churns at 60fps
  // when telemetry or timeline scrubbers tick.
  const keydownPropsRef = useRef(props);
  keydownPropsRef.current = props;

  // Global keyboard polish while an expanded dock drawer or Doodle pen is active:
  // - In Direct/Doodle: Escape exits pen first if draft has text, else collapses cleanly; Mod+Z undoes stroke.
  // - In Canvas: Escape collapses the drawer cleanly.
  // - In Animate: Space toggles playback (when not typing); Delete/Backspace removes selected keyframe/marker only; Escape collapses.
  useEffect(() => {
    if (!directOpen && !props.doodleActive && activeLens !== 'animate' && activeLens !== 'canvas') return;
    const isTypingTarget = (target: EventTarget | null) => {
      if (!(target instanceof HTMLElement)) return false;
      const tag = target.tagName;
      if (tag === 'INPUT') {
        const inputType = ((target as HTMLInputElement).type || 'text').toLowerCase();
        return !['range', 'checkbox', 'radio', 'color', 'button', 'submit', 'reset', 'file'].includes(
          inputType,
        );
      }
      return tag === 'TEXTAREA' || tag === 'SELECT' || target.isContentEditable;
    };
    const onKeyDown = (e: KeyboardEvent) => {
      const p = keydownPropsRef.current;
      if (activeLens === 'canvas') {
        if (e.key === 'Escape' && !isTypingTarget(e.target)) {
          e.stopPropagation();
          e.stopImmediatePropagation?.();
          setDockLens(null);
        }
        return;
      }
      if (activeLens === 'animate') {
        if (e.key === 'Escape' && !isTypingTarget(e.target)) {
          e.stopPropagation();
          e.stopImmediatePropagation?.();
          setDockLens(null);
          return;
        }
        if (!isTypingTarget(e.target) && e.code === 'Space' && p.onToggleTimelinePlay) {
          e.preventDefault();
          e.stopPropagation();
          p.onToggleTimelinePlay();
          return;
        }
        if (
          !isTypingTarget(e.target) &&
          (e.key === 'Delete' || e.key === 'Backspace') &&
          p.selectedTimelineItem &&
          p.onTimelineEdit
        ) {
          e.preventDefault();
          e.stopPropagation();
          e.stopImmediatePropagation?.();
          const item = p.selectedTimelineItem;
          if (item.kind === 'keyframe') {
            p.onTimelineEdit({
              kind: 'deleteKeyframe',
              scopeId: item.scopeId,
              nodeId: item.nodeId,
              keyframeId: item.id,
            });
          } else {
            p.onTimelineEdit({
              kind: 'deleteMarker',
              scopeId: item.scopeId,
              markerId: item.id,
            });
          }
          p.onSelectTimelineItem?.(null);
          return;
        }
        return;
      }
      if (e.key === 'Escape') {
        e.stopPropagation();
        e.stopImmediatePropagation?.();
        if (p.doodleActive && directDraftRef.current.trim().length > 0) {
          p.onOpenDoodle();
          return;
        }
        setDockLens(null);
        if (p.doodleActive) {
          p.onOpenDoodle();
        }
        return;
      }
      if (
        p.doodleActive &&
        p.onUndoDoodle &&
        (p.doodleStrokeCount ?? 0) > 0 &&
        (e.metaKey || e.ctrlKey) &&
        !e.shiftKey &&
        e.key.toLowerCase() === 'z' &&
        directDraftRef.current.length === 0
      ) {
        e.preventDefault();
        e.stopPropagation();
        p.onUndoDoodle();
      }
    };
    window.addEventListener('keydown', onKeyDown, true);
    return () => window.removeEventListener('keydown', onKeyDown, true);
  }, [activeLens, directOpen, props.doodleActive]);

  const submitDirect = (draftText: string): boolean => {
    const trimmed = draftText.trim();
    const text =
      trimmed ||
      (props.hasDoodleStrokes
        ? props.hasGesturePath
          ? 'Follow the motion arrows sketched on the canvas.'
          : 'Apply the sketch annotations drawn on the canvas.'
        : '');
    if (!text || !props.onSubmitDirectPrompt || props.directPromptBusy) return false;
    props.onSubmitDirectPrompt(text);
    setDockLens(null);
    if (props.doodleActive) {
      props.onOpenDoodle();
    }
    return true;
  };

  const isLoading = Boolean(props.loadingText);
  useEffect(() => {
    if (!isLoading) {
      setElapsedSec(0);
      return;
    }
    setElapsedSec(0);
    const id = setInterval(() => {
      setElapsedSec((s) => s + 1);
    }, 1000);
    return () => clearInterval(id);
  }, [isLoading, props.loadingText]);

  const progressPct =
    typeof props.loadingProgress === 'number' && Number.isFinite(props.loadingProgress)
      ? Math.max(4, Math.min(100, Math.round(props.loadingProgress * 100)))
      : null;

  const dotsLabel =
    props.dotCount >= 1000 ? `${(props.dotCount / 1000).toFixed(1)}k` : String(props.dotCount);

  const renderMode = props.renderOnly ?? 'all';
  const showLoader = renderMode !== 'toolbar';
  const showToolbar = renderMode !== 'loader';

  return (
    <>
      {showLoader && isLoading ? (
        <div
          className="dw-loader-overlay"
          role="status"
          aria-live="polite"
          data-testid="stage-loader"
        >
          <div className="dw-loader-card">
            <div className="dw-loader-head">
              <svg className="dw-loader-orbit" viewBox="0 0 36 36" aria-hidden="true">
                <circle className="dw-loader-ring-bg" cx="18" cy="18" r="14" />
                <circle className="dw-loader-ring-arc" cx="18" cy="18" r="14" />
                <circle className="dw-loader-core" cx="18" cy="18" r="3" />
              </svg>
              <div className="dw-loader-copy">
                <div className="dw-loader-title-row">
                  <span className="dw-loader-title">{props.loadingText}</span>
                  {progressPct !== null ? (
                    <span className="dw-loader-pct">{progressPct}%</span>
                  ) : elapsedSec >= 2 ? (
                    <span className="dw-loader-pct">{elapsedSec}s</span>
                  ) : null}
                </div>
                {props.loadingDetail ? (
                  <div className="dw-loader-detail">{props.loadingDetail}</div>
                ) : null}
              </div>
            </div>
            <div className="dw-loader-track" aria-hidden="true">
              {progressPct !== null ? (
                <div className="dw-loader-fill" style={{ width: `${progressPct}%` }} />
              ) : (
                <div className="dw-loader-fill dw-loader-fill--indeterminate" />
              )}
            </div>
          </div>
        </div>
      ) : null}

      {showToolbar ? (
      <div className="dw-stage-bottom">
        {props.filmstripFrames && props.filmstripFrames.length > 0 ? (
          <div className="dw-filmstrip-popover" data-testid="stage-filmstrip-popover">
            <div className="dw-filmstrip-popover-head">
              <span className="dw-filmstrip-popover-title">Motion Filmstrip · click or hover to scrub</span>
              <div style={{ display: 'inline-flex', gap: 6, alignItems: 'center' }}>
                {props.onCaptureFilmstrip ? (
                  <button
                    type="button"
                    className="dw-filmstrip-action"
                    disabled={props.filmstripLoading}
                    onClick={props.onCaptureFilmstrip}
                  >
                    {props.filmstripLoading ? 'Capturing…' : 'Refresh'}
                  </button>
                ) : null}
                {props.onClearFilmstrip ? (
                  <button
                    type="button"
                    className="dw-filmstrip-action"
                    onClick={props.onClearFilmstrip}
                  >
                    Close
                  </button>
                ) : null}
              </div>
            </div>
            <div className="dw-filmstrip-grid">
              {props.filmstripFrames.map((frame) => (
                <button
                  key={frame.time}
                  type="button"
                  className="dw-filmstrip-tile"
                  title={`Seek to ${frame.time.toFixed(2)}s`}
                  onMouseEnter={() => props.onScrubFilmstripTime?.(frame.time)}
                  onClick={() => props.onScrubFilmstripTime?.(frame.time)}
                >
                  <img src={frame.url} alt={`Frame at ${frame.time.toFixed(2)}s`} />
                  <span className="dw-filmstrip-time">{frame.time.toFixed(1)}s</span>
                </button>
              ))}
            </div>
          </div>
        ) : null}

        {(() => {
          const renderLensRail = () => (
            <div className="dw-dock-lens-rail" role="tablist" aria-label="Control bar tabs">
              {effectiveLenses.map((lens) => {
                const isActive = activeLens === lens.id;
                const isDirect = lens.id === 'direct';
                const isAnimate = lens.id === 'animate';
                const title =
                  isDirect && props.directPromptTargetLabel
                    ? `Direct "${props.directPromptTargetLabel}" with AI (⌘J)`
                    : lens.shortcut
                      ? `${lens.label} (${lens.shortcut})`
                      : lens.label;
                return (
                  <button
                    key={lens.id}
                    type="button"
                    role="tab"
                    aria-selected={isActive}
                    className={`dw-dock-lens-btn${isDirect ? ' dw-dock-lens-btn--direct' : ''}${isActive ? ' dw-dock-lens-btn--active' : ''}`}
                    title={isActive ? `Collapse ${lens.label} (Esc)` : title}
                    aria-label={lens.label}
                    data-testid={isDirect ? 'stage-direct-toggle' : `dock-lens-${lens.id}`}
                    onClick={() => selectLens(lens.id)}
                  >
                    <IconDockLens icon={lens.icon ?? lens.id} />
                    {!isActive && lens.activeDot ? (
                      <span
                        className={`dw-dock-lens-dot${isAnimate && props.timelinePlaying ? ' dw-dock-lens-dot--playing' : ''}`}
                        data-testid={isDirect ? 'stage-doodle-badge' : `dock-lens-dot-${lens.id}`}
                        aria-hidden="true"
                        style={
                          isDirect && props.doodleColor
                            ? { background: props.doodleColor }
                            : undefined
                        }
                      />
                    ) : null}
                  </button>
                );
              })}
            </div>
          );

          const drawerContent = (() => {
            if (activeLens === 'pin') {
              return (
                <div
                  className="dw-dock-drawer dw-dock-drawer--pin"
                  role="status"
                  data-testid="stage-pin-mode-pill"
                >
                  <IconComment />
                  <span>Click anywhere on canvas to drop a pin</span>
                  <button
                    type="button"
                    className="dw-pin-mode-cancel"
                    title="Exit pin mode (Esc)"
                    aria-label="Exit pin mode"
                    onClick={props.onToggleCommentMode}
                  >
                    ✕
                  </button>
                </div>
              );
            }

            if (activeLens === 'direct' && props.onSubmitDirectPrompt) {
              return (
                <form
                  className="dw-dock-drawer dw-dock-drawer--direct"
                  data-testid="stage-direct-prompt"
                  onSubmit={(e) => {
                    e.preventDefault();
                    if (submitDirect(directDraftRef.current)) {
                      clearDirectDraftRef.current?.();
                    }
                  }}
                >
                  <div className="dw-morph-island-top">
                    <div className="dw-morph-island-chips">
                      <span className="dw-direct-chip" title="Current AI target">
                        <span className="dw-direct-spark" aria-hidden="true">✦</span>
                        <span>{props.directPromptTargetLabel || 'Canvas'}</span>
                      </span>
                      {props.hasDoodleStrokes && (props.doodleStrokeCount ?? 0) > 0 ? (
                        <span className="dw-morph-doodle-chip">
                          <span
                            className="dw-morph-doodle-swatch"
                            style={{ background: props.doodleColor || '#f472b6' }}
                          />
                          <span>
                            {props.doodleStrokeCount} {props.doodleStrokeCount === 1 ? 'doodle' : 'doodles'}
                          </span>
                          {props.onUndoDoodle ? (
                            <button
                              type="button"
                              className="dw-direct-chip-clear"
                              data-testid="doodle-undo-btn"
                              title="Undo last stroke (⌘Z)"
                              aria-label="Undo last doodle stroke"
                              onClick={(e) => {
                                e.stopPropagation();
                                props.onUndoDoodle?.();
                              }}
                            >
                              <IconUndo size="xs" />
                            </button>
                          ) : null}
                          {props.onClearDoodles ? (
                            <button
                              type="button"
                              className="dw-direct-chip-clear"
                              data-testid="doodle-clear-btn"
                              title="Clear all doodles"
                              aria-label="Clear doodles"
                              onClick={(e) => {
                                e.stopPropagation();
                                props.onClearDoodles?.();
                              }}
                            >
                              <IconTrash size="xs" />
                            </button>
                          ) : null}
                        </span>
                      ) : null}
                    </div>

                    <div className="dw-morph-island-right">
                      {props.doodleActive && props.onDoodleModeChange ? (
                        <div
                          className="dw-morph-inks"
                          data-testid="doodle-mode-toggle"
                          role="group"
                          aria-label="Doodle stroke mode"
                          style={{ gap: 3, marginRight: 6 }}
                        >
                          <button
                            type="button"
                            className="dw-morph-close"
                            data-testid="doodle-mode-stroke"
                            aria-pressed={(props.doodleMode ?? 'stroke') !== 'arrow'}
                            title="Freehand region sketch"
                            style={{
                              padding: '2px 7px',
                              fontSize: 'var(--dw-textSmall, 12px)',
                              opacity: (props.doodleMode ?? 'stroke') !== 'arrow' ? 1 : 0.62,
                              borderColor:
                                (props.doodleMode ?? 'stroke') !== 'arrow'
                                  ? 'var(--dw-accent, #38bdf8)'
                                  : undefined,
                            }}
                            onClick={() => props.onDoodleModeChange?.('stroke')}
                          >
                            Sketch
                          </button>
                          <button
                            type="button"
                            className="dw-morph-close"
                            data-testid="doodle-mode-arrow"
                            aria-pressed={props.doodleMode === 'arrow' || Boolean(props.sketchingPath)}
                            title="Motion or direction arrow"
                            style={{
                              padding: '2px 7px',
                              fontSize: 'var(--dw-textSmall, 12px)',
                              opacity:
                                props.doodleMode === 'arrow' || Boolean(props.sketchingPath)
                                  ? 1
                                  : 0.62,
                              borderColor:
                                props.doodleMode === 'arrow' || Boolean(props.sketchingPath)
                                  ? 'var(--dw-accent, #38bdf8)'
                                  : undefined,
                            }}
                            onClick={() => props.onDoodleModeChange?.('arrow')}
                          >
                            Arrow ↗
                          </button>
                        </div>
                      ) : null}
                      {props.doodleActive && props.onDoodleColorChange ? (
                        <div
                          className="dw-morph-inks"
                          data-testid="doodle-color-fan"
                          role="group"
                          aria-label="Doodle ink colors"
                        >
                          {[
                            { hex: '#85aed1', label: 'Slate blue ink' },
                            { hex: '#c2ade0', label: 'Violet ink' },
                            { hex: '#eef2f6', label: 'Chalk ink' },
                            { hex: '#6ec49c', label: 'Mint ink' },
                            { hex: '#d8b577', label: 'Ochre ink' },
                          ].map((sw) => {
                            const selected =
                              (props.doodleColor || '#85aed1').toLowerCase() === sw.hex.toLowerCase();
                            return (
                              <button
                                key={sw.hex}
                                type="button"
                                className={`dw-ink-dot${selected ? ' dw-ink-dot--selected' : ''}`}
                                title={sw.label}
                                aria-label={sw.label}
                                aria-pressed={selected}
                                style={{ background: sw.hex }}
                                onClick={() => props.onDoodleColorChange?.(sw.hex)}
                              />
                            );
                          })}
                          <DoodleColorPickerMetal
                            options={{
                              targetId: null,
                              placement: 'above',
                              triggerClassName: 'dw-ink-dot dw-ink-dot--rainbow',
                              triggerTitle: 'Custom doodle color',
                              triggerTestId: 'doodle-custom-color-trigger',
                              control: {
                                kind: 'color',
                                id: 'doodle-ink',
                                label: 'Doodle ink',
                                value: props.doodleColor || '#6ee7b7',
                                allowGradient: false,
                                tokenSwatches:
                                  props.doodleTokenSwatches && props.doodleTokenSwatches.length > 0
                                    ? props.doodleTokenSwatches
                                    : undefined,
                                swatches: ['#6ee7b7', '#7dd3fc', '#fcd34d', '#f472b6', '#f8fafc'],
                              },
                              onChange: (_targetId, _controlId, nextColor) => {
                                props.onDoodleColorChange?.(nextColor);
                              },
                            }}
                          />
                        </div>
                      ) : null}
                      <button
                        type="button"
                        className="dw-morph-close"
                        title="Collapse bar (Esc)"
                        aria-label="Collapse bar"
                        data-testid="dock-collapse-btn"
                        onClick={() => {
                          setDockLens(null);
                          if (props.doodleActive) props.onOpenDoodle();
                        }}
                      >
                        {props.doodleActive ? <IconCheck size="xs" /> : <IconClose size="xs" />}
                      </button>
                    </div>
                  </div>

                  <DirectPromptMainRow
                    inputRef={directInputRef}
                    draftRef={directDraftRef}
                    clearDraftRef={clearDirectDraftRef}
                    busy={props.directPromptBusy}
                    hasDoodleStrokes={props.hasDoodleStrokes}
                    doodleActive={props.doodleActive}
                    doodleColor={props.doodleColor}
                    targetLabel={props.directPromptTargetLabel}
                    onOpenDoodle={props.onOpenDoodle}
                    onCollapseAndPin={() => {
                      setDockLens(null);
                      if (props.doodleActive) props.onOpenDoodle();
                      props.onToggleCommentMode();
                    }}
                    onEscapeClose={() => {
                      setDockLens(null);
                      if (props.doodleActive) props.onOpenDoodle();
                    }}
                  />
                </form>
              );
            }

            if (activeLens === 'animate' && props.timeline && timelineDur > 0) {
              const scopeId = props.timelineCapability?.scopeId ?? 'stage';
              const scopeLabel =
                props.timelineCapability?.scopeLabel ||
                props.directPromptTargetLabel ||
                'Scene';
              const canEditKeyframes = Boolean(
                props.timelineCapability?.editableKeyframes && props.onTimelineEdit,
              );
              const canEditTiming = Boolean(
                props.timelineCapability?.editableTiming && props.onTimelineEdit,
              );
              const canEditMarkers = Boolean(
                props.timelineCapability?.editableMarkers && props.onTimelineEdit,
              );
              const currentLoopMode = props.timeline.loopMode ?? 'loop';
              const nextLoopMode =
                currentLoopMode === 'loop'
                  ? 'pingpong'
                  : currentLoopMode === 'pingpong'
                    ? 'once'
                    : 'loop';
              const allKeyframes = props.timeline.keyframes ?? [];
              const activeSourceSet = new Set<string>([
                ...(props.timelineCapability?.activeSourceIds ?? []),
                ...(props.selectedNodeId ? [props.selectedNodeId] : []),
              ]);
              const directKeyframes =
                activeSourceSet.size > 0
                  ? allKeyframes.filter((kf) => activeSourceSet.has(kf.nodeId))
                  : allKeyframes;
              // When the selected node is a component root whose *children* animate (e.g. `OrigamiPortal`,
              // `QuantumGyroscope`), fall back to deduped beat keyframes across the active blend so every
              // beat diamond remains visible and editable on the ruler.
              const nodeKeyframes = (() => {
                if (directKeyframes.length > 0) return directKeyframes;
                const deduped: typeof allKeyframes = [];
                for (const kf of allKeyframes) {
                  if (!deduped.some((existing) => Math.abs(existing.timeSeconds - kf.timeSeconds) < 0.005)) {
                    deduped.push(kf);
                  }
                }
                return deduped;
              })();
              const timelineChoices = props.timelineCapability?.choices ?? [];
              const frameTol = props.timeline.fps ? 0.5 / props.timeline.fps : 0.025;
              const kfAtPlayhead = nodeKeyframes.find(
                (kf) => Math.abs(kf.timeSeconds - activeTimelineTime) <= frameTol,
              );
              const progressPct = Math.max(0, Math.min(100, (activeTimelineTime / timelineDur) * 100));
              const markers = props.timeline.markers ?? [];
              const readoutText = props.timeline.fps
                ? `f${Math.round(activeTimelineTime * props.timeline.fps)} / ${Math.round(timelineDur * props.timeline.fps)}`
                : `${activeTimelineTime.toFixed(2)}s / ${timelineDur.toFixed(2)}s`;
              return (
                <div
                  className="dw-dock-drawer dw-dock-drawer--animate"
                  role="group"
                  aria-label="Animation bar"
                  data-testid="stage-timeline-pill"
                >
                  <div className="dw-timeline-top">
                    <div className="dw-timeline-top-left">
                      {timelineChoices.length > 1 && props.onSelectTimeline ? (
                        <label
                          className="dw-direct-chip dw-direct-chip--select"
                          title={`Switch animation track (${scopeLabel})`}
                        >
                          <IconDockLens icon="animate" />
                          <select
                            className="dw-timeline-choice-select"
                            aria-label="Active animation track"
                            data-testid="timeline-choice-select"
                            value={scopeId}
                            onChange={(e) => props.onSelectTimeline?.(e.target.value)}
                          >
                            {timelineChoices.map((ch) => (
                              <option key={ch.id} value={ch.id}>
                                {ch.label} ({ch.durationSeconds.toFixed(1)}s)
                              </option>
                            ))}
                          </select>
                        </label>
                      ) : (
                        <span className="dw-direct-chip" title={`Timeline scope: ${scopeLabel}`}>
                          <IconDockLens icon="animate" />
                          <span>{scopeLabel}</span>
                        </span>
                      )}
                      {markers.length > 0 ? (
                        <div className="dw-timeline-marker-chips" role="group" aria-label="Scene markers">
                          {markers.map((marker) => {
                            const isMarkerSelected =
                              marker.active ||
                              (props.selectedTimelineItem?.kind === 'marker' &&
                                props.selectedTimelineItem.id === marker.id);
                            return (
                              <button
                                key={`chip-${marker.id}`}
                                type="button"
                                className={`dw-timeline-marker-chip${isMarkerSelected ? ' dw-timeline-marker-chip--active' : ''}`}
                                title={`Jump to ${marker.label} (${marker.timeSeconds.toFixed(2)}s)`}
                                onClick={() => {
                                  props.onSelectTimelineItem?.({
                                    kind: 'marker',
                                    scopeId,
                                    id: marker.id,
                                  });
                                  if (props.onSelectTimelineMarker) {
                                    props.onSelectTimelineMarker(marker.id, marker.timeSeconds);
                                  } else {
                                    props.onSeekTimeline?.(marker.timeSeconds);
                                  }
                                }}
                              >
                                {marker.label}
                              </button>
                            );
                          })}
                        </div>
                      ) : null}
                    </div>

                    <div className="dw-timeline-top-right">
                      {canEditKeyframes ? (
                        <>
                          <button
                            type="button"
                            className={`dw-timeline-action-btn${kfAtPlayhead ? ' dw-timeline-action-btn--active' : ''}`}
                            title={kfAtPlayhead ? 'Remove keyframe at playhead' : 'Add keyframe at playhead'}
                            aria-label={kfAtPlayhead ? 'Remove keyframe' : 'Add keyframe'}
                            data-testid="timeline-keyframe-toggle"
                            onClick={() => {
                              const targetNodeId = props.selectedNodeId ?? scopeId;
                              if (kfAtPlayhead) {
                                props.onTimelineEdit?.({
                                  kind: 'deleteKeyframe',
                                  scopeId,
                                  nodeId: kfAtPlayhead.nodeId,
                                  keyframeId: kfAtPlayhead.id,
                                });
                              } else {
                                props.onTimelineEdit?.({
                                  kind: 'addKeyframe',
                                  scopeId,
                                  nodeId: targetNodeId,
                                  timeSeconds: activeTimelineTime,
                                });
                              }
                            }}
                          >
                            {kfAtPlayhead ? '◆' : '+◆'}
                          </button>
                          {props.onToggleAutoKey ? (
                            <button
                              type="button"
                              className={`dw-timeline-action-btn${props.autoKey ? ' dw-timeline-action-btn--autokey' : ''}`}
                              title={props.autoKey ? 'Auto-key ON (edits drop keyframes)' : 'Enable Auto-key recording'}
                              aria-label="Toggle auto-key"
                              aria-pressed={Boolean(props.autoKey)}
                              data-testid="timeline-autokey-toggle"
                              onClick={props.onToggleAutoKey}
                            >
                              ●
                            </button>
                          ) : null}
                        </>
                      ) : null}
                      {canEditTiming ? (
                        <button
                          type="button"
                          className="dw-timeline-action-btn"
                          title={`Loop mode: ${currentLoopMode} (click to switch to ${nextLoopMode})`}
                          aria-label={`Loop mode ${currentLoopMode}`}
                          data-testid="timeline-loop-toggle"
                          onClick={() =>
                            props.onTimelineEdit?.({
                              kind: 'setTiming',
                              scopeId,
                              loopMode: nextLoopMode,
                            })
                          }
                        >
                          <IconRepeat size="xs" />
                          {currentLoopMode !== 'loop' ? (
                            <span style={{ marginLeft: 3 }}>{currentLoopMode === 'pingpong' ? '⇄' : '1×'}</span>
                          ) : null}
                        </button>
                      ) : null}
                      <span className="dw-timeline-readout" data-testid="timeline-readout">
                        {readoutText}
                      </span>
                      <button
                        type="button"
                        className="dw-morph-close"
                        title="Collapse bar (Esc)"
                        aria-label="Collapse animation bar"
                        data-testid="dock-collapse-btn"
                        onClick={() => selectLens(null)}
                      >
                        <IconClose size="xs" />
                      </button>
                    </div>
                  </div>

                  <div className="dw-timeline-main">
                    <button
                      type="button"
                      className={`dw-timeline-play${props.timelinePlaying ? ' dw-timeline-play--active' : ''}`}
                      title={props.timelinePlaying ? 'Pause playback (Space)' : 'Play timeline (Space)'}
                      aria-label={props.timelinePlaying ? 'Pause' : 'Play'}
                      aria-pressed={Boolean(props.timelinePlaying)}
                      data-testid="timeline-play-toggle"
                      onClick={props.onToggleTimelinePlay}
                    >
                      {props.timelinePlaying ? (
                        <IconPause size="xs" />
                      ) : (
                        <IconPlay size="xs" />
                      )}
                    </button>

                    <div className="dw-timeline-track-well">
                      <div className="dw-timeline-ruler" aria-hidden="true" />
                      <div
                        className="dw-timeline-progress"
                        style={{ width: `${progressPct}%` }}
                        aria-hidden="true"
                      />
                      <div
                        className="dw-timeline-playhead"
                        style={{ left: `${progressPct}%` }}
                        aria-hidden="true"
                      />
                      <input
                        type="range"
                        className="dw-timeline-scrubber"
                        aria-label="Scrub timeline"
                        data-testid="timeline-scrubber"
                        min={0}
                        max={timelineDur}
                        step={Math.max(0.005, timelineDur / 240)}
                        value={Math.max(0, Math.min(timelineDur, activeTimelineTime))}
                        onChange={(e) => {
                          const next = Number(e.target.value);
                          if (!Number.isFinite(next)) return;
                          props.onSeekTimeline?.(next);
                        }}
                      />
                      {markers.map((marker) => {
                        const pct = Math.max(0, Math.min(100, (marker.timeSeconds / timelineDur) * 100));
                        const isMarkerSelected =
                          props.selectedTimelineItem?.kind === 'marker' &&
                          props.selectedTimelineItem.id === marker.id;
                        return (
                          <button
                            key={marker.id}
                            type="button"
                            className={`dw-timeline-tick${marker.active || isMarkerSelected ? ' dw-timeline-tick--active' : ''}`}
                            style={{ left: `${pct}%` }}
                            title={
                              canEditMarkers
                                ? `${marker.label} (${marker.timeSeconds.toFixed(2)}s) — drag to retime`
                                : `${marker.label} (${marker.timeSeconds.toFixed(2)}s)`
                            }
                            aria-label={`Jump to marker ${marker.label}`}
                            data-testid={`timeline-marker-${marker.id}`}
                            onPointerDown={(e) => {
                              if (!canEditMarkers || e.button !== 0) return;
                              const well = e.currentTarget.parentElement;
                              if (!well) return;
                              const rect = well.getBoundingClientRect();
                              if (rect.width <= 0) return;
                              markerDragRef.current = {
                                pointerId: e.pointerId,
                                markerId: marker.id,
                                startX: e.clientX,
                                wellLeft: rect.left,
                                wellWidth: rect.width,
                                moved: false,
                                lastTime: marker.timeSeconds,
                              };
                              e.currentTarget.setPointerCapture?.(e.pointerId);
                            }}
                            onPointerMove={(e) => {
                              const drag = markerDragRef.current;
                              if (!drag || drag.pointerId !== e.pointerId || drag.markerId !== marker.id) {
                                return;
                              }
                              if (!drag.moved && Math.abs(e.clientX - drag.startX) < 3) return;
                              drag.moved = true;
                              const frac = Math.max(
                                0,
                                Math.min(1, (e.clientX - drag.wellLeft) / drag.wellWidth),
                              );
                              drag.lastTime = frac * timelineDur;
                              props.onSeekTimeline?.(drag.lastTime);
                            }}
                            onPointerUp={(e) => {
                              const drag = markerDragRef.current;
                              if (!drag || drag.pointerId !== e.pointerId || drag.markerId !== marker.id) {
                                return;
                              }
                              markerDragRef.current = null;
                              e.currentTarget.releasePointerCapture?.(e.pointerId);
                              if (drag.moved) {
                                props.onTimelineEdit?.({
                                  kind: 'retimeMarker',
                                  scopeId,
                                  markerId: marker.id,
                                  timeSeconds: drag.lastTime,
                                  phase: 'commit',
                                });
                              }
                            }}
                            onPointerCancel={(e) => {
                              const drag = markerDragRef.current;
                              if (drag && drag.pointerId === e.pointerId) {
                                markerDragRef.current = null;
                                e.currentTarget.releasePointerCapture?.(e.pointerId);
                              }
                            }}
                            onClick={() => {
                              props.onSelectTimelineItem?.({
                                kind: 'marker',
                                scopeId,
                                id: marker.id,
                              });
                              if (props.onSelectTimelineMarker) {
                                props.onSelectTimelineMarker(marker.id, marker.timeSeconds);
                              } else {
                                props.onSeekTimeline?.(marker.timeSeconds);
                              }
                            }}
                          />
                        );
                      })}
                      {nodeKeyframes.map((kf) => {
                        const pct = Math.max(0, Math.min(100, (kf.timeSeconds / timelineDur) * 100));
                        const isKfSelected =
                          props.selectedTimelineItem?.kind === 'keyframe' &&
                          props.selectedTimelineItem.id === kf.id;
                        return (
                          <button
                            key={kf.id}
                            type="button"
                            className={`dw-timeline-keyframe${isKfSelected ? ' dw-timeline-keyframe--selected' : ''}`}
                            style={{ left: `${pct}%` }}
                            title={`Keyframe at ${kf.timeSeconds.toFixed(2)}s (${kf.properties.join(', ')})`}
                            aria-label={`Select keyframe at ${kf.timeSeconds.toFixed(2)} seconds`}
                            data-testid={`timeline-keyframe-${kf.id}`}
                            onClick={() => {
                              props.onSelectTimelineItem?.({
                                kind: 'keyframe',
                                scopeId,
                                nodeId: kf.nodeId,
                                id: kf.id,
                              });
                              props.onSeekTimeline?.(kf.timeSeconds);
                            }}
                          />
                        );
                      })}
                    </div>
                  </div>
                </div>
              );
            }

            if (activeLens === 'canvas' && props.canvasTools && props.canvasTools.length > 1 && props.onSelectCanvasTool) {
              return (
                <div
                  className="dw-dock-drawer dw-dock-drawer--canvas"
                  role="tabpanel"
                  aria-label="Canvas tools"
                  data-testid="dock-drawer-canvas"
                >
                  <div className="dw-dock-canvas-tools">
                    {props.canvasTools.map((tool) => {
                      const isActive = tool.id === props.activeCanvasToolId;
                      return (
                        <StageToolBtn
                          key={tool.id}
                          active={isActive}
                          root={{
                            title: tool.shortcut ? `${tool.label} (${tool.shortcut})` : tool.label,
                            'aria-label': tool.label,
                            'aria-pressed': isActive,
                            'data-testid': `canvas-tool-${tool.id}`,
                            onClick: () => props.onSelectCanvasTool?.(tool.id),
                          }}
                        >
                          <IconCanvasTool icon={tool.icon ?? tool.id} />
                        </StageToolBtn>
                      );
                    })}
                  </div>
                  <button
                    type="button"
                    className="dw-dock-collapse-btn"
                    title="Collapse tools (Esc)"
                    aria-label="Collapse canvas tools"
                    data-testid="dock-collapse-btn"
                    onClick={() => selectLens(null)}
                  >
                    ×
                  </button>
                </div>
              );
            }

            return null;
          })();

          const hasTray = Boolean(props.trayContent);
          const dockMode = drawerContent ? (activeLens ?? 'resting') : hasTray ? 'tray' : 'resting';
          const shellClass = `dw-dock-shell${
            drawerContent || hasTray ? ` dw-dock-shell--expanded dw-dock-shell--${dockMode}` : ''
          }`;

          // Unified tabbed dock: bottom tab bar stays persistently visible; active tab or tray expands above a horizontal divider.
          return (
            <div
              className={shellClass}
              role="toolbar"
              aria-label="Stage control bar"
              data-testid="stage-toolbar"
              data-dock-mode={dockMode}
              onPointerDown={(e) => e.stopPropagation()}
            >
              {hasTray ? (
                <div className="dw-dock-tray-wrap">
                  {props.trayContent}
                </div>
              ) : null}
              {drawerContent ? (
                <div className="dw-dock-drawer-wrap">
                  {drawerContent}
                </div>
              ) : null}

              <div className="dw-dock-tab-bar" data-testid="dock-tab-bar">
                <div className="dw-dock-tab-left">
                  {effectiveLenses.length > 0 ? renderLensRail() : null}
                  {props.onResetSim ? (
                    <>
                      {effectiveLenses.length > 0 ? <StageToolSep root={{ 'aria-hidden': true }} /> : null}
                      <StageToolBtn
                        root={{
                          title: 'Reset simulation',
                          'aria-label': 'Reset simulation',
                          'data-testid': 'transport-reset-sim',
                          onClick: props.onResetSim,
                        }}
                      >
                        <span className="dw-reset-glyph" aria-hidden="true">↺</span>
                      </StageToolBtn>
                    </>
                  ) : null}
                  {!props.onSubmitDirectPrompt ? (
                    <StageToolBtn
                      active={props.placingComment}
                      root={{
                        title: 'Comment pin',
                        'aria-label': 'Comment pin',
                        'aria-pressed': props.placingComment,
                        onClick: props.onToggleCommentMode,
                      }}
                    >
                      <IconComment />
                    </StageToolBtn>
                  ) : null}
                </div>

                <div className="dw-dock-tab-right">
                  {effectiveLenses.length > 0 || props.onResetSim || !props.onSubmitDirectPrompt ? (
                    <StageToolSep root={{ 'aria-hidden': true }} />
                  ) : null}

                  {props.zoomControlsSlot ?? (
                    <StageZoomGroup
                      zoomPercent={Math.round(props.zoom * 100)}
                      onZoomIn={props.onZoomIn}
                      onZoomOut={props.onZoomOut}
                      onZoomReset={props.onZoomReset}
                    />
                  )}

                  {props.telemetrySlot !== undefined ? (
                    props.telemetrySlot
                  ) : props.dotCount > 0 ? (
                    <>
                      <StageToolSep className="dw-telemetry-meta" root={{ 'aria-hidden': true }} />
                      <span className="dw-tool-meta dw-telemetry-meta">
                        {props.fps > 0 ? `${props.fps} fps · ` : ''}
                        {dotsLabel}
                      </span>
                    </>
                  ) : null}
                </div>
              </div>
            </div>
          );
        })()}
      </div>
      ) : null}
    </>
  );
}

export const StageChrome = memo(StageChromeInner);
