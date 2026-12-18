import { useCallback, useRef, type ReactNode } from 'react';
import {
  createColorPickerWidget,
  createThreadFileAttachExtern,
  createThreadRichBodyExtern,
  MetalMount,
  mountAttentionOverlayView,
  mountCanvasMinimapStandalone,
  mountStageChromeView,
  mountStageViewportStandalone,
  mountThreadViewRoot,
  type AttentionEdgeArrowSpec,
  type AttentionHaloSpec,
  type CanvasBoardLayerData,
  type CanvasMinimapProps,
  type CanvasMinimapStandaloneCtx,
  type StageChromeCallbacks,
  type StageChromeData,
  type StagePinItem,
  type StagePixelGridSpec,
  type StageViewportData,
  type StageViewportStandaloneCtx,
  type StageWheelPayload,
  type ToolsLayerData,
} from '@dotwork/ui';
import type { Transform } from '@dotwork/stage-protocol';
import { createMachineGroup, type MachineGroup } from '../machines/runtime.ts';
import {
  createAttentionOverlayContext,
  type AttentionOverlayContextHandle,
} from '../machines/contexts/attentionOverlay.gen.ts';
import { attentionOverlayPure } from '../machines/contexts/attentionOverlay.pure.ts';
import {
  createStageChromeContext,
  type StageChromeContextHandle,
} from '../machines/contexts/stageChrome.gen.ts';
import { stageChromePure } from '../machines/contexts/stageChrome.pure.ts';
import { createThreadViewContext } from '../machines/contexts/threadView.gen.ts';
import { threadViewPure } from '../machines/contexts/threadView.pure.ts';

export function AttentionOverlayHost(props: {
  halo?: AttentionHaloSpec | null;
  edgeArrow?: AttentionEdgeArrowSpec | null;
  onCenterBeacon?: () => void;
  onCycleInstance?: (delta: number) => void;
  onDismissBeacon?: () => void;
}) {
  const propsRef = useRef(props);
  propsRef.current = props;
  const groupRef = useRef<MachineGroup | null>(null);

  const createRuntime = useCallback(() => {
    const group = createMachineGroup();
    groupRef.current = group;
    const ctx = createAttentionOverlayContext({ pure: attentionOverlayPure, group });
    return { ctx, dispose: () => group.dispose() };
  }, []);

  const onSync = useCallback((ctx: AttentionOverlayContextHandle) => {
    ctx.in.synced({
      halo: propsRef.current.halo ?? null,
      edgeArrow: propsRef.current.edgeArrow ?? null,
    });
  }, []);

  const onConnect = useCallback(() => {
    const group = groupRef.current;
    if (!group) return;
    return group.bus.subscribe((fact) => {
      const p = propsRef.current;
      if (fact === 'attentionOverlay/aoCenterRequested') p.onCenterBeacon?.();
      else if (fact === 'attentionOverlay/aoCycleInstanceRequested') p.onCycleInstance?.(1);
      else if (fact === 'attentionOverlay/aoDismissRequested') p.onDismissBeacon?.();
    });
  }, []);

  const mountFn = useCallback(
    (rootEl: Element, ctx: AttentionOverlayContextHandle) => mountAttentionOverlayView(rootEl, ctx),
    [],
  );

  return (
    <MetalMount
      createRuntime={createRuntime}
      mount={mountFn}
      onSync={onSync}
      onConnect={onConnect}
    />
  );
}

export function CanvasMinimapHost(props: CanvasMinimapProps) {
  const propsRef = useRef(props);
  propsRef.current = props;
  const listenersRef = useRef(new Set<() => void>());
  const ctxRef = useRef<CanvasMinimapStandaloneCtx | null>(null);
  if (!ctxRef.current) {
    ctxRef.current = {
      getProps: () => propsRef.current,
      subscribe: (fn) => {
        listenersRef.current.add(fn);
        return () => listenersRef.current.delete(fn);
      },
    };
  }
  const onSync = useCallback(() => {
    for (const fn of listenersRef.current) fn();
  }, []);
  const mountFn = useCallback(
    (rootEl: Element, ctx: CanvasMinimapStandaloneCtx) => mountCanvasMinimapStandalone(rootEl, ctx),
    [],
  );
  return <MetalMount ctx={ctxRef.current} mount={mountFn} onSync={onSync} />;
}

