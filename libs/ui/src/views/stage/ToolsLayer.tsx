import { useEffect, useRef, useState } from 'react';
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

function toSurfacePoint(pt: Point, transform: Transform): Point {
  const z = transform.z || 1;
  return { x: (pt.x - transform.x) / z, y: (pt.y - transform.y) / z };
}

function computeEdgeAutoPan(cursorClient: Point, stageRect: Box): Point {
  if (stageRect.width <= 0 || stageRect.height <= 0) return { x: 0, y: 0 };
  const margin = Math.min(48, Math.max(12, Math.min(stageRect.width, stageRect.height) / 5));
  const maxSpeed = 22;
  const axisSpeed = (pos: number, minEdge: number, maxEdge: number): number => {
    const distFromMin = pos - minEdge;
    if (distFromMin < margin) {
      const p = Math.min(2, (margin - distFromMin) / margin);
      return -Math.min(maxSpeed, Math.max(2, p * p * maxSpeed * 0.65));
    }
    const distFromMax = maxEdge - pos;
    if (distFromMax < margin) {
      const p = Math.min(2, (margin - distFromMax) / margin);
      return Math.min(maxSpeed, Math.max(2, p * p * maxSpeed * 0.65));
    }
    return 0;
  };
  return {
    x: axisSpeed(cursorClient.x, stageRect.x, stageRect.x + stageRect.width),
    y: axisSpeed(cursorClient.y, stageRect.y, stageRect.y + stageRect.height),
  };
}

function computeGroupSnapDelta(args: {
  groupBox: Box;
  dxWorld: number;
  dyWorld: number;
  zoom: number;
  snapBounds?: Box | null;
  snapTargets?: readonly Box[];
  disableSnap?: boolean;
}): { dxWorld: number; dyWorld: number; guideX: number | null; guideY: number | null } {
  let { dxWorld, dyWorld } = args;
  let guideX: number | null = null;
  let guideY: number | null = null;
  if (args.disableSnap) return { dxWorld, dyWorld, guideX, guideY };
  const z = Math.max(0.1, args.zoom || 1);
  const thresh = 6 / z;
  const xTargets: number[] = [];
  const yTargets: number[] = [];
  if (args.snapBounds && args.snapBounds.width > 0 && args.snapBounds.height > 0) {
    xTargets.push(args.snapBounds.x + args.snapBounds.width / 2);
    yTargets.push(args.snapBounds.y + args.snapBounds.height / 2);
  }
  if (args.snapTargets) {
    for (const sib of args.snapTargets) {
      if (sib.width <= 0 || sib.height <= 0) continue;
      xTargets.push(sib.x, sib.x + sib.width / 2, sib.x + sib.width);
      yTargets.push(sib.y, sib.y + sib.height / 2, sib.y + sib.height);
    }
  }
  const bestSnap = (anchors: readonly [number, number, number], targets: readonly number[]) => {
    let bestAbs = thresh + 1e-6;
    let best: { delta: number; guide: number } | null = null;
    for (const a of anchors) {
      for (const t of targets) {
        const diff = t - a;
        const abs = Math.abs(diff);
        if (abs < bestAbs) {
          bestAbs = abs;
          best = { delta: diff, guide: t };
        }
      }
    }
    return best;
  };
  if (xTargets.length > 0) {
    const nextLeft = args.groupBox.x + dxWorld;
    const snapX = bestSnap(
      [nextLeft, nextLeft + args.groupBox.width / 2, nextLeft + args.groupBox.width],
      xTargets,
    );
    if (snapX) {
      dxWorld += snapX.delta;
      guideX = snapX.guide;
    }
  }
  if (yTargets.length > 0) {
    const nextTop = args.groupBox.y + dyWorld;
    const snapY = bestSnap(
      [nextTop, nextTop + args.groupBox.height / 2, nextTop + args.groupBox.height],
      yTargets,
    );
    if (snapY) {
      dyWorld += snapY.delta;
      guideY = snapY.guide;
    }
  }
  return { dxWorld, dyWorld, guideX, guideY };
}
import {
  Selectable,
  type SelectableAccentColor,
  type SelectableSnapGuides,
} from './Selectable.tsx';
import { OverlayRenderer } from './OverlayRenderer.tsx';
import { DoodleLayer, type StageDoodleStroke } from './DoodleLayer.tsx';
import { PinOverlayLayer, type StageDraftPin, type StagePinItem } from './PinOverlayLayer.tsx';
export type { StageDoodleStroke, StageDraftPin, StagePinItem };

export const DOTWORK_COMPONENT_DRAG_MIME = 'application/x-dotwork-component';

export type StageFrameHeader = {
  id: string;
  label: string;
  box: Box;
  selected?: boolean;
};

export type CanvasClickTarget = {
  ref?: NodeRef | null;
  label?: string | null;
  box?: Box | null;
};

export type StageMarqueeSelectPayload = {
  /** Drag start point in world/surface coordinates. */
  start: Point;
  /** Current drag point in world/surface coordinates. */
  current: Point;
  phase: 'start' | 'move' | 'commit' | 'cancel';
  additive: boolean;
  deep: boolean;
};

