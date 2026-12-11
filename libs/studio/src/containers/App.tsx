import { useCallback, useMemo, useState } from 'react';
import {
  HistoryReelBar,
  HistoryTopBanner,
  HomeLibrary,
  ImpactGalleryDrawer,
  QuickFindModal,
  StudioWorkspace,
  type HistoryReelBeatItem,
  type LeftEngineOption,
  type LeftPcPageEntry,
  type LeftPcSearchSymbol,
  type QuickFindItem,
  type SaveColorTokenRequest,
  type SaveColorTokenResult,
} from '@dotwork/ui';
import type {
  ComponentPreviewProvider,
  DropSource,
  DropTarget,
  RenderEngineRegistry,
  StageHost,
} from '@dotwork/stage-protocol';
import type { UseHistoryReelResult } from '../session/useHistoryReel.ts';
import {
  resolveComponentInsertPlan,
  resolveHistoryElementTarget,
  resolvePcNodeByRuntimeId,
} from '../session/pcLayerTree.ts';
import type {
  PcMutationOp,
  PcProjectIndex,
  PcRefactorResult,
  StudioRecentEdit,
} from '../session/types.ts';
import { useDotwork, useSend } from '../app/hooks.ts';
import { LeftPanel } from './LeftPanel.tsx';
import { RightPanel } from './RightPanel.tsx';
import { StageTopBar, type SessionOverlayAttentionActions } from './SessionOverlays.tsx';
import { Stage, StageBottomBar } from './Stage.tsx';
import { Modals } from './Modals.tsx';

function formatTokenJsonValue(val: unknown): string {
  if (val == null) return '';
  if (typeof val === 'string' || typeof val === 'number' || typeof val === 'boolean') {
    return String(val);
  }
  if (Array.isArray(val)) {
    return val.map(formatTokenJsonValue).filter(Boolean).join(', ');
  }
  if (typeof val === 'object') {
    const obj = val as Record<string, unknown>;
    if (typeof obj.kind === 'string') {
      const fnName = obj.kind;
      const args: string[] = [];
      for (let i = 0; i < 8; i += 1) {
        const key = `arg${i}`;
        if (!(key in obj)) break;
        args.push(formatTokenJsonValue(obj[key]));
      }
      if (args.length > 0) return `${fnName}(${args.join(', ')})`;
    }
    return Object.entries(obj)
      .map(([k, v]) => `${k}: ${formatTokenJsonValue(v)}`)
      .join(', ');
  }
  return '';
}