export function StageChromeHost(props: StageChromeData & StageChromeCallbacks) {
  const propsRef = useRef(props);
  propsRef.current = props;
  const groupRef = useRef<MachineGroup | null>(null);

  const createRuntime = useCallback(() => {
    const group = createMachineGroup();
    groupRef.current = group;
    const ctx = createStageChromeContext({ pure: stageChromePure, group });
    return { ctx, dispose: () => group.dispose() };
  }, []);

  const onSync = useCallback((ctx: StageChromeContextHandle) => {
    const p = propsRef.current;
    ctx.in.synced({
      renderOnly: p.renderOnly ?? 'all',
      playing: p.playing,
      placingComment: p.placingComment,
      doodleActive: Boolean(p.doodleActive),
      doodleMode: p.doodleMode ?? 'off',
      doodleColor: p.doodleColor || '#85aed1',
      doodleStrokeCount: p.doodleStrokeCount ?? 0,
      zoom: p.zoom || 1,
      fps: Math.round(p.fps || 0),
      dotCount: Math.round(p.dotCount || 0),
      loadingText: p.loadingText || '',
      loadingDetail: p.loadingDetail || '',
      directPromptTargetLabel: p.directPromptTargetLabel ?? null,
      directPromptBusy: Boolean(p.directPromptBusy),
      canTogglePlay: Boolean(p.onTogglePlay),
      canResetSim: Boolean(p.onResetSim),
      canvasTools: [...(p.canvasTools ?? [])],
      activeCanvasToolId: p.activeCanvasToolId ?? null,
      timeline: p.timeline ?? null,
      timelinePlaying: Boolean(p.timelinePlaying),
      dockLenses: [...(p.dockLenses ?? [])],
      activeDockLens: p.activeDockLens ?? null,
      autoKey: Boolean(p.autoKey),
      filmstripFrames: p.filmstripFrames ?? [],
      playtestPills: p.playtestPills ?? [],
    });
  }, []);

  const onConnect = useCallback(() => {
    const group = groupRef.current;
    if (!group) return;
    return group.bus.subscribe((fact, payload) => {
      const p = propsRef.current;
      const d = (payload ?? {}) as Record<string, unknown>;
      switch (fact) {
        case 'stageChrome/scLensSelected':
          p.onSelectDockLens?.((d.emitLensId as string | null) ?? null);
          break;
        case 'stageChrome/scCanvasToolSelected':
          p.onSelectCanvasTool?.(String(d.emitToolId ?? ''));
          break;
        case 'stageChrome/scDoodleColorSelected':
          p.onDoodleColorChange?.(String(d.emitColor ?? '#85aed1'));
          break;
        case 'stageChrome/scDoodleModeSelected':
          p.onDoodleModeChange?.((d.emitDoodleMode as 'off' | 'stroke' | 'arrow') ?? 'off');
          break;
        case 'stageChrome/scDoodleUndoRequested':
          p.onUndoDoodle?.();
          break;
        case 'stageChrome/scDoodleClearRequested':
          p.onClearDoodles?.();
          break;
        case 'stageChrome/scCommentToggled':
          p.onToggleCommentMode();
          break;
        case 'stageChrome/scDirectPromptSubmitted': {
          const text = String(d.emitText ?? '').trim();
          if (text) p.onSubmitDirectPrompt?.(text);
          break;
        }
        case 'stageChrome/scTimelinePlayToggled':
          p.onToggleTimelinePlay?.();
          break;
        case 'stageChrome/scTimelineSeekRequested':
          p.onSeekTimeline?.(Number(d.emitTimeSecs ?? 0));
          break;
        case 'stageChrome/scTimelineAutoKeyToggled':
          p.onToggleAutoKey?.();
          break;
        case 'stageChrome/scTransportPlayToggled':
          p.onTogglePlay?.();
          break;
        case 'stageChrome/scTransportResetRequested':
          p.onResetSim?.();
          break;
        case 'stageChrome/scZoomAction': {
          const kind = String(d.emitZoomKind ?? 'reset');
          if (kind === 'in') p.onZoomIn();
          else if (kind === 'out') p.onZoomOut();
          else p.onZoomReset();
          break;
        }
        case 'stageChrome/scFilmstripScrubbed':
          p.onScrubFilmstripTime?.(Number(d.emitTimeSecs ?? 0));
          break;
        case 'stageChrome/scFilmstripCleared':
          p.onClearFilmstrip?.();
          break;
        case 'stageChrome/scPlaytestPillSelected': {
          const id = String(d.emitPillId ?? '');
          const pill = (p.playtestPills ?? []).find((x) => x.id === id);
          if (pill) p.onSelectPlaytestPill?.(pill);
          break;
        }
      }
    });
  }, []);

  const mountFn = useCallback((rootEl: Element, ctx: StageChromeContextHandle) => {
    const buildColorOpts = () => {
      const p = propsRef.current;
      return {
        targetId: null,
        placement: 'above' as const,
        triggerClassName: 'dw-ink-dot dw-ink-dot--rainbow',
        triggerTitle: 'Custom doodle color',
        triggerTestId: 'doodle-custom-color-trigger',
        control: {
          kind: 'color' as const,
          id: 'doodle-ink',
          label: 'Doodle ink',
          value: p.doodleColor || '#6ee7b7',
          allowGradient: false,
          tokenSwatches:
            p.doodleTokenSwatches && p.doodleTokenSwatches.length > 0
              ? p.doodleTokenSwatches
              : undefined,
          swatches: ['#6ee7b7', '#7dd3fc', '#fcd34d', '#f472b6', '#f8fafc'],
        },
        onChange: (_targetId: string | null, _controlId: string, nextColor: string) => {
          propsRef.current.onDoodleColorChange?.(nextColor);
        },
      };
    };

    return mountStageChromeView(rootEl, ctx, {
      externs: {
        '@dotwork/ui/DoodleColorPicker': () => {
          const w = createColorPickerWidget(buildColorOpts());
          return {
            root: w.root,
            update() {
              w.update(buildColorOpts());
            },
            destroy() {
              w.destroy();
            },
          };
        },
      },
    });
  }, []);

  return (
    <MetalMount
      createRuntime={createRuntime}
      mount={mountFn}
      onSync={onSync}
      onConnect={onConnect}
    />
  );
}

