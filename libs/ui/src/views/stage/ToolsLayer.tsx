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
  Size,
  StageInteractionHost,
  Transform,
} from '@dotwork/stage-protocol';

function toSurfacePoint(pt: Point, transform: Transform): Point {
  const z = transform.z || 1;
  return { x: (pt.x - transform.x) / z, y: (pt.y - transform.y) / z };
}
import { Selectable, type SelectableAccentColor } from './Selectable.tsx';
import { OverlayRenderer } from './OverlayRenderer.tsx';
import {
  CanvasDoodleToolbar,
  CanvasPinActivityPill,
  CanvasPinComposer,
  CanvasPinMarker,
} from '../../studio-ui.dotproj/pc/chat-room.pc.tsx';
import { PillButton } from '../../studio-ui.dotproj/pc/modals.pc.tsx';
import {
  ThreadView,
  type ThreadViewActivePeer,
  type ThreadViewEntry,
} from '../room/ThreadView.tsx';

export const DOTWORK_COMPONENT_DRAG_MIME = 'application/x-dotwork-component';

export type StagePinItem = {
  id: string;
  index: number;
  x: number;
  y: number;
  /** Infinite-canvas world coordinates (when present, overrides normalized `x`/`y` * `stageSize`). */
  worldX?: number;
  worldY?: number;
  orphaned?: boolean;
  claimedBy?: string | null;
  /** Live participant/AI activity label projected onto this stage pin (triggers pulsing ring + floating pill). */
  activityLabel?: string | null;
  replyCount?: number;
  resolved?: boolean;
  entries?: ThreadViewEntry[];
  activePeers?: ThreadViewActivePeer[];
  seenBy?: string[];
  active: boolean;
  label: string;
};

export type StageDraftPin = {
  x: number;
  y: number;
  worldX?: number;
  worldY?: number;
  entityName: string | null;
};

export type StageDoodleStroke = {
  id: string;
  kind: 'stroke' | 'arrow' | 'callout';
  authorName: string;
  color: string;
  width: number;
  points: Array<[number, number]>;
  label?: string | null;
};

export type StageFrameHeader = {
  id: string;
  label: string;
  box: Box;
  selected?: boolean;
};

export type ToolsLayerProps = {
  stageSize: Size;
  transform: Transform;
  placingComment: boolean;
  selected: { id: string; label: string; box: Box } | null;
  highlighted: { id: string; label: string; box: Box } | null;
  /** Engine-owned target-agnostic interaction host (`hitTest`, `measure`, `observeSelection`, `resolveDropTargets`). */
  interaction?: StageInteractionHost | null;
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
  pins: StagePinItem[];
  draftPin: StageDraftPin | null;
  onCanvasClick: (point: Point, altKey: boolean) => void;
  /** Invoked when `interaction.hitTest` resolves a click / double-click / Cmd-click target. */
  onSelectRef?: (ref: NodeRef | null, label?: string) => void;
  /** Invoked when a frame header strip is clicked. */
  onSelectFrame?: (frameId: string) => void;
  /** Invoked when a frame header strip is dragged to a new canvas position. */
  onMoveFrame?: (frameId: string, nextBox: Box, label: string) => void;
  /** Invoked when dragging a component card over the canvas enters/exits (for drag-lock). */
  onDragActiveChange?: (dragging: boolean) => void;
  /** Invoked when a valid component drop is released onto a resolved `DropTarget`. */
  onDropTargetCommit?: (target: DropTarget, source: DropSource) => void;
  onMoveSelected?: (
    dxScreen: number,
    dyScreen: number,
    phase: 'start' | 'move' | 'end',
    coalesceKey: string,
  ) => void;
  onResizeSelected?: (
    scaleRatio: number,
    phase: 'start' | 'move' | 'end',
    coalesceKey: string,
  ) => void;
  /** Exact 8-point independent box resize (corners + edges) for artboards & layout elements. */
  onResizeSelectedBox?: (
    nextBox: Box,
    phase: 'start' | 'move' | 'end',
    coalesceKey: string,
  ) => void;
  onNudgeSelected?: (dxNorm: number, dyNorm: number) => void;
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
  /** Stage-space bounding box of the active drilled-in scope (or full stage when at root). */
  activeScopeBox?: Box | null;
  /** Optional declarative canvas tool statechart mode (T4) gating hover & gesture exclusivity. */
  toolMode?: CanvasToolMode;
  onToolEvent?: (event: CanvasToolEvent) => void;
  /** Invoked when a non-select canvas tool gesture completes (coordinates normalized to active scope). */
  onCanvasToolGesture?: (gesture: CanvasToolGesture) => void;
  /** Multiplayer Doodle & Motion-Arrow Board mode (`'off' | 'stroke' | 'arrow'`). */
  doodleMode?: 'off' | 'stroke' | 'arrow';
  /** Visibility of the doodle overlay (`'show' | 'dim' | 'hide'`, auto-dims on render `E12`). */
  doodleVisibility?: 'show' | 'dim' | 'hide';
  doodleStrokes?: StageDoodleStroke[];
  liveDoodleStrokes?: StageDoodleStroke[];
  onDoodleModeChange?: (mode: 'off' | 'stroke' | 'arrow') => void;
  onDoodleVisibilityChange?: (visibility: 'show' | 'dim' | 'hide') => void;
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
  }) => void;
  onDoodleClear?: () => void;
  onDoodleCommitToThread?: (pngBlob?: Blob | null) => void;
};

