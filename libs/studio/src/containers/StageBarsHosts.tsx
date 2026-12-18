import { useCallback, useMemo, useRef } from 'react';
import {
  createThreadFileAttachExtern,
  createThreadRichBodyExtern,
  MetalMount,
  mountHistoryReelBarView,
  mountHistoryTopBannerView,
  mountImpactGalleryView,
  mountPipelineUiView,
  mountPreviewHudView,
  mountThreadViewRoot,
  mountWorkshopBarView,
  type HistoryReelBeatItem,
  type HistoryReelPlaybackSpeed,
  type ImpactGalleryCardItem,
  type ImpactGateBanner,
  type ImpactGraftStrategy,
  type PipelineLayerCardItem,
  type PipelineStageId,
  type PipelineStudyOption,
  type PreviewCanvasOption,
  type PreviewViewportOption,
  type ThreadBlockActionCallbacks,
  type ThreadViewActivePeer,
  type ThreadViewEntry,
  type WorkshopExclusiveGroup,
  type WorkshopFlagVariant,
} from '@dotwork/ui';
import { createMachineGroup, type MachineGroup } from '../machines/runtime.ts';
import {
  createPreviewHudContext,
  type PreviewHudContextHandle,
} from '../machines/contexts/previewHud.gen.ts';
import { previewHudPure } from '../machines/contexts/previewHud.pure.ts';
import {
  createWorkshopBarContext,
  type WorkshopBarContextHandle,
} from '../machines/contexts/workshopBar.gen.ts';
import { workshopBarPure } from '../machines/contexts/workshopBar.pure.ts';
import {
  createPipelineUiContext,
  type PipelineUiContextHandle,
} from '../machines/contexts/pipelineUi.gen.ts';
import { pipelineUiPure } from '../machines/contexts/pipelineUi.pure.ts';
import {
  createHistoryTopBannerContext,
  type HistoryTopBannerContextHandle,
} from '../machines/contexts/historyTopBanner.gen.ts';
import { historyTopBannerPure } from '../machines/contexts/historyTopBanner.pure.ts';
import {
  createHistoryReelBarContext,
  type HistoryReelBarContextHandle,
} from '../machines/contexts/historyReelBar.gen.ts';
import { historyReelBarPure } from '../machines/contexts/historyReelBar.pure.ts';
import {
  createImpactGalleryContext,
  type ImpactGalleryContextHandle,
} from '../machines/contexts/impactGallery.gen.ts';
import { impactGalleryPure } from '../machines/contexts/impactGallery.pure.ts';
import {
  createThreadViewContext,
  type ThreadViewContextHandle,
} from '../machines/contexts/threadView.gen.ts';
import { threadViewPure } from '../machines/contexts/threadView.pure.ts';