export function StageViewportHost(props: {
  data: StageViewportData;
  onSurfaceMount: (el: HTMLElement | null) => void;
}) {
  const propsRef = useRef(props);
  propsRef.current = props;
  const listenersRef = useRef(new Set<() => void>());

  const mountPinThread = useCallback((hostEl: Element, initialPin: StagePinItem) => {
    const group = createMachineGroup();
    const ctx = createThreadViewContext({ pure: threadViewPure, group });
    const syncPin = (pin: StagePinItem) => {
      const tools = propsRef.current.data.tools;
      ctx.in.synced({
        variant: 'popover',
        threadId: pin.id,
        rootText: pin.label,
        rootAuthorName: 'You',
        entries: pin.entries ?? [],
        activePeers: pin.activePeers ?? [],
        claimedBy: pin.claimedBy ?? null,
        workingLabel: pin.activityLabel ?? null,
        resolved: Boolean(pin.resolved),
        seenBy: pin.seenBy ?? [],
        canUploadFile: Boolean(tools.onPinUploadFile),
        canToggleResolve: Boolean(tools.onPinToggleResolve),
        canCancelActive: Boolean(tools.onPinCancelActive),
        canRevertTx: Boolean(tools.onPinRevertTx),
        canQuickReply: Boolean(tools.onPinReply),
      });
    };
    let currentPin = initialPin;
    syncPin(initialPin);

    const unsub = group.bus.subscribe((fact, payload) => {
      const tools = propsRef.current.data.tools;
      const d = (payload ?? {}) as Record<string, unknown>;
      if (fact === 'threadView/tvReplySubmitted') {
        const text = String(d.emitText ?? '').trim();
        if (text) tools.onPinReply?.(currentPin.id, text);
      } else if (fact === 'threadView/tvTypingChanged') {
        tools.onPinTypingChange?.(currentPin.id, Boolean(d.emitTyping));
      } else if (fact === 'threadView/tvResolveToggled') {
        tools.onPinToggleResolve?.(currentPin.id, !currentPin.resolved);
      } else if (fact === 'threadView/tvCancelRequested') {
        tools.onPinCancelActive?.(currentPin.id);
      } else if (fact === 'threadView/tvRevertRequested') {
        const txId = String(d.emitTxId ?? '');
        if (txId) tools.onPinRevertTx?.(txId, (d.emitTxGroupId as string | null) ?? null);
      } else if (fact === 'threadView/tvCloseRequested') {
        tools.onPinClose?.();
      }
    });

    const handle = mountThreadViewRoot(hostEl, ctx, {
      externs: {
        '@dotwork/ui/ThreadRichBody': createThreadRichBodyExtern(() => {
          const tools = propsRef.current.data.tools;
          return {
            resolveBlobUrl: tools.resolveBlobUrl,
            onAnswerPrompt: tools.onPinAnswerPrompt,
            onSelectGallery: tools.onPinSelectGallery,
            onReact: tools.onPinReact,
          };
        }),
        '@dotwork/ui/ThreadFileAttach': createThreadFileAttachExtern(() => {
          const tools = propsRef.current.data.tools;
          return tools.onPinUploadFile
            ? (file) => tools.onPinUploadFile?.(currentPin.id, file)
            : undefined;
        }),
      },
    });

    return {
      update(nextPin: StagePinItem) {
        currentPin = nextPin;
        syncPin(nextPin);
      },
      destroy() {
        unsub();
        handle.destroy();
        group.dispose();
      },
    };
  }, []);

  const ctxRef = useRef<StageViewportStandaloneCtx | null>(null);
  if (!ctxRef.current) {
    ctxRef.current = {
      getData: () => ({ ...propsRef.current.data, mountPinThread }),
      subscribe: (fn) => {
        listenersRef.current.add(fn);
        return () => listenersRef.current.delete(fn);
      },
      onRenderMountEl: (el) => propsRef.current.onSurfaceMount(el),
    };
  }

  const onSync = useCallback(() => {
    for (const fn of listenersRef.current) fn();
  }, []);

  const mountFn = useCallback(
    (rootEl: Element, ctx: StageViewportStandaloneCtx) => mountStageViewportStandalone(rootEl, ctx),
    [],
  );

  return <MetalMount ctx={ctxRef.current} mount={mountFn} onSync={onSync} className="dw-stage-viewport-host" />;
}