export type ToolsLayerProps = {
  stageSize: Size;
  transform: Transform;
  placingComment: boolean;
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
  /** Top-level artboard frame headers rendered cleanly above each frame (Paperclip/Figma style). */
  frameHeaders?: StageFrameHeader[];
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
  /** Invoked when a non-select canvas tool gesture completes (coordinates normalized to active scope). */
  onCanvasToolGesture?: (gesture: CanvasToolGesture) => void;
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

export function ToolsLayer(props: ToolsLayerProps) {
  const [inlineDraft, setInlineDraft] = useState('');
  const inlineInputRef = useRef<HTMLInputElement | null>(null);
  const toolsRef = useRef<HTMLDivElement | null>(null);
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
  const [hoverOverlays, setHoverOverlays] = useState<OverlayPrimitive[]>([]);
  const [measureOverlays, setMeasureOverlays] = useState<OverlayPrimitive[]>([]);
  const [observedOverlays, setObservedOverlays] = useState<OverlayPrimitive[]>([]);
  const [dropTarget, setDropTarget] = useState<DropTarget | null>(null);
  const [snapGuides, setSnapGuides] = useState<SelectableSnapGuides | null>(null);
  const [selectionGestureActive, setSelectionGestureActive] = useState(false);
  const [altHeld, setAltHeld] = useState(false);
  const [draggingFrame, setDraggingFrame] = useState<{
    id: string;
    label: string;
    box: Box;
    dxWorld: number;
    dyWorld: number;
  } | null>(null);
  const [liveToolStroke, setLiveToolStroke] = useState<Array<readonly [number, number]> | null>(
    null,
  );
  const [liveMarquee, setLiveMarquee] = useState<{
    startSurface: Point;
    currentSurface: Point;
    additive: boolean;
    deep: boolean;
    spaceHeld: boolean;
  } | null>(null);
  const marqueeCandidateRef = useRef<{
    pointerId: number;
    startClient: Point;
    lastClient: Point;
    startSurface: Point;
    currentSurface: Point;
    additive: boolean;
    deep: boolean;
    spaceHeld: boolean;
  } | null>(null);
  const marqueeActiveRef = useRef(false);
  const transformRef = useRef(props.transform);
  transformRef.current = props.transform;
  const onMarqueeSelectRef = useRef(props.onMarqueeSelect);
  onMarqueeSelectRef.current = props.onMarqueeSelect;
  const onPanViewportRef = useRef(props.onPanViewport);
  onPanViewportRef.current = props.onPanViewport;
  const [groupDragOffset, setGroupDragOffset] = useState<{
    dxWorld: number;
    dyWorld: number;
  } | null>(null);
  const groupDragCleanupRef = useRef<(() => void) | null>(null);
  const toolStrokeRef = useRef<Array<readonly [number, number]>>([]);
  const toolDrawingRef = useRef(false);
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
      setMeasureOverlays([]);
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
        if (!cancelled) setMeasureOverlays(res);
      });
    return () => {
      cancelled = true;
    };
  }, [altHeld, props.interaction, props.selectedRef, hoverOverlays]);

  const clearHoverOverlays = () => {
    hoverReqSeqRef.current += 1;
    hoverRefCurrent.current = null;
    setHoverOverlays([]);
    setMeasureOverlays([]);
  };

  // Fast 60fps selection tracking channel for animated engines (Brushwork / 3D) bypassing Redux.
  useEffect(() => {
    // Purge stale hover/measure overlays whenever selection or interaction host switches
    // (e.g., clicking a hovered node, drilling into a live stream, or switching documents).
    clearHoverOverlays();
    const observeFn = props.observeSelection ?? props.interaction?.observeSelection;
    if (!observeFn || !props.selectedRef) {
      setObservedOverlays([]);
      return;
    }
    return observeFn([props.selectedRef], (update) => {
      setObservedOverlays(update.overlays);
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
        intent: isComment ? 'select' : 'hover',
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
          const chipLabel = res.target.label ?? res.target.ref.runtimeId;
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
    const rect = ev.currentTarget.getBoundingClientRect();
    const pt = { x: ev.clientX - rect.left, y: ev.clientY - rect.top };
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
        const intent = ev.metaKey || ev.ctrlKey ? 'deep-select' : 'select';
        void props.interaction
          .hitTest({
            requestId: reqId,
            surfaceId: 'main',
            point: surfacePt,
            intent,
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
                    label: res.target.label ?? null,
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
    const intent = ev.metaKey || ev.ctrlKey ? 'deep-select' : 'select';
    const additive = ev.shiftKey;
    void props.interaction
      .hitTest({
        requestId: reqId,
        surfaceId: 'main',
        point: surfacePt,
        intent,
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
      !isDoodleActive &&
      !isActiveDrawTool &&
      !props.placingComment &&
      !props.previewCommentOnly &&
      !props.inlineTextEdit &&
      !draggingFrame &&
      !groupDragOffset &&
      !selectionGestureActive,
  );

  const cancelActiveMarquee = (ev?: ReactPointerEvent<HTMLDivElement>) => {
    const cand = marqueeCandidateRef.current;
    const wasActive = marqueeActiveRef.current;
    marqueeCandidateRef.current = null;
    marqueeActiveRef.current = false;
    if (!wasActive) return;
    if (ev && ev.currentTarget.hasPointerCapture?.(ev.pointerId)) {
      try {
        ev.currentTarget.releasePointerCapture(ev.pointerId);
      } catch {
        /* ignore */
      }
    }
    setLiveMarquee(null);
    props.onToolEvent?.({ type: 'cancel' });
    if (cand) {
      onMarqueeSelectRef.current?.({
        start: cand.startSurface,
        current: cand.startSurface,
        phase: 'cancel',
        additive: cand.additive,
        deep: cand.deep,
      });
    }
  };

  // Instant mid-drag keyboard handling while marquee is active:
  // - Escape cancels marquee and restores base selection
  // - Space holds box dimensions constant and translates both corners with pointer movement
  // - Shift / Cmd / Ctrl immediately live-preview additive / deep selection without waiting for mousemove
  const isMarqueeVisuallyActive = Boolean(liveMarquee);
  useEffect(() => {
    if (!isMarqueeVisuallyActive) return;
    const syncModifiers = (e: KeyboardEvent, isDown: boolean) => {
      const cand = marqueeCandidateRef.current;
      if (!cand || !marqueeActiveRef.current) return;
      if (isDown && e.key === 'Escape') {
        e.preventDefault();
        e.stopPropagation();
        cancelActiveMarquee();
        return;
      }
      if (e.code === 'Space') {
        e.preventDefault();
        if (cand.spaceHeld !== isDown) {
          cand.spaceHeld = isDown;
          setLiveMarquee({
            startSurface: cand.startSurface,
            currentSurface: cand.currentSurface,
            additive: cand.additive,
            deep: cand.deep,
            spaceHeld: cand.spaceHeld,
          });
        }
        return;
      }
      if (e.key === 'Shift' || e.key === 'Meta' || e.key === 'Control') {
        const nextAdditive = e.shiftKey;
        const nextDeep = e.metaKey || e.ctrlKey;
        if (cand.additive !== nextAdditive || cand.deep !== nextDeep) {
          cand.additive = nextAdditive;
          cand.deep = nextDeep;
          setLiveMarquee({
            startSurface: cand.startSurface,
            currentSurface: cand.currentSurface,
            additive: nextAdditive,
            deep: nextDeep,
            spaceHeld: cand.spaceHeld,
          });
          onMarqueeSelectRef.current?.({
            start: cand.startSurface,
            current: cand.currentSurface,
            phase: 'move',
            additive: nextAdditive,
            deep: nextDeep,
          });
        }
      }
    };
    const onKeyDown = (e: KeyboardEvent) => syncModifiers(e, true);
    const onKeyUp = (e: KeyboardEvent) => syncModifiers(e, false);
    const onBlur = () => cancelActiveMarquee();
    window.addEventListener('keydown', onKeyDown, true);
    window.addEventListener('keyup', onKeyUp, true);
    window.addEventListener('blur', onBlur);
    return () => {
      window.removeEventListener('keydown', onKeyDown, true);
      window.removeEventListener('keyup', onKeyUp, true);
      window.removeEventListener('blur', onBlur);
    };
  }, [isMarqueeVisuallyActive]);

  // Smooth 60fps edge auto-pan when dragging a marquee near or past the viewport edges.
  useEffect(() => {
    if (!isMarqueeVisuallyActive || !props.onPanViewport) return;
    let rafId: number | null = null;
    const tick = () => {
      rafId = null;
      const cand = marqueeCandidateRef.current;
      const el = toolsRef.current;
      if (!marqueeActiveRef.current || !cand || !el) return;
      if (!cand.spaceHeld) {
        const rect = el.getBoundingClientRect();
        const pan = computeEdgeAutoPan(cand.lastClient, {
          x: rect.left,
          y: rect.top,
          width: rect.width,
          height: rect.height,
        });
        if (pan.x !== 0 || pan.y !== 0) {
          onPanViewportRef.current?.(pan.x, pan.y);
          const curTf = transformRef.current;
          const nextTf: Transform = {
            x: curTf.x - pan.x,
            y: curTf.y - pan.y,
            z: curTf.z,
          };
          transformRef.current = nextTf;
          const curScreen: Point = {
            x: cand.lastClient.x - rect.left,
            y: cand.lastClient.y - rect.top,
          };
          const nextSurface = toSurfacePoint(curScreen, nextTf);
          cand.currentSurface = nextSurface;
          setLiveMarquee({
            startSurface: cand.startSurface,
            currentSurface: nextSurface,
            additive: cand.additive,
            deep: cand.deep,
            spaceHeld: cand.spaceHeld,
          });
          onMarqueeSelectRef.current?.({
            start: cand.startSurface,
            current: nextSurface,
            phase: 'move',
            additive: cand.additive,
            deep: cand.deep,
          });
        }
      }
      rafId = requestAnimationFrame(tick);
    };
    rafId = requestAnimationFrame(tick);
    return () => {
      if (rafId !== null) cancelAnimationFrame(rafId);
    };
  }, [isMarqueeVisuallyActive, Boolean(props.onPanViewport)]);

  // Cleanup any in-flight multi-selection group drag on unmount.
  useEffect(() => {
    return () => {
      groupDragCleanupRef.current?.();
      groupDragCleanupRef.current = null;
    };
  }, []);

  // Arrow-key nudge (1px, or 10px with Shift) for active multi-selections.
  const hasMultiSelection = Boolean(props.selected && (props.extraSelected?.length ?? 0) > 0);
  useEffect(() => {
    if (
      !hasMultiSelection ||
      !props.onNudgeSelectedGroup ||
      props.placingComment ||
      props.previewCommentOnly ||
      props.inlineTextEdit
    ) {
      return;
    }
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
      const stepPx = e.shiftKey ? 10 : 1;
      if (e.key === 'ArrowLeft') {
        e.preventDefault();
        props.onNudgeSelectedGroup?.(-stepPx, 0);
      } else if (e.key === 'ArrowRight') {
        e.preventDefault();
        props.onNudgeSelectedGroup?.(stepPx, 0);
      } else if (e.key === 'ArrowUp') {
        e.preventDefault();
        props.onNudgeSelectedGroup?.(0, -stepPx);
      } else if (e.key === 'ArrowDown') {
        e.preventDefault();
        props.onNudgeSelectedGroup?.(0, stepPx);
      }
    };
    window.addEventListener('keydown', onKeyDown);
    return () => window.removeEventListener('keydown', onKeyDown);
  }, [
    hasMultiSelection,
    props.onNudgeSelectedGroup,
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
        if (
          isMarqueeAllowed &&
          ev.pointerType !== 'touch' &&
          (ev.target === ev.currentTarget || canStartFromOverlayWithMod)
        ) {
          const rect = ev.currentTarget.getBoundingClientRect();
          const startScreen: Point = { x: ev.clientX - rect.left, y: ev.clientY - rect.top };
          const startSurface = toSurfacePoint(startScreen, props.transform);
          marqueeCandidateRef.current = {
            pointerId: ev.pointerId,
            startClient: { x: ev.clientX, y: ev.clientY },
            lastClient: { x: ev.clientX, y: ev.clientY },
            startSurface,
            currentSurface: startSurface,
            additive: ev.shiftKey,
            deep: ev.metaKey || ev.ctrlKey,
            spaceHeld: false,
          };
          marqueeActiveRef.current = false;
        }
      }
      return;
    }
    if (ev.button !== 0) return;
    ev.stopPropagation();
    ev.currentTarget.setPointerCapture(ev.pointerId);
    const rect = ev.currentTarget.getBoundingClientRect();
    const screenPt: readonly [number, number] = [ev.clientX - rect.left, ev.clientY - rect.top];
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
      const cand = marqueeCandidateRef.current;
      if (!cand || cand.pointerId !== ev.pointerId) return;
      const dist = Math.hypot(
        ev.clientX - cand.startClient.x,
        ev.clientY - cand.startClient.y,
      );
      const isFirstFrame = !marqueeActiveRef.current;
      if (isFirstFrame) {
        if (dist < 4) return;
        marqueeActiveRef.current = true;
        suppressNextClickRef.current = true;
        clearHoverOverlays();
        try {
          ev.currentTarget.setPointerCapture(ev.pointerId);
        } catch {
          /* ignore synthetic pointer events */
        }
        props.onToolEvent?.({ type: 'marqueeStart', point: cand.startSurface });
      }
      ev.stopPropagation();
      const rect = ev.currentTarget.getBoundingClientRect();
      const tf = transformRef.current;
      const z = Math.max(0.05, tf.z || 1);
      if (cand.spaceHeld) {
        const dxWorld = (ev.clientX - cand.lastClient.x) / z;
        const dyWorld = (ev.clientY - cand.lastClient.y) / z;
        cand.startSurface = {
          x: cand.startSurface.x + dxWorld,
          y: cand.startSurface.y + dyWorld,
        };
        cand.currentSurface = {
          x: cand.currentSurface.x + dxWorld,
          y: cand.currentSurface.y + dyWorld,
        };
      } else {
        const curScreen: Point = { x: ev.clientX - rect.left, y: ev.clientY - rect.top };
        cand.currentSurface = toSurfacePoint(curScreen, tf);
      }
      cand.lastClient = { x: ev.clientX, y: ev.clientY };
      cand.additive = ev.shiftKey;
      cand.deep = ev.metaKey || ev.ctrlKey;
      const phase = isFirstFrame ? 'start' : 'move';
      setLiveMarquee({
        startSurface: cand.startSurface,
        currentSurface: cand.currentSurface,
        additive: cand.additive,
        deep: cand.deep,
        spaceHeld: cand.spaceHeld,
      });
      props.onToolEvent?.({ type: 'marqueeMove', point: cand.currentSurface });
      onMarqueeSelectRef.current?.({
        start: cand.startSurface,
        current: cand.currentSurface,
        phase,
        additive: cand.additive,
        deep: cand.deep,
      });
      return;
    }
    ev.stopPropagation();
    const rect = ev.currentTarget.getBoundingClientRect();
    const screenPt: readonly [number, number] = [ev.clientX - rect.left, ev.clientY - rect.top];
    const prev = toolStrokeRef.current[toolStrokeRef.current.length - 1];
    if (!prev || Math.hypot(screenPt[0] - prev[0], screenPt[1] - prev[1]) >= 4) {
      toolStrokeRef.current = [...toolStrokeRef.current, screenPt];
      setLiveToolStroke(toolStrokeRef.current);
      props.onToolEvent?.({ type: 'drawMove', point: screenPt });
    }
  };

  const handleToolPointerUp = (ev: ReactPointerEvent<HTMLDivElement>) => {
    if (!toolDrawingRef.current) {
      const cand = marqueeCandidateRef.current;
      const wasActive = marqueeActiveRef.current;
      marqueeCandidateRef.current = null;
      marqueeActiveRef.current = false;
      if (!wasActive || !cand) return;
      ev.stopPropagation();
      if (ev.currentTarget.hasPointerCapture?.(ev.pointerId)) {
        try {
          ev.currentTarget.releasePointerCapture(ev.pointerId);
        } catch {
          /* ignore */
        }
      }
      let finalCurrent = cand.currentSurface;
      if (!cand.spaceHeld) {
        const rect = ev.currentTarget.getBoundingClientRect();
        const curScreen: Point = { x: ev.clientX - rect.left, y: ev.clientY - rect.top };
        finalCurrent = toSurfacePoint(curScreen, transformRef.current);
      }
      setLiveMarquee(null);
      props.onToolEvent?.({ type: 'marqueeEnd' });
      onMarqueeSelectRef.current?.({
        start: cand.startSurface,
        current: finalCurrent,
        phase: 'commit',
        additive: ev.shiftKey,
        deep: ev.metaKey || ev.ctrlKey,
      });
      return;
    }
    ev.stopPropagation();
    toolDrawingRef.current = false;
    const rawScreenPts = toolStrokeRef.current;
    toolStrokeRef.current = [];
    setLiveToolStroke(null);
    props.onToolEvent?.({ type: 'drawEnd' });
    if (!props.activeCanvasToolId || !props.onCanvasToolGesture || rawScreenPts.length === 0) return;
    const normPts = rawScreenPts.map(([sx, sy]) =>
      normalizeSurfacePointForScope(toSurfacePoint({ x: sx, y: sy }, props.transform)),
    );
    const scopeBox = props.activeScopeBox;
    props.onCanvasToolGesture({
      toolId: props.activeCanvasToolId,
      points: normPts,
      start: normPts[0]!,
      end: normPts[normPts.length - 1]!,
      surfaceSize: scopeBox
        ? { width: scopeBox.width, height: scopeBox.height }
        : { width: props.stageSize.width, height: props.stageSize.height },
      shiftKey: ev.shiftKey,
      altKey: ev.altKey,
    });
  };

  const handleToolPointerCancel = (ev: ReactPointerEvent<HTMLDivElement>) => {
    if (marqueeActiveRef.current || marqueeCandidateRef.current) {
      ev.stopPropagation();
      cancelActiveMarquee(ev);
    }
  };

  const handleDoodlePointerDown = (ev: ReactPointerEvent<HTMLDivElement>) => {
    if (!isDoodleActive || ev.button !== 0) return;
    ev.stopPropagation();
    ev.currentTarget.setPointerCapture(ev.pointerId);
    const rect = ev.currentTarget.getBoundingClientRect();
    const worldPt = toSurfacePoint(
      { x: ev.clientX - rect.left, y: ev.clientY - rect.top },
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
    const rect = ev.currentTarget.getBoundingClientRect();
    const worldPt = toSurfacePoint(
      { x: ev.clientX - rect.left, y: ev.clientY - rect.top },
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

  const combinedOverlays: OverlayPrimitive[] = props.previewCommentOnly
    ? [...draftPinTargetOverlays, ...hoverOverlays]
    : [
        ...observedOverlays,
        ...draftPinTargetOverlays,
        ...hoverOverlays,
        ...measureOverlays,
        ...(dropTarget?.overlays ?? []),
      ];

  if (props.previewCommentOnly) {
    return (
      <div
        ref={toolsRef}
        className={`dw-tools-layer${props.placingComment ? ' dw-tools-layer--interactive dw-tools-layer--comment' : ''}`}
        data-testid="tools-layer"
        onMouseMove={props.placingComment ? handlePointerMove : undefined}
        onMouseLeave={props.placingComment ? handlePointerLeave : undefined}
        onClick={props.placingComment ? handleClick : undefined}
      >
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
          ? { cursor: 'crosshair' }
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
      {liveMarquee
        ? (() => {
            const z = props.transform.z || 1;
            const sx = liveMarquee.startSurface.x * z + props.transform.x;
            const sy = liveMarquee.startSurface.y * z + props.transform.y;
            const cx = liveMarquee.currentSurface.x * z + props.transform.x;
            const cy = liveMarquee.currentSurface.y * z + props.transform.y;
            const left = Math.min(sx, cx);
            const top = Math.min(sy, cy);
            const width = Math.max(1, Math.abs(cx - sx));
            const height = Math.max(1, Math.abs(cy - sy));
            const liveCount = (props.selected ? 1 : 0) + (props.extraSelected?.length ?? 0);
            const modeTag = liveMarquee.spaceHeld
              ? 'Move box'
              : liveMarquee.deep
                ? '⌘ Deep'
                : liveMarquee.additive
                  ? '⇧ Add'
                  : null;
            const hudText =
              modeTag && liveCount > 0
                ? `${modeTag} · ${liveCount}`
                : modeTag
                  ? modeTag
                  : liveCount > 0
                    ? `${liveCount}`
                    : null;
            return (
              <div
                data-testid="marquee-selection-box"
                aria-hidden="true"
                style={{
                  position: 'absolute',
                  left: `${left}px`,
                  top: `${top}px`,
                  width: `${width}px`,
                  height: `${height}px`,
                  border: liveMarquee.deep
                    ? '1px solid rgba(168, 85, 247, 0.95)'
                    : '1px solid rgba(96, 149, 255, 0.92)',
                  background: liveMarquee.deep
                    ? 'rgba(168, 85, 247, 0.14)'
                    : 'rgba(96, 149, 255, 0.14)',
                  borderRadius: 2,
                  pointerEvents: 'none',
                  zIndex: 28,
                  boxSizing: 'border-box',
                }}
              >
                {hudText && width >= 28 && height >= 18 ? (
                  <span
                    data-testid="marquee-hud-pill"
                    style={{
                      position: 'absolute',
                      right: 4,
                      bottom: 4,
                      padding: '1px 6px',
                      borderRadius: 999,
                      background: liveMarquee.deep
                        ? 'rgba(126, 34, 206, 0.92)'
                        : 'rgba(30, 58, 138, 0.9)',
                      color: '#f8fafc',
                      fontSize: 10,
                      fontWeight: 600,
                      letterSpacing: '0.02em',
                      whiteSpace: 'nowrap',
                      lineHeight: '14px',
                      boxShadow: '0 2px 6px rgba(0, 0, 0, 0.35)',
                    }}
                  >
                    {hudText}
                  </span>
                ) : null}
              </div>
            );
          })()
        : null}

      {/* Crisp artboard frame title strips (Paperclip / Figma style — click to select, drag to move) */}
      {(props.frameHeaders ?? []).map((fh) => {
        const isDraggingThis = draggingFrame?.id === fh.id;
        const isGroupDraggingThis = Boolean(groupDragOffset && fh.selected);
        const dxW = isDraggingThis
          ? draggingFrame.dxWorld
          : isGroupDraggingThis
            ? (groupDragOffset?.dxWorld ?? 0)
            : 0;
        const dyW = isDraggingThis
          ? draggingFrame.dyWorld
          : isGroupDraggingThis
            ? (groupDragOffset?.dyWorld ?? 0)
            : 0;
        const left = (fh.box.x + dxW) * props.transform.z + props.transform.x;
        const top = (fh.box.y + dyW) * props.transform.z + props.transform.y - 22;
        return (
          <button
            key={`fh-${fh.id}`}
            type="button"
            className={`dw-frame-header${fh.selected || isDraggingThis ? ' dw-frame-header--selected' : ''}`}
            style={{
              left: `${left}px`,
              top: `${top}px`,
              cursor: props.onMoveFrame ? (isDraggingThis ? 'grabbing' : 'grab') : 'pointer',
            }}
            onPointerDown={(e) => {
              e.stopPropagation();
            }}
            onMouseDown={(e) => {
              if (e.button !== 0 || !props.onMoveFrame || e.shiftKey) return;
              e.stopPropagation();
              const startX = e.clientX;
              const startY = e.clientY;
              const scale = Math.max(0.1, props.transform.z || 1);
              let moved = false;
              let latestDx = 0;
              let latestDy = 0;

              const onMove = (ev: MouseEvent) => {
                const dxScreen = ev.clientX - startX;
                const dyScreen = ev.clientY - startY;
                if (!moved && Math.hypot(dxScreen, dyScreen) < 3) return;
                moved = true;
                latestDx = Math.round(dxScreen / scale);
                latestDy = Math.round(dyScreen / scale);
                setDraggingFrame({
                  id: fh.id,
                  label: fh.label,
                  box: fh.box,
                  dxWorld: latestDx,
                  dyWorld: latestDy,
                });
              };

              const onUp = () => {
                window.removeEventListener('mousemove', onMove);
                window.removeEventListener('mouseup', onUp);
                setDraggingFrame(null);
                props.onSelectFrame?.(fh.id, { additive: false });
                if (moved && (latestDx !== 0 || latestDy !== 0)) {
                  props.onMoveFrame?.(
                    fh.id,
                    {
                      x: Math.round(fh.box.x + latestDx),
                      y: Math.round(fh.box.y + latestDy),
                      width: Math.max(80, Math.round(fh.box.width)),
                      height: Math.max(40, Math.round(fh.box.height)),
                    },
                    fh.label,
                  );
                }
              };

              window.addEventListener('mousemove', onMove);
              window.addEventListener('mouseup', onUp);
            }}
            onClick={(e) => {
              e.stopPropagation();
              if (!props.onMoveFrame || e.shiftKey) {
                props.onSelectFrame?.(fh.id, { additive: e.shiftKey });
              }
            }}
          >
            {fh.label}
            {isDraggingThis
              ? ` · ${Math.round(fh.box.x + dxW)}, ${Math.round(fh.box.y + dyW)}`
              : ''}
          </button>
        );
      })}

      {/* Live ghost preview outline while dragging an artboard frame */}
      {draggingFrame ? (
        <div
          data-testid="frame-drag-ghost"
          style={{
            position: 'absolute',
            left: `${(draggingFrame.box.x + draggingFrame.dxWorld) * props.transform.z + props.transform.x}px`,
            top: `${(draggingFrame.box.y + draggingFrame.dyWorld) * props.transform.z + props.transform.y}px`,
            width: `${draggingFrame.box.width * props.transform.z}px`,
            height: `${draggingFrame.box.height * props.transform.z}px`,
            border: '1.5px dashed #6095ff',
            background: 'rgba(96, 149, 255, 0.08)',
            borderRadius: 8,
            pointerEvents: 'none',
            zIndex: 20,
          }}
        />
      ) : null}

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
              transition: 'transform 90ms linear',
              pointerEvents: 'none',
              zIndex: 18,
              display: 'inline-flex',
              alignItems: 'flex-start',
              gap: 3,
            }}
          >
            <svg width="14" height="14" viewBox="0 0 16 16" fill="none" aria-hidden="true">
              <path
                d="M2.2 1.8l11 4.6-4.7 1.7-1.7 4.7-4.6-11Z"
                fill={fill}
                stroke="#0a0b0e"
                strokeWidth="1.2"
                strokeLinejoin="round"
              />
            </svg>
            <span
              style={{
                marginTop: 10,
                display: 'inline-flex',
                flexDirection: 'column',
                alignItems: 'flex-start',
                gap: 4,
              }}
            >
              <span
                style={{
                  padding: '1px 6px',
                  borderRadius: 999,
                  background: chipBg,
                  color: chipInk,
                  fontSize: 10,
                  fontWeight: 600,
                  whiteSpace: 'nowrap',
                  boxShadow: '0 2px 8px rgba(0, 0, 0, 0.35)',
                }}
              >
                {cursor.kind === 'agent' ? `🤖 ${cursor.name}` : cursor.name}
              </span>
              {cursor.cursorChat ? (
                <span
                  className="dw-cursor-chat-bubble"
                  data-testid={`peer-cursor-chat-${cursor.id}`}
                  style={{
                    padding: '4px 9px',
                    borderRadius: '4px 12px 12px 12px',
                    background: chipBg,
                    color: chipInk,
                    fontSize: 11,
                    fontWeight: 500,
                    maxWidth: 220,
                    lineHeight: 1.3,
                    boxShadow: '0 6px 18px rgba(0, 0, 0, 0.42)',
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
          style={{ left: `${snapGuides.x * props.transform.z + props.transform.x}px` }}
        />
      ) : null}
      {snapGuides && typeof snapGuides.y === 'number' ? (
        <div
          className="dw-snap-guide dw-snap-guide--y"
          data-testid="snap-guide-y"
          style={{ top: `${snapGuides.y * props.transform.z + props.transform.y}px` }}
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
              left: `${left}px`,
              top: `${top}px`,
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
      {props.selected && (props.extraSelected?.length ?? 0) > 0
        ? (() => {
            const allBoxes = [props.selected.box, ...(props.extraSelected ?? []).map((i) => i.box)];
            let minX = Infinity;
            let minY = Infinity;
            let maxX = -Infinity;
            let maxY = -Infinity;
            for (const b of allBoxes) {
              if (b.x < minX) minX = b.x;
              if (b.y < minY) minY = b.y;
              if (b.x + b.width > maxX) maxX = b.x + b.width;
              if (b.y + b.height > maxY) maxY = b.y + b.height;
            }
            if (!Number.isFinite(minX) || maxX <= minX || maxY <= minY) return null;
            const groupWorldBox: Box = {
              x: minX,
              y: minY,
              width: maxX - minX,
              height: maxY - minY,
            };
            const dxW = groupDragOffset?.dxWorld ?? 0;
            const dyW = groupDragOffset?.dyWorld ?? 0;
            const left = (minX + dxW) * props.transform.z + props.transform.x;
            const top = (minY + dyW) * props.transform.z + props.transform.y;
            const width = groupWorldBox.width * props.transform.z;
            const height = groupWorldBox.height * props.transform.z;
            const canMoveGroup = Boolean(props.onMoveSelectedGroup && !props.placingComment);
            const handleGroupPointerDown = (e: ReactPointerEvent<HTMLDivElement>) => {
              if (!canMoveGroup || e.button !== 0 || e.pointerType === 'touch') return;
              // Allow Shift/Cmd/Ctrl+drag on the group box to start a marquee instead of moving.
              if (e.shiftKey || e.metaKey || e.ctrlKey) return;
              e.stopPropagation();
              const startX = e.clientX;
              const startY = e.clientY;
              const z = Math.max(0.1, transformRef.current.z || 1);
              const snapBounds =
                props.stageSize.width > 0 && props.stageSize.height > 0
                  ? { x: 0, y: 0, width: props.stageSize.width, height: props.stageSize.height }
                  : null;
              let moved = false;
              let lastDxWorld = 0;
              let lastDyWorld = 0;

              const resetUi = () => {
                setGroupDragOffset(null);
                setSnapGuides(null);
                setSelectionGestureActive(false);
              };

              const onMove = (ev: PointerEvent) => {
                let dxScreen = ev.clientX - startX;
                let dyScreen = ev.clientY - startY;
                if (!moved && Math.hypot(dxScreen, dyScreen) < 3) return;
                if (!moved) {
                  moved = true;
                  suppressNextClickRef.current = true;
                  clearHoverOverlays();
                  setSelectionGestureActive(true);
                  props.onMoveSelectedGroup?.(0, 0, 'start');
                }
                if (ev.shiftKey) {
                  if (Math.abs(dxScreen) >= Math.abs(dyScreen)) dyScreen = 0;
                  else dxScreen = 0;
                }
                const snapped = computeGroupSnapDelta({
                  groupBox: groupWorldBox,
                  dxWorld: dxScreen / z,
                  dyWorld: dyScreen / z,
                  zoom: z,
                  snapBounds,
                  snapTargets: props.snapTargets,
                  disableSnap: ev.altKey,
                });
                lastDxWorld = Math.round(snapped.dxWorld);
                lastDyWorld = Math.round(snapped.dyWorld);
                setSnapGuides(
                  snapped.guideX !== null || snapped.guideY !== null
                    ? { x: snapped.guideX, y: snapped.guideY }
                    : null,
                );
                setGroupDragOffset({ dxWorld: lastDxWorld, dyWorld: lastDyWorld });
                props.onMoveSelectedGroup?.(lastDxWorld, lastDyWorld, 'move');
              };

              const onKeyDown = (ev: KeyboardEvent) => {
                if (ev.key !== 'Escape') return;
                ev.preventDefault();
                ev.stopPropagation();
                cleanup();
                resetUi();
                if (moved) {
                  suppressNextClickRef.current = true;
                  props.onMoveSelectedGroup?.(0, 0, 'cancel');
                }
              };

              const onUp = () => {
                cleanup();
                resetUi();
                if (moved && (lastDxWorld !== 0 || lastDyWorld !== 0)) {
                  suppressNextClickRef.current = true;
                  props.onMoveSelectedGroup?.(lastDxWorld, lastDyWorld, 'end');
                }
              };

              const cleanup = () => {
                window.removeEventListener('pointermove', onMove);
                window.removeEventListener('pointerup', onUp);
                window.removeEventListener('pointercancel', onUp);
                window.removeEventListener('keydown', onKeyDown, true);
                if (groupDragCleanupRef.current === cleanup) {
                  groupDragCleanupRef.current = null;
                }
              };

              groupDragCleanupRef.current?.();
              groupDragCleanupRef.current = cleanup;
              window.addEventListener('pointermove', onMove);
              window.addEventListener('pointerup', onUp);
              window.addEventListener('pointercancel', onUp);
              window.addEventListener('keydown', onKeyDown, true);
            };
            const pillText = groupDragOffset
              ? `${groupDragOffset.dxWorld >= 0 ? '+' : ''}${groupDragOffset.dxWorld}, ${groupDragOffset.dyWorld >= 0 ? '+' : ''}${groupDragOffset.dyWorld}`
              : `${allBoxes.length} selected`;
            return (
              <div
                data-testid="multi-selection-group-box"
                onPointerDown={handleGroupPointerDown}
                style={{
                  position: 'absolute',
                  left: `${left}px`,
                  top: `${top}px`,
                  width: `${width}px`,
                  height: `${height}px`,
                  border: groupDragOffset
                    ? '1.5px solid rgba(96, 149, 255, 0.95)'
                    : '1px dashed rgba(96, 149, 255, 0.72)',
                  background: groupDragOffset ? 'rgba(96, 149, 255, 0.06)' : 'transparent',
                  borderRadius: 4,
                  pointerEvents: canMoveGroup ? 'auto' : 'none',
                  cursor: canMoveGroup ? (groupDragOffset ? 'grabbing' : 'grab') : 'default',
                  zIndex: 14,
                }}
              >
                <span
                  style={{
                    position: 'absolute',
                    top: -22,
                    right: 0,
                    padding: '1px 7px',
                    borderRadius: 999,
                    background: '#3b82f6',
                    color: '#ffffff',
                    fontSize: 10,
                    fontWeight: 600,
                    letterSpacing: '0.02em',
                    whiteSpace: 'nowrap',
                    pointerEvents: 'none',
                    boxShadow: '0 2px 8px rgba(0,0,0,0.35)',
                  }}
                >
                  {pillText}
                </span>
              </div>
            );
          })()
        : null}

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
            left: `${props.inlineTextEdit.box.x * props.transform.z + props.transform.x}px`,
            top: `${props.inlineTextEdit.box.y * props.transform.z + props.transform.y}px`,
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