/** Render vector strokes & directional motion arrows into a padded transparent PNG `Blob` for multimodal AI agents. */
function renderDoodleStrokesToPngBlob(strokes: StageDoodleStroke[]): Promise<Blob | null> {
  if (typeof document === 'undefined' || strokes.length === 0) return Promise.resolve(null);
  let minX = Infinity;
  let minY = Infinity;
  let maxX = -Infinity;
  let maxY = -Infinity;
  for (const st of strokes) {
    for (const [x, y] of st.points) {
      if (x < minX) minX = x;
      if (y < minY) minY = y;
      if (x > maxX) maxX = x;
      if (y > maxY) maxY = y;
    }
  }
  if (!Number.isFinite(minX) || !Number.isFinite(minY)) return Promise.resolve(null);
  const pad = 28;
  const rawW = Math.max(64, maxX - minX + pad * 2);
  const rawH = Math.max(64, maxY - minY + pad * 2);
  const scale = Math.min(2, 1024 / Math.max(rawW, rawH));
  const canvas = document.createElement('canvas');
  canvas.width = Math.max(64, Math.round(rawW * scale));
  canvas.height = Math.max(64, Math.round(rawH * scale));
  const ctx = canvas.getContext('2d');
  if (!ctx) return Promise.resolve(null);
  ctx.scale(scale, scale);
  ctx.translate(-minX + pad, -minY + pad);
  ctx.lineCap = 'round';
  ctx.lineJoin = 'round';
  for (const st of strokes) {
    if (st.points.length === 0) continue;
    ctx.save();
    ctx.strokeStyle = st.color || '#6ee7b7';
    ctx.fillStyle = st.color || '#6ee7b7';
    ctx.lineWidth = Math.max(2.5, st.width || 3);
    if (st.kind === 'arrow') ctx.setLineDash([8, 5]);
    ctx.beginPath();
    ctx.moveTo(st.points[0]![0], st.points[0]![1]);
    for (let i = 1; i < st.points.length; i += 1) {
      ctx.lineTo(st.points[i]![0], st.points[i]![1]);
    }
    ctx.stroke();
    if (st.kind === 'arrow' && st.points.length >= 2) {
      ctx.setLineDash([]);
      const last = st.points[st.points.length - 1]!;
      const prev = st.points[st.points.length - 2]!;
      const ang = Math.atan2(last[1] - prev[1], last[0] - prev[0]);
      const head = 13;
      ctx.beginPath();
      ctx.moveTo(last[0], last[1]);
      ctx.lineTo(last[0] - head * Math.cos(ang - Math.PI / 6), last[1] - head * Math.sin(ang - Math.PI / 6));
      ctx.lineTo(last[0] - head * Math.cos(ang + Math.PI / 6), last[1] - head * Math.sin(ang + Math.PI / 6));
      ctx.closePath();
      ctx.fill();
    }
    ctx.restore();
  }
  return new Promise((resolve) => {
    try {
      canvas.toBlob((blob) => resolve(blob), 'image/png');
    } catch {
      resolve(null);
    }
  });
}