export function PreviewHudHost(props: {
  projectTitle: string;
  canvases: PreviewCanvasOption[];
  activeSceneIndex: number;
  viewport: PreviewViewportOption;
  placingComment?: boolean;
  onToggleComment?: () => void;
  onSelectCanvas: (sceneIndex: number) => void;
  onRestart?: () => void;
  onChangeViewport: (viewport: PreviewViewportOption) => void;
  onExitPreview: () => void;
}) {
  const groupRef = useRef<MachineGroup | null>(null);
  const propsRef = useRef(props);
  propsRef.current = props;

  const createRuntime = useCallback(() => {
    const group = createMachineGroup();
    const ctx = createPreviewHudContext({ pure: previewHudPure, group });
    groupRef.current = group;
    return {
      ctx,
      dispose: () => {
        if (groupRef.current === group) groupRef.current = null;
        group.dispose();
      },
    };
  }, []);

  const onSync = useCallback(
    (ctx: PreviewHudContextHandle) => {
      ctx.in.synced({
        projectTitle: props.projectTitle,
        canvases: props.canvases,
        activeSceneIndex: props.activeSceneIndex,
        viewport: props.viewport,
        placingComment: Boolean(props.placingComment),
        canComment: Boolean(props.onToggleComment),
        canRestart: Boolean(props.onRestart),
      });
    },
    [
      props.activeSceneIndex,
      props.canvases,
      props.onRestart,
      props.onToggleComment,
      props.placingComment,
      props.projectTitle,
      props.viewport,
    ],
  );

  const onConnect = useCallback(() => {
    const group = groupRef.current;
    if (!group) return;
    return group.bus.subscribe((fact, payload) => {
      const p = propsRef.current;
      if (fact === 'previewHud/phCanvasSelected') {
        p.onSelectCanvas(Number(payload.emitSceneIndex ?? 0));
      } else if (fact === 'previewHud/phViewportChanged') {
        p.onChangeViewport(payload.emitViewport as PreviewViewportOption);
      } else if (fact === 'previewHud/phCommentToggled') {
        p.onToggleComment?.();
      } else if (fact === 'previewHud/phRestartRequested') {
        p.onRestart?.();
      } else if (fact === 'previewHud/phExitRequested') {
        p.onExitPreview();
      }
    });
  }, []);

  return (
    <MetalMount
      mount={mountPreviewHudView}
      createRuntime={createRuntime}
      onSync={onSync}
      onConnect={onConnect}
    />
  );
}

export function WorkshopBarHost(props: {
  inline?: boolean;
  rootLabel: string;
  componentName: string;
  usageCount: number;
  readOnly?: boolean;
  exclusiveGroups: WorkshopExclusiveGroup[];
  flags: WorkshopFlagVariant[];
  activeVariants: string[];
  viewMode: 'context' | 'isolated';
  supportsViewToggle: boolean;
  canAddVariant: boolean;
  onBack: () => void;
  onResetVariants: () => void;
  onToggleVariant: (
    name: string,
    options?: { stack?: boolean; exclusiveGroupStates?: string[] },
  ) => void;
  onAddVariant?: (rawLabel: string) => void;
  onChangeViewMode?: (mode: 'context' | 'isolated') => void;
}) {
  const groupRef = useRef<MachineGroup | null>(null);
  const propsRef = useRef(props);
  propsRef.current = props;

  const createRuntime = useCallback(() => {
    const group = createMachineGroup();
    const ctx = createWorkshopBarContext({ pure: workshopBarPure, group });
    groupRef.current = group;
    return {
      ctx,
      dispose: () => {
        if (groupRef.current === group) groupRef.current = null;
        group.dispose();
      },
    };
  }, []);

  const onSync = useCallback(
    (ctx: WorkshopBarContextHandle) => {
      ctx.in.synced({
        inline: Boolean(props.inline),
        rootLabel: props.rootLabel,
        componentName: props.componentName,
        usageCount: props.usageCount,
        readOnly: Boolean(props.readOnly),
        exclusiveGroups: props.exclusiveGroups,
        flags: props.flags,
        activeVariants: props.activeVariants,
        viewMode: props.viewMode,
        supportsViewToggle: props.supportsViewToggle,
        canAddVariant: props.canAddVariant && Boolean(props.onAddVariant),
      });
    },
    [
      props.activeVariants,
      props.canAddVariant,
      props.componentName,
      props.exclusiveGroups,
      props.flags,
      props.inline,
      props.onAddVariant,
      props.readOnly,
      props.rootLabel,
      props.supportsViewToggle,
      props.usageCount,
      props.viewMode,
    ],
  );

  const onConnect = useCallback(() => {
    const group = groupRef.current;
    if (!group) return;
    return group.bus.subscribe((fact, payload) => {
      const p = propsRef.current;
      if (fact === 'workshopBar/wbBackRequested') {
        p.onBack();
      } else if (fact === 'workshopBar/wbVariantsReset') {
        p.onResetVariants();
      } else if (fact === 'workshopBar/wbVariantToggled') {
        const name = String(payload.emitName ?? '');
        if (!name) return;
        const states = (payload.emitExclusiveStates as string[] | null) ?? undefined;
        p.onToggleVariant(name, states ? { exclusiveGroupStates: states } : undefined);
      } else if (fact === 'workshopBar/wbVariantAdded') {
        p.onAddVariant?.(String(payload.emitLabel ?? ''));
      } else if (fact === 'workshopBar/wbViewModeChanged') {
        p.onChangeViewMode?.(payload.emitViewMode as 'context' | 'isolated');
      }
    });
  }, []);

  return (
    <MetalMount
      mount={mountWorkshopBarView}
      createRuntime={createRuntime}
      onSync={onSync}
      onConnect={onConnect}
    />
  );
}

