import { memo, useEffect, useRef, useState } from 'react';
import type {
  DragEvent as ReactDragEvent,
  MouseEvent as ReactMouseEvent,
  PointerEvent as ReactPointerEvent,
  ReactNode,
} from 'react';
import type {
  Box,
  CanvasToolEvent,
  CanvasToolGesture,
  CanvasToolMode,
  DropSource,
  DropTarget,
  NodeRef,
  OverlayPrimitive,
  Point,
  SelectionGesturePhase,
  Size,
  StageInteractionHost,
  Transform,
} from '@dotwork/stage-protocol';
import {
  Selectable,
  type SelectableAccentColor,
  type SelectableSnapGuides,
} from './Selectable.tsx';
import { toSurfacePoint } from './stageGeometry.ts';
import { MarqueeOverlay, type LiveMarqueeState } from './MarqueeOverlay.tsx';
import {
  FrameHeadersLayer,
  type DraggingFrameState,
  type StageFrameHeader,
} from './FrameHeadersLayer.tsx';
import { MultiSelectionGroupBox, type GroupDragOffset } from './MultiSelectionGroupBox.tsx';
import {
  createMarqueeController,
  type MarqueeController,
  type MarqueeSelectEmission,
} from './marqueeController.ts';
import { OverlayRenderer } from './OverlayRenderer.tsx';
import { DoodleLayer, type StageDoodleStroke } from './DoodleLayer.tsx';
import { PinOverlayLayer, type StageDraftPin, type StagePinItem } from './PinOverlayLayer.tsx';
export type { StageDoodleStroke, StageDraftPin, StagePinItem };

export const DOTWORK_COMPONENT_DRAG_MIME = 'application/x-dotwork-component';

export type { StageFrameHeader };

export type CanvasClickTarget = {
  ref?: NodeRef | null;
  label?: string | null;
  box?: Box | null;
};

export type StageMarqueeSelectPayload = MarqueeSelectEmission;

/** Extra stage context for a completed canvas tool gesture (insertion targeting). */
export type CanvasToolGestureContext = {
  /** Unclamped world-px (surface) points where the gesture started and ended. */
  worldStart: Point;
  worldEnd: Point;
  /** True when `interaction.hitTest` ran at `worldStart` (empty `hitRefs` then means blank canvas). */
  hitTested: boolean;
  /** Refs under `worldStart`: the winning target first, then the hit path deepest → root. */
  hitRefs: readonly NodeRef[];
};

export type ToolsLayerProps = {
  stageSize: Size;
  transform: Transform;
  placingComment: boolean;
  /** When true, hit-testing bypasses component-instance and `<Mount>` boundaries to outline & target every nested element (defaults to `placingComment`). */
  deepHitTest?: boolean;
  /** Preview-only comment overlay mode: passes pointer input through to Preview unless placing a comment pin. */
  previewCommentOnly?: boolean;
  selected: { id: string; label: string; box: Box; rotationDeg?: number } | null;
  /** Additional boxes when Shift-click Batch/AI multi-selection is active (renders non-interactive outlines + group box). */
  extraSelected?: Array<{ id: string; label: string; box: Box }>;
  highlighted: { id: string; label: string; box: Box } | null;
  /** Optional sibling boxes in world coordinates for magnetic edge & center smart-guide snapping. */
  snapTargets?: readonly Box[];
  /** Engine-owned target-agnostic interaction host (`hitTest`, `measure`, `observeSelection`, `resolveDropTargets`). */
  interaction?: StageInteractionHost | null;
  /** Optional 60fps selection-tracking observer decoupled from hit-testing (for multi-canvas board hosts). */
  observeSelection?: StageInteractionHost['observeSelection'];
  /** Currently selected scoped NodeRef for drill-in, Option-hover measurements, and 60fps `observeSelection`. */
  selectedRef?: NodeRef | null;
  /** Optional resolver mapping raw engine node IDs (e.g. hex AST IDs) to human element names. */
  resolveOverlayLabel?: (id: string, fallback?: string | null) => string | null;
  /** Top-level artboard frame headers rendered cleanly above each frame (Paperclip/Figma style). */
  frameHeaders?: StageFrameHeader[];
  /** Stage viewport dimensions from ResizeObserver state (used for zero-DOM-read viewport culling). */
  viewportSize?: { width: number; height: number };
  /** Current document revision used to fence drop targets against mid-drag mutations. */
  documentRevision?: number;
  /** External drag source (set when dragging from Component Library while DataTransfer types are hidden during dragover). */
  activeDragSource?: DropSource | null;
  peerSelections?: Array<{
    id: string;
    label: string;
    box: Box;
    accentColor?: SelectableAccentColor;
  }>;
  peerCursors?: Array<{
    id: string;
    name: string;
    kind: 'human' | 'agent' | 'tool';
    point: Point;
    accentColor?: SelectableAccentColor;
    cursorChat?: string | null;
  }>;
  peerSpotlights?: Array<{
    id: string;
    name: string;
    point: Point;
    label?: string | null;
    accentColor?: SelectableAccentColor;
  }>;
  /** Honest architectural Artboard Preloaders for screens currently being synthesized by AI agents. */
  pendingArtboards?: Array<{
    id: string;
    name: string;
    box: Box;
    agentName: string;
    model?: string | null;
    label?: string | null;
    runId?: string | null;
    workerId?: string | null;
    phase: 'loading' | 'settling';
    accentColor?: SelectableAccentColor;
  }>;
  onCancelPendingArtboard?: (runId: string, workerId: string) => void;
  onPendingArtboardSettled?: (id: string) => void;
  /** Non-interactive amber spotlight boxes highlighting elements changed at the active History Mode beat. */
  historySpotlightBoxes?: Array<{ id: string; box: Box }>;
  pins: StagePinItem[];
  draftPin: StageDraftPin | null;
  onCanvasClick: (
    point: Point,
    altKey: boolean,
    hitTarget?: CanvasClickTarget | null,
    shiftKey?: boolean,
  ) => void;
  /** Optional fallback hover probe when placing a comment on a canvas without `interaction.hitTest`. */
  onCommentHover?: (point: Point | null) => void;
  /** Invoked when `interaction.hitTest` resolves a click / double-click / Cmd-click / Shift-click target. */
  onSelectRef?: (ref: NodeRef | null, label?: string, opts?: { additive?: boolean }) => void;
  /** Invoked during drag-to-select (marquee / rubber-band) gestures on the canvas in Select mode. */
  onMarqueeSelect?: (payload: StageMarqueeSelectPayload) => void;
  /** Optional active editing scope ref (e.g. Component Workshop root) forwarded to `interaction.hitTestBox`. */
  marqueeScopeRef?: NodeRef | null;
  /** Invoked when dragging a marquee near viewport edges to smoothly auto-pan the camera. */
  onPanViewport?: (dxScreen: number, dyScreen: number) => void;
  /** Invoked when a frame header strip is clicked. */
  onSelectFrame?: (frameId: string, opts?: { additive?: boolean }) => void;
  /** Invoked when a frame header strip is dragged to a new canvas position. */
  onMoveFrame?: (frameId: string, nextBox: Box, label: string) => void;
  /** Invoked when dragging a component card over the canvas enters/exits (for drag-lock). */
  onDragActiveChange?: (dragging: boolean) => void;
  /** Invoked when a valid component drop is released onto a resolved `DropTarget`. */
  onDropTargetCommit?: (target: DropTarget, source: DropSource) => void;
  onMoveSelected?: (
    dxScreen: number,
    dyScreen: number,
    phase: SelectionGesturePhase,
    coalesceKey: string,
  ) => void;
  onResizeSelected?: (
    scaleRatio: number,
    phase: SelectionGesturePhase,
    coalesceKey: string,
  ) => void;
  /** Exact 8-point independent box resize (corners + edges) for artboards & layout elements. */
  onResizeSelectedBox?: (
    nextBox: Box,
    phase: SelectionGesturePhase,
    coalesceKey: string,
  ) => void;
  /** Outer-corner rotation gesture for rotatable elements / virtual sub-layers. */
  onRotateSelected?: (
    deltaDeg: number,
    phase: SelectionGesturePhase,
    coalesceKey: string,
  ) => void;
  onNudgeSelected?: (dxNorm: number, dyNorm: number) => void;
  /** Invoked when a multi-selection group bounding box is dragged on the canvas (world delta). */
  onMoveSelectedGroup?: (dxWorld: number, dyWorld: number, phase: SelectionGesturePhase) => void;
  /** Invoked when arrow keys nudge an active multi-selection (world CSS pixels: 1px or 10px with Shift). */
  onNudgeSelectedGroup?: (dxPx: number, dyPx: number) => void;
  /** Invoked on double-click of a hit-tested element (for inline text editing / component drill-in). */
  onDoubleClickRef?: (ref: NodeRef, label?: string) => void;
  /** Active zoom-matched inline text editor overlay on the canvas. */
  inlineTextEdit?: { id: string; text: string; box: Box } | null;
  onCommitInlineText?: (id: string, nextText: string) => void;
  onCancelInlineText?: () => void;
  /** Invoked on right-click on the canvas with the hit-tested target and client coordinates. */
  onContextMenuRef?: (ref: NodeRef | null, clientPoint: Point) => void;
  /** Optional rendered context menu portal/overlay anchored to the canvas. */
  canvasContextMenu?: ReactNode;
  onPinClick: (pinId: string) => void;
  onPinReply?: (pinId: string, text: string) => void;
  onPinToggleResolve?: (pinId: string, nextResolved: boolean) => void;
  onPinClose?: () => void;
  onPinCancelActive?: (pinId: string) => void;
  onPinRevertTx?: (txId: string, txGroupId?: string | null) => void;
  onPinTypingChange?: (pinId: string, typing: boolean) => void;
  onPinAnswerPrompt?: (
    entryId: string,
    promptId: string,
    answer: { selectedIds?: string[]; value?: number | null; note?: string | null },
  ) => void;
  onPinSelectGallery?: (entryId: string, galleryId: string, itemId: string) => void;
  onPinReact?: (entryId: string, emoji: string) => void;
  onPinUploadFile?: (pinId: string, file: File) => void;
  resolveBlobUrl?: (sha256: string) => string;
  onDraftPinSubmit: (text: string, isRule: boolean) => void;
  onDraftPinDismiss: () => void;
  /** Active canvas tool id contributed by the current scope's engine (`'select'` = pointer selection). */
  activeCanvasToolId?: string;
  /** CSS cursor for the active non-select canvas tool. */
  activeCanvasToolCursor?: string;
  /** Engine-declared canvas tools whose single-key shortcuts switch the active tool. */
  canvasToolShortcuts?: ReadonlyArray<{ id: string; shortcut?: string }>;
  onSelectCanvasTool?: (toolId: string) => void;
  /** Stage-space bounding box of the active drilled-in scope (or full stage when at root). */
  activeScopeBox?: Box | null;
  /** Optional declarative canvas tool statechart mode (T4) gating hover & gesture exclusivity. */
  toolMode?: CanvasToolMode;
  onToolEvent?: (event: CanvasToolEvent) => void;
  /**
   * Invoked when a non-select canvas tool gesture completes (coordinates normalized to active
   * scope). `context` carries world-px endpoints and the hit-test refs under the gesture start.
   */
  onCanvasToolGesture?: (gesture: CanvasToolGesture, context?: CanvasToolGestureContext) => void;
  /** Multiplayer Doodle pen mode controlled by the bottom stage toolbar (`'off' | 'stroke' | 'arrow'`). */
  doodleMode?: 'off' | 'stroke' | 'arrow';
  /** Active ink color selected from the bottom-bar Doodle pen fan-out. */
  doodleColor?: string;
  /** Human-readable label of the currently selected layer/component (`.pc` AST or stage entity). */
  selectedTargetLabel?: string | null;
  /** Gently dim fulfilled strokes after an AI turn finishes. */
  doodlesDimmed?: boolean;
  doodleStrokes?: StageDoodleStroke[];
  liveDoodleStrokes?: StageDoodleStroke[];
  onDoodleLiveStroke?: (stroke: {
    strokeId: string;
    kind: 'stroke' | 'arrow';
    color: string;
    width: number;
    points: Array<[number, number]>;
  } | null) => void;
  onDoodleStrokeCommit?: (req: {
    kind: 'stroke' | 'arrow';
    color: string;
    width: number;
    points: Array<[number, number]>;
    pointTimesMs?: number[];
    durationMs?: number;
  }) => void;
};

