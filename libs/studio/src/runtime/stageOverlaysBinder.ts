// Stage chrome overlays controller: Workshop frame, Context Menu, Preview HUD,
// Pipeline strip, and Stage Loader chrome.

import type { EngineCapabilities } from '@dotwork/stage-protocol';
import {
  mountPipelineUiView,
  mountPreviewHudView,
  mountStageContextMenuView,
  type PipelineLayerCardItem,
  type PipelineStageId,
  type PipelineStudyOption,
  type PreviewCanvasOption,
  type PreviewViewportOption,
} from '@dotwork/ui/metal';
import { enterComponentWorkshop } from '../app/componentWorkshop.ts';
import {
  selectActiveBranch,
  selectActiveProject,
  selectCanRedo,
  selectCanUndo,
  selectEntityRows,
  selectSelectedBox,
} from '../app/selectors.ts';
import type { LayeredManifest } from '../domains/pipeline/state.ts';
import {
  resolveCanonicalLayerLockPath,
  resolveFieldLockStatus,
  resolveToggleLockTarget,
} from '../domains/session/fieldLocks.ts';
import {
  createPipelineUiContext,
  type PipelineUiContextHandle,
} from '../machines/contexts/pipelineUi.gen.ts';
import { pipelineUiPure } from '../machines/contexts/pipelineUi.pure.ts';
import {
  createPreviewHudContext,
  type PreviewHudContextHandle,
} from '../machines/contexts/previewHud.gen.ts';
import { previewHudPure } from '../machines/contexts/previewHud.pure.ts';
import {
  createStageContextMenuContext,
  type ScmEntryView,
  type StageContextMenuContextHandle,
} from '../machines/contexts/stageContextMenu.gen.ts';
import { stageContextMenuPure } from '../machines/contexts/stageContextMenu.pure.ts';
import { evaluatedValueToPcExpr } from '../session/pcExpr.ts';
import {
  bareComponentName,
  projectPcPreviewCanvases,
  resolvePcNodeByRuntimeId,
} from '../session/pcLayerTree.ts';
import type { PcMutationOp } from '../session/types.ts';
import { createInlineSelectionPromptController } from './inlineSelectionPromptBinder.ts';
import { createStageChromeController, formatProviderBadge } from './stageChromeBinder.ts';
import type { StudioMountEnv } from './studioBindingsTypes.ts';

export interface StageOverlaysSyncArgs {
  st: ReturnType<StudioMountEnv['studio']['getState']>;
  project: ReturnType<typeof selectActiveProject>;
  activeBranch: ReturnType<typeof selectActiveBranch>;
  entityRows: ReturnType<typeof selectEntityRows>;
  previewMode: boolean;
  previewViewport: PreviewViewportOption;
  pcTree: ReturnType<StudioMountEnv['studio']['getState']>['session']['pcTree'];
  activeSceneIndex: number;
  activeCompScope: { componentName?: string | null } | null;
  activeCaps: EngineCapabilities | null;
}