export function PipelineUiHost(props: {
  showStrip: boolean;
  activeStage: PipelineStageId;
  hasDoodle: boolean;
  providerLabel: string;
  playbookCount: number;
  doodleUrl?: string | null;
  studies: PipelineStudyOption[];
  layers: PipelineLayerCardItem[];
  rechoreographing: boolean;
  onSelectStage: (stage: PipelineStageId) => void;
  onOpenDoodleEditor: () => void;
  onSelectStudy: (study: PipelineStudyOption) => void;
  onToggleMode: (layerId: string, nextMode: 'plane' | 'particles') => void;
  onChangeDepth: (layerId: string, nextDepth: number) => void;
  onToggleFocus: (layerId: string) => void;
  onToggleVisibility: (layerId: string) => void;
  onSaveToPlaybook: (layerId: string) => void;
  onRechoreograph: () => void;
}) {
  const groupRef = useRef<MachineGroup | null>(null);
  const propsRef = useRef(props);
  propsRef.current = props;

  const createRuntime = useCallback(() => {
    const group = createMachineGroup();
    const ctx = createPipelineUiContext({ pure: pipelineUiPure, group });
    groupRef.current = group;
    return {
      ctx,
      dispose: () => {
        if (groupRef.current === group) groupRef.current = null;
        group.dispose();
      },
    };
  }, []);

  const onSync = useCallback(
    (ctx: PipelineUiContextHandle) => {
      ctx.in.synced({
        showStrip: props.showStrip,
        activeStage: props.activeStage,
        hasDoodle: props.hasDoodle,
        providerLabel: props.providerLabel,
        playbookCount: props.playbookCount,
        doodleUrl: props.doodleUrl ?? null,
        studies: props.studies,
        layers: props.layers,
        rechoreographing: props.rechoreographing,
      });
    },
    [
      props.activeStage,
      props.doodleUrl,
      props.hasDoodle,
      props.layers,
      props.playbookCount,
      props.providerLabel,
      props.rechoreographing,
      props.showStrip,
      props.studies,
    ],
  );

  const onConnect = useCallback(() => {
    const group = groupRef.current;
    if (!group) return;
    return group.bus.subscribe((fact, payload) => {
      const p = propsRef.current;
      if (fact === 'pipelineUi/puStageSelected') {
        const stage = payload.emitStage as PipelineStageId | null;
        if (stage) p.onSelectStage(stage);
      } else if (fact === 'pipelineUi/puOpenDoodleRequested') {
        p.onOpenDoodleEditor();
      } else if (fact === 'pipelineUi/puStudySelected') {
        const study = payload.emitStudy as PipelineStudyOption | null;
        if (study) p.onSelectStudy(study);
      } else if (fact === 'pipelineUi/puLayerModeChanged') {
        const layerId = payload.emitLayerId as string | null;
        if (layerId) p.onToggleMode(layerId, payload.emitMode as 'plane' | 'particles');
      } else if (fact === 'pipelineUi/puLayerDepthChanged') {
        const layerId = payload.emitLayerId as string | null;
        if (layerId) p.onChangeDepth(layerId, Number(payload.emitDepth ?? 0));
      } else if (fact === 'pipelineUi/puLayerFocusToggled') {
        const layerId = payload.emitLayerId as string | null;
        if (layerId) p.onToggleFocus(layerId);
      } else if (fact === 'pipelineUi/puLayerVisibilityToggled') {
        const layerId = payload.emitLayerId as string | null;
        if (layerId) p.onToggleVisibility(layerId);
      } else if (fact === 'pipelineUi/puLayerSavePlaybook') {
        const layerId = payload.emitLayerId as string | null;
        if (layerId) p.onSaveToPlaybook(layerId);
      } else if (fact === 'pipelineUi/puRechoreographRequested') {
        if (!p.rechoreographing) p.onRechoreograph();
      }
    });
  }, []);

  if (!props.showStrip && !(props.activeStage === 'layers' && props.layers.length > 0)) {
    return null;
  }

  return (
    <MetalMount
      mount={mountPipelineUiView}
      createRuntime={createRuntime}
      onSync={onSync}
      onConnect={onConnect}
    />
  );
}