const EMPTY_OVERLAYS: OverlayPrimitive[] = [];

function overlayListSignature(overlays: readonly OverlayPrimitive[]): string {
  if (overlays.length === 0) return '';
  let sig = '';
  for (let i = 0; i < overlays.length; i += 1) {
    const ov = overlays[i]!;
    sig += `${ov.id}|${ov.tone}|${ov.label ?? ''}|${ov.shape.kind}|`;
    if (ov.shape.kind === 'rect') {
      const b = ov.shape.box;
      sig += `${Math.round(b.x * 2)},${Math.round(b.y * 2)},${Math.round(b.width * 2)},${Math.round(b.height * 2)};`;
    } else if (ov.shape.kind === 'point') {
      sig += `${Math.round(ov.shape.x * 2)},${Math.round(ov.shape.y * 2)};`;
    } else if ('points' in ov.shape) {
      sig += `${ov.shape.points.length};`;
    } else {
      sig += 'full;';
    }
  }
  return sig;
}

function ToolsLayerInner(props: ToolsLayerProps) {
  const [inlineDraft, setInlineDraft] = useState('');
  const inlineInputRef = useRef<HTMLInputElement | null>(null);
  const toolsRef = useRef<HTMLDivElement | null>(null);
  const toolsOriginRef = useRef<{ left: number; top: number; vpKey: string } | null>(null);
  const currentVpKey = `${props.viewportSize?.width ?? props.stageSize.width}x${props.viewportSize?.height ?? props.stageSize.height}`;
  const readToolsOrigin = (el: HTMLElement, forceRefresh = false): { left: number; top: number } => {
    const cached = toolsOriginRef.current;
    if (!forceRefresh && cached && cached.vpKey === currentVpKey) {
      return cached;
    }
    const rect = el.getBoundingClientRect();
    const next = { left: rect.left, top: rect.top, vpKey: currentVpKey };
    toolsOriginRef.current = next;
    return next;
  };
  const [previewOffset, setPreviewOffset] = useState<Point>({ x: 0, y: 0 });

  const syncPreviewOffset = () => {
    if (!props.previewCommentOnly) return { x: props.transform.x, y: props.transform.y, z: props.transform.z };
    const toolsEl = toolsRef.current;
    const renderEl = toolsEl?.parentElement?.querySelector('.dw-render-layer') as HTMLElement | null;
    if (!toolsEl || !renderEl) return { x: 0, y: 0, z: 1 };
    const tr = toolsEl.getBoundingClientRect();
    const rr = renderEl.getBoundingClientRect();
    const next = { x: Math.round(rr.left - tr.left), y: Math.round(rr.top - tr.top) };
    setPreviewOffset((prev) => (prev.x === next.x && prev.y === next.y ? prev : next));
    return { x: next.x, y: next.y, z: 1 };
  };

  useEffect(() => {
    if (!props.previewCommentOnly) return;
    syncPreviewOffset();
    const onResize = () => syncPreviewOffset();
    window.addEventListener('resize', onResize);
    return () => window.removeEventListener('resize', onResize);
  }, [props.previewCommentOnly, props.placingComment, props.stageSize.width, props.stageSize.height]);

  const activeTransform: Transform = props.previewCommentOnly
    ? { x: previewOffset.x, y: previewOffset.y, z: 1 }
    : props.transform;

  useEffect(() => {
    if (!props.inlineTextEdit) return;
    setInlineDraft(props.inlineTextEdit.text);
    const id = requestAnimationFrame(() => {
      inlineInputRef.current?.focus();
      inlineInputRef.current?.select();
    });
    return () => cancelAnimationFrame(id);
  }, [props.inlineTextEdit?.id, props.inlineTextEdit?.text]);

  // Target-agnostic live overlay state (bypassing Redux for 60fps hover, measurements, & drag)
  const [hoverOverlays, setHoverOverlaysRaw] = useState<OverlayPrimitive[]>(EMPTY_OVERLAYS);
  const lastHoverSigRef = useRef('');
  const setHoverOverlays = (next: OverlayPrimitive[]) => {
    const sig = overlayListSignature(next);
    if (sig === lastHoverSigRef.current) return;
    lastHoverSigRef.current = sig;
    setHoverOverlaysRaw(next.length === 0 ? EMPTY_OVERLAYS : next);
  };
  const [measureOverlays, setMeasureOverlays] = useState<OverlayPrimitive[]>(EMPTY_OVERLAYS);
  const [observedOverlays, setObservedOverlays] = useState<OverlayPrimitive[]>(EMPTY_OVERLAYS);
  const [dropTarget, setDropTarget] = useState<DropTarget | null>(null);
  const [snapGuides, setSnapGuides] = useState<SelectableSnapGuides | null>(null);
  const [selectionGestureActive, setSelectionGestureActive] = useState(false);
  const [altHeld, setAltHeld] = useState(false);
  const [draggingFrame, setDraggingFrame] = useState<DraggingFrameState | null>(null);
  const [liveToolStroke, setLiveToolStroke] = useState<Array<readonly [number, number]> | null>(
    null,
  );
  const [liveMarquee, setLiveMarquee] = useState<LiveMarqueeState | null>(null);
  const marqueeControllerRef = useRef<MarqueeController | null>(null);
  const marqueeContextRef = useRef<{
    isAllowed: boolean;
    transform: Transform;
    interaction: StageInteractionHost | null | undefined;
    scopeRef: NodeRef | null | undefined;
    documentRevision: number;
    onSelect: ((payload: StageMarqueeSelectPayload) => void) | undefined;
    onToolEvent: ((event: CanvasToolEvent) => void) | undefined;
    onPanViewport: ((dxScreen: number, dyScreen: number) => void) | undefined;
  }>({
    isAllowed: false,
    transform: props.transform,
    interaction: props.interaction,
    scopeRef: props.marqueeScopeRef,
    documentRevision: props.documentRevision ?? 0,
    onSelect: props.onMarqueeSelect,
    onToolEvent: props.onToolEvent,
    onPanViewport: props.onPanViewport,
  });
  const [groupDragOffset, setGroupDragOffset] = useState<GroupDragOffset | null>(null);
  const groupDragCleanupRef = useRef<(() => void) | null>(null);
  const toolStrokeRef = useRef<Array<readonly [number, number]>>([]);
  const toolDrawingRef = useRef(false);
  const toolHitReqSeqRef = useRef(0);
  const doodleColor = props.doodleColor || '#6ee7b7';
  const [localDoodlePts, setLocalDoodlePts] = useState<Array<[number, number]> | null>(null);
  const doodlePtsRef = useRef<Array<[number, number]>>([]);
  const doodleTimesRef = useRef<number[]>([]);
  const doodleStartMsRef = useRef<number>(0);
  const doodleWidthRef = useRef<number>(3);
  const doodleDrawingRef = useRef(false);
  const doodleSeqRef = useRef(0);

  const hoverRefCurrent = useRef<NodeRef | null>(null);
  const hoverReqSeqRef = useRef(0);
  const clickReqSeqRef = useRef(0);
  const dblClickReqSeqRef = useRef(0);
  const contextReqSeqRef = useRef(0);
  const dropReqSeqRef = useRef(0);
  const hoverRafRef = useRef<number | null>(null);
  const pendingMovePtRef = useRef<Point | null>(null);
  const pointerDownPtRef = useRef<Point | null>(null);
  const suppressNextClickRef = useRef(false);

  // Track Option/Alt key state globally so spacing rulers appear/disappear instantly without moving the mouse.
  useEffect(() => {
    const onKeyDown = (e: KeyboardEvent) => {
      if (e.key === 'Alt') setAltHeld(true);
    };
    const onKeyUp = (e: KeyboardEvent) => {
      if (e.key === 'Alt') setAltHeld(false);
    };
    const onBlur = () => setAltHeld(false);
    window.addEventListener('keydown', onKeyDown);
    window.addEventListener('keyup', onKeyUp);
    window.addEventListener('blur', onBlur);
    return () => {
      window.removeEventListener('keydown', onKeyDown);
      window.removeEventListener('keyup', onKeyUp);
      window.removeEventListener('blur', onBlur);
    };
  }, []);

  // Re-run engine `measure()` whenever Alt is held with an active selection.
  useEffect(() => {
    if (!altHeld || !props.interaction?.measure || !props.selectedRef) {
      setMeasureOverlays((prev) => (prev.length === 0 ? prev : EMPTY_OVERLAYS));
      return;
    }
    let cancelled = false;
    void props.interaction
      .measure({
        surfaceId: props.selectedRef.surfaceId,
        from: props.selectedRef,
        to: hoverRefCurrent.current,
      })
      .then((res) => {
        if (!cancelled) setMeasureOverlays(res.length === 0 ? EMPTY_OVERLAYS : res);
      });
    return () => {
      cancelled = true;
    };
  }, [altHeld, props.interaction, props.selectedRef, hoverOverlays]);

  const clearHoverOverlays = () => {
    hoverReqSeqRef.current += 1;
    hoverRefCurrent.current = null;
    setHoverOverlays(EMPTY_OVERLAYS);
    setMeasureOverlays((prev) => (prev.length === 0 ? prev : EMPTY_OVERLAYS));
  };

  // Fast 60fps selection tracking channel for animated engines (Brushwork / 3D) bypassing Redux.
  useEffect(() => {
    // Purge stale hover/measure overlays whenever selection or interaction host switches
    // (e.g., clicking a hovered node, drilling into a live stream, or switching documents).
    clearHoverOverlays();
    const observeFn = props.observeSelection ?? props.interaction?.observeSelection;
    if (!observeFn || !props.selectedRef) {
      setObservedOverlays((prev) => (prev.length === 0 ? prev : EMPTY_OVERLAYS));
      return;
    }
    return observeFn([props.selectedRef], (update) => {
      setObservedOverlays(update.overlays.length === 0 ? EMPTY_OVERLAYS : update.overlays);
    });
  }, [props.observeSelection, props.interaction, props.selectedRef]);

  useEffect(() => {
    return () => {
      if (hoverRafRef.current !== null && typeof cancelAnimationFrame === 'function') {
        cancelAnimationFrame(hoverRafRef.current);
      }
    };
  }, []);

  const hoverAllowed =
    !props.toolMode || props.toolMode === 'idle' || props.toolMode === 'selecting';
  const isDeepHitTest = props.deepHitTest ?? props.placingComment;

  const runHoverHitTest = (screenPt: Point) => {
    if (
      !props.interaction?.hitTest ||
      (!hoverAllowed && !props.placingComment) ||
      draggingFrame ||
      selectionGestureActive
    ) {
      return;
    }
    const xf = props.previewCommentOnly ? syncPreviewOffset() : props.transform;
    const surfacePt = toSurfacePoint(screenPt, xf);
    const reqId = ++hoverReqSeqRef.current;
    const isComment = props.placingComment;
    void props.interaction
      .hitTest({
        requestId: reqId,
        surfaceId: 'main',
        point: surfacePt,
        intent: 'hover',
        deep: isDeepHitTest,
        currentSelection: isComment ? null : (props.selectedRef ?? null),
      })
      .then((res) => {
        if (res.requestId !== hoverReqSeqRef.current) return;
        hoverRefCurrent.current = res.target?.ref ?? null;
        if (!res.target) {
          setHoverOverlays([]);
          return;
        }
        // In regular select mode, avoid duplicating the exact same box on the already-selected node.
        // In Comment mode, always show the emerald target outline + element label pill so the user
        // clearly sees which element the comment will attach to!
        if (!isComment && props.selectedRef && res.target.ref.runtimeId === props.selectedRef.runtimeId) {
          setHoverOverlays([]);
          return;
        }
        if (isComment) {
          const rawChipLabel = res.target.label ?? res.target.ref.runtimeId;
          const chipLabel =
            props.resolveOverlayLabel?.(
              res.target.ref.virtId ?? res.target.ref.runtimeId,
              rawChipLabel,
            ) ?? rawChipLabel;
          setHoverOverlays(
            res.target.overlays.map((ov, idx) => ({
              ...ov,
              tone: 'slot' as const,
              label: idx === 0 ? `◇ ${chipLabel}` : undefined,
            })),
          );
          return;
        }
        setHoverOverlays(
          res.target.overlays.map((ov) => ({ ...ov, label: undefined })),
        );
      });
  };

  const handlePointerMove = (ev: ReactMouseEvent<HTMLDivElement>) => {
    const origin = readToolsOrigin(ev.currentTarget);
    const pt = { x: ev.clientX - origin.left, y: ev.clientY - origin.top };
    if (!props.interaction?.hitTest) {
      if (props.placingComment) {
        props.onCommentHover?.(pt);
      }
      return;
    }
    pendingMovePtRef.current = pt;
    if (hoverRafRef.current !== null) return;
    hoverRafRef.current = requestAnimationFrame(() => {
      hoverRafRef.current = null;
      const latest = pendingMovePtRef.current;
      if (latest) runHoverHitTest(latest);
    });
  };

  const handlePointerLeave = () => {
    toolsOriginRef.current = null;
    clearHoverOverlays();
    if (props.placingComment) {
      props.onCommentHover?.(null);
    }
  };

  const handleClick = (ev: ReactMouseEvent<HTMLDivElement>) => {
    const downPt = pointerDownPtRef.current;
    pointerDownPtRef.current = null;
    if (suppressNextClickRef.current) {
      suppressNextClickRef.current = false;
      return;
    }
    if (downPt && Math.hypot(ev.clientX - downPt.x, ev.clientY - downPt.y) > 5) {
      return;
    }
    const rect = ev.currentTarget.getBoundingClientRect();
    const screenPt: Point = { x: ev.clientX - rect.left, y: ev.clientY - rect.top };

    if (props.placingComment) {
      setHoverOverlays([]);
      props.onCommentHover?.(null);
      if (props.interaction?.hitTest) {
        const xf = props.previewCommentOnly ? syncPreviewOffset() : props.transform;
        const surfacePt = toSurfacePoint(screenPt, xf);
        const reqId = ++clickReqSeqRef.current;
        const deep = isDeepHitTest || ev.metaKey || ev.ctrlKey;
        const intent = deep ? 'deep-select' : 'select';
        void props.interaction
          .hitTest({
            requestId: reqId,
            surfaceId: 'main',
            point: surfacePt,
            intent,
            deep,
            currentSelection: null,
          })
          .then((res) => {
            if (res.requestId !== clickReqSeqRef.current) return;
            const rectOv = res.target?.overlays.find((ov) => ov.shape.kind === 'rect');
            const box = rectOv && rectOv.shape.kind === 'rect' ? rectOv.shape.box : null;
            const clickPt = props.previewCommentOnly
              ? { x: surfacePt.x, y: surfacePt.y }
              : screenPt;
            props.onCanvasClick(
              clickPt,
              ev.altKey,
              res.target
                ? {
                    ref: res.target.ref,
                    label:
                      props.resolveOverlayLabel?.(
                        res.target.ref.virtId ?? res.target.ref.runtimeId,
                        res.target.label ?? null,
                      ) ??
                      res.target.label ??
                      null,
                    box,
                  }
                : null,
            );
          });
        return;
      }
      props.onCanvasClick(screenPt, ev.altKey);
      return;
    }

    if (!props.interaction?.hitTest || !props.onSelectRef) {
      props.onCanvasClick(screenPt, ev.altKey, undefined, ev.shiftKey);
      return;
    }

    // Dismiss active pin or draft pin before selecting elements
    if (props.draftPin) {
      props.onCanvasClick(screenPt, ev.altKey);
      return;
    }

    const surfacePt = toSurfacePoint(screenPt, props.transform);
    const reqId = ++clickReqSeqRef.current;
    const deep = isDeepHitTest || ev.metaKey || ev.ctrlKey;
    const intent = deep ? 'deep-select' : 'select';
    const additive = ev.shiftKey;
    void props.interaction
      .hitTest({
        requestId: reqId,
        surfaceId: 'main',
        point: surfacePt,
        intent,
        deep,
        currentSelection: props.selectedRef ?? null,
      })
      .then((res) => {
        if (res.requestId !== clickReqSeqRef.current) return;
        clearHoverOverlays();
        props.onSelectRef?.(res.target?.ref ?? null, res.target?.label, { additive });
      });
  };

  const handleDoubleClick = (ev: ReactMouseEvent<HTMLDivElement>) => {
    if (props.placingComment) return;
    if (!props.interaction?.hitTest) {
      if (props.selectedRef && props.onDoubleClickRef) {
        ev.stopPropagation();
        clearHoverOverlays();
        props.onDoubleClickRef(props.selectedRef);
      }
      return;
    }
    if (!props.onSelectRef) return;
    const rect = ev.currentTarget.getBoundingClientRect();
    const screenPt: Point = { x: ev.clientX - rect.left, y: ev.clientY - rect.top };
    const surfacePt = toSurfacePoint(screenPt, props.transform);
    const reqId = ++dblClickReqSeqRef.current;
    void props.interaction
      .hitTest({
        requestId: reqId,
        surfaceId: 'main',
        point: surfacePt,
        intent: 'drill-in',
        currentSelection: props.selectedRef ?? null,
      })
      .then((res) => {
        if (res.requestId !== dblClickReqSeqRef.current) return;
        clearHoverOverlays();
        if (res.target && !res.handled) {
          props.onSelectRef?.(res.target.ref, res.target.label);
          props.onDoubleClickRef?.(res.target.ref, res.target.label);
        }
      });
  };

  const handleContextMenu = (ev: ReactMouseEvent<HTMLDivElement>) => {
    if (!props.onContextMenuRef || props.placingComment) return;
    ev.preventDefault();
    ev.stopPropagation();
    const clientPoint: Point = { x: ev.clientX, y: ev.clientY };
    if (!props.interaction?.hitTest) {
      props.onContextMenuRef(props.selectedRef ?? null, clientPoint);
      return;
    }
    const rect = ev.currentTarget.getBoundingClientRect();
    const screenPt: Point = { x: ev.clientX - rect.left, y: ev.clientY - rect.top };
    const surfacePt = toSurfacePoint(screenPt, props.transform);
    const reqId = ++contextReqSeqRef.current;
    void props.interaction
      .hitTest({
        requestId: reqId,
        surfaceId: 'main',
        point: surfacePt,
        intent: 'select',
        currentSelection: props.selectedRef ?? null,
      })
      .then((res) => {
        if (res.requestId !== contextReqSeqRef.current) return;
        if (res.target) {
          props.onSelectRef?.(res.target.ref, res.target.label);
        }
        props.onContextMenuRef?.(res.target?.ref ?? props.selectedRef ?? null, clientPoint);
      });
  };

  const readDragSource = (ev: ReactDragEvent<HTMLDivElement>): DropSource | null => {
    if (props.activeDragSource) return props.activeDragSource;
    try {
      const raw = ev.dataTransfer.getData(DOTWORK_COMPONENT_DRAG_MIME);
      if (!raw) return null;
      return JSON.parse(raw) as DropSource;
    } catch {
      return null;
    }
  };

  const handleDragOver = (ev: ReactDragEvent<HTMLDivElement>) => {
    const hasComponentMime =
      Boolean(props.activeDragSource) ||
      Array.from(ev.dataTransfer.types).includes(DOTWORK_COMPONENT_DRAG_MIME);
    if (!hasComponentMime) return;

    ev.preventDefault();
    ev.stopPropagation();
    ev.dataTransfer.dropEffect =
      dropTarget?.acceptance.status === 'rejected' ? 'none' : 'copy';
    props.onDragActiveChange?.(true);
    props.onToolEvent?.({
      type: 'dropEnter',
      targetId: dropTarget?.id ?? null,
    });

    const source = readDragSource(ev);
    if (!source || !props.interaction?.resolveDropTargets) return;

    const rect = ev.currentTarget.getBoundingClientRect();
    const screenPt: Point = { x: ev.clientX - rect.left, y: ev.clientY - rect.top };
    const surfacePt = toSurfacePoint(screenPt, props.transform);
    const reqId = ++dropReqSeqRef.current;
    void props.interaction
      .resolveDropTargets({
        requestId: reqId,
        surfaceId: 'main',
        point: surfacePt,
        source,
        documentRevision: props.documentRevision ?? 0,
      })
      .then((targets) => {
        if (reqId !== dropReqSeqRef.current) return;
        setDropTarget(targets[0] ?? null);
      });
  };

  const handleDragLeave = (ev: ReactDragEvent<HTMLDivElement>) => {
    if (ev.currentTarget !== ev.target) return;
    dropReqSeqRef.current += 1;
    setDropTarget(null);
    props.onDragActiveChange?.(false);
    props.onToolEvent?.({ type: 'dropEnd' });
  };

  const handleDrop = (ev: ReactDragEvent<HTMLDivElement>) => {
    const source = readDragSource(ev);
    if (!source) return;
    ev.preventDefault();
    ev.stopPropagation();
    props.onDragActiveChange?.(false);
    props.onToolEvent?.({ type: 'dropEnd' });

    const currentTarget = dropTarget;
    setDropTarget(null);

    if (currentTarget && currentTarget.acceptance.status === 'accepted') {
      props.onDropTargetCommit?.(currentTarget, source);
      return;
    }

    // Re-resolve synchronously on drop if pointer moved rapidly before dragOver settled
    if (props.interaction?.resolveDropTargets) {
      const rect = ev.currentTarget.getBoundingClientRect();
      const surfacePt = toSurfacePoint(
        { x: ev.clientX - rect.left, y: ev.clientY - rect.top },
        props.transform,
      );
      const reqId = ++dropReqSeqRef.current;
      void props.interaction
        .resolveDropTargets({
          requestId: reqId,
          surfaceId: 'main',
          point: surfacePt,
          source,
          documentRevision: props.documentRevision ?? 0,
        })
        .then((targets) => {
          const best = targets[0];
          if (best && best.acceptance.status === 'accepted') {
            props.onDropTargetCommit?.(best, source);
          }
        });
    }
  };

  const isDoodleActive = Boolean(props.doodleMode && props.doodleMode !== 'off');
  const isActiveDrawTool = Boolean(
    !isDoodleActive &&
      !props.placingComment &&
      props.activeCanvasToolId &&
      props.activeCanvasToolId !== 'select' &&
      props.onCanvasToolGesture,
  );

  const normalizeSurfacePointForScope = (surfacePt: Point): readonly [number, number] => {
    const scopeBox = props.activeScopeBox;
    if (scopeBox && scopeBox.width > 1 && scopeBox.height > 1) {
      return [
        Math.max(0, Math.min(1, (surfacePt.x - scopeBox.x) / scopeBox.width)),
        Math.max(0, Math.min(1, (surfacePt.y - scopeBox.y) / scopeBox.height)),
      ];
    }
    return [
      Math.max(0, Math.min(1, surfacePt.x / Math.max(1, props.stageSize.width))),
      Math.max(0, Math.min(1, surfacePt.y / Math.max(1, props.stageSize.height))),
    ];
  };

  const isMarqueeAllowed = Boolean(
    props.onMarqueeSelect &&
      hoverAllowed &&
      !isDoodleActive &&
      !isActiveDrawTool &&
      !props.placingComment &&
      !props.previewCommentOnly &&
      !props.inlineTextEdit &&
      !draggingFrame &&
      !groupDragOffset &&
      !selectionGestureActive,
  );

  marqueeContextRef.current = {
    isAllowed: isMarqueeAllowed,
    transform: props.transform,
    interaction: props.interaction,
    scopeRef: props.marqueeScopeRef,
    documentRevision: props.documentRevision ?? 0,
    onSelect: props.onMarqueeSelect,
    onToolEvent: props.onToolEvent,
    onPanViewport: props.onPanViewport,
  };

  if (!marqueeControllerRef.current) {
    marqueeControllerRef.current = createMarqueeController({
      isAllowed: () => marqueeContextRef.current.isAllowed,
      getTransform: () => marqueeContextRef.current.transform,
      getStageElement: () => toolsRef.current,
      getInteraction: () => marqueeContextRef.current.interaction,
      getScopeRef: () => marqueeContextRef.current.scopeRef,
      getFenceContext: () => ({
        docGeneration: marqueeContextRef.current.documentRevision,
        surfaceId: marqueeContextRef.current.scopeRef?.surfaceId ?? 'main',
        layoutRevision: marqueeContextRef.current.documentRevision,
      }),
      onLiveMarqueeChange: setLiveMarquee,
      onSelect: (payload) => marqueeContextRef.current.onSelect?.(payload),
      onToolEvent: (event) => marqueeContextRef.current.onToolEvent?.(event),
      onPanViewport: (dx, dy) => marqueeContextRef.current.onPanViewport?.(dx, dy),
      onActivateDrag: () => {
        suppressNextClickRef.current = true;
        clearHoverOverlays();
      },
    });
  }

  // Cleanup any in-flight marquee or multi-selection group drag on unmount.
  useEffect(() => {
    return () => {
      marqueeControllerRef.current?.dispose();
      groupDragCleanupRef.current?.();
      groupDragCleanupRef.current = null;
    };
  }, []);

  // Arrow-key nudge (1px, or 10px with Shift) for active multi-selections.
  const onNudgeSelectedGroupRef = useRef(props.onNudgeSelectedGroup);
  onNudgeSelectedGroupRef.current = props.onNudgeSelectedGroup;
  const hasMultiSelection = Boolean(props.selected && (props.extraSelected?.length ?? 0) > 0);
  const hasGroupNudge = Boolean(props.onNudgeSelectedGroup);
  useEffect(() => {
    if (
      !hasMultiSelection ||
      !hasGroupNudge ||
      props.placingComment ||
      props.previewCommentOnly ||
      props.inlineTextEdit
    ) {
      return;
    }
    const onKeyDown = (e: KeyboardEvent) => {
      if (e.metaKey || e.ctrlKey || e.altKey || e.defaultPrevented) return;
      const nudgeGroup = onNudgeSelectedGroupRef.current;
      if (!nudgeGroup) return;
      const target = e.target as HTMLElement | null;
      if (
        target &&
        (target.tagName === 'INPUT' ||
          target.tagName === 'TEXTAREA' ||
          target.tagName === 'SELECT' ||
          target.isContentEditable)
      ) {
        return;
      }
      const stepPx = e.shiftKey ? 10 : 1;
      if (e.key === 'ArrowLeft') {
        e.preventDefault();
        nudgeGroup(-stepPx, 0);
      } else if (e.key === 'ArrowRight') {
        e.preventDefault();
        nudgeGroup(stepPx, 0);
      } else if (e.key === 'ArrowUp') {
        e.preventDefault();
        nudgeGroup(0, -stepPx);
      } else if (e.key === 'ArrowDown') {
        e.preventDefault();
        nudgeGroup(0, stepPx);
      }
    };
    window.addEventListener('keydown', onKeyDown);
    return () => window.removeEventListener('keydown', onKeyDown);
  }, [
    hasMultiSelection,
    hasGroupNudge,
    props.placingComment,
    props.previewCommentOnly,
    props.inlineTextEdit,
  ]);

  const handleToolPointerDown = (ev: ReactPointerEvent<HTMLDivElement>) => {
    suppressNextClickRef.current = false;
    if (!isActiveDrawTool) {
      if (ev.button === 0) {
        pointerDownPtRef.current = { x: ev.clientX, y: ev.clientY };
        const targetEl = ev.target as HTMLElement | null;
        const canStartFromOverlayWithMod =
          Boolean(ev.shiftKey || ev.metaKey || ev.ctrlKey) &&
          Boolean(
            targetEl?.classList?.contains('dw-selectable') ||
              targetEl?.dataset?.testid === 'multi-selection-group-box',
          );
        if (ev.target === ev.currentTarget || canStartFromOverlayWithMod) {
          marqueeControllerRef.current?.handlePointerDown(ev, ev.currentTarget);
        }
      }
      return;
    }
    if (ev.button !== 0) return;
    ev.stopPropagation();
    ev.currentTarget.setPointerCapture(ev.pointerId);
    const origin = readToolsOrigin(ev.currentTarget, true);
    const screenPt: readonly [number, number] = [ev.clientX - origin.left, ev.clientY - origin.top];
    toolDrawingRef.current = true;
    toolStrokeRef.current = [screenPt];
    setLiveToolStroke([screenPt]);
    props.onToolEvent?.({
      type: 'drawStart',
      toolId: props.activeCanvasToolId ?? 'draw',
      point: screenPt,
    });
  };

  const handleToolPointerMove = (ev: ReactPointerEvent<HTMLDivElement>) => {
    if (!toolDrawingRef.current) {
      if (marqueeControllerRef.current?.handlePointerMove(ev, ev.currentTarget)) {
        ev.stopPropagation();
      }
      return;
    }
    ev.stopPropagation();
    const origin = readToolsOrigin(ev.currentTarget);
    const screenPt: readonly [number, number] = [ev.clientX - origin.left, ev.clientY - origin.top];
    const prev = toolStrokeRef.current[toolStrokeRef.current.length - 1];
    if (!prev || Math.hypot(screenPt[0] - prev[0], screenPt[1] - prev[1]) >= 4) {
      toolStrokeRef.current = [...toolStrokeRef.current, screenPt];
      setLiveToolStroke(toolStrokeRef.current);
      props.onToolEvent?.({ type: 'drawMove', point: screenPt });
    }
  };

  const handleToolPointerUp = (ev: ReactPointerEvent<HTMLDivElement>) => {
    if (!toolDrawingRef.current) {
      if (marqueeControllerRef.current?.handlePointerUp(ev, ev.currentTarget)) {
        ev.stopPropagation();
      }
      return;
    }
    ev.stopPropagation();
    toolDrawingRef.current = false;
    const rawScreenPts = toolStrokeRef.current;
    toolStrokeRef.current = [];
    setLiveToolStroke(null);
    props.onToolEvent?.({ type: 'drawEnd' });
    const emitGesture = props.onCanvasToolGesture;
    if (!props.activeCanvasToolId || !emitGesture || rawScreenPts.length === 0) return;
    const worldPts = rawScreenPts.map(([sx, sy]) => toSurfacePoint({ x: sx, y: sy }, props.transform));
    const normPts = worldPts.map((pt) => normalizeSurfacePointForScope(pt));
    const scopeBox = props.activeScopeBox;
    const gesture: CanvasToolGesture = {
      toolId: props.activeCanvasToolId,
      points: normPts,
      start: normPts[0]!,
      end: normPts[normPts.length - 1]!,
      surfaceSize: scopeBox
        ? { width: scopeBox.width, height: scopeBox.height }
        : { width: props.stageSize.width, height: props.stageSize.height },
      shiftKey: ev.shiftKey,
      altKey: ev.altKey,
    };
    const worldStart = worldPts[0]!;
    const worldEnd = worldPts[worldPts.length - 1]!;
    const interaction = props.interaction;
    if (!interaction?.hitTest) {
      emitGesture(gesture, { worldStart, worldEnd, hitTested: false, hitRefs: [] });
      return;
    }
    // Resolve the element/frame under the gesture start so engines insert into the hit container.
    const reqId = ++toolHitReqSeqRef.current;
    void interaction
      .hitTest({
        requestId: reqId,
        surfaceId: 'main',
        point: worldStart,
        intent: 'select',
        currentSelection: null,
      })
      .then(
        (res) => {
          // Every completed gesture commits exactly once (never dropped as "stale").
          const hitRefs: NodeRef[] = [];
          const pushRef = (ref: NodeRef | null | undefined) => {
            if (ref && !hitRefs.includes(ref)) hitRefs.push(ref);
          };
          pushRef(res.target?.ref);
          for (let i = res.path.length - 1; i >= 0; i -= 1) pushRef(res.path[i]!.ref);
          emitGesture(gesture, { worldStart, worldEnd, hitTested: true, hitRefs });
        },
        () => emitGesture(gesture, { worldStart, worldEnd, hitTested: false, hitRefs: [] }),
      );
  };

  const handleToolPointerCancel = (ev: ReactPointerEvent<HTMLDivElement>) => {
    if (marqueeControllerRef.current?.hasCandidate()) {
      ev.stopPropagation();
      marqueeControllerRef.current.cancel(ev.currentTarget);
    }
  };

  const handleDoodlePointerDown = (ev: ReactPointerEvent<HTMLDivElement>) => {
    if (!isDoodleActive || ev.button !== 0) return;
    ev.stopPropagation();
    ev.currentTarget.setPointerCapture(ev.pointerId);
    const origin = readToolsOrigin(ev.currentTarget, true);
    const worldPt = toSurfacePoint(
      { x: ev.clientX - origin.left, y: ev.clientY - origin.top },
      props.transform,
    );
    const pt: [number, number] = [Math.round(worldPt.x * 10) / 10, Math.round(worldPt.y * 10) / 10];
    const strokeWidth =
      ev.pointerType === 'pen' && Number.isFinite(ev.pressure) && ev.pressure > 0
        ? Math.round((1.6 + Math.min(1, ev.pressure) * 4.8) * 10) / 10
        : 3;
    doodleDrawingRef.current = true;
    doodleSeqRef.current += 1;
    doodleStartMsRef.current = ev.timeStamp;
    doodlePtsRef.current = [pt];
    doodleTimesRef.current = [0];
    doodleWidthRef.current = strokeWidth;
    setLocalDoodlePts([pt]);
    props.onDoodleLiveStroke?.({
      strokeId: `live-${doodleSeqRef.current}`,
      kind: props.doodleMode === 'arrow' ? 'arrow' : 'stroke',
      color: doodleColor,
      width: strokeWidth,
      points: [pt],
    });
  };

  const handleDoodlePointerMove = (ev: ReactPointerEvent<HTMLDivElement>) => {
    if (!doodleDrawingRef.current) return;
    ev.stopPropagation();
    const origin = readToolsOrigin(ev.currentTarget);
    const worldPt = toSurfacePoint(
      { x: ev.clientX - origin.left, y: ev.clientY - origin.top },
      props.transform,
    );
    const pt: [number, number] = [Math.round(worldPt.x * 10) / 10, Math.round(worldPt.y * 10) / 10];
    if (ev.pointerType === 'pen' && Number.isFinite(ev.pressure) && ev.pressure > 0) {
      const sampleW = 1.6 + Math.min(1, ev.pressure) * 4.8;
      doodleWidthRef.current = Math.round((doodleWidthRef.current * 0.7 + sampleW * 0.3) * 10) / 10;
    }
    const prev = doodlePtsRef.current[doodlePtsRef.current.length - 1];
    if (!prev || Math.hypot(pt[0] - prev[0], pt[1] - prev[1]) >= 4) {
      const dtMs = Math.max(0, Math.round(ev.timeStamp - doodleStartMsRef.current));
      doodlePtsRef.current = [...doodlePtsRef.current, pt];
      doodleTimesRef.current = [...doodleTimesRef.current, dtMs];
      setLocalDoodlePts(doodlePtsRef.current);
      props.onDoodleLiveStroke?.({
        strokeId: `live-${doodleSeqRef.current}`,
        kind: props.doodleMode === 'arrow' ? 'arrow' : 'stroke',
        color: doodleColor,
        width: doodleWidthRef.current,
        points: doodlePtsRef.current,
      });
    }
  };

  const abortDoodleStroke = (ev?: ReactPointerEvent<HTMLDivElement>) => {
    if (!doodleDrawingRef.current) return;
    if (ev && ev.currentTarget.hasPointerCapture?.(ev.pointerId)) {
      try {
        ev.currentTarget.releasePointerCapture(ev.pointerId);
      } catch {
        /* ignore */
      }
    }
    doodleDrawingRef.current = false;
    doodlePtsRef.current = [];
    doodleTimesRef.current = [];
    doodleWidthRef.current = 3;
    setLocalDoodlePts(null);
    props.onDoodleLiveStroke?.(null);
  };

  useEffect(() => {
    if (!isDoodleActive && doodleDrawingRef.current) {
      abortDoodleStroke();
    }
  }, [isDoodleActive]);

  useEffect(() => {
    const tools = props.canvasToolShortcuts;
    if (!tools || tools.length <= 1 || !props.onSelectCanvasTool) return;
    const onKeyDown = (e: KeyboardEvent) => {
      if (e.metaKey || e.ctrlKey || e.altKey || e.defaultPrevented) return;
      const target = e.target as HTMLElement | null;
      if (
        target &&
        (target.tagName === 'INPUT' ||
          target.tagName === 'TEXTAREA' ||
          target.tagName === 'SELECT' ||
          target.isContentEditable)
      ) {
        return;
      }
      const key = e.key.toUpperCase();
      const matched = tools.find((t) => t.shortcut?.toUpperCase() === key);
      if (matched) {
        props.onSelectCanvasTool?.(matched.id);
      }
    };
    window.addEventListener('keydown', onKeyDown);
    return () => window.removeEventListener('keydown', onKeyDown);
  }, [props.canvasToolShortcuts, props.onSelectCanvasTool]);

  const handleDoodlePointerUp = (ev: ReactPointerEvent<HTMLDivElement>) => {
    if (!doodleDrawingRef.current) return;
    ev.stopPropagation();
    if (ev.currentTarget.hasPointerCapture?.(ev.pointerId)) {
      try {
        ev.currentTarget.releasePointerCapture(ev.pointerId);
      } catch {
        /* ignore */
      }
    }
    doodleDrawingRef.current = false;
    const pts = doodlePtsRef.current;
    const times = doodleTimesRef.current;
    const durationMs = Math.max(
      times[times.length - 1] ?? 0,
      Math.round(ev.timeStamp - doodleStartMsRef.current),
    );
    const finalWidth = doodleWidthRef.current;
    doodlePtsRef.current = [];
    doodleTimesRef.current = [];
    doodleWidthRef.current = 3;
    setLocalDoodlePts(null);
    props.onDoodleLiveStroke?.(null);
    if (!isDoodleActive) return;
    if (pts.length >= 2) {
      // Keep every freehand pen stroke 100% faithful to what the user actually drew —
      // never rewrite shapes into synthetic arrows or override the chosen ink color.
      props.onDoodleStrokeCommit?.({
        kind: props.doodleMode === 'arrow' ? 'arrow' : 'stroke',
        color: doodleColor,
        width: finalWidth,
        points: pts,
        pointTimesMs: times.length === pts.length ? times : undefined,
        durationMs: durationMs > 0 ? durationMs : undefined,
      });
    }
  };

  const handleDoodlePointerCancel = (ev: ReactPointerEvent<HTMLDivElement>) => {
    if (!doodleDrawingRef.current) return;
    ev.stopPropagation();
    abortDoodleStroke(ev);
  };

  const allDoodleStrokes: StageDoodleStroke[] = [
    ...(props.doodleStrokes ?? []),
    ...(props.liveDoodleStrokes ?? []),
    ...(localDoodlePts && localDoodlePts.length >= 2
      ? [
          {
            id: 'local-doodle-preview',
            kind: props.doodleMode === 'arrow' ? ('arrow' as const) : ('stroke' as const),
            authorName: 'You',
            color: doodleColor,
            width: doodleWidthRef.current,
            points: localDoodlePts,
          },
        ]
      : []),
  ];

  const draftPinTargetOverlays: OverlayPrimitive[] =
    props.draftPin?.targetBox && (props.previewCommentOnly || observedOverlays.length === 0)
      ? [
          {
            id: 'draft-pin-target',
            tone: 'slot',
            shape: { kind: 'rect', box: props.draftPin.targetBox },
            label: props.draftPin.entityName ? `◇ ${props.draftPin.entityName}` : undefined,
          },
        ]
      : [];

  const resolvedObservedOverlays: OverlayPrimitive[] = props.resolveOverlayLabel
    ? observedOverlays.map((ov) => {
        if (!ov.label) return ov;
        const resolved = props.resolveOverlayLabel!(
          props.selectedRef?.virtId ?? props.selectedRef?.runtimeId ?? ov.id,
          ov.label,
        );
        return resolved && resolved !== ov.label ? { ...ov, label: resolved } : ov;
      })
    : observedOverlays;

  const combinedOverlays: OverlayPrimitive[] = props.previewCommentOnly
    ? [...draftPinTargetOverlays, ...hoverOverlays]
    : [
        ...resolvedObservedOverlays,
        ...draftPinTargetOverlays,
        ...hoverOverlays,
        ...measureOverlays,
        ...(dropTarget?.overlays ?? []),
      ];

  if (props.previewCommentOnly) {
    return (
      <div
        ref={toolsRef}
        className={`dw-tools-layer${props.placingComment || isDoodleActive ? ' dw-tools-layer--interactive' : ''}${props.placingComment ? ' dw-tools-layer--comment' : ''}`}
        data-testid="tools-layer"
        style={isDoodleActive ? { cursor: 'crosshair', zIndex: 25, pointerEvents: 'auto' } : undefined}
        onPointerDown={isDoodleActive ? handleDoodlePointerDown : undefined}
        onPointerMove={isDoodleActive ? handleDoodlePointerMove : undefined}
        onPointerUp={isDoodleActive ? handleDoodlePointerUp : undefined}
        onPointerCancel={isDoodleActive ? handleDoodlePointerCancel : undefined}
        onLostPointerCapture={isDoodleActive ? handleDoodlePointerCancel : undefined}
        onMouseMove={props.placingComment && !isDoodleActive ? handlePointerMove : undefined}
        onMouseLeave={props.placingComment && !isDoodleActive ? handlePointerLeave : undefined}
        onClick={isDoodleActive ? (e) => e.stopPropagation() : props.placingComment ? handleClick : undefined}
      >
        <DoodleLayer
          strokes={allDoodleStrokes}
          transform={activeTransform}
          visible={allDoodleStrokes.length > 0}
          dimmed={Boolean(props.doodlesDimmed)}
        />
        <OverlayRenderer
          overlays={combinedOverlays}
          transform={activeTransform}
          stageSize={props.stageSize}
        />
        <PinOverlayLayer
          stageSize={props.stageSize}
          transform={activeTransform}
          pins={props.pins}
          draftPin={props.draftPin}
          selectedTargetLabel={props.selectedTargetLabel ?? props.selected?.label ?? null}
          activeSketchCount={0}
          doodleColor={doodleColor}
          onPinClick={props.onPinClick}
          onPinReply={props.onPinReply}
          onPinToggleResolve={props.onPinToggleResolve}
          onPinClose={props.onPinClose}
          onPinCancelActive={props.onPinCancelActive}
          onPinRevertTx={props.onPinRevertTx}
          onPinTypingChange={props.onPinTypingChange}
          onPinAnswerPrompt={props.onPinAnswerPrompt}
          onPinSelectGallery={props.onPinSelectGallery}
          onPinReact={props.onPinReact}
          onPinUploadFile={props.onPinUploadFile}
          resolveBlobUrl={props.resolveBlobUrl}
          onDraftPinSubmit={props.onDraftPinSubmit}
          onDraftPinDismiss={props.onDraftPinDismiss}
        />
      </div>
    );
  }

  return (
    <div
      ref={toolsRef}
      className={`dw-tools-layer${props.interaction || isActiveDrawTool || isDoodleActive ? ' dw-tools-layer--interactive' : ''}${props.placingComment ? ' dw-tools-layer--comment' : ''}`}
      data-testid="tools-layer"
      style={
        isDoodleActive
          ? { cursor: 'crosshair', zIndex: 25, pointerEvents: 'auto' }
          : isActiveDrawTool
            ? { cursor: props.activeCanvasToolCursor ?? 'crosshair' }
            : undefined
      }
      onPointerDown={isDoodleActive ? handleDoodlePointerDown : handleToolPointerDown}
      onPointerMove={isDoodleActive ? handleDoodlePointerMove : handleToolPointerMove}
      onPointerUp={isDoodleActive ? handleDoodlePointerUp : handleToolPointerUp}
      onPointerCancel={isDoodleActive ? handleDoodlePointerCancel : handleToolPointerCancel}
      onLostPointerCapture={isDoodleActive ? handleDoodlePointerCancel : handleToolPointerCancel}
      onMouseMove={isDoodleActive || isActiveDrawTool || liveMarquee || groupDragOffset ? undefined : handlePointerMove}
      onMouseLeave={isDoodleActive || isActiveDrawTool || liveMarquee || groupDragOffset ? undefined : handlePointerLeave}
      onClick={isDoodleActive || isActiveDrawTool ? (e) => e.stopPropagation() : handleClick}
      onDoubleClick={isDoodleActive || isActiveDrawTool ? (e) => e.stopPropagation() : handleDoubleClick}
      onContextMenu={handleContextMenu}
      onDragOver={handleDragOver}
      onDragLeave={handleDragLeave}
      onDrop={handleDrop}
    >
      <DoodleLayer
        strokes={allDoodleStrokes}
        transform={props.transform}
        visible={allDoodleStrokes.length > 0}
        dimmed={Boolean(props.doodlesDimmed)}
      />
      {liveToolStroke && liveToolStroke.length > 0 ? (
        <svg
          data-testid="live-tool-stroke"
          style={{
            position: 'absolute',
            inset: 0,
            width: '100%',
            height: '100%',
            pointerEvents: 'none',
            zIndex: 25,
          }}
          aria-hidden="true"
        >
          {liveToolStroke.length >= 2 ? (
            <polyline
              points={liveToolStroke.map(([x, y]) => `${x},${y}`).join(' ')}
              fill="none"
              stroke="rgba(103, 232, 249, 0.92)"
              strokeWidth="2.5"
              strokeLinecap="round"
              strokeLinejoin="round"
              strokeDasharray="6 4"
            />
          ) : null}
          <circle
            cx={liveToolStroke[0]![0]}
            cy={liveToolStroke[0]![1]}
            r="5"
            fill="rgba(103, 232, 249, 0.9)"
          />
          {liveToolStroke.length >= 2 ? (
            <circle
              cx={liveToolStroke[liveToolStroke.length - 1]![0]}
              cy={liveToolStroke[liveToolStroke.length - 1]![1]}
              r="6"
              fill="none"
              stroke="rgba(192, 132, 252, 0.95)"
              strokeWidth="2"
            />
          ) : null}
        </svg>
      ) : null}
      {/* Live marquee / rubber-band selection rectangle (world-anchored so edge auto-pan stays pinned) */}
      <MarqueeOverlay
        marquee={liveMarquee}
        transform={props.transform}
        selectedCount={(props.selected ? 1 : 0) + (props.extraSelected?.length ?? 0)}
      />

      <FrameHeadersLayer
        frameHeaders={props.frameHeaders}
        transform={props.transform}
        viewportSize={props.viewportSize ?? props.stageSize}
        draggingFrame={draggingFrame}
        groupDragOffset={groupDragOffset}
        onDraggingFrameChange={setDraggingFrame}
        onSelectFrame={props.onSelectFrame}
        onMoveFrame={props.onMoveFrame}
      />

      {/* Incompatible drop target dimming veil + rejection badge */}
      {dropTarget && dropTarget.acceptance.status === 'rejected' ? (
        <div
          data-testid="incompatible-drop-veil"
          style={{
            position: 'absolute',
            inset: 0,
            background: 'rgba(8, 10, 16, 0.45)',
            pointerEvents: 'none',
            zIndex: 25,
            display: 'flex',
            alignItems: 'flex-start',
            justifyContent: 'center',
            paddingTop: 52,
          }}
        >
          <div
            style={{
              padding: '6px 12px',
              borderRadius: 999,
              background: 'rgba(127, 29, 29, 0.92)',
              border: '1px solid rgba(248, 113, 113, 0.45)',
              color: '#fee2e2',
              fontSize: 12,
              fontWeight: 500,
              boxShadow: '0 8px 24px rgba(0,0,0,0.35)',
            }}
          >
            {dropTarget.acceptance.reason}
          </div>
        </div>
      ) : null}

      {/* Target-agnostic SVG + badge overlay layer (hover, measurements, slots, drop beams, quads, 60fps tracking) */}
      <OverlayRenderer
        overlays={combinedOverlays}
        transform={props.transform}
        stageSize={props.stageSize}
      />

      {props.highlighted ? (
        <Selectable
          label={props.highlighted.label}
          box={props.highlighted.box}
          transform={props.transform}
          variant="hover"
        />
      ) : null}

      {(props.peerSelections ?? []).map((peer) => (
        <Selectable
          key={peer.id}
          label={peer.label}
          box={peer.box}
          transform={props.transform}
          variant="peer"
          accentColor={peer.accentColor}
        />
      ))}

      {(props.pendingArtboards ?? []).map((pending) => {
        const sx = pending.box.x * props.transform.z + props.transform.x;
        const sy = pending.box.y * props.transform.z + props.transform.y;
        const sw = Math.max(24, pending.box.width * props.transform.z);
        const sh = Math.max(24, pending.box.height * props.transform.z);
        const accent = pending.accentColor?.stroke ?? '#7dd3fc';
        const chipBg = pending.accentColor?.chipBg ?? accent;
        const chipInk = pending.accentColor?.chipInk ?? '#0a0b0e';
        const radius = Math.max(6, Math.min(20, Math.round(14 * props.transform.z)));
        const settling = pending.phase === 'settling';
        const showSpinner = sw >= 48 && sh >= 48;
        const showWireframe = sw >= 100 && sh >= 110;
        return (
          <div
            key={`pending-artboard-${pending.id}`}
            data-testid={`pending-artboard-${pending.id}`}
            className={
              settling
                ? 'dw-artboard-preloader dw-artboard-preloader--settling'
                : 'dw-artboard-preloader'
            }
            onTransitionEnd={(e) => {
              if (settling && e.propertyName === 'opacity') {
                props.onPendingArtboardSettled?.(pending.id);
              }
            }}
            style={{
              left: 0,
              top: 0,
              transform: `translate3d(${Math.round(sx)}px, ${Math.round(sy)}px, 0)`,
              width: Math.round(sw),
              height: Math.round(sh),
              borderRadius: radius,
              borderColor: accent,
              boxShadow: `0 0 0 1px ${accent}33, 0 16px 40px rgba(0, 0, 0, 0.36)`,
              ['--dw-preloader-accent' as string]: accent,
            }}
          >
            <div className="dw-artboard-preloader-header">
              <span
                className="dw-artboard-preloader-agent"
                style={{ background: chipBg, color: chipInk }}
              >
                <span className="dw-artboard-preloader-dot" />
                <span>{pending.agentName}</span>
                {pending.model ? (
                  <span className="dw-artboard-preloader-model">· {pending.model}</span>
                ) : null}
              </span>
              {pending.runId && pending.workerId && props.onCancelPendingArtboard ? (
                <button
                  type="button"
                  className="dw-artboard-preloader-stop"
                  title={`Stop ${pending.agentName}`}
                  onClick={(e) => {
                    e.stopPropagation();
                    props.onCancelPendingArtboard?.(pending.runId!, pending.workerId!);
                  }}
                >
                  ×
                </button>
              ) : null}
            </div>

            <div className="dw-artboard-preloader-surface" style={{ borderRadius: radius }}>
              <div className="dw-artboard-preloader-grid" />
              <div className="dw-artboard-preloader-shimmer" />
              {showWireframe ? (
                <div className="dw-artboard-preloader-skeleton" aria-hidden="true">
                  <div className="dw-artboard-skel-bar dw-artboard-skel-bar--sm" />
                  <div className="dw-artboard-skel-block" />
                  <div className="dw-artboard-skel-row">
                    <div className="dw-artboard-skel-tile" />
                    <div className="dw-artboard-skel-tile" />
                  </div>
                </div>
              ) : null}
              {showSpinner ? (
                <span
                  className="dw-artboard-preloader-spinner"
                  style={{ borderTopColor: accent }}
                  aria-hidden="true"
                />
              ) : null}
            </div>
          </div>
        );
      })}

      {(props.peerCursors ?? []).map((cursor) => {
        const sx = cursor.point.x * props.transform.z + props.transform.x;
        const sy = cursor.point.y * props.transform.z + props.transform.y;
        const fill = cursor.accentColor?.stroke ?? '#6ee7b7';
        const chipBg = cursor.accentColor?.chipBg ?? fill;
        const chipInk = cursor.accentColor?.chipInk ?? '#0a0b0e';
        return (
          <div
            key={`cursor-${cursor.id}`}
            data-testid={`peer-cursor-${cursor.id}`}
            style={{
              position: 'absolute',
              left: 0,
              top: 0,
              transform: `translate3d(${Math.round(sx)}px, ${Math.round(sy)}px, 0)`,
              transition:
                cursor.kind === 'agent'
                  ? 'transform 240ms cubic-bezier(0.22, 1, 0.36, 1)'
                  : 'transform 90ms linear',
              pointerEvents: 'none',
              zIndex: 18,
              display: 'inline-flex',
              alignItems: 'flex-start',
              gap: 3,
            }}
          >
            <svg
              width="22"
              height="22"
              viewBox="0 0 24 24"
              fill="none"
              aria-hidden="true"
              style={{
                flexShrink: 0,
                filter: 'drop-shadow(0 2px 5px rgba(0, 0, 0, 0.45))',
              }}
            >
              <path
                d="M3.5 2.5L20 10.2L12.6 12.8L10 20.2L3.5 2.5Z"
                fill={fill}
                stroke="#0a0b0e"
                strokeWidth="1.6"
                strokeLinejoin="round"
              />
            </svg>
            <span
              style={{
                marginTop: 16,
                marginLeft: -2,
                display: 'inline-flex',
                flexDirection: 'column',
                alignItems: 'flex-start',
                gap: 5,
              }}
            >
              <span
                style={{
                  padding: '3px 9px',
                  borderRadius: 999,
                  background: chipBg,
                  color: chipInk,
                  fontSize: 12,
                  fontWeight: 600,
                  lineHeight: 1.25,
                  whiteSpace: 'nowrap',
                  border: '1px solid rgba(10, 11, 14, 0.22)',
                  boxShadow: '0 3px 10px rgba(0, 0, 0, 0.38)',
                }}
              >
                {cursor.kind === 'agent' ? `🤖 ${cursor.name}` : cursor.name}
              </span>
              {cursor.cursorChat ? (
                <span
                  className="dw-cursor-chat-bubble"
                  data-testid={`peer-cursor-chat-${cursor.id}`}
                  style={{
                    padding: '5px 11px',
                    borderRadius: '4px 12px 12px 12px',
                    background: chipBg,
                    color: chipInk,
                    fontSize: 12,
                    fontWeight: 500,
                    maxWidth: 240,
                    lineHeight: 1.35,
                    boxShadow: '0 6px 18px rgba(0, 0, 0, 0.44)',
                    wordBreak: 'break-word',
                  }}
                >
                  {cursor.cursorChat}
                </span>
              ) : null}
            </span>
          </div>
        );
      })}

      {(props.peerSpotlights ?? []).map((spot) => {
        const sx = spot.point.x * props.transform.z + props.transform.x;
        const sy = spot.point.y * props.transform.z + props.transform.y;
        const ringColor = spot.accentColor?.stroke ?? '#6ee7b7';
        const chipBg = spot.accentColor?.chipBg ?? ringColor;
        const chipInk = spot.accentColor?.chipInk ?? '#0a0b0e';
        return (
          <div
            key={`spotlight-${spot.id}`}
            className="dw-canvas-spotlight"
            data-testid={`peer-spotlight-${spot.id}`}
            style={{
              position: 'absolute',
              left: 0,
              top: 0,
              transform: `translate3d(${Math.round(sx)}px, ${Math.round(sy)}px, 0)`,
              pointerEvents: 'none',
              zIndex: 17,
            }}
          >
            <span className="dw-spotlight-ring" style={{ borderColor: ringColor }} />
            <span className="dw-spotlight-ring dw-spotlight-ring--delay" style={{ borderColor: ringColor }} />
            <span
              className="dw-spotlight-chip"
              style={{
                background: chipBg,
                color: chipInk,
              }}
            >
              {spot.label ? `${spot.name}: ${spot.label}` : spot.name}
            </span>
          </div>
        );
      })}

      {snapGuides && typeof snapGuides.x === 'number' ? (
        <div
          className="dw-snap-guide dw-snap-guide--x"
          data-testid="snap-guide-x"
          style={{
            left: 0,
            transform: `translate3d(${snapGuides.x * props.transform.z + props.transform.x}px, 0, 0)`,
          }}
        />
      ) : null}
      {snapGuides && typeof snapGuides.y === 'number' ? (
        <div
          className="dw-snap-guide dw-snap-guide--y"
          data-testid="snap-guide-y"
          style={{
            top: 0,
            transform: `translate3d(0, ${snapGuides.y * props.transform.z + props.transform.y}px, 0)`,
          }}
        />
      ) : null}

      {props.selected && observedOverlays.length === 0 ? (
        <Selectable
          label={props.selected.label}
          box={
            groupDragOffset
              ? {
                  ...props.selected.box,
                  x: props.selected.box.x + groupDragOffset.dxWorld,
                  y: props.selected.box.y + groupDragOffset.dyWorld,
                }
              : props.selected.box
          }
          rotationDeg={props.selected.rotationDeg}
          snapBounds={
            props.stageSize.width > 0 && props.stageSize.height > 0
              ? { x: 0, y: 0, width: props.stageSize.width, height: props.stageSize.height }
              : null
          }
          snapTargets={props.snapTargets}
          onSnapGuidesChange={setSnapGuides}
          onGestureActiveChange={(active) => {
            setSelectionGestureActive(active);
            if (active) clearHoverOverlays();
          }}
          onGestureConsumedClick={() => {
            suppressNextClickRef.current = true;
          }}
          transform={props.transform}
          variant="selected"
          interactive={
            !props.placingComment &&
            (props.extraSelected?.length ?? 0) === 0 &&
            Boolean(
              props.onMoveSelected ||
                props.onResizeSelected ||
                props.onResizeSelectedBox ||
                props.onRotateSelected,
            )
          }
          onDragMove={props.onMoveSelected}
          onResize={props.onResizeSelected}
          onResizeBox={props.onResizeSelectedBox}
          onRotate={props.onRotateSelected}
          onNudge={props.onNudgeSelected}
        />
      ) : null}

      {/* Non-interactive amber Change-Spotlight rings during History Mode scrub/playback */}
      {(props.historySpotlightBoxes ?? []).map((item) => {
        const left = item.box.x * props.transform.z + props.transform.x;
        const top = item.box.y * props.transform.z + props.transform.y;
        const width = Math.max(4, item.box.width * props.transform.z);
        const height = Math.max(4, item.box.height * props.transform.z);
        return (
          <div
            key={`history-spot-${item.id}`}
            className="dw-history-spotlight-box"
            data-testid="history-spotlight-box"
            aria-hidden="true"
            style={{
              left: 0,
              top: 0,
              transform: `translate3d(${left}px, ${top}px, 0)`,
              width: `${width}px`,
              height: `${height}px`,
            }}
          />
        );
      })}

      {/* Secondary outlines + interactive group bounding frame during Batch/Marquee multi-selection */}
      {(props.extraSelected ?? []).map((item) => (
        <Selectable
          key={`multi-${item.id}`}
          label={item.label}
          box={
            groupDragOffset
              ? {
                  ...item.box,
                  x: item.box.x + groupDragOffset.dxWorld,
                  y: item.box.y + groupDragOffset.dyWorld,
                }
              : item.box
          }
          transform={props.transform}
          variant="selected"
          interactive={false}
        />
      ))}
      {props.selected && (props.extraSelected?.length ?? 0) > 0 ? (
        <MultiSelectionGroupBox
          boxes={[props.selected.box, ...(props.extraSelected ?? []).map((i) => i.box)]}
          transform={props.transform}
          stageSize={props.stageSize}
          snapTargets={props.snapTargets}
          offset={groupDragOffset}
          canMove={Boolean(props.onMoveSelectedGroup && !props.placingComment)}
          onOffsetChange={setGroupDragOffset}
          onSnapGuidesChange={setSnapGuides}
          onGestureActiveChange={(active) => {
            setSelectionGestureActive(active);
            if (active) clearHoverOverlays();
          }}
          onGestureConsumedClick={() => {
            suppressNextClickRef.current = true;
          }}
          onMoveGroup={props.onMoveSelectedGroup}
          registerCleanup={(cleanup) => {
            if (cleanup) {
              groupDragCleanupRef.current?.();
              groupDragCleanupRef.current = cleanup;
            } else {
              groupDragCleanupRef.current = null;
            }
          }}
        />
      ) : null}

      {/* Zoom-matched inline canvas text editor (double-click any text node) */}
      {props.inlineTextEdit ? (
        <input
          ref={inlineInputRef}
          type="text"
          value={inlineDraft}
          data-testid="canvas-inline-text-editor"
          onClick={(e) => e.stopPropagation()}
          onDoubleClick={(e) => e.stopPropagation()}
          onChange={(e) => setInlineDraft(e.target.value)}
          onBlur={() => {
            if (props.inlineTextEdit) {
              props.onCommitInlineText?.(props.inlineTextEdit.id, inlineDraft);
            }
          }}
          onKeyDown={(e) => {
            e.stopPropagation();
            if (e.key === 'Enter' && props.inlineTextEdit) {
              e.preventDefault();
              props.onCommitInlineText?.(props.inlineTextEdit.id, inlineDraft);
            } else if (e.key === 'Escape') {
              e.preventDefault();
              props.onCancelInlineText?.();
            }
          }}
          style={{
            position: 'absolute',
            left: 0,
            top: 0,
            transform: `translate3d(${props.inlineTextEdit.box.x * props.transform.z + props.transform.x}px, ${props.inlineTextEdit.box.y * props.transform.z + props.transform.y}px, 0)`,
            minWidth: `${Math.max(80, props.inlineTextEdit.box.width * props.transform.z + 16)}px`,
            height: `${Math.max(24, props.inlineTextEdit.box.height * props.transform.z)}px`,
            padding: '2px 6px',
            borderRadius: 4,
            border: '1.5px solid #38bdf8',
            background: 'var(--dw-panel-strong, rgba(11, 12, 16, 0.94))',
            color: 'var(--dw-ink, #f8fafc)',
            fontSize: `${Math.max(11, Math.round(13 * props.transform.z))}px`,
            fontFamily: 'Inter, -apple-system, sans-serif',
            outline: 'none',
            pointerEvents: 'auto',
            zIndex: 45,
            boxShadow: '0 6px 20px rgba(0, 0, 0, 0.45)',
          }}
        />
      ) : null}

      {props.canvasContextMenu}

      <PinOverlayLayer
        stageSize={props.stageSize}
        transform={props.transform}
        pins={props.pins}
        draftPin={props.draftPin}
        selectedTargetLabel={props.selectedTargetLabel ?? props.selected?.label ?? null}
        activeSketchCount={props.doodlesDimmed ? 0 : (props.doodleStrokes?.length ?? 0)}
        doodleColor={doodleColor}
        onPinClick={props.onPinClick}
        onPinReply={props.onPinReply}
        onPinToggleResolve={props.onPinToggleResolve}
        onPinClose={props.onPinClose}
        onPinCancelActive={props.onPinCancelActive}
        onPinRevertTx={props.onPinRevertTx}
        onPinTypingChange={props.onPinTypingChange}
        onPinAnswerPrompt={props.onPinAnswerPrompt}
        onPinSelectGallery={props.onPinSelectGallery}
        onPinReact={props.onPinReact}
        onPinUploadFile={props.onPinUploadFile}
        resolveBlobUrl={props.resolveBlobUrl}
        onDraftPinSubmit={props.onDraftPinSubmit}
        onDraftPinDismiss={props.onDraftPinDismiss}
      />
    </div>
  );
}

export const ToolsLayer = memo(ToolsLayerInner);
