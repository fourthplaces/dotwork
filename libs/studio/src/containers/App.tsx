import { useCallback, useMemo, useRef } from 'react';
import {
  MetalMount,
  mountHomeLibraryView,
  StudioWorkspace,
  type HistoryReelBeatItem,
  type LeftEngineOption,
  type LeftPcPageEntry,
  type LeftPcSearchSymbol,
  type SaveColorTokenRequest,
  type SaveColorTokenResult,
} from '@dotwork/ui';
import { createMachineGroup, type MachineGroup } from '../machines/runtime.ts';
import {
  createHomeLibraryContext,
  type HomeLibraryContextHandle,
} from '../machines/contexts/homeLibrary.gen.ts';
import { homeLibraryPure } from '../machines/contexts/homeLibrary.pure.ts';
import type {
  ComponentPreviewProvider,
  DropSource,
  DropTarget,
  RenderEngineRegistry,
  StageHost,
} from '@dotwork/stage-protocol';
import type { CommandRegistry } from '../commands/registry.ts';
import type { UseHistoryReelResult } from '../session/useHistoryReel.ts';
import { resolveHistoryElementTarget } from '../session/pcLayerTree.ts';
import type {
  PcMutationOp,
  PcProjectIndex,
  PcRefactorResult,
  StudioRecentEdit,
} from '../session/types.ts';
import {
  useCanvasView,
  useSelectionView,
  useSessionSlice,
  useStageSlice,
  useStudio,
  useStudioShellView,
} from '../app/hooks.ts';
import type { DotworkState } from '../app/state.ts';
import { LeftPanel } from './LeftPanel.tsx';
import { QuickFindHost } from './QuickFindHost.tsx';
import { RightPanel } from './RightPanel.tsx';
import { StageTopBar, type SessionOverlayAttentionActions } from './SessionOverlays.tsx';
import { Stage, StageBottomBar } from './Stage.tsx';
import { Modals } from './Modals.tsx';
import {
  HistoryReelBarHost,
  HistoryTopBannerMetalHost,
  ImpactGalleryHost,
} from './StageBarsHosts.tsx';