export function StageViewportBridge(
  props: ToolsLayerData & {
    viewportTransform: Transform;
    previewMode?: boolean;
    previewViewport?: 'fill' | '16:9' | 'desktop' | 'mobile';
    smoothCamera?: boolean;
    pixelGrid?: StagePixelGridSpec | null;
    onWheel?: (payload: StageWheelPayload) => void;
    onDoubleTapZoomFit?: () => void;
    onBackgroundClick?: () => void;
    boardData?: CanvasBoardLayerData | null;
    onSurfaceMount: (el: HTMLElement | null) => void;
    canvasContextMenu?: ReactNode;
    chromeLayer?: ReactNode;
  },
) {
  const {
    viewportTransform,
    previewMode,
    previewViewport,
    smoothCamera,
    pixelGrid,
    onWheel,
    onDoubleTapZoomFit,
    onBackgroundClick,
    boardData,
    onSurfaceMount,
    canvasContextMenu,
    chromeLayer,
    ...tools
  } = props;
  return (
    <div style={{ position: 'relative', width: '100%', height: '100%', overflow: 'hidden' }}>
      <StageViewportHost
        onSurfaceMount={onSurfaceMount}
        data={{
          transform: viewportTransform,
          previewMode,
          previewViewport,
          smoothCamera,
          pixelGrid,
          onWheel,
          onDoubleTapZoomFit,
          onBackgroundClick,
          board: boardData,
          tools,
        }}
      />
      {canvasContextMenu}
      {chromeLayer}
    </div>
  );
}