export function HistoryTopBannerMetalHost(props: {
  activeRef: string;
  availableRefs: string[];
  onSelectRef: (refName: string) => void;
  elementScopeLabel?: string | null;
  onClearElementScope?: () => void;
  selectedTargetLabel?: string | null;
  onStartElementScope?: () => void;
  liveUpdatesBehind: number;
  onRefreshLive: () => void;
  placingComment?: boolean;
  onToggleCommentMode?: () => void;
  onExit: () => void;
}) {
  const groupRef = useRef<MachineGroup | null>(null);
  const propsRef = useRef(props);
  propsRef.current = props;

  const createRuntime = useCallback(() => {
    const group = createMachineGroup();
    const ctx = createHistoryTopBannerContext({ pure: historyTopBannerPure, group });
    groupRef.current = group;
    return {
      ctx,
      dispose: () => {
        if (groupRef.current === group) groupRef.current = null;
        group.dispose();
      },
    };
  }, []);

  const onSync = useCallback(
    (ctx: HistoryTopBannerContextHandle) => {
      ctx.in.synced({
        activeRef: props.activeRef,
        availableRefs: props.availableRefs,
        elementScopeLabel: props.elementScopeLabel ?? null,
        canClearElementScope: Boolean(props.onClearElementScope),
        selectedTargetLabel: props.selectedTargetLabel ?? null,
        canStartElementScope: Boolean(props.onStartElementScope),
        liveUpdatesBehind: props.liveUpdatesBehind,
        placingComment: Boolean(props.placingComment),
        canComment: Boolean(props.onToggleCommentMode),
      });
    },
    [
      props.activeRef,
      props.availableRefs,
      props.elementScopeLabel,
      props.liveUpdatesBehind,
      props.onClearElementScope,
      props.onStartElementScope,
      props.onToggleCommentMode,
      props.placingComment,
      props.selectedTargetLabel,
    ],
  );

  const onConnect = useCallback(() => {
    const group = groupRef.current;
    if (!group) return;
    return group.bus.subscribe((fact, payload) => {
      const p = propsRef.current;
      if (fact === 'historyTopBanner/htbRefSelected') {
        p.onSelectRef(String(payload.emitRef ?? ''));
      } else if (fact === 'historyTopBanner/htbClearScopeRequested') {
        p.onClearElementScope?.();
      } else if (fact === 'historyTopBanner/htbStartScopeRequested') {
        p.onStartElementScope?.();
      } else if (fact === 'historyTopBanner/htbRefreshLiveRequested') {
        p.onRefreshLive();
      } else if (fact === 'historyTopBanner/htbCommentToggled') {
        p.onToggleCommentMode?.();
      } else if (fact === 'historyTopBanner/htbExitRequested') {
        p.onExit();
      }
    });
  }, []);

  return (
    <MetalMount
      mount={mountHistoryTopBannerView}
      createRuntime={createRuntime}
      onSync={onSync}
      onConnect={onConnect}
    />
  );
}

