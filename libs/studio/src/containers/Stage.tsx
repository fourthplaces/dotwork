import {
  CanvasBoardLayer,
  LayersDrawer,
  PipelineStrip,
  StageChrome,
  StageShell,
  ToolsLayer,
  type PipelineLayerCardItem,
  type PipelineStudyOption,
} from '@dotwork/ui';
import { useDotwork, useSend } from '../app/hooks.ts';
import {
  selectActiveBranch,
  selectActiveProject,
  selectEntityRows,
  selectHighlightedBox,
  selectSelectedBox,
  selectVisiblePins,
} from '../app/selectors.ts';
import type { LayeredManifest } from '../domains/pipeline/state.ts';

function formatProviderBadge(raw?: string | null): string {
  const s = String(raw || '').toLowerCase();
  if (!s) return '';
  if (s.includes('fal')) return 'Qwen · fal';
  if (s.includes('replicate')) return 'Qwen · Replicate';
  if (s.includes('coreml')) return 'CoreML · Vision';
  if (s.includes('primitives')) return '3D Primitives';
  return 'Local Vision';
}

export function Stage(props: {
  onCanvasMount: (canvas: HTMLCanvasElement | null) => void;
  onSurfaceMount?: (el: HTMLElement | null) => void;
  onBoardCanvasElement: (canvasId: string, el: HTMLCanvasElement | null) => void;
}) {
  const send = useSend();
  const project = useDotwork(selectActiveProject);
  const activeBranch = useDotwork(selectActiveBranch);
  const entityRows = useDotwork(selectEntityRows);
  const baseBook = useDotwork((s) => s.stage.baseBook);
  const pipelineState = useDotwork((s) => s.pipeline);
  const leftPanelOpen = useDotwork((s) => s.workspace.leftPanelOpen);
  const rightPanelOpen = useDotwork((s) => s.workspace.rightPanelOpen);
  const playing = useDotwork((s) => s.stage.playing);
  const fps = useDotwork((s) => s.stage.fps);
  const dotCount = useDotwork((s) => s.stage.dotCount);
  const playtest = useDotwork((s) => s.stage.playtest);
  const canvases = useDotwork((s) => s.stage.canvases);
  const activeCanvasId = useDotwork((s) => s.stage.activeCanvasId);
  const authoringCanUndo = useDotwork((s) => s.stage.authoringCanUndo);
  const authoringCanRedo = useDotwork((s) => s.stage.authoringCanRedo);
  const sessionHistory = useDotwork((s) => s.stage.sessionHistory);
  const sessionHistoryCursor = useDotwork((s) => s.stage.sessionHistoryCursor);
  const sessionCanUndo = useDotwork((s) => s.stage.sessionCanUndo);
  const sessionCanRedo = useDotwork((s) => s.stage.sessionCanRedo);
  const progressText = useDotwork((s) =>
    s.stage.loading || s.stage.progressText ? s.stage.progressText : '',
  );
  const progressDetail = useDotwork((s) =>
    s.stage.loading || s.stage.progressText ? s.stage.progressDetail : '',
  );
  const progressValue = useDotwork((s) =>
    s.stage.loading || s.stage.progressText ? s.stage.progressValue : null,
  );
  const stageSize = useDotwork((s) => s.canvas.size);
  const transform = useDotwork((s) => s.canvas.transform);
  const placingComment = useDotwork((s) => s.canvas.placingComment);
  const selected = useDotwork(selectSelectedBox);
  const highlighted = useDotwork(selectHighlightedBox);
  const activePinId = useDotwork((s) => s.selection.pinId);
  const draftPin = useDotwork((s) => s.selection.draftPin);
  const visiblePins = useDotwork(selectVisiblePins);

  const manifest = (baseBook as { layeredManifest?: LayeredManifest } | null)?.layeredManifest ?? null;
  const manifestLayers = manifest?.layers ?? [];
  const modeKey = project ? `${project.id}::${activeBranch.id}` : '';
  const modeOverrides = pipelineState.layerModesByKey[modeKey] ?? {};

  const studyOptions: PipelineStudyOption[] = [];
  if (project?.pipeline?.illustrations?.length) {
    project.pipeline.illustrations.forEach((ill, idx) => {
      const id = `v${idx + 1}`;
      studyOptions.push({
        id,
        label: ill.label || `Study ${String.fromCharCode(65 + idx)}`,
        url: ill.url,
        active: activeBranch.id === id,
      });
    });
  } else if (project?.pipeline?.illustration) {
    studyOptions.push({
      id: 'v1',
      label: project.title,
      url: project.pipeline.illustration,
      active: activeBranch.id === 'v1',
    });
  }

  const rowById = new Map(entityRows.map((r) => [r.id, r]));
  const savedLayerKeySet = new Set(
    pipelineState.playbookEntries
      .filter((e) => !project || e.projectTitle === project.title)
      .map((e) => e.layerId || e.layerLabel),
  );

  const layerCards: PipelineLayerCardItem[] = manifestLayers.map((ml) => {
    const row = rowById.get(ml.id);
    const effectiveMode =
      modeOverrides[ml.id] ?? (ml.renderMode === 'plane' ? 'plane' : 'particles');
    const liveDepth = typeof row?.depth === 'number' ? row.depth : ml.depth;
    return {
      id: ml.id,
      label: ml.label || ml.id,
      role: ml.role || 'subject',
      renderMode: effectiveMode,
      url: ml.url,
      depth: liveDepth,
      dots: ml.dots ?? 0,
      notes: ml.notes || '',
      hidden: Boolean(row?.hidden),
      focused: Boolean(row?.focused),
      savedToPlaybook: savedLayerKeySet.has(ml.id),
      savingToPlaybook: pipelineState.savingLayerId === ml.id,
    };
  });

  const showPipelineStrip = Boolean(
    project && !project.renderModuleId && (project.pipeline?.sketch || studyOptions.length > 0 || layerCards.length > 0),
  );
  const providerLabel = formatProviderBadge(
    manifest?.provider ?? pipelineState.providerStatus?.activeProvider,
  );

  const pinItems = visiblePins.map((n, idx) => ({
    id: n.id,
    index: idx + 1,
    x: n.pin!.x,
    y: n.pin!.y,
    active: activePinId === n.id,
    label: n.text,
  }));

  const isSurfaceEngine =
    project?.engine === 'html' || (Boolean(project?.targetId) && project?.targetId !== 'dotwork/skin' && project?.targetId !== 'dotwork/brushwork');
  const canvasEngineKey = isSurfaceEngine
    ? `surface:${project?.targetId ?? project?.engine ?? 'html'}:${project?.pcPath ?? project?.id ?? 'main'}`
    : project?.renderModuleId
      ? `render:${project.renderModuleId}`
      : 'particle';

  return (
    <StageShell
      transform={transform}
      leftPanelOpen={leftPanelOpen}
      rightPanelOpen={rightPanelOpen}
      onWheel={(payload) => send({ type: 'ui/canvasPanned', ...payload })}
      renderLayer={
        isSurfaceEngine && props.onSurfaceMount ? (
          <div
            key={canvasEngineKey}
            ref={props.onSurfaceMount}
            className="dw-html-stage-surface"
            data-testid="studio-surface-mount"
            style={{
              width: '100%',
              height: '100%',
              overflow: 'auto',
              display: canvases.length > 0 ? 'none' : 'block',
            }}
          />
        ) : (
          <canvas
            key={canvasEngineKey}
            ref={props.onCanvasMount}
            style={canvases.length > 0 ? { display: 'none' } : undefined}
          />
        )
      }
      boardLayer={
        canvases.length > 0 ? (
          <CanvasBoardLayer
            canvases={canvases}
            activeCanvasId={activeCanvasId ?? ''}
            zoom={transform.z}
            onSelectCanvas={(canvasId) => send({ type: 'ui/canvasSelected', canvasId })}
            onMoveCanvas={(canvasId, x, y) => send({ type: 'ui/canvasMoved', canvasId, x, y })}
            onCanvasElement={props.onBoardCanvasElement}
            onSurfaceClick={(canvasId, normPoint, altKey) => {
              const target = canvases.find((c) => c.id === canvasId);
              if (!target) return;
              const screenX = (target.x + normPoint.x * target.width) * transform.z + transform.x;
              const screenY = (target.y + normPoint.y * target.height) * transform.z + transform.y;
              send({ type: 'ui/canvasClicked', point: { x: screenX, y: screenY }, altKey });
            }}
          />
        ) : undefined
      }
      toolsLayer={
        canvases.length > 0 &&
        !placingComment &&
        !draftPin &&
        pinItems.length === 0 &&
        !selected &&
        !highlighted ? null : (
          <ToolsLayer
            stageSize={stageSize}
            transform={transform}
            placingComment={placingComment}
            selected={
              selected
                ? {
                    id: selected.entity.id,
                    label: selected.entity.name,
                    box: selected.box,
                  }
                : null
            }
            highlighted={
              highlighted
                ? {
                    id: highlighted.entity.id,
                    label: highlighted.entity.name,
                    box: highlighted.box,
                  }
                : null
            }
            pins={pinItems}
            draftPin={
              draftPin
                ? { x: draftPin.x, y: draftPin.y, entityName: draftPin.entityName }
                : null
            }
            onCanvasClick={(point, altKey) => send({ type: 'ui/canvasClicked', point, altKey })}
            onPinClick={(pinId) => send({ type: 'ui/pinSelected', pinId })}
            onDraftPinDismiss={() => send({ type: 'ui/draftPinDismissed' })}
            onDraftPinSubmit={(text, isRule) => {
              if (!project || !draftPin) return;
              send({
                type: 'ui/pinSubmitted',
                projectId: project.id,
                text,
                isRule,
                x: draftPin.x,
                y: draftPin.y,
                entityId: draftPin.entityId,
              });
            }}
          />
        )
      }
      chromeLayer={
        <>
          {showPipelineStrip ? (
            <PipelineStrip
              activeStage={pipelineState.activeStage}
              hasDoodle={Boolean(project?.pipeline?.sketch)}
              hasStudies={studyOptions.length > 0}
              layerCount={layerCards.length}
              providerLabel={providerLabel}
              playbookCount={pipelineState.playbookEntries.length}
              doodleUrl={project?.pipeline?.sketch ?? null}
              studies={studyOptions}
              onSelectStage={(stage) => send({ type: 'ui/pipelineStageSelected', stage })}
              onOpenDoodleEditor={() => send({ type: 'ui/modalOpened', modal: 'doodle' })}
              onSelectStudy={(study) => {
                send({
                  type: 'ui/variationPicked',
                  noteId: 'pipeline-strip',
                  replyId: 'pipeline-study',
                  choiceId: study.id,
                  choiceLabel: study.label,
                  choiceUrl: study.url,
                });
                send({ type: 'ui/pipelineStageSelected', stage: 'canvas' });
              }}
            />
          ) : null}

          <LayersDrawer
            open={pipelineState.activeStage === 'layers' && layerCards.length > 0}
            providerLabel={providerLabel}
            layers={layerCards}
            rechoreographing={pipelineState.rechoreographing}
            playbookCount={pipelineState.playbookEntries.length}
            onClose={() => send({ type: 'ui/pipelineStageSelected', stage: 'canvas' })}
            onToggleMode={(layerId, mode) => {
              if (!project) return;
              send({
                type: 'ui/layerRenderModeChanged',
                projectId: project.id,
                branchId: activeBranch.id,
                layerId,
                mode,
              });
            }}
            onChangeDepth={(layerId, depth) => {
              if (!project) return;
              send({
                type: 'ui/layerDepthAdjusted',
                projectId: project.id,
                layerId,
                depth,
              });
            }}
            onToggleFocus={(layerId) => send({ type: 'ui/entityFocusToggled', entityId: layerId })}
            onToggleVisibility={(layerId) =>
              send({ type: 'ui/entityVisibilityToggled', entityId: layerId })
            }
            onSaveToPlaybook={(layerId) => {
              if (!project) return;
              const ml = manifestLayers.find((l) => l.id === layerId);
              const card = layerCards.find((c) => c.id === layerId);
              if (!ml || !card) return;
              send({
                type: 'ui/playbookLayerSaved',
                projectId: project.id,
                projectTitle: project.title,
                layerId,
                entry: {
                  layerId,
                  layerLabel: card.label,
                  role: card.role,
                  renderMode: card.renderMode,
                  depth: card.depth,
                  zRelief: ml.zRelief,
                  stroke: ml.stroke,
                  brush: ml.brush,
                  drift: ml.drift ?? null,
                  flows: ml.flows ?? [],
                  swing: ml.swing ?? null,
                  body: ml.body ?? null,
                  hasAccents: Boolean(ml.accents?.length),
                  note: ml.notes || '',
                },
              });
            }}
            onRechoreograph={() => {
              if (!manifest?.cacheKey) return;
              send({
                type: 'ui/layersRechoreographRequested',
                cacheKey: manifest.cacheKey,
                label: project?.title || '',
              });
            }}
          />

          <StageChrome
            playing={playing}
            placingComment={placingComment}
            zoom={transform.z}
            fps={fps}
            dotCount={dotCount}
            loadingText={progressText}
            loadingDetail={progressDetail}
            loadingProgress={progressValue}
            history={
              sessionHistory.length > 0
                ? sessionHistory
                : activeBranch.history.map((e) => ({ id: e.id, label: e.label, by: e.by }))
            }
            historyCursor={
              sessionHistory.length > 0 ? sessionHistoryCursor : activeBranch.cursor
            }
            canUndoOverride={
              sessionCanUndo || authoringCanUndo || activeBranch.cursor > 0
            }
            canRedoOverride={
              sessionCanRedo || authoringCanRedo || activeBranch.cursor < activeBranch.history.length
            }
            onTogglePlay={() => send({ type: 'ui/playToggled' })}
            onResetSim={playtest ? () => send({ type: 'ui/simReset' }) : undefined}
            onToggleCommentMode={() => send({ type: 'ui/commentModeToggled' })}
            onOpenDoodle={() => send({ type: 'ui/modalOpened', modal: 'doodle' })}
            onZoomIn={() => send({ type: 'ui/canvasZoomStepped', direction: 'in' })}
            onZoomOut={() => send({ type: 'ui/canvasZoomStepped', direction: 'out' })}
            onZoomReset={() => send({ type: 'ui/canvasZoomReset' })}
            onUndo={() => send({ type: 'ui/historyUndone' })}
            onRedo={() => send({ type: 'ui/historyRedone' })}
            onScrubHistory={(cursor) => send({ type: 'ui/historyScrubbed', cursor })}
          />
        </>
      }
    />
  );
}