export function App(props: {
  hideChat?: boolean;
  onCanvasMount: (canvas: HTMLCanvasElement | null) => void;
  onSurfaceMount?: (el: HTMLElement | null) => void;
  onBoardCanvasElement: (canvasId: string, el: HTMLCanvasElement | null) => void;
  onBackHome?: () => void;
  hideHome?: boolean;
  engines?: LeftEngineOption[];
  activeEngineId?: string | null;
  engineRegistry?: RenderEngineRegistry;
  sessionClient?: import('../session/client.ts').DotworkSessionClient | null;
  stageHost?: StageHost | null;
  previewProvider?: ComponentPreviewProvider | null;
  previewRevision?: number;
  activeDragSource?: DropSource | null;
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
  focusFilesSearchNonce?: number;
  directPromptFocusNonce?: number;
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
  const send = useSend();
  const screen = useDotwork((s) => s.workspace.screen);
  const previewMode = useDotwork((s) => s.workspace.previewMode);
  const openProjectId = useDotwork((s) => s.workspace.openProjectId);
  const leftPanelOpen = useDotwork((s) => s.workspace.leftPanelOpen);
  const rightPanelOpen = useDotwork((s) => s.workspace.rightPanelOpen);
  const projects = useDotwork((s) => s.workspace.projects);
  const thumbnails = useDotwork((s) => s.workspace.thumbnails);
  const placingComment = useDotwork((s) => s.canvas.placingComment);
  const selectedEntityId = useDotwork((s) => s.selection.entityId);
  const pcTree = useDotwork((s) => s.session.pcTree);
  const pcInterface = useDotwork((s) => s.stage.pcInterface);
  const storePcPages = useDotwork((s) => s.session.pcPages);
  const storePcProjectIndex = useDotwork((s) => s.session.pcProjectIndex);
  const storeActivePcPath = useDotwork((s) => s.session.activePcPath);
  const storePreviewRevision = useDotwork((s) => s.session.previewRevision);
  const activeSceneIndex = useDotwork((s) => s.stage.sceneIndex);
  const [selectedCanvasToolId, setSelectedCanvasToolId] = useState<string>('select');
  const [quickFindOpen, setQuickFindOpen] = useState(false);

  const effectivePcPages = props.pcPages ?? storePcPages;
  const effectivePcIndex = props.pcProjectIndex ?? storePcProjectIndex;
  const effectiveActivePcPath = props.activePcPagePath ?? storeActivePcPath;
  const effectivePreviewRevision = props.previewRevision ?? storePreviewRevision;

  const quickFindItems = useMemo<QuickFindItem[]>(() => {
    const out: QuickFindItem[] = [];
    const seen = new Set<string>();
    const pushUnique = (item: QuickFindItem) => {
      const key = `${item.kind}:${item.id}`;
      if (seen.has(key)) return;
      seen.add(key);
      out.push(item);
    };

    const fileExportsMap = new Map<
      string,
      Array<{ kind: 'component' | 'token' | 'style'; name: string; detail?: string }>
    >();
    const addFileExport = (
      path: string,
      exp: { kind: 'component' | 'token' | 'style'; name: string; detail?: string },
    ) => {
      const list = fileExportsMap.get(path) ?? [];
      list.push(exp);
      fileExportsMap.set(path, list);
    };

    for (const c of effectivePcIndex?.canvases ?? []) {
      for (const compName of c.components ?? []) {
        addFileExport(c.path, { kind: 'component', name: compName });
        const baseFile = c.path.split('/').pop() ?? c.path;
        const usedHits = effectivePcIndex?.componentUsedBy?.[`${c.path}::${compName}`];
        pushUnique({
          id: `${c.path}#${compName}`,
          kind: 'component',
          name: compName,
          path: c.path,
          subtitle: baseFile,
          target: c.target,
          usageCount: usedHits ? usedHits.length : undefined,
        });
      }
    }

    for (const tf of effectivePcIndex?.tokenFiles ?? []) {
      for (const [tokName, tokVal] of Object.entries(tf.tokens ?? {})) {
        const valStr = formatTokenJsonValue(tokVal);
        addFileExport(tf.path, { kind: 'token', name: tokName, detail: valStr });
        pushUnique({
          id: `${tf.path}#${tokName}`,
          kind: 'token',
          name: tokName,
          path: tf.path,
          subtitle: valStr,
          target: 'any',
          tokenValue: valStr,
        });
      }
    }

    for (const sl of effectivePcIndex?.styleLibraries ?? []) {
      for (const styleName of sl.styles ?? []) {
        addFileExport(sl.path, { kind: 'style', name: styleName, detail: 'style' });
      }
    }

    // Files & Folders from pcPages + index files
    const allFilePaths = new Map<string, { target?: string; isTokenFile?: boolean }>();
    for (const p of effectivePcPages ?? []) {
      allFilePaths.set(p.path, { target: p.target });
    }
    for (const c of effectivePcIndex?.canvases ?? []) {
      if (!allFilePaths.has(c.path)) allFilePaths.set(c.path, { target: c.target });
    }
    for (const tf of effectivePcIndex?.tokenFiles ?? []) {
      allFilePaths.set(tf.path, { target: 'any', isTokenFile: true });
    }

    const folderMap = new Map<
      string,
      Array<{ name: string; path: string; isTokenFile?: boolean; countLabel?: string }>
    >();

    for (const [filePath, info] of allFilePaths.entries()) {
      const parts = filePath.split('/');
      const fileName = parts[parts.length - 1] ?? filePath;
      const folderPath = parts.length > 1 ? parts.slice(0, -1).join('/') : '';
      const exportsList = fileExportsMap.get(filePath) ?? [];

      pushUnique({
        id: filePath,
        kind: 'file',
        name: fileName,
        path: filePath,
        subtitle: folderPath ? `${folderPath}/` : info.isTokenFile ? 'tokens' : undefined,
        target: info.target,
        fileExports: exportsList,
      });

      if (folderPath) {
        const list = folderMap.get(folderPath) ?? [];
        const compCount = exportsList.filter((e) => e.kind === 'component').length;
        const tokCount = exportsList.filter((e) => e.kind === 'token').length;
        list.push({
          name: fileName,
          path: filePath,
          isTokenFile: info.isTokenFile,
          countLabel:
            compCount > 0
              ? `${compCount} ${compCount === 1 ? 'comp' : 'comps'}`
              : tokCount > 0
                ? `${tokCount} tokens`
                : undefined,
        });
        folderMap.set(folderPath, list);
      }
    }

    for (const [folderPath, children] of folderMap.entries()) {
      pushUnique({
        id: `folder:${folderPath}`,
        kind: 'folder',
        name: folderPath,
        path: folderPath,
        subtitle: `${children.length} ${children.length === 1 ? 'file' : 'files'}`,
        folderChildren: children.sort((a, b) => a.name.localeCompare(b.name)),
      });
    }

    return out;
  }, [effectivePcIndex, effectivePcPages]);

  const handleQuickFindGoToSource = useCallback(
    (item: QuickFindItem) => {
      if (item.kind === 'component') {
        props.onSelectPcPage?.(item.path, item.name);
        return;
      }
      if (item.kind === 'file' || item.kind === 'token') {
        props.onSelectPcPage?.(item.path);
        return;
      }
      if (item.kind === 'folder') {
        if (!leftPanelOpen) send({ type: 'ui/panelToggled', side: 'left' });
      }
    },
    [leftPanelOpen, props, send],
  );

  const selectedPcNode = useMemo(
    () =>
      selectedEntityId
        ? resolvePcNodeByRuntimeId(pcTree, selectedEntityId, activeSceneIndex)
        : null,
    [activeSceneIndex, pcTree, selectedEntityId],
  );

  const handleQuickFindUseItem = useCallback(
    (item: QuickFindItem) => {
      if (item.kind === 'component') {
        if (props.onPcLayerMutate) {
          const plan = resolveComponentInsertPlan(
            item.name,
            pcInterface,
            pcTree?.entry ?? effectiveActivePcPath,
            item.path,
          );
          const parentId =
            selectedPcNode?.sourceId ??
            pcTree?.nodes?.[0]?.sourceId ??
            undefined;
          if (parentId) {
            const ops: PcMutationOp[] = [];
            if (plan.ensureImport) ops.push(plan.ensureImport);
            ops.push({
              op: 'insertChildElement',
              parentId,
              element: {
                id: `${item.name.toLowerCase()}-${Math.random().toString(36).slice(2, 8)}`,
                ...(plan.namespace ? { namespace: plan.namespace } : {}),
                tag: plan.tag,
                name: null,
                args: [],
                styles: [],
                overrides: [],
                children: [],
              },
            });
            props.onPcLayerMutate(ops, `Insert ${item.name}`);
            return;
          }
        }
        send({ type: 'ui/pcComponentInserted', componentName: item.name });
        return;
      }
      if (item.kind === 'token') {
        const isColor = Boolean(
          item.tokenValue &&
            /^(#|rgb|hsl|oklch)/i.test(item.tokenValue.trim()),
        );
        if (isColor && selectedPcNode?.sourceId && props.onPcLayerMutate) {
          props.onPcLayerMutate(
            {
              op: 'setElementStyleDecl',
              elementId: selectedPcNode.sourceId,
              property: selectedPcNode.kind === 'text' ? 'color' : 'background',
              value: { kind: 'raw', value: item.tokenValue ?? item.name },
            },
            `Apply ${item.name}`,
          );
          return;
        }
        if (typeof navigator !== 'undefined' && navigator.clipboard) {
          void navigator.clipboard.writeText(item.name).catch(() => {});
        }
      }
    },
    [effectiveActivePcPath, pcInterface, pcTree, props, selectedPcNode?.sourceId, send],
  );

  const handleQuickFindAskAi = useCallback(
    (promptText: string) => {
      const trimmed = promptText.trim();
      if (!trimmed) return;
      if (!rightPanelOpen) send({ type: 'ui/panelToggled', side: 'right' });
      send({ type: 'ui/rightTabSelected', tab: 'chat' });
      if (openProjectId) {
        send({
          type: 'ui/messageSubmitted',
          projectId: openProjectId,
          text: trimmed,
          isRule: false,
          entityId: selectedEntityId ?? null,
          pinId: null,
          attachments: [],
        });
      }
    },
    [openProjectId, rightPanelOpen, selectedEntityId, send],
  );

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

  const selectedElementTarget = useMemo(
    () =>
      resolveHistoryElementTarget(
        pcTree,
        selectedEntityId,
        props.activePcPagePath ?? historyReel?.state.canvasPath ?? null,
        activeSceneIndex,
      ),
    [activeSceneIndex, historyReel?.state.canvasPath, pcTree, props.activePcPagePath, selectedEntityId],
  );

  return (
    <>
      {screen === 'home' && !props.hideHome ? (
        <HomeLibrary
          projects={projects.map((p) => {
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
          })}
          workspace={[]}
          workspaceOpening={null}
          onOpenProject={(projectId) => send({ type: 'ui/projectOpened', projectId })}
          onOpenWorkspaceCard={() => {}}
          onNewProject={() => send({ type: 'ui/modalOpened', modal: 'newProject' })}
        />
      ) : (
        <StudioWorkspace
          previewMode={previewMode}
          topBar={
            historyActive && historyReel ? (
              <HistoryTopBanner
                activeRef={historyReel.state.activeRef}
                availableRefs={availableRefs}
                onSelectRef={(refName) => void historyReel.actions.selectTakeRef(refName)}
                elementScopeLabel={historyReel.state.elementScope?.label ?? null}
                onClearElementScope={() => void historyReel.actions.clearElementTimeMachine()}
                selectedTargetLabel={selectedElementTarget?.label ?? null}
                onStartElementScope={
                  selectedElementTarget
                    ? () => void historyReel.actions.enterElementTimeMachine(selectedElementTarget)
                    : undefined
                }
                liveUpdatesBehind={historyReel.state.liveUpdatesBehind}
                onRefreshLive={() => void historyReel.actions.refreshLiveBeats()}
                placingComment={placingComment}
                onToggleCommentMode={() => send({ type: 'ui/commentModeToggled' })}
                onExit={() => void historyReel.actions.exitHistoryMode()}
              />
            ) : (
              <StageTopBar
                engineRegistry={props.engineRegistry}
                activePcPagePath={props.activePcPagePath}
                onSelectPcPage={props.onSelectPcPage}
                onPcLayerMutate={props.onPcLayerMutate}
                attention={props.attention}
                onEnterHistoryMode={
                  props.sessionClient && historyReel
                    ? () =>
                        void historyReel.actions.enterHistoryMode({
                          elementTarget: selectedElementTarget,
                        })
                    : undefined
                }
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
              <HistoryReelBar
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
                directPromptFocusNonce={props.directPromptFocusNonce}
                selectedCanvasToolId={selectedCanvasToolId}
                onSelectCanvasTool={setSelectedCanvasToolId}
                canMutateCanvas={Boolean(props.onPcLayerMutate)}
              />
            )
          }
          stage={
            <Stage
              onCanvasMount={props.onCanvasMount}
              onSurfaceMount={props.onSurfaceMount}
              onBoardCanvasElement={props.onBoardCanvasElement}
              onCaptureFilmstrip={props.onCaptureFilmstrip}
              onScrubFilmstripTime={props.onScrubFilmstripTime}
              onPcLayerMutate={props.onPcLayerMutate}
              onSelectPcPage={props.onSelectPcPage}
              engineRegistry={props.engineRegistry}
              stageHost={props.stageHost}
              activeDragSource={props.activeDragSource}
              onDragActiveChange={props.onDragActiveChange}
              onDropTargetCommit={props.onDropTargetCommit}
              resolveBlobUrl={props.resolveBlobUrl}
              selectedCanvasToolId={selectedCanvasToolId}
              onSelectCanvasTool={setSelectedCanvasToolId}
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
                focusFilesSearchNonce={props.focusFilesSearchNonce}
                onSelectPcPage={props.onSelectPcPage}
                onCreatePcPage={props.onCreatePcPage}
                onOpenQuickFind={() => setQuickFindOpen(true)}
              />
            )
          }
          rightPanel={
            historyActive ? null : (
              <RightPanel
                hideChat={props.hideChat}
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
              <ImpactGalleryDrawer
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

      <QuickFindModal
        open={quickFindOpen}
        items={quickFindItems}
        previewProvider={props.previewProvider}
        previewRevision={effectivePreviewRevision}
        defaultTargetId={props.activeEngineId ?? pcTree?.target ?? 'html'}
        onToggleOpen={() => setQuickFindOpen((prev) => !prev)}
        onClose={() => setQuickFindOpen(false)}
        onGoToSource={handleQuickFindGoToSource}
        onUseItem={handleQuickFindUseItem}
        onDragStartItem={props.onComponentDragStart}
        onDragEndItem={props.onComponentDragEnd}
        onAskAi={handleQuickFindAskAi}
      />

      <Modals />
    </>
  );
}