function HomeLibraryHost() {
  const studio = useStudio();
  const projects = useStudioShellView((v) => v.projects);
  const thumbnails = useStudioShellView((v) => v.thumbnails);
  const groupRef = useRef<MachineGroup | null>(null);

  const createRuntime = useCallback(() => {
    const group = createMachineGroup();
    const ctx = createHomeLibraryContext({ pure: homeLibraryPure, group });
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
    (ctx: HomeLibraryContextHandle) => {
      ctx.in.synced({
        projects: projects.map((p) => {
          const thumb = thumbnails[p.id] ?? null;
          const ill = p.pipeline?.illustration ?? null;
          const sketch = p.pipeline?.sketch ?? null;
          const previewUrl = thumb ?? ill ?? sketch;
          const isSketchPreview = !thumb && !ill && Boolean(sketch);
          return {
            id: p.id,
            title: p.title,
            collectionTitle: p.collectionTitle,
            previewUrl,
            isSketchPreview,
            engineBadge: p.engineBadge,
          };
        }),
        workspace: [],
        workspaceOpening: null,
      });
    },
    [projects, thumbnails],
  );

  const onConnect = useCallback(() => {
    const group = groupRef.current;
    if (!group) return;
    return group.bus.subscribe((fact, payload) => {
      if (fact === 'homeLibrary/hlProjectOpened') {
        studio.actions.openProject(String(payload.emitId ?? ''));
      } else if (fact === 'homeLibrary/hlWorkspaceOpened') {
        // Workspace card opening is wired for desktop/workspace hosts.
      } else if (fact === 'homeLibrary/hlNewProjectRequested') {
        studio.contexts.studioShell.in.modalOpened({ modal: 'newProject' });
      }
    });
  }, [studio]);

  return (
    <MetalMount
      mount={mountHomeLibraryView}
      createRuntime={createRuntime}
      onSync={onSync}
      onConnect={onConnect}
    />
  );
}

function HistoryTopBannerHost(props: {
  historyReel: UseHistoryReelResult;
  availableRefs: string[];
  activePcPagePath?: string | null;
}) {
  const studio = useStudio();
  const placingComment = useCanvasView((v) => v.placingComment);
  const selectedEntityId = useSelectionView((v) => v.entityId);
  const pcTree = useSessionSlice((v) => v.pcTree);
  const activeSceneIndex = useStageSlice((v) => v.sceneIndex);

  const selectedElementTarget = useMemo(
    () =>
      resolveHistoryElementTarget(
        pcTree,
        selectedEntityId,
        props.activePcPagePath ?? props.historyReel.state.canvasPath ?? null,
        activeSceneIndex,
      ),
    [
      activeSceneIndex,
      props.activePcPagePath,
      props.historyReel.state.canvasPath,
      pcTree,
      selectedEntityId,
    ],
  );

  return (
    <HistoryTopBannerMetalHost
      activeRef={props.historyReel.state.activeRef}
      availableRefs={props.availableRefs}
      onSelectRef={(refName) => void props.historyReel.actions.selectTakeRef(refName)}
      elementScopeLabel={props.historyReel.state.elementScope?.label ?? null}
      onClearElementScope={() => void props.historyReel.actions.clearElementTimeMachine()}
      selectedTargetLabel={selectedElementTarget?.label ?? null}
      onStartElementScope={
        selectedElementTarget
          ? () => void props.historyReel.actions.enterElementTimeMachine(selectedElementTarget)
          : undefined
      }
      liveUpdatesBehind={props.historyReel.state.liveUpdatesBehind}
      onRefreshLive={() => void props.historyReel.actions.refreshLiveBeats()}
      placingComment={placingComment}
      onToggleCommentMode={() => studio.actions.toggleCommentMode()}
      onExit={() => void props.historyReel.actions.exitHistoryMode()}
    />
  );
}

export function App(props: {
  getState?: () => DotworkState;
  hideChat?: boolean;
  onSurfaceMount: (el: HTMLElement | null) => void;
  onBoardSurfaceElement: (surfaceId: string, el: HTMLElement | null) => void;
  onBackHome?: () => void;
  hideHome?: boolean;
  engines?: LeftEngineOption[];
  activeEngineId?: string | null;
  engineRegistry?: RenderEngineRegistry;
  sessionClient?: import('../session/client.ts').DotworkSessionClient | null;
  stageHost?: StageHost | null;
  previewProvider?: ComponentPreviewProvider | null;
  previewRevision?: number;
  onComponentDragStart?: (source: DropSource) => void;
  onComponentDragEnd?: () => void;
  onDragActiveChange?: (dragging: boolean) => void;
  onDropTargetCommit?: (target: DropTarget, source: DropSource) => void;
  onSelectEngine?: (engineId: string) => void;
  onControlDragStateChange?: (controlId: string, dragging: boolean) => void;
  onPreviewVariation?: (variationId: string | null) => void;
  onKeepVariation?: (variationId: string, label: string) => void;
  onDismissVariations?: () => void;
  onCaptureFilmstrip?: () => void;
  onScrubFilmstripTime?: (timeSecs: number) => void;
  onPcLayerMutate?: (op: PcMutationOp | PcMutationOp[], label?: string) => void;
  onPcRefactor?: (
    op: Record<string, unknown>,
    options?: { dryRun?: boolean },
  ) => Promise<PcRefactorResult | null>;
  onOverridePcSlot?: (instanceId: string, slotName: string) => void;
  pcPages?: LeftPcPageEntry[];
  activePcPagePath?: string | null;
  pcSearchSymbols?: LeftPcSearchSymbol[];
  pcProjectIndex?: PcProjectIndex | null;
  commandRegistry?: CommandRegistry;
  isMacPlatform?: boolean;
  onSelectPcPage?: (path: string, focusComponent?: string, focusNodeId?: string) => void;
  onCreatePcPage?: (relPath: string) => void;
  onSaveColorToken?: (
    req: SaveColorTokenRequest,
  ) => Promise<SaveColorTokenResult | void> | SaveColorTokenResult | void;
  onSendFeedback?: (
    message: string,
    options?: { category?: string; fileGithubIssue?: boolean; contextText?: string },
  ) => Promise<{ id: string; githubIssueUrl?: string | null } | void> | void;
  onRecordRecentEdit?: (entry: Omit<StudioRecentEdit, 'at'>) => void;
  attention?: SessionOverlayAttentionActions;
  resolveBlobUrl?: (sha256: string) => string;
  historyReel?: UseHistoryReelResult;
  onCancelSwarmWorker?: (runId: string, workerId: string) => void;
}) {
  const studio = useStudio();
  const screen = useStudioShellView((v) => v.screen);
  const previewMode = useStudioShellView((v) => v.previewMode);
  const isFileDragging = useStudioShellView((v) => v.isFileDragging);

  const historyReel = props.historyReel;
  const historyActive = Boolean(historyReel?.state.active);

  const historyBeatItems = useMemo<HistoryReelBeatItem[]>(() => {
    if (!historyReel) return [];
    return historyReel.timelineBeats.map((b, i) => ({
      id: b.id,
      label: b.label,
      author: b.author,
      by: b.by,
      kind: b.kind,
      rev: b.rev,
      bookmarked: b.bookmarked,
      visualMagnitude: historyReel.beatMagnitudes[i] ?? 0,
    }));
  }, [historyReel]);

  const availableRefs = useMemo(() => {
    if (!historyReel) return ['main'];
    const keys = Object.keys(historyReel.state.refs);
    if (keys.length === 0) return ['main'];
    return keys.sort((a, b) => (a === 'main' ? -1 : b === 'main' ? 1 : a.localeCompare(b)));
  }, [historyReel]);

  const handleEnterHistoryMode = useMemo(() => {
    if (!props.sessionClient || !historyReel) return undefined;
    return () => {
      const st = props.getState?.();
      const elementTarget = st
        ? resolveHistoryElementTarget(
            st.session.pcTree,
            st.selection.entityId,
            props.activePcPagePath ?? historyReel.state.canvasPath ?? null,
            st.stage.sceneIndex,
          )
        : null;
      void historyReel.actions.enterHistoryMode({ elementTarget });
    };
  }, [historyReel, props.activePcPagePath, props.getState, props.sessionClient]);

  return (
    <>
      {screen === 'home' && !props.hideHome ? (
        <HomeLibraryHost />
      ) : (
        <StudioWorkspace
          previewMode={previewMode}
          topBar={
            historyActive && historyReel ? (
              <HistoryTopBannerHost
                historyReel={historyReel}
                availableRefs={availableRefs}
                activePcPagePath={props.activePcPagePath}
              />
            ) : (
              <StageTopBar
                engineRegistry={props.engineRegistry}
                activePcPagePath={props.activePcPagePath}
                onSelectPcPage={props.onSelectPcPage}
                onPcLayerMutate={props.onPcLayerMutate}
                attention={props.attention}
                onEnterHistoryMode={handleEnterHistoryMode}
                activeTakes={historyReel?.activeTakes}
                onOpenTake={
                  props.sessionClient && historyReel
                    ? (refName) => void historyReel.actions.enterHistoryMode({ refName })
                    : undefined
                }
              />
            )
          }
          bottomDock={
            historyActive && historyReel ? (
              <HistoryReelBarHost
                beats={historyBeatItems}
                playheadIndex={historyReel.state.playheadIndex}
                liveBeatId={historyReel.state.liveBeatId}
                activeRef={historyReel.state.activeRef}
                playing={historyReel.state.playing}
                playbackSpeed={historyReel.state.playbackSpeed}
                blinkCommitted={historyReel.state.blinkCommitted}
                loading={historyReel.state.loading}
                preparing={historyReel.state.preparing}
                elementScopeActive={Boolean(historyReel.state.elementScope)}
                changedCount={historyReel.state.changedVirtIds.length}
                error={historyReel.state.error}
                onSeek={(idx) => historyReel.actions.seekToIndex(idx)}
                onTogglePlay={() => historyReel.actions.togglePlay()}
                onSetSpeed={(speed) => historyReel.actions.setPlaybackSpeed(speed)}
                onToggleBlinkCommitted={() => historyReel.actions.toggleBlinkCommitted()}
                onToggleBookmark={() => void historyReel.actions.toggleBookmark()}
                onPrepareCommit={() => void historyReel.actions.prepareCommit()}
              />
            ) : (
              <StageBottomBar
                onCaptureFilmstrip={props.onCaptureFilmstrip}
                onScrubFilmstripTime={props.onScrubFilmstripTime}
                engineRegistry={props.engineRegistry}
                stageHost={props.stageHost}
                sessionClient={props.sessionClient}
                onRecordRecentEdit={props.onRecordRecentEdit}
                onPcLayerMutate={props.onPcLayerMutate}
                canMutateCanvas={Boolean(props.onPcLayerMutate)}
              />
            )
          }
          stage={
            <Stage
              onSurfaceMount={props.onSurfaceMount}
              onBoardSurfaceElement={props.onBoardSurfaceElement}
              onCaptureFilmstrip={props.onCaptureFilmstrip}
              onScrubFilmstripTime={props.onScrubFilmstripTime}
              onPcLayerMutate={props.onPcLayerMutate}
              onSelectPcPage={props.onSelectPcPage}
              engineRegistry={props.engineRegistry}
              stageHost={props.stageHost}
              onDragActiveChange={props.onDragActiveChange}
              onDropTargetCommit={props.onDropTargetCommit}
              resolveBlobUrl={props.resolveBlobUrl}
              historySpotlightIds={
                historyActive && historyReel && !historyReel.state.blinkCommitted
                  ? historyReel.state.changedVirtIds
                  : undefined
              }
              historyCommentContext={
                historyActive && historyReel && historyReel.activeBeat
                  ? {
                      beatId: historyReel.activeBeat.id,
                      beatLabel: historyReel.activeBeat.label,
                      refName: historyReel.state.activeRef,
                    }
                  : null
              }
              onRecordHistoryBeatNote={
                historyActive && historyReel
                  ? (beatId, text, sourceId) =>
                      void historyReel.actions.addBeatNote(text, { beatId, sourceId })
                  : undefined
              }
              onCancelSwarmWorker={props.onCancelSwarmWorker}
            />
          }
          leftPanel={
            historyActive ? null : (
              <LeftPanel
                onBackHome={props.onBackHome}
                hideHome={props.hideHome}
                engines={props.engines}
                activeEngineId={props.activeEngineId}
                engineRegistry={props.engineRegistry}
                previewProvider={props.previewProvider}
                previewRevision={props.previewRevision}
                onComponentDragStart={props.onComponentDragStart}
                onComponentDragEnd={props.onComponentDragEnd}
                onSelectEngine={props.onSelectEngine}
                onPcLayerMutate={props.onPcLayerMutate}
                onPcRefactor={props.onPcRefactor}
                pcPages={props.pcPages}
                activePcPagePath={props.activePcPagePath}
                pcSearchSymbols={props.pcSearchSymbols}
                onSelectPcPage={props.onSelectPcPage}
                onCreatePcPage={props.onCreatePcPage}
                onOpenQuickFind={() =>
                  studio.contexts.studioShell.in.quickFindOpened({ initialQuery: '' })
                }
              />
            )
          }
          rightPanel={
            historyActive ? null : (
              <RightPanel
                hideChat={props.hideChat}
                engineRegistry={props.engineRegistry}
                onControlDragStateChange={props.onControlDragStateChange}
                onPreviewVariation={props.onPreviewVariation}
                onKeepVariation={props.onKeepVariation}
                onDismissVariations={props.onDismissVariations}
                onPcLayerMutate={props.onPcLayerMutate}
                onOverridePcSlot={props.onOverridePcSlot}
                pcProjectIndex={props.pcProjectIndex}
                activePcPagePath={props.activePcPagePath}
                onSelectPcPage={props.onSelectPcPage}
                onSaveColorToken={props.onSaveColorToken}
                onSendFeedback={props.onSendFeedback}
                resolveBlobUrl={props.resolveBlobUrl}
              />
            )
          }
          overlays={
            historyActive &&
            historyReel &&
            (historyReel.state.prepared !== null || historyReel.state.preparing) ? (
              <ImpactGalleryHost
                open
                beatLabel={historyReel.activeBeat?.label ?? 'Selected Revision'}
                compatibility={historyReel.state.prepared?.compatibility ?? 'clean'}
                changedPaths={historyReel.state.prepared?.changedPaths ?? []}
                affectedComponentCount={
                  historyReel.state.prepared?.affectedComponents.length ?? 0
                }
                elementScopeLabel={historyReel.state.elementScope?.label ?? null}
                strategy={historyReel.state.prepareStrategy}
                onChangeStrategy={(strat) => void historyReel.actions.setPrepareStrategy(strat)}
                gateVerdict={historyReel.state.prepared?.gateVerdict ?? null}
                cards={historyReel.galleryCards}
                lockedConflicts={historyReel.state.prepared?.lockedConflicts ?? []}
                compositionConflicts={historyReel.state.prepared?.compositionConflicts ?? []}
                missingDependencyPaths={
                  historyReel.state.prepared?.missingDependencyPaths ?? []
                }
                diagnostics={historyReel.state.prepared?.diagnostics ?? []}
                preparing={historyReel.state.preparing}
                applying={historyReel.state.applying}
                error={historyReel.state.error}
                onCommit={(allowWarnings) => void historyReel.actions.applyPrepared(allowWarnings)}
                onCancel={() => historyReel.actions.dismissPrepared()}
              />
            ) : null
          }
        />
      )}

      <QuickFindHost
        activeEngineId={props.activeEngineId}
        previewProvider={props.previewProvider}
        previewRevision={props.previewRevision}
        pcPages={props.pcPages}
        activePcPagePath={props.activePcPagePath}
        pcProjectIndex={props.pcProjectIndex}
        onSelectPcPage={props.onSelectPcPage}
        onPcLayerMutate={props.onPcLayerMutate}
        onComponentDragStart={props.onComponentDragStart}
        onComponentDragEnd={props.onComponentDragEnd}
      />

      <Modals commandRegistry={props.commandRegistry} isMacPlatform={props.isMacPlatform} />

      {isFileDragging ? (
        <div className="dw-studio-drop-overlay">
          <div className="dw-studio-drop-pill">Drop .dotwork file to import into this project</div>
        </div>
      ) : null}
    </>
  );
}