export function HistoryReelBarHost(props: {
  beats: HistoryReelBeatItem[];
  playheadIndex: number;
  liveBeatId: string | null;
  activeRef: string;
  playing: boolean;
  playbackSpeed: HistoryReelPlaybackSpeed;
  blinkCommitted: boolean;
  loading: boolean;
  preparing: boolean;
  elementScopeActive: boolean;
  changedCount: number;
  error?: string | null;
  onSeek: (index: number) => void;
  onTogglePlay: () => void;
  onSetSpeed: (speed: HistoryReelPlaybackSpeed) => void;
  onToggleBlinkCommitted: () => void;
  onToggleBookmark: () => void;
  onPrepareCommit: () => void;
}) {
  const groupRef = useRef<MachineGroup | null>(null);
  const propsRef = useRef(props);
  propsRef.current = props;

  const createRuntime = useCallback(() => {
    const group = createMachineGroup();
    const ctx = createHistoryReelBarContext({ pure: historyReelBarPure, group });
    groupRef.current = group;
    return {
      ctx,
      dispose: () => {
        if (groupRef.current === group) groupRef.current = null;
        group.dispose();
      },
    };
  }, []);

  const onSync = useCallback(
    (ctx: HistoryReelBarContextHandle) => {
      ctx.in.synced({
        beats: props.beats,
        playheadIndex: props.playheadIndex,
        liveBeatId: props.liveBeatId,
        activeRef: props.activeRef,
        playing: props.playing,
        playbackSpeed: props.playbackSpeed,
        blinkCommitted: props.blinkCommitted,
        loading: props.loading,
        preparing: props.preparing,
        elementScopeActive: props.elementScopeActive,
        changedCount: props.changedCount,
        error: props.error ?? null,
      });
    },
    [
      props.activeRef,
      props.beats,
      props.blinkCommitted,
      props.changedCount,
      props.elementScopeActive,
      props.error,
      props.liveBeatId,
      props.loading,
      props.playbackSpeed,
      props.playheadIndex,
      props.playing,
      props.preparing,
    ],
  );

  const onConnect = useCallback(() => {
    const group = groupRef.current;
    if (!group) return;
    return group.bus.subscribe((fact, payload) => {
      const p = propsRef.current;
      if (fact === 'historyReelBar/hrbSeekRequested') {
        p.onSeek(Number(payload.emitIndex ?? 0));
      } else if (fact === 'historyReelBar/hrbPlayToggled') {
        p.onTogglePlay();
      } else if (fact === 'historyReelBar/hrbSpeedChanged') {
        p.onSetSpeed(Number(payload.emitSpeed ?? 1) as HistoryReelPlaybackSpeed);
      } else if (fact === 'historyReelBar/hrbBlinkToggled') {
        p.onToggleBlinkCommitted();
      } else if (fact === 'historyReelBar/hrbBookmarkToggled') {
        p.onToggleBookmark();
      } else if (fact === 'historyReelBar/hrbPrepareCommitRequested') {
        p.onPrepareCommit();
      }
    });
  }, []);

  return (
    <MetalMount
      mount={mountHistoryReelBarView}
      createRuntime={createRuntime}
      onSync={onSync}
      onConnect={onConnect}
    />
  );
}