export function ToolsLayer(props: ToolsLayerProps) {
  const [pinText, setPinText] = useState('');
  const pinInputRef = useRef<HTMLTextAreaElement | null>(null);
  const [inlineDraft, setInlineDraft] = useState('');
  const inlineInputRef = useRef<HTMLInputElement | null>(null);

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
  const toolStrokeRef = useRef<Array<readonly [number, number]>>([]);
  const toolDrawingRef = useRef(false);
  const [doodleColor, setDoodleColor] = useState<string>('#6ee7b7');
  const [localDoodlePts, setLocalDoodlePts] = useState<Array<[number, number]> | null>(null);
  const doodlePtsRef = useRef<Array<[number, number]>>([]);
  const doodleDrawingRef = useRef(false);
  const doodleSeqRef = useRef(0);

  const hoverRefCurrent = useRef<NodeRef | null>(null);
  const hoverReqSeqRef = useRef(0);
  const dropReqSeqRef = useRef(0);
  const hoverRafRef = useRef<number | null>(null);
  const pendingMovePtRef = useRef<Point | null>(null);

  useEffect(() => {
    if (!props.draftPin) return;
    const id = requestAnimationFrame(() => {
      pinInputRef.current?.focus();
    });
    return () => cancelAnimationFrame(id);
  }, [props.draftPin]);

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

  // Fast 60fps selection tracking channel for animated engines (Brushwork / 3D) bypassing Redux.
  useEffect(() => {
    if (!props.interaction?.observeSelection || !props.selectedRef) {
      setObservedOverlays([]);
      return;
    }
    return props.interaction.observeSelection([props.selectedRef], (update) => {
      setObservedOverlays(update.overlays);
    });
  }, [props.interaction, props.selectedRef]);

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
    if (!props.interaction?.hitTest || props.placingComment || !hoverAllowed || draggingFrame) return;
    const surfacePt = toSurfacePoint(screenPt, props.transform);
    const reqId = ++hoverReqSeqRef.current;
    void props.interaction
      .hitTest({
        requestId: reqId,
        surfaceId: 'main',
        point: surfacePt,
        intent: 'hover',
        currentSelection: props.selectedRef ?? null,
      })
      .then((res) => {
        if (res.requestId !== hoverReqSeqRef.current) return;
        hoverRefCurrent.current = res.target?.ref ?? null;
        if (!res.target) {
          setHoverOverlays([]);
          return;
        }
        // Avoid duplicating the exact same box when hovering the already-selected node
        if (props.selectedRef && res.target.ref.runtimeId === props.selectedRef.runtimeId) {
          setHoverOverlays([]);
          return;
        }
        setHoverOverlays(
          res.target.overlays.map((ov) => ({ ...ov, label: undefined })),
        );
      });
  };

  const handlePointerMove = (ev: ReactMouseEvent<HTMLDivElement>) => {
    if (!props.interaction?.hitTest || props.placingComment) return;
    const rect = ev.currentTarget.getBoundingClientRect();
    pendingMovePtRef.current = { x: ev.clientX - rect.left, y: ev.clientY - rect.top };
    if (hoverRafRef.current !== null) return;
    hoverRafRef.current = requestAnimationFrame(() => {
      hoverRafRef.current = null;
      const pt = pendingMovePtRef.current;
      if (pt) runHoverHitTest(pt);
    });
  };

  const handlePointerLeave = () => {
    hoverReqSeqRef.current += 1;
    hoverRefCurrent.current = null;
    setHoverOverlays([]);
    setMeasureOverlays([]);
  };

  const handleClick = (ev: ReactMouseEvent<HTMLDivElement>) => {
    const rect = ev.currentTarget.getBoundingClientRect();
    const screenPt: Point = { x: ev.clientX - rect.left, y: ev.clientY - rect.top };

    if (props.placingComment || !props.interaction?.hitTest || !props.onSelectRef) {
      props.onCanvasClick(screenPt, ev.altKey);
      return;
    }

    // Dismiss active pin or draft pin before selecting elements
    if (props.draftPin) {
      props.onCanvasClick(screenPt, ev.altKey);
      return;
    }

    const surfacePt = toSurfacePoint(screenPt, props.transform);
    const reqId = ++hoverReqSeqRef.current;
    const intent = ev.metaKey || ev.ctrlKey ? 'deep-select' : 'select';
    void props.interaction
      .hitTest({
        requestId: reqId,
        surfaceId: 'main',
        point: surfacePt,
        intent,
        currentSelection: props.selectedRef ?? null,
      })
      .then((res) => {
        if (res.requestId !== hoverReqSeqRef.current) return;
        props.onSelectRef?.(res.target?.ref ?? null, res.target?.label);
      });
  };

  const handleDoubleClick = (ev: ReactMouseEvent<HTMLDivElement>) => {
    if (props.placingComment || !props.interaction?.hitTest || !props.onSelectRef) return;
    const rect = ev.currentTarget.getBoundingClientRect();
    const screenPt: Point = { x: ev.clientX - rect.left, y: ev.clientY - rect.top };
    const surfacePt = toSurfacePoint(screenPt, props.transform);
    const reqId = ++hoverReqSeqRef.current;
    void props.interaction
      .hitTest({
        requestId: reqId,
        surfaceId: 'main',
        point: surfacePt,
        intent: 'drill-in',
        currentSelection: props.selectedRef ?? null,
      })
      .then((res) => {
        if (res.requestId !== hoverReqSeqRef.current) return;
        if (res.target) {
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
    const reqId = ++hoverReqSeqRef.current;
    void props.interaction
      .hitTest({
        requestId: reqId,
        surfaceId: 'main',
        point: surfacePt,
        intent: 'select',
        currentSelection: props.selectedRef ?? null,
      })
      .then((res) => {
        if (res.requestId !== hoverReqSeqRef.current) return;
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

  const handleToolPointerDown = (ev: ReactPointerEvent<HTMLDivElement>) => {
    if (!isActiveDrawTool || ev.button !== 0) return;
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
    if (!toolDrawingRef.current) return;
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
    if (!toolDrawingRef.current) return;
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
    doodleDrawingRef.current = true;
    doodleSeqRef.current += 1;
    doodlePtsRef.current = [pt];
    setLocalDoodlePts([pt]);
    props.onDoodleLiveStroke?.({
      strokeId: `live-${doodleSeqRef.current}`,
      kind: props.doodleMode === 'arrow' ? 'arrow' : 'stroke',
      color: doodleColor,
      width: 3,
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
    const prev = doodlePtsRef.current[doodlePtsRef.current.length - 1];
    if (!prev || Math.hypot(pt[0] - prev[0], pt[1] - prev[1]) >= 4) {
      doodlePtsRef.current = [...doodlePtsRef.current, pt];
      setLocalDoodlePts(doodlePtsRef.current);
      props.onDoodleLiveStroke?.({
        strokeId: `live-${doodleSeqRef.current}`,
        kind: props.doodleMode === 'arrow' ? 'arrow' : 'stroke',
        color: doodleColor,
        width: 3,
        points: doodlePtsRef.current,
      });
    }
  };

  const handleDoodlePointerUp = (ev: ReactPointerEvent<HTMLDivElement>) => {
    if (!doodleDrawingRef.current) return;
    ev.stopPropagation();
    doodleDrawingRef.current = false;
    const pts = doodlePtsRef.current;
    doodlePtsRef.current = [];
    setLocalDoodlePts(null);
    props.onDoodleLiveStroke?.(null);
    if (pts.length >= 2) {
      props.onDoodleStrokeCommit?.({
        kind: props.doodleMode === 'arrow' ? 'arrow' : 'stroke',
        color: doodleColor,
        width: 3,
        points: pts,
      });
    }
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
            width: 3,
            points: localDoodlePts,
          },
        ]
      : []),
  ];

  const combinedOverlays: OverlayPrimitive[] = [
    ...observedOverlays,
    ...hoverOverlays,
    ...measureOverlays,
    ...(dropTarget?.overlays ?? []),
  ];

  return (
    <div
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
      onMouseMove={isDoodleActive || isActiveDrawTool ? undefined : handlePointerMove}
      onMouseLeave={isDoodleActive || isActiveDrawTool ? undefined : handlePointerLeave}
      onClick={isDoodleActive || isActiveDrawTool ? (e) => e.stopPropagation() : handleClick}
      onDoubleClick={isDoodleActive || isActiveDrawTool ? (e) => e.stopPropagation() : handleDoubleClick}
      onContextMenu={handleContextMenu}
      onDragOver={handleDragOver}
      onDragLeave={handleDragLeave}
      onDrop={handleDrop}
    >
      {allDoodleStrokes.length > 0 && (isDoodleActive || props.doodleVisibility !== 'hide') ? (
        <svg
          data-testid="multiplayer-doodle-layer"
          style={{
            position: 'absolute',
            inset: 0,
            width: '100%',
            height: '100%',
            pointerEvents: 'none',
            zIndex: 24,
            opacity: !isDoodleActive && props.doodleVisibility === 'dim' ? 0.25 : 1,
            transition: 'opacity 180ms ease',
          }}
          aria-hidden="true"
        >
          {allDoodleStrokes.map((st) => {
            if (st.points.length === 0) return null;
            const screenPts = st.points.map(([wx, wy]) => [
              wx * props.transform.z + props.transform.x,
              wy * props.transform.z + props.transform.y,
            ]);
            const ptsAttr = screenPts.map(([sx, sy]) => `${sx},${sy}`).join(' ');
            const last = screenPts[screenPts.length - 1]!;
            const prev = screenPts[Math.max(0, screenPts.length - 2)]!;
            const angle = Math.atan2(last[1]! - prev[1]!, last[0]! - prev[0]!);
            const head = 12;
            const ax1 = last[0]! - head * Math.cos(angle - Math.PI / 6);
            const ay1 = last[1]! - head * Math.sin(angle - Math.PI / 6);
            const ax2 = last[0]! - head * Math.cos(angle + Math.PI / 6);
            const ay2 = last[1]! - head * Math.sin(angle + Math.PI / 6);
            return (
              <g key={st.id}>
                <polyline
                  points={ptsAttr}
                  fill="none"
                  stroke={st.color}
                  strokeWidth={Math.max(2, st.width)}
                  strokeLinecap="round"
                  strokeLinejoin="round"
                  strokeDasharray={st.kind === 'arrow' ? '8 5' : undefined}
                />
                {st.kind === 'arrow' && screenPts.length >= 2 ? (
                  <polygon
                    points={`${last[0]},${last[1]} ${ax1},${ay1} ${ax2},${ay2}`}
                    fill={st.color}
                  />
                ) : null}
              </g>
            );
          })}
        </svg>
      ) : null}

      {isDoodleActive || (props.doodleStrokes?.length ?? 0) > 0 ? (
        <CanvasDoodleToolbar
          root={{
            'data-testid': 'multiplayer-doodle-toolbar',
            onPointerDown: (e) => e.stopPropagation(),
            onClick: (e) => e.stopPropagation(),
          }}
          style={{
            position: 'absolute',
            top: 56,
            left: '50%',
            transform: 'translateX(-50%)',
            zIndex: 40,
            pointerEvents: 'auto',
          }}
        >
          <button
            type="button"
            onClick={() => props.onDoodleModeChange?.('stroke')}
            style={{
              padding: '3px 9px',
              borderRadius: 999,
              border: 'none',
              background: props.doodleMode === 'stroke' ? 'rgba(110, 231, 183, 0.2)' : 'transparent',
              color: props.doodleMode === 'stroke' ? '#6ee7b7' : 'var(--dw-muted, #94a3b8)',
              fontSize: 11,
              fontWeight: 600,
              cursor: 'pointer',
            }}
          >
            Sketch
          </button>
          <button
            type="button"
            onClick={() => props.onDoodleModeChange?.('arrow')}
            style={{
              padding: '3px 9px',
              borderRadius: 999,
              border: 'none',
              background: props.doodleMode === 'arrow' ? 'rgba(125, 211, 252, 0.2)' : 'transparent',
              color: props.doodleMode === 'arrow' ? '#7dd3fc' : 'var(--dw-muted, #94a3b8)',
              fontSize: 11,
              fontWeight: 600,
              cursor: 'pointer',
            }}
          >
            Motion Arrow
          </button>
          {isDoodleActive ? (
            <>
              <span style={{ width: 1, height: 14, background: 'rgba(255,255,255,0.14)' }} />
              {['#6ee7b7', '#7dd3fc', '#fcd34d', '#f472b6'].map((hex) => (
                <button
                  key={hex}
                  type="button"
                  aria-label={`Doodle color ${hex}`}
                  onClick={() => setDoodleColor(hex)}
                  style={{
                    width: 15,
                    height: 15,
                    borderRadius: 999,
                    background: hex,
                    border: doodleColor === hex ? '2px solid #fff' : '1px solid rgba(255,255,255,0.28)',
                    cursor: 'pointer',
                    padding: 0,
                  }}
                />
              ))}
            </>
          ) : null}
          {(props.doodleStrokes?.length ?? 0) > 0 && props.onDoodleVisibilityChange ? (
            <button
              type="button"
              data-testid="doodle-visibility-toggle"
              onClick={() => {
                const cur = props.doodleVisibility ?? 'show';
                const next = cur === 'show' ? 'dim' : cur === 'dim' ? 'hide' : 'show';
                props.onDoodleVisibilityChange?.(next);
              }}
              style={{
                padding: '3px 8px',
                borderRadius: 999,
                border: '1px solid rgba(255,255,255,0.14)',
                background: 'rgba(255,255,255,0.06)',
                color: 'var(--dw-muted, #cbd5e1)',
                fontSize: 11,
                cursor: 'pointer',
              }}
            >
              {(props.doodleVisibility ?? 'show') === 'show'
                ? 'Overlay: On'
                : props.doodleVisibility === 'dim'
                  ? 'Overlay: Dim'
                  : 'Overlay: Hidden'}
            </button>
          ) : null}
          {(props.doodleStrokes?.length ?? 0) > 0 && props.onDoodleCommitToThread ? (
            <button
              type="button"
              data-testid="doodle-send-to-thread"
              onClick={() => {
                const committed = props.doodleStrokes ?? [];
                void renderDoodleStrokesToPngBlob(committed).then((pngBlob) => {
                  props.onDoodleCommitToThread?.(pngBlob);
                });
              }}
              style={{
                padding: '3px 10px',
                borderRadius: 999,
                border: '1px solid rgba(110, 231, 183, 0.45)',
                background: 'rgba(110, 231, 183, 0.16)',
                color: '#6ee7b7',
                fontSize: 11,
                fontWeight: 600,
                cursor: 'pointer',
              }}
            >
              Send to Chat
            </button>
          ) : null}
          {(props.doodleStrokes?.length ?? 0) > 0 && props.onDoodleClear ? (
            <button
              type="button"
              onClick={props.onDoodleClear}
              style={{
                padding: '3px 8px',
                borderRadius: 999,
                border: 'none',
                background: 'transparent',
                color: 'var(--dw-muted, #94a3b8)',
                fontSize: 11,
                cursor: 'pointer',
              }}
            >
              Clear
            </button>
          ) : null}
          {isDoodleActive ? (
            <button
              type="button"
              onClick={() => props.onDoodleModeChange?.('off')}
              style={{
                padding: '3px 8px',
                borderRadius: 999,
                border: 'none',
                background: 'rgba(255,255,255,0.08)',
                color: 'var(--dw-ink, #f8fafc)',
                fontSize: 11,
                fontWeight: 550,
                cursor: 'pointer',
              }}
            >
              Done
            </button>
          ) : null}
        </CanvasDoodleToolbar>
      ) : null}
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
      {/* Crisp artboard frame title strips (Paperclip / Figma style — click to select, drag to move) */}
      {(props.frameHeaders ?? []).map((fh) => {
        const isDraggingThis = draggingFrame?.id === fh.id;
        const dxW = isDraggingThis ? draggingFrame.dxWorld : 0;
        const dyW = isDraggingThis ? draggingFrame.dyWorld : 0;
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
            onMouseDown={(e) => {
              if (e.button !== 0 || !props.onMoveFrame) return;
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
                props.onSelectFrame?.(fh.id);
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
              if (!props.onMoveFrame) {
                props.onSelectFrame?.(fh.id);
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

      {props.selected && observedOverlays.length === 0 ? (
        <Selectable
          label={props.selected.label}
          box={props.selected.box}
          transform={props.transform}
          variant="selected"
          interactive={
            !props.placingComment &&
            Boolean(props.onMoveSelected || props.onResizeSelected || props.onResizeSelectedBox)
          }
          onDragMove={props.onMoveSelected}
          onResize={props.onResizeSelected}
          onResizeBox={props.onResizeSelectedBox}
          onNudge={props.onNudgeSelected}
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
            left: `${props.inlineTextEdit.box.x * props.transform.z + props.transform.x}px`,
            top: `${props.inlineTextEdit.box.y * props.transform.z + props.transform.y}px`,
            minWidth: `${Math.max(80, props.inlineTextEdit.box.width * props.transform.z + 16)}px`,
            height: `${Math.max(24, props.inlineTextEdit.box.height * props.transform.z)}px`,
            padding: '2px 6px',
            borderRadius: 4,
            border: '1.5px solid #38bdf8',
            background: 'rgba(11, 12, 16, 0.94)',
            color: '#f8fafc',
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

      {props.pins.map((pin) => {
        const px =
          pin.worldX != null
            ? pin.worldX * props.transform.z + props.transform.x
            : pin.x * props.stageSize.width * props.transform.z + props.transform.x;
        const py =
          pin.worldY != null
            ? pin.worldY * props.transform.z + props.transform.y
            : pin.y * props.stageSize.height * props.transform.z + props.transform.y;
        const isWorking = Boolean(pin.activityLabel);
        const hasReplies = Boolean(pin.replyCount && pin.replyCount > 0);
        const badgeTitle = [
          pin.label,
          pin.activityLabel ? pin.activityLabel : pin.claimedBy ? `Claimed by ${pin.claimedBy}` : null,
          hasReplies ? `${pin.replyCount} ${pin.replyCount === 1 ? 'reply' : 'replies'}` : null,
          pin.orphaned ? '(orphaned anchor)' : null,
        ]
          .filter(Boolean)
          .join(' · ');
        return (
          <div key={pin.id}>
            <CanvasPinMarker
              active={pin.active}
              claimed={Boolean(pin.claimedBy)}
              working={isWorking}
              responded={hasReplies}
              orphaned={Boolean(pin.orphaned)}
              style={{
                position: 'absolute',
                left: `${px}px`,
                top: `${py}px`,
                transform: 'translate(-50%, -50%)',
                pointerEvents: 'auto',
                zIndex: pin.active ? 26 : isWorking ? 22 : 18,
              }}
              root={{
                'data-testid': `stage-pin-marker-${pin.id}`,
                title: badgeTitle,
                onClick: (e) => {
                  e.stopPropagation();
                  props.onPinClick(pin.id);
                },
              }}
            >
              {pin.index}
            </CanvasPinMarker>

            {!pin.active && pin.activityLabel ? (
              <CanvasPinActivityPill
                style={{
                  position: 'absolute',
                  left: `${px + 18}px`,
                  top: `${py}px`,
                  transform: 'translateY(-50%)',
                  zIndex: 23,
                }}
                root={{
                  'data-testid': `stage-pin-activity-${pin.id}`,
                  onClick: (e) => {
                    e.stopPropagation();
                    props.onPinClick(pin.id);
                  },
                }}
              >
                {pin.activityLabel}
              </CanvasPinActivityPill>
            ) : null}

            {pin.active ? (
              <CanvasPinComposer
                responded={hasReplies || isWorking}
                className="dw-pin-popover"
                style={{
                  position: 'absolute',
                  left: `${px + 14}px`,
                  top: `${py + 14}px`,
                  width: 316,
                  pointerEvents: 'auto',
                  zIndex: 30,
                }}
                root={{
                  role: 'dialog',
                  'data-testid': `stage-pin-popover-${pin.id}`,
                  'aria-label': `Comment thread ${pin.index}`,
                  onClick: (e) => e.stopPropagation(),
                  onPointerDown: (e) => e.stopPropagation(),
                }}
                header={
                  <>
                    <span>
                      Comment #{pin.index}
                      {pin.orphaned ? ' · detached' : ''}
                    </span>
                    <button
                      type="button"
                      aria-label="Close comment thread"
                      onClick={(e) => {
                        e.stopPropagation();
                        props.onPinClose?.();
                      }}
                    >
                      ✕
                    </button>
                  </>
                }
                body={
                  <ThreadView
                    variant="popover"
                    threadId={pin.id}
                    rootText={pin.label}
                    entries={pin.entries ?? []}
                    activePeers={pin.activePeers ?? []}
                    claimedBy={pin.claimedBy}
                    workingLabel={pin.activityLabel}
                    resolved={pin.resolved}
                    onReply={(text) => props.onPinReply?.(pin.id, text)}
                    onTypingChange={
                      props.onPinTypingChange
                        ? (typing) => props.onPinTypingChange?.(pin.id, typing)
                        : undefined
                    }
                    onToggleResolve={
                      props.onPinToggleResolve
                        ? () => props.onPinToggleResolve?.(pin.id, !pin.resolved)
                        : undefined
                    }
                    onCancelActive={
                      props.onPinCancelActive ? () => props.onPinCancelActive?.(pin.id) : undefined
                    }
                    onRevertTx={props.onPinRevertTx}
                    onQuickReply={(prompt) => props.onPinReply?.(pin.id, prompt)}
                    resolveBlobUrl={props.resolveBlobUrl}
                    onAnswerPrompt={props.onPinAnswerPrompt}
                    onSelectGallery={props.onPinSelectGallery}
                    onReact={props.onPinReact}
                    seenBy={pin.seenBy}
                    onUploadFile={
                      props.onPinUploadFile
                        ? (file) => props.onPinUploadFile?.(pin.id, file)
                        : undefined
                    }
                    onClose={props.onPinClose}
                  />
                }
                footer={null}
              />
            ) : null}
          </div>
        );
      })}

      {props.draftPin ? (
        <CanvasPinComposer
          className="dw-pin-bubble"
          style={{
            position: 'absolute',
            left: `${
              props.draftPin.worldX != null
                ? props.draftPin.worldX * props.transform.z + props.transform.x
                : props.draftPin.x * props.stageSize.width * props.transform.z + props.transform.x
            }px`,
            top: `${
              props.draftPin.worldY != null
                ? props.draftPin.worldY * props.transform.z + props.transform.y
                : props.draftPin.y * props.stageSize.height * props.transform.z + props.transform.y
            }px`,
            transform: 'translate(10px, 10px)',
            pointerEvents: 'auto',
            zIndex: 28,
          }}
          root={{
            role: 'dialog',
            'aria-label': 'Canvas comment bubble',
            onClick: (e) => e.stopPropagation(),
          }}
          header={
            <>
              <span>{props.draftPin.entityName ? `Pin on ${props.draftPin.entityName}` : 'Canvas pin'}</span>
              <button type="button" aria-label="Dismiss comment bubble" onClick={props.onDraftPinDismiss}>✕</button>
            </>
          }
          body={
            <textarea
              ref={pinInputRef}
              autoFocus
              value={pinText}
              placeholder="Describe a note or change here…"
              onChange={(e) => setPinText(e.target.value)}
              onKeyDown={(e) => {
                if (e.key === 'Enter' && !e.shiftKey && pinText.trim()) {
                  e.preventDefault();
                  props.onDraftPinSubmit(pinText.trim(), false);
                  setPinText('');
                }
              }}
            />
          }
          footer={
            <>
              <span style={{ fontSize: 10, color: 'var(--dw-faint, var(--dw-muted))' }}>Enter to pin</span>
              <PillButton
                tone="primary"
                root={{
                  disabled: !pinText.trim(),
                  onClick: () => {
                    if (!pinText.trim()) return;
                    props.onDraftPinSubmit(pinText.trim(), false);
                    setPinText('');
                  },
                }}
              >
                Pin
              </PillButton>
            </>
          }
        />
      ) : null}
    </div>
  );
}