export function createStageOverlaysController(
  chromeOverlayHost: HTMLElement,
  menuOverlayHost: HTMLElement,
  viewportHost: HTMLElement,
  env: StudioMountEnv,
) {
  const { studio, scheduler } = env;

  // Sub-slots inside chromeOverlayHost
  const workshopFrameEl = document.createElement('div');
  workshopFrameEl.setAttribute('aria-hidden', 'true');
  workshopFrameEl.className = 'dw-workshop-frame';
  workshopFrameEl.setAttribute('data-testid', 'component-workshop-frame');
  workshopFrameEl.style.display = 'none';

  const previewHudHost = document.createElement('div');
  const pipelineHost = document.createElement('div');
  const loaderHost = document.createElement('div');
  const inlinePromptHost = document.createElement('div');
  chromeOverlayHost.appendChild(workshopFrameEl);
  chromeOverlayHost.appendChild(previewHudHost);
  chromeOverlayHost.appendChild(pipelineHost);
  chromeOverlayHost.appendChild(loaderHost);
  chromeOverlayHost.appendChild(inlinePromptHost);

  const inlinePromptCtrl = createInlineSelectionPromptController(
    inlinePromptHost,
    viewportHost,
    env,
  );

  // Preview HUD Metal controller
  let phCtx: PreviewHudContextHandle | null = null;
  let phMount: { destroy(): void } | null = null;
  let unsubPhBus: (() => void) | null = null;
  let unsubPhPointerMove: (() => void) | null = null;
  let latestPreviewCanvases: PreviewCanvasOption[] = [];

  // Pipeline UI Metal controller
  let puCtx: PipelineUiContextHandle | null = null;
  let puMount: { destroy(): void } | null = null;
  let unsubPuBus: (() => void) | null = null;
  let latestPipelineManifest: LayeredManifest | null = null;
  let latestPipelineLayerCards: PipelineLayerCardItem[] = [];

  // StageChrome Loader controller
  let loaderCtrl: ReturnType<typeof createStageChromeController> | null = null;

  // Last rendered context menu key (avoid clobbering focus on unrelated syncs)
  let lastMenuKey = '';
  let menuCtx: StageContextMenuContextHandle | null = null;
  let menuMount: { destroy(): void } | null = null;
  let unsubMenuBus: (() => void) | null = null;
  const menuActions = new Map<string, () => void>();

  const teardownContextMenu = () => {
    menuMount?.destroy();
    menuMount = null;
    unsubMenuBus?.();
    unsubMenuBus = null;
    menuCtx?.dispose();
    menuCtx = null;
    menuActions.clear();
    menuOverlayHost.replaceChildren();
  };

  const teardownPreviewHud = () => {
    unsubPhPointerMove?.();
    unsubPhPointerMove = null;
    phMount?.destroy();
    phMount = null;
    unsubPhBus?.();
    unsubPhBus = null;
    phCtx?.dispose();
    phCtx = null;
    previewHudHost.replaceChildren();
  };

  const teardownPipeline = () => {
    puMount?.destroy();
    puMount = null;
    unsubPuBus?.();
    unsubPuBus = null;
    puCtx?.dispose();
    puCtx = null;
    pipelineHost.replaceChildren();
  };

  const teardownLoader = () => {
    loaderCtrl?.dispose();
    loaderCtrl = null;
    loaderHost.replaceChildren();
  };

  const renderContextMenu = () => {
    const st = studio.getState();
    const canvasUi = studio.contexts.canvas.views.ui();
    const canvasMenu = canvasUi.canvasMenu;
    if (!canvasMenu) {
      if (lastMenuKey || menuCtx) {
        lastMenuKey = '';
        menuCtx?.in.synced({ open: false, menuX: 0, menuY: 0, entries: [] });
        menuActions.clear();
      }
      return;
    }
    const key = `${canvasMenu.x}:${canvasMenu.y}:${canvasMenu.ref?.runtimeId ?? ''}:${st.selection.entityId ?? ''}`;
    if (key === lastMenuKey) return;
    lastMenuKey = key;

    const project = selectActiveProject(st);
    const pcTree = st.session.pcTree;
    const pcInterface = st.stage.pcInterface;
    const pcInspectedNode = st.stage.pcInspectedNode;
    const activeSceneIndex = st.stage.sceneIndex;
    const selectedEntityId = st.selection.entityId;
    const stageRects = st.stage.rects;
    const entityRows = selectEntityRows(st);
    const selected = selectSelectedBox(st);
    const closeMenu = () => studio.contexts.canvas.in.canvasMenuClosed();

    const menuNode = resolvePcNodeByRuntimeId(
      pcTree,
      canvasMenu.ref?.virtId ?? canvasMenu.ref?.runtimeId ?? selectedEntityId,
      activeSceneIndex,
    );
    const targetBox =
      (canvasMenu.ref?.virtId ? stageRects[canvasMenu.ref.virtId] : null) ??
      (canvasMenu.ref?.runtimeId ? stageRects[canvasMenu.ref.runtimeId] : null) ??
      (canvasMenu.ref?.sourceId ? stageRects[canvasMenu.ref.sourceId] : null) ??
      selected?.box ??
      null;
    const activePcEntry = (
      st.session.activePcPath ??
      pcTree?.entry ??
      pcInterface?.entry ??
      ''
    )
      .replace(/^\/+/, '')
      .replace(/^pc\//, '');
    const menuRuntimeId =
      canvasMenu.ref?.runtimeId ?? canvasMenu.ref?.virtId ?? selectedEntityId ?? '';
    const menuAfterScope = menuRuntimeId.includes('::')
      ? menuRuntimeId.slice(menuRuntimeId.indexOf('::') + 2)
      : menuRuntimeId;
    const menuShadowOwnerId =
      canvasMenu.ref?.instancePath?.[0] ??
      (menuAfterScope.includes('/')
        ? menuAfterScope.split('/')[0]!.replace(/@\d+$/, '')
        : menuAfterScope.includes('.')
          ? menuAfterScope.split('.')[0]!.replace(/@\d+$/, '')
          : null) ??
      pcInspectedNode?.ownerInstanceSourceId ??
      null;
    const shadowOwnerMenuNode = menuShadowOwnerId
      ? resolvePcNodeByRuntimeId(pcTree, menuShadowOwnerId, activeSceneIndex)
      : null;
    const effectiveMenuInstanceNode =
      menuNode && (menuNode.kind === 'instance' || menuNode.kind === 'component') && menuNode.componentRef
        ? menuNode
        : shadowOwnerMenuNode &&
            (shadowOwnerMenuNode.kind === 'instance' || shadowOwnerMenuNode.kind === 'component') &&
            shadowOwnerMenuNode.componentRef
          ? shadowOwnerMenuNode
          : null;
    const instanceCompDef =
      canvasMenu.ref?.componentRef ??
      (effectiveMenuInstanceNode?.componentRef
        ? (pcInterface?.components?.find(
            (c) =>
              c.name === effectiveMenuInstanceNode.componentRef ||
              c.name === bareComponentName(effectiveMenuInstanceNode.componentRef),
          ) ?? {
            name: effectiveMenuInstanceNode.componentRef,
            file: effectiveMenuInstanceNode.sourceFile ?? activePcEntry ?? null,
          })
        : null);
    const canGoToComponent = Boolean(
      instanceCompDef &&
        !effectiveMenuInstanceNode?.isExternal &&
        !menuNode?.isExternal &&
        (instanceCompDef.name || menuNode?.componentSourceId),
    );
    const inspectedOverrideDecls =
      pcInspectedNode && pcInspectedNode.ownerInstanceSourceId && pcInspectedNode.sourceId
        ? Object.entries(pcInspectedNode.styles ?? {}).filter(
            ([, val]) => val.origin.kind === 'override',
          )
        : [];
    const canPushOrResetOverrides = Boolean(
      env.onPcLayerMutate &&
        pcInspectedNode?.ownerInstanceSourceId &&
        pcInspectedNode?.sourceId &&
        inspectedOverrideDecls.length > 0,
    );

    const items: ScmEntryView[] = [];
    menuActions.clear();
    let divSeq = 0;
    const addRow = (
      label: string,
      testId: string,
      onClick: () => void,
      opts?: { shortcut?: string; danger?: boolean },
    ) => {
      menuActions.set(testId, onClick);
      items.push({
        id: testId,
        kind: { kind: 'item' },
        label,
        testId,
        shortcut: opts?.shortcut ?? '',
        hasShortcut: Boolean(opts?.shortcut),
        danger: Boolean(opts?.danger),
      });
    };

    if (targetBox) {
      addRow('Center in Canvas', 'canvas-ctx-center', () => studio.actions.centerBox(targetBox, false), {
        shortcut: '⌘2',
      });
    }
    if (env.onToggleFieldLock && env.getSessionClient()) {
      const lockTargetNode =
        menuNode && !menuNode.isFallbackPreview
          ? menuNode
          : effectiveMenuInstanceNode && !effectiveMenuInstanceNode.isFallbackPreview
            ? effectiveMenuInstanceNode
            : null;
      const ctxLockPath = resolveCanonicalLayerLockPath({
        pcNode: lockTargetNode,
        fallbackFilePath:
          lockTargetNode?.sourceFile ?? pcTree?.entry ?? activePcEntry ?? project?.pcPath ?? null,
        designId: project?.id ?? 'main',
        entityId: selectedEntityId,
      });
      if (ctxLockPath) {
        const lockStatus = resolveFieldLockStatus(st.session.fieldLocks, ctxLockPath);
        const toggleTarget = resolveToggleLockTarget(st.session.fieldLocks, ctxLockPath);
        const lockTargetLabel =
          lockTargetNode?.label ?? selected?.entity.name ?? 'Layer';
        if (toggleTarget) {
          addRow(
            lockStatus.locked ? `Unlock ${lockTargetLabel}` : `Lock ${lockTargetLabel} (Protect from AI)`,
            'canvas-ctx-toggle-lock',
            () => env.onToggleFieldLock!(toggleTarget.path, toggleTarget.nextLocked, lockTargetLabel),
          );
        }
      }
    }
    if (
      menuNode &&
      !menuNode.isFallbackPreview &&
      menuNode.sourceId &&
      env.onPcLayerMutate &&
      (menuNode.kind === 'element' || menuNode.kind === 'instance')
    ) {
      addRow(
        'Create Component',
        'canvas-ctx-create-component',
        () => {
          const name =
            (menuNode.label || 'Component')
              .replace(/[^A-Za-z0-9]+/g, ' ')
              .trim()
              .split(/\s+/)
              .map((w) => (w ? w[0]!.toUpperCase() + w.slice(1) : ''))
              .join('') || 'Component';
          env.onPcLayerMutate!(
            { op: 'convertToComponent', elementId: menuNode.sourceId!, name },
            `Create component ${name}`,
          );
        },
        { shortcut: '⌥⌘K' },
      );
    }
    if (
      menuNode &&
      !menuNode.isFallbackPreview &&
      menuNode.sourceId &&
      menuNode.inComponent &&
      env.onPcLayerMutate &&
      (menuNode.kind === 'element' || menuNode.kind === 'instance')
    ) {
      addRow('Convert to Slot', 'canvas-ctx-convert-slot', () => {
        const slotName = (menuNode.label || 'children').replace(/[^A-Za-z0-9]+/g, '') || 'children';
        env.onPcLayerMutate!(
          { op: 'convertToSlot', elementId: menuNode.sourceId!, name: slotName },
          `Convert to slot ${slotName}`,
        );
      });
    }
    if (canGoToComponent && instanceCompDef) {
      addRow(`Go to Component (${instanceCompDef.name})`, 'canvas-ctx-go-to-main', () => {
        enterComponentWorkshop({
          componentName: instanceCompDef.name,
          componentSourceId:
            effectiveMenuInstanceNode?.componentSourceId ?? menuNode?.componentSourceId ?? null,
          componentFile: instanceCompDef.file ?? null,
          returnEntityId:
            canvasMenu.ref?.runtimeId ?? canvasMenu.ref?.virtId ?? selectedEntityId ?? null,
          activePcPath: st.session.activePcPath,
          pcTree,
          pcInterface,
          entityRows,
          project,
          stageRects,
          studio,
          onSelectPcPage: env.onSelectPcPage,
        });
      });
    }
    if (canPushOrResetOverrides && pcInspectedNode) {
      addRow(
        `Push Overrides to Main (${inspectedOverrideDecls.length})`,
        'canvas-ctx-push-overrides',
        () => {
          const ownerInstId = pcInspectedNode.ownerInstanceSourceId!;
          const mainElemId = pcInspectedNode.sourceId!;
          const ops: PcMutationOp[] = [];
          for (const [property, val] of inspectedOverrideDecls) {
            if (val.origin.kind !== 'override') continue;
            ops.push({
              op: 'setElementStyleDecl',
              elementId: mainElemId,
              property,
              value: evaluatedValueToPcExpr(val),
            });
            ops.push({
              op: 'removeOverrideStyleDecl',
              instanceId: ownerInstId,
              path: val.origin.path,
              property,
            });
          }
          if (ops.length > 0) {
            env.onPcLayerMutate!(
              ops,
              `Push ${inspectedOverrideDecls.length} ${inspectedOverrideDecls.length === 1 ? 'override' : 'overrides'} to ${instanceCompDef?.name ?? 'main component'}`,
            );
          }
        },
      );
      addRow('Reset Overrides', 'canvas-ctx-reset-overrides', () => {
        const ownerInstId = pcInspectedNode.ownerInstanceSourceId!;
        const ops: PcMutationOp[] = [];
        for (const [property, val] of inspectedOverrideDecls) {
          if (val.origin.kind !== 'override') continue;
          ops.push({
            op: 'removeOverrideStyleDecl',
            instanceId: ownerInstId,
            path: val.origin.path,
            property,
          });
        }
        if (ops.length > 0) env.onPcLayerMutate!(ops, 'Reset instance overrides');
      });
    }
    if (menuNode && !menuNode.isFallbackPreview && menuNode.sourceId && env.onPcLayerMutate) {
      divSeq += 1;
      items.push({
        id: `div-${divSeq}`,
        kind: { kind: 'divider' },
        label: '',
        testId: '',
        shortcut: '',
        hasShortcut: false,
        danger: false,
      });
      addRow(
        'Delete',
        'canvas-ctx-delete',
        () => {
          env.onPcLayerMutate!(
            { op: 'deleteNode', nodeId: menuNode.sourceId! },
            `Delete ${menuNode.label}`,
          );
          studio.actions.selectEntity(null);
        },
        { shortcut: '⌫', danger: true },
      );
    }

    if (!menuCtx) {
      const c = createStageContextMenuContext({ pure: stageContextMenuPure, group: studio.group });
      menuCtx = c;
      unsubMenuBus = studio.bus.subscribe((fact, payload) => {
        if (fact === 'stageContextMenu/scmItemClicked') {
          const id = String(payload.emitId ?? '');
          const fn = menuActions.get(id);
          closeMenu();
          fn?.();
        } else if (fact === 'stageContextMenu/scmClosed') {
          closeMenu();
        }
      });
      menuMount = mountStageContextMenuView(menuOverlayHost, c, { scheduler });
    }
    menuCtx.in.synced({
      open: true,
      menuX: canvasMenu.x,
      menuY: canvasMenu.y,
      entries: items,
    });
  };

  const sync = ({
    st,
    project,
    activeBranch,
    entityRows,
    previewMode,
    previewViewport,
    pcTree,
    activeSceneIndex,
    activeCompScope,
    activeCaps,
  }: StageOverlaysSyncArgs) => {
    // Workshop frame indicator
    workshopFrameEl.style.display = !previewMode && Boolean(activeCompScope?.componentName) ? '' : 'none';

    // Context menu
    renderContextMenu();

    // Inline selection prompt pill ("Cmd+J on what you clicked")
    inlinePromptCtrl.sync(st, env.historyReel.getSnapshot().state.active);

    // Preview HUD vs Pipeline + Loader
    if (previewMode) {
      teardownPipeline();
      teardownLoader();
      const projected = projectPcPreviewCanvases(pcTree);
      latestPreviewCanvases =
        projected.length > 0
          ? projected
          : (st.stage.playtest?.variants ?? [])
              .filter(
                (v) =>
                  v.lifecycle !== 'ephemeral' &&
                  v.kind !== 'flag' &&
                  !v.group &&
                  v.lifecycle !== 'saved',
              )
              .map((v, idx) => ({ id: v.id, label: v.label, sceneIndex: idx }));
      if (!phMount) {
        const c = createPreviewHudContext({ pure: previewHudPure, group: studio.group });
        phCtx = c;
        unsubPhBus = studio.bus.subscribe((fact, payload) => {
          if (fact === 'previewHud/phCanvasSelected') {
            studio.actions.tapScene(Number(payload.emitSceneIndex ?? 0));
          } else if (fact === 'previewHud/phViewportChanged') {
            studio.contexts.studioShell.in.previewViewportChanged({
              viewport: payload.emitViewport as PreviewViewportOption,
            });
          } else if (fact === 'previewHud/phRestartRequested') {
            if (latestPreviewCanvases.length > 0) {
              studio.actions.tapScene(latestPreviewCanvases[0]!.sceneIndex);
            }
            studio.actions.resetSim();
          } else if (fact === 'previewHud/phExitRequested') {
            studio.actions.togglePreview(false);
          }
        });
        phMount = mountPreviewHudView(previewHudHost, c, { scheduler });
        const onPreviewPointerMove = () => {
          c.in.pointerActivity();
        };
        window.addEventListener('pointermove', onPreviewPointerMove, { passive: true });
        unsubPhPointerMove = () => window.removeEventListener('pointermove', onPreviewPointerMove);
      }
      phCtx?.in.synced({
        projectTitle: project?.title ?? 'Preview',
        canvases: latestPreviewCanvases,
        activeSceneIndex,
        viewport: previewViewport,
        placingComment: false,
        canComment: false,
        canRestart: true,
      });
    } else {
      teardownPreviewHud();

      // Pipeline strip
      const manifest =
        ((st.stage.baseBook as { layeredManifest?: LayeredManifest } | null)?.layeredManifest ??
          null);
      const manifestLayers = manifest?.layers ?? [];
      const modeKey = project ? `${project.id}::${activeBranch.id}` : '';
      const modeOverrides = st.pipeline.layerModesByKey[modeKey] ?? {};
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
        st.pipeline.playbookEntries
          .filter((e) => !project || e.projectTitle === project.title)
          .map((e) => e.layerId || e.layerLabel),
      );
      const layerCards: PipelineLayerCardItem[] = manifestLayers.map((ml) => {
        const row = rowById.get(ml.id);
        return {
          id: ml.id,
          label: ml.label || ml.id,
          role: ml.role || 'subject',
          renderMode: modeOverrides[ml.id] ?? (ml.renderMode === 'plane' ? 'plane' : 'particles'),
          url: ml.url,
          depth: typeof row?.depth === 'number' ? row.depth : ml.depth,
          dots: ml.dots ?? 0,
          notes: ml.notes || '',
          hidden: Boolean(row?.hidden),
          focused: Boolean(row?.focused),
          savedToPlaybook: savedLayerKeySet.has(ml.id),
          savingToPlaybook: st.pipeline.savingLayerId === ml.id,
        };
      });
      latestPipelineManifest = manifest;
      latestPipelineLayerCards = layerCards;

      const showStrip = Boolean(
        project &&
          !project.renderModuleId &&
          (project.pipeline?.sketch || studyOptions.length > 0 || layerCards.length > 0),
      );
      const shouldShowPipeline =
        showStrip || (st.pipeline.activeStage === 'layers' && layerCards.length > 0);
      if (!shouldShowPipeline) {
        teardownPipeline();
      } else {
        if (!puMount) {
          const c = createPipelineUiContext({ pure: pipelineUiPure, group: studio.group });
          puCtx = c;
          unsubPuBus = studio.bus.subscribe((fact, payload) => {
            const curSt = studio.getState();
            const curProj = selectActiveProject(curSt);
            const curBranch = selectActiveBranch(curSt);
            if (fact === 'pipelineUi/puStageSelected') {
              const stage = payload.emitStage as PipelineStageId | null;
              if (stage) studio.contexts.pipeline.in.stageSelected({ stage });
            } else if (fact === 'pipelineUi/puOpenDoodleRequested') {
              studio.contexts.studioShell.in.modalOpened({ modal: 'doodle' });
            } else if (fact === 'pipelineUi/puStudySelected') {
              const study = payload.emitStudy as PipelineStudyOption | null;
              if (study) {
                studio.actions.pickVariation({
                  noteId: 'pipeline-strip',
                  replyId: 'pipeline-study',
                  choiceId: study.id,
                  choiceLabel: study.label,
                  choiceUrl: study.url,
                });
                studio.contexts.pipeline.in.stageSelected({ stage: 'canvas' });
              }
            } else if (fact === 'pipelineUi/puLayerModeChanged' && curProj) {
              const layerId = payload.emitLayerId as string | null;
              if (layerId) {
                studio.contexts.pipeline.in.layerRenderModeChanged({
                  projectId: curProj.id,
                  branchId: curBranch.id,
                  layerId,
                  mode: payload.emitMode as 'plane' | 'particles',
                });
              }
            } else if (fact === 'pipelineUi/puLayerDepthChanged' && curProj) {
              const layerId = payload.emitLayerId as string | null;
              if (layerId) studio.actions.adjustLayerDepth(curProj.id, layerId, Number(payload.emitDepth ?? 0));
            } else if (fact === 'pipelineUi/puLayerFocusToggled') {
              const layerId = payload.emitLayerId as string | null;
              if (layerId) {
                studio.contexts.selection.in.entityFocusToggled({
                  entityId: layerId,
                  preserveSelection: false,
                });
              }
            } else if (fact === 'pipelineUi/puLayerVisibilityToggled') {
              const layerId = payload.emitLayerId as string | null;
              if (layerId) studio.actions.toggleEntityVisibility(layerId);
            } else if (fact === 'pipelineUi/puLayerSavePlaybook' && curProj) {
              const layerId = payload.emitLayerId as string | null;
              const ml = latestPipelineManifest?.layers?.find((l) => l.id === layerId);
              const card = latestPipelineLayerCards.find((c) => c.id === layerId);
              if (layerId && ml && card) {
                studio.contexts.pipeline.in.playbookLayerSaved({
                  projectTitle: curProj.title,
                  layerId,
                  entry: {
                    id: layerId,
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
              }
            } else if (fact === 'pipelineUi/puRechoreographRequested') {
              if (latestPipelineManifest?.cacheKey && !curSt.pipeline.rechoreographing) {
                studio.contexts.pipeline.in.rechoreographRequested({
                  cacheKey: latestPipelineManifest.cacheKey,
                  label: curProj?.title || '',
                });
              }
            }
          });
          puMount = mountPipelineUiView(pipelineHost, c, { scheduler });
        }
        puCtx?.in.synced({
          showStrip,
          activeStage: st.pipeline.activeStage,
          hasDoodle: Boolean(project?.pipeline?.sketch),
          providerLabel: formatProviderBadge(
            manifest?.provider ?? st.pipeline.providerStatus?.activeProvider,
          ),
          playbookCount: st.pipeline.playbookEntries.length,
          doodleUrl: project?.pipeline?.sketch ?? null,
          studies: studyOptions,
          layers: layerCards,
          rechoreographing: st.pipeline.rechoreographing,
        });
      }

      // Loader chrome
      const progressText = st.stage.loading || st.stage.progressText ? st.stage.progressText : '';
      const progressDetail = st.stage.loading || st.stage.progressText ? st.stage.progressDetail : '';
      if (!progressText && !progressDetail) {
        teardownLoader();
      } else {
        if (!loaderCtrl) loaderCtrl = createStageChromeController(loaderHost, studio, scheduler);
        loaderCtrl.sync({
          renderOnly: 'loader',
          playing: st.stage.playing,
          placingComment: st.canvas.placingComment,
          doodleActive: st.session.doodleMode !== 'off',
          doodleMode: st.session.doodleMode,
          doodleColor: st.session.doodleColor,
          zoom: 1,
          fps: 0,
          dotCount: 0,
          loadingText: progressText,
          loadingDetail: progressDetail,
          loadingProgress: st.stage.progressValue,
          filmstripFrames: st.session.filmstripFrames,
          filmstripLoading: st.session.filmstripLoading,
          history:
            st.stage.sessionHistory.length > 0
              ? st.stage.sessionHistory
              : activeBranch.history.map((e) => ({ id: e.id, label: e.label, by: e.by })),
          historyCursor:
            st.stage.sessionHistory.length > 0 ? st.stage.sessionHistoryCursor : activeBranch.cursor,
          canUndoOverride: selectCanUndo(st),
          canRedoOverride: selectCanRedo(st),
          onTogglePlay:
            activeCaps && activeCaps.clockModel !== 'static'
              ? () => studio.contexts.stage.in.playToggled()
              : undefined,
          onResetSim:
            st.stage.playtest && activeCaps?.clockModel === 'simulation'
              ? () => studio.actions.resetSim()
              : undefined,
          onToggleCommentMode: () => studio.actions.toggleCommentMode(),
          onOpenDoodle: () =>
            studio.actions.setDoodleMode(st.session.doodleMode === 'off' ? 'stroke' : 'off'),
          onZoomIn: () => studio.actions.stepZoom('in'),
          onZoomOut: () => studio.actions.stepZoom('out'),
          onZoomReset: () => studio.actions.resetZoom(),
          onUndo: () => studio.actions.undo(),
          onRedo: () => studio.actions.redo(),
          onScrubHistory: (cursor) => studio.actions.scrubHistory(cursor),
        });
      }
    }
  };

  return {
    sync,
    syncCamera() {
      inlinePromptCtrl.syncCamera();
    },
    setDragging(dragging: boolean) {
      inlinePromptCtrl.setDragging(dragging);
    },
    dispose() {
      inlinePromptCtrl.dispose();
      teardownPreviewHud();
      teardownPipeline();
      teardownLoader();
      teardownContextMenu();
    },
  };
}