export function ImpactGalleryHost(props: {
  open: boolean;
  beatLabel: string;
  compatibility: 'clean' | 'needsDependencies' | 'blockedByLock' | 'hasConflicts' | 'hasDiagnostics';
  changedPaths: string[];
  affectedComponentCount: number;
  elementScopeLabel?: string | null;
  strategy: ImpactGraftStrategy;
  onChangeStrategy?: (strategy: ImpactGraftStrategy) => void;
  gateVerdict?: ImpactGateBanner | null;
  cards: ImpactGalleryCardItem[];
  lockedConflicts: string[];
  compositionConflicts: Array<{ path: string; reason: string }>;
  missingDependencyPaths: string[];
  diagnostics: Array<{ message: string; file?: string }>;
  preparing: boolean;
  applying: boolean;
  error?: string | null;
  onCommit: (allowWarnings?: boolean) => void;
  onCancel: () => void;
  onSelectCard?: (card: ImpactGalleryCardItem) => void;
}) {
  const groupRef = useRef<MachineGroup | null>(null);
  const propsRef = useRef(props);
  propsRef.current = props;

  const createRuntime = useCallback(() => {
    const group = createMachineGroup();
    const ctx = createImpactGalleryContext({ pure: impactGalleryPure, group });
    groupRef.current = group;
    return {
      ctx,
      dispose: () => {
        if (groupRef.current === group) groupRef.current = null;
        group.dispose();
      },
    };
  }, []);

  const onSync = useCallback(
    (ctx: ImpactGalleryContextHandle) => {
      ctx.in.synced({
        open: props.open,
        beatLabel: props.beatLabel,
        compatibility: props.compatibility,
        changedPaths: props.changedPaths,
        affectedComponentCount: props.affectedComponentCount,
        elementScopeLabel: props.elementScopeLabel ?? null,
        strategy: props.strategy,
        canChangeStrategy: Boolean(props.onChangeStrategy),
        canSelectCard: Boolean(props.onSelectCard),
        gateVerdict: props.gateVerdict ?? null,
        cards: props.cards,
        lockedConflicts: props.lockedConflicts,
        compositionConflicts: props.compositionConflicts,
        missingDependencyPaths: props.missingDependencyPaths,
        diagnostics: props.diagnostics.map((d) => ({ message: d.message, file: d.file ?? null })),
        preparing: props.preparing,
        applying: props.applying,
        error: props.error ?? null,
      });
    },
    [
      props.affectedComponentCount,
      props.applying,
      props.beatLabel,
      props.cards,
      props.changedPaths,
      props.compatibility,
      props.compositionConflicts,
      props.diagnostics,
      props.elementScopeLabel,
      props.error,
      props.gateVerdict,
      props.lockedConflicts,
      props.missingDependencyPaths,
      props.onChangeStrategy,
      props.onSelectCard,
      props.open,
      props.preparing,
      props.strategy,
    ],
  );

  const onConnect = useCallback(() => {
    const group = groupRef.current;
    if (!group) return;
    return group.bus.subscribe((fact, payload) => {
      const p = propsRef.current;
      if (fact === 'impactGallery/igStrategyChanged') {
        const strat = payload.emitStrategy as ImpactGraftStrategy | null;
        if (strat) p.onChangeStrategy?.(strat);
      } else if (fact === 'impactGallery/igCardSelected') {
        const cardId = String(payload.emitCardId ?? '');
        const card = p.cards.find(
          (c) => `${c.targetId ?? 'default'}::${c.file}::${c.componentName}` === cardId,
        );
        if (card) p.onSelectCard?.(card);
      } else if (fact === 'impactGallery/igCancelRequested') {
        p.onCancel();
      } else if (fact === 'impactGallery/igCommitRequested') {
        p.onCommit(Boolean(payload.emitAllowWarnings));
      }
    });
  }, []);

  if (!props.open) return null;

  return (
    <MetalMount
      mount={mountImpactGalleryView}
      createRuntime={createRuntime}
      onSync={onSync}
      onConnect={onConnect}
    />
  );
}

export function ThreadViewHost(
  props: {
    variant?: 'popover' | 'panel';
    threadId: string;
    title?: string;
    rootText: string;
    rootAuthorName?: string;
    entries: ThreadViewEntry[];
    activePeers?: ThreadViewActivePeer[];
    claimedBy?: string | null;
    workingLabel?: string | null;
    resolved?: boolean;
    seenBy?: string[];
    onReply: (text: string) => void;
    onUploadFile?: (file: File) => void;
    onTypingChange?: (typing: boolean) => void;
    onToggleResolve?: () => void;
    onCancelActive?: () => void;
    onRevertTx?: (txId: string, txGroupId?: string | null) => void;
    onQuickReply?: (prompt: string) => void;
    onClose?: () => void;
  } & ThreadBlockActionCallbacks,
) {
  const groupRef = useRef<MachineGroup | null>(null);
  const propsRef = useRef(props);
  propsRef.current = props;

  const createRuntime = useCallback(() => {
    const group = createMachineGroup();
    const ctx = createThreadViewContext({ pure: threadViewPure, group });
    groupRef.current = group;
    return {
      ctx,
      dispose: () => {
        if (groupRef.current === group) groupRef.current = null;
        group.dispose();
      },
    };
  }, []);

  const mountOpts = useMemo(
    () => ({
      externs: {
        '@dotwork/ui/ThreadRichBody': createThreadRichBodyExtern(() => ({
          resolveBlobUrl: propsRef.current.resolveBlobUrl,
          onAnswerPrompt: propsRef.current.onAnswerPrompt,
          onSelectGallery: propsRef.current.onSelectGallery,
          onReact: propsRef.current.onReact,
        })),
        '@dotwork/ui/ThreadFileAttach': createThreadFileAttachExtern(
          () => propsRef.current.onUploadFile,
        ),
      },
    }),
    [],
  );

  const onSync = useCallback(
    (ctx: ThreadViewContextHandle) => {
      ctx.in.synced({
        variant: props.variant ?? 'popover',
        threadId: props.threadId,
        rootText: props.rootText,
        rootAuthorName: props.rootAuthorName ?? null,
        entries: props.entries,
        activePeers: props.activePeers ?? [],
        claimedBy: props.claimedBy ?? null,
        workingLabel: props.workingLabel ?? null,
        resolved: Boolean(props.resolved),
        seenBy: props.seenBy ?? [],
        canUploadFile: Boolean(props.onUploadFile),
        canToggleResolve: Boolean(props.onToggleResolve),
        canCancelActive: Boolean(props.onCancelActive),
        canRevertTx: Boolean(props.onRevertTx),
        canQuickReply: Boolean(props.onQuickReply),
      });
    },
    [
      props.activePeers,
      props.claimedBy,
      props.entries,
      props.onCancelActive,
      props.onQuickReply,
      props.onRevertTx,
      props.onToggleResolve,
      props.onUploadFile,
      props.resolved,
      props.rootAuthorName,
      props.rootText,
      props.seenBy,
      props.threadId,
      props.variant,
      props.workingLabel,
    ],
  );

  const onConnect = useCallback(() => {
    const group = groupRef.current;
    if (!group) return;
    return group.bus.subscribe((fact, payload) => {
      const p = propsRef.current;
      if (fact === 'threadView/tvReplySubmitted') {
        const text = String(payload.emitText ?? '').trim();
        if (text) {
          p.onTypingChange?.(false);
          p.onReply(text);
        }
      } else if (fact === 'threadView/tvTypingChanged') {
        p.onTypingChange?.(Boolean(payload.emitTyping));
      } else if (fact === 'threadView/tvCancelRequested') {
        p.onCancelActive?.();
      } else if (fact === 'threadView/tvRevertRequested') {
        p.onRevertTx?.(String(payload.emitTxId ?? ''), (payload.emitTxGroupId as string | null) ?? null);
      } else if (fact === 'threadView/tvQuickReplySelected') {
        p.onQuickReply?.(String(payload.emitPrompt ?? ''));
      } else if (fact === 'threadView/tvResolveToggled') {
        p.onToggleResolve?.();
      } else if (fact === 'threadView/tvCloseRequested') {
        p.onClose?.();
      }
    });
  }, []);

  return (
    <MetalMount
      mount={mountThreadViewRoot}
      createRuntime={createRuntime}
      opts={mountOpts}
      onSync={onSync}
      onConnect={onConnect}
    />
  );
}
