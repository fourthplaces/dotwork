import { useCallback, useMemo, useRef } from 'react';
import type {
  ComponentPreviewProvider,
  DropPlacement,
  DropSource,
  RenderEngineRegistry,
} from '@dotwork/stage-protocol';
import {
  IconButton,
  IconHome,
  IconPanelLeft,
  LeftEntitiesPanel,
  MetalMount,
  mountFilesNavPanel,
  type LeftEngineOption,
  type LeftFileDeletePolicy,
  type LeftFileRefactorPreview,
  type LeftLayerTreeActions,
  type LeftPcPageEntry,
  type LeftPcSearchSymbol,
  type LeftSidebarSection,
} from '@dotwork/ui';
import { createMachineGroup, type MachineGroup } from '../machines/runtime.ts';
import {
  createFilesNavContext,
  type FilesNavContextHandle,
} from '../machines/contexts/filesNav.gen.ts';
import { filesNavPure } from '../machines/contexts/filesNav.pure.ts';
import {
  useActiveComponentScope,
  useActiveProject,
  useEntityRows,
  useFocusedEntity,
  useSelectionView,
  useSessionSlice,
  useStageSlice,
  useStudio,
  useStudioShellView,
} from '../app/hooks.ts';
import { enterComponentWorkshop } from '../app/componentWorkshop.ts';
import {
  buildFallbackSceneLayers,
  findMountedArtifactEntry,
  findRuntimeIdForPcNode,
  listAvailableComponents,
  mergeRuntimeVirtualLayers,
  parseMountedChildLayerId,
  resolveComponentInsertPlan,
  resolvePcNodeByRuntimeId,
  splitPcLayerTree,
} from '../session/pcLayerTree.ts';
import {
  planComponentDropOps,
  planLayerElementInsert,
  type PcInsertSelection,
} from '../session/pcInsert.ts';
import type { PcMutationOp, PcRefactorResult } from '../session/types.ts';

type LeftPanelProps = {
  onBackHome?: () => void;
  hideHome?: boolean;
  engines?: LeftEngineOption[];
  activeEngineId?: string | null;
  engineRegistry?: RenderEngineRegistry;
  previewProvider?: ComponentPreviewProvider | null;
  previewRevision?: number;
  onComponentDragStart?: (source: DropSource) => void;
  onComponentDragEnd?: () => void;
  onSelectEngine?: (engineId: string) => void;
  onPcLayerMutate?: (
    op: PcMutationOp | PcMutationOp[],
    label?: string,
    options?: { select?: PcInsertSelection | null },
  ) => void;
  onPcRefactor?: (
    op: Record<string, unknown>,
    options?: { dryRun?: boolean },
  ) => Promise<PcRefactorResult | null>;
  pcPages?: LeftPcPageEntry[];
  activePcPagePath?: string | null;
  pcSearchSymbols?: LeftPcSearchSymbol[];
  onSelectPcPage?: (path: string, focusComponent?: string, focusNodeId?: string) => void;
  onCreatePcPage?: (relPath: string) => void;
  onOpenQuickFind?: () => void;
  focusFilesSearchNonce?: number;
};

/**
 * Outer visibility gate: when the Left panel is collapsed or in Preview mode, subscribes to ZERO
 * `pcTree`, `entities`, `stage.rects`, or `runtimeLayers` slices and skips `splitPcLayerTree`.
 */
export function LeftPanel(props: LeftPanelProps = {}) {
  const studio = useStudio();
  const hasProject = Boolean(useActiveProject());
  const open = useStudioShellView((v) => v.leftPanelOpen);
  const previewMode = useStudioShellView((v) => v.previewMode);

  if (!hasProject || previewMode) return null;

  if (!open) {
    const backHome =
      props.onBackHome ??
      (props.hideHome ? undefined : () => studio.actions.goHome());
    return (
      <div className="dw-panel-reveal dw-panel-reveal--left">
        {backHome ? (
          <IconButton title="Home" onClick={backHome}>
            <IconHome />
          </IconButton>
        ) : null}
        <IconButton
          title="Show layers (⌘[)"
          onClick={() => studio.contexts.studioShell.in.panelToggled({ side: 'left' })}
        >
          <IconPanelLeft />
        </IconButton>
      </div>
    );
  }

  return <LeftPanelOpen {...props} />;
}

function LeftPanelOpen(props: LeftPanelProps) {
  const studio = useStudio();
  const project = useActiveProject();
  const activeCompScope = useActiveComponentScope();
  const open = true;
  const width = useStudioShellView((v) => v.leftPanelWidth);
  const previewMode = false;
  const entities = useEntityRows();
  const focused = useFocusedEntity();
  const selectedEntityId = useSelectionView((v) => v.entityId);
  const selectedEntityIds = useSelectionView((v) => v.entityIds);
  const focusedEntityId = useSelectionView((v) => v.focusedEntityId);
  const activeSceneIndex = useStageSlice((v) => v.sceneIndex);
  const canvases = useStageSlice((v) => v.canvases);
  const activeCanvasId = useStageSlice((v) => v.activeCanvasId);
  const playtest = useStageSlice((v) => v.playtest);
  const pcInterface = useStageSlice((v) => v.pcInterface);
  const selectedStyleMixin = useStageSlice((v) => v.selectedStyleMixin);
  const storePcPages = useSessionSlice((v) => v.pcPages);
  const storeActivePcPath = useSessionSlice((v) => v.activePcPath);
  const storePcProjectIndex = useSessionSlice((v) => v.pcProjectIndex);
  const storePreviewRevision = useSessionSlice((v) => v.previewRevision);

  const effectivePcPages = props.pcPages ?? storePcPages;
  const effectiveActivePcPath = props.activePcPagePath ?? storeActivePcPath;
  const effectivePreviewRevision = props.previewRevision ?? storePreviewRevision;
  const effectivePcSearchSymbols = useMemo<LeftPcSearchSymbol[]>(() => {
    if (props.pcSearchSymbols) return props.pcSearchSymbols;
    if (!storePcProjectIndex) return [];
    const out: LeftPcSearchSymbol[] = [];
    for (const c of storePcProjectIndex.canvases ?? []) {
      for (const compName of c.components ?? []) {
        out.push({ kind: 'component', name: compName, path: c.path, target: c.target });
      }
    }
    for (const sl of storePcProjectIndex.styleLibraries ?? []) {
      for (const styleName of sl.styles ?? []) {
        out.push({ kind: 'mixin', name: styleName, path: sl.path, target: sl.target });
      }
    }
    for (const tf of storePcProjectIndex.tokenFiles ?? []) {
      for (const tokName of Object.keys(tf.tokens ?? {})) {
        out.push({ kind: 'token', name: tokName, path: tf.path, target: 'any' });
      }
    }
    return out;
  }, [props.pcSearchSymbols, storePcProjectIndex]);
  const styleSections = useMemo<LeftSidebarSection[]>(() => {
    const entries: Array<{ file: string; name: string; label: string }> = [];
    const seen = new Set<string>();
    const pushMixin = (file: string, name: string, isPublic?: boolean) => {
      const key = `${file}::${name}`;
      if (seen.has(key)) return;
      seen.add(key);
      entries.push({ file, name, label: isPublic ? name : `${name} (local)` });
    };
    for (const sm of pcInterface?.styleMixins ?? []) {
      pushMixin(sm.file, sm.name, sm.isPublic);
    }
    for (const sl of storePcProjectIndex?.styleLibraries ?? []) {
      for (const sName of sl.styles ?? []) {
        pushMixin(sl.path, sName, true);
      }
    }
    if (entries.length === 0) return [];
    return [
      {
        id: 'pc-styles',
        title: 'Styles',
        items: entries.map((e) => ({
          id: `${e.file}::${e.name}`,
          label: e.label,
          active:
            selectedStyleMixin?.file === e.file && selectedStyleMixin?.name === e.name,
        })),
        onSelect: (item) => {
          const hit = entries.find((e) => `${e.file}::${e.name}` === item.id);
          if (!hit) return;
          studio.contexts.stage.in.styleMixinSelected({
            mixin: { file: hit.file, name: hit.name, activeVariant: null },
          });
        },
      },
    ];
  }, [pcInterface?.styleMixins, storePcProjectIndex?.styleLibraries, selectedStyleMixin, studio]);

  const activeDocVariants = useStageSlice((v) => v.activeDocVariants);
  const mountedArtifacts = useStageSlice((v) => v.mountedArtifacts);
  const runtimeLayers = useStageSlice((v) => v.runtimeLayers);
  const stageRects = useStageSlice((v) => v.rects);
  const pcTree = useSessionSlice((v) => v.pcTree);
  const scopeStack = useSelectionView((v) => v.scopeStack);

  const engineScenes = useMemo(
    () =>
      (playtest?.variants ?? []).filter(
        (v) =>
          v.lifecycle !== 'ephemeral' &&
          v.kind !== 'flag' &&
          !v.group &&
          v.lifecycle !== 'saved',
      ),
    [playtest?.variants],
  );

  const activeTargetForPalette = project?.targetId ?? pcTree?.target ?? null;
  const activeTargetCaps = activeTargetForPalette
    ? props.engineRegistry?.get(activeTargetForPalette)?.capabilities
    : undefined;
  const hiddenLayerTags = activeTargetCaps?.hiddenLayerTags;

  // Framer-grade split AST projection:
  // - `Layers` tab puts Canvases at indent 0 (unwrapping Book/Skin), active Canvas expanded
  // - `Components` tab lists reusable component definitions with usage/slot badges & drill-in
  const split = useMemo(() => {
    const markMultiSelected = (
      layers: ReturnType<typeof mergeRuntimeVirtualLayers> | null,
    ): ReturnType<typeof mergeRuntimeVirtualLayers> | null => {
      if (!layers || selectedEntityIds.length <= 1) return layers;
      const selSet = new Set(selectedEntityIds);
      return layers.map((l) => {
        const isMulti =
          selSet.has(l.id) ||
          Boolean(l.virtId && selSet.has(l.virtId)) ||
          Boolean(l.sourceId && selSet.has(l.sourceId));
        return isMulti && !l.selected ? { ...l, selected: true } : l;
      });
    };
    if (pcTree && pcTree.nodes.length > 0) {
      const base = splitPcLayerTree(pcTree, pcInterface, {
        entities,
        selectedEntityId,
        focusedEntityId,
        activeSceneIndex,
        mountedArtifacts,
      });
      return {
        ...base,
        canvasLayers: markMultiSelected(
          mergeRuntimeVirtualLayers(
            base.canvasLayers,
            runtimeLayers,
            selectedEntityId,
            hiddenLayerTags,
          ),
        ),
      };
    }
    const fallbackBase = buildFallbackSceneLayers(entities, engineScenes, activeSceneIndex);
    const fallback = fallbackBase
      ? mergeRuntimeVirtualLayers(fallbackBase, runtimeLayers, selectedEntityId, hiddenLayerTags)
      : runtimeLayers.length > 0
        ? mergeRuntimeVirtualLayers([], runtimeLayers, selectedEntityId, hiddenLayerTags)
        : null;
    return {
      canvasLayers: markMultiSelected(fallback),
      components: [],
      defaultCollapsedIds: [],
      canvases: [],
    };
  }, [
    pcTree,
    pcInterface,
    entities,
    selectedEntityId,
    selectedEntityIds,
    focusedEntityId,
    activeSceneIndex,
    engineScenes,
    mountedArtifacts,
    runtimeLayers,
    hiddenLayerTags,
  ]);

  const acceptsChildTargets = useMemo(
    () =>
      activeTargetCaps?.supportsChildMounts
        ? activeTargetCaps.composition?.acceptsChildTargets?.length
          ? activeTargetCaps.composition.acceptsChildTargets
          : props.engineRegistry
              ?.capabilities()
              .filter(
                (c) =>
                  c.targetId !== activeTargetForPalette && Boolean(c.composition?.mountable),
              )
              .map((c) => c.targetId)
        : undefined,
    [activeTargetCaps, activeTargetForPalette, props.engineRegistry],
  );

  const availableComponents = useMemo(
    () => listAvailableComponents(pcTree, pcInterface, acceptsChildTargets),
    [pcTree, pcInterface, acceptsChildTargets],
  );

  const revealedLayerId = useSessionSlice((v) => {
    const t = v.activeBeacon?.stop.target;
    return t?.kind === 'layer' ? t.id : null;
  });

  const filesNavGroupRef = useRef<MachineGroup | null>(null);
  const createFilesNavRuntime = useCallback(() => {
    const group = createMachineGroup();
    const ctx = createFilesNavContext({ pure: filesNavPure, group });
    filesNavGroupRef.current = group;
    return {
      ctx,
      dispose: () => {
        if (filesNavGroupRef.current === group) filesNavGroupRef.current = null;
        group.dispose();
      },
    };
  }, []);
  const filesNavHandlersRef = useRef({
    onSelectPcPage: props.onSelectPcPage,
    onCreatePcPage: props.onCreatePcPage,
    onPcRefactor: props.onPcRefactor,
    activePath: effectiveActivePcPath,
    studio,
  });
  filesNavHandlersRef.current = {
    onSelectPcPage: props.onSelectPcPage,
    onCreatePcPage: props.onCreatePcPage,
    onPcRefactor: props.onPcRefactor,
    activePath: effectiveActivePcPath,
    studio,
  };
  const seenFocusSearchNonceRef = useRef(props.focusFilesSearchNonce ?? 0);
  const onSyncFilesNav = useCallback(
    (ctx: FilesNavContextHandle) => {
      ctx.in.synced({
        entries: effectivePcPages ?? [],
        activePath: effectiveActivePcPath ?? null,
        symbols: effectivePcSearchSymbols,
        embedded: true,
        canCreate: Boolean(props.onCreatePcPage),
        canRename: Boolean(props.onPcRefactor),
        canDelete: Boolean(props.onPcRefactor),
      });
      const nextNonce = props.focusFilesSearchNonce ?? 0;
      if (nextNonce !== seenFocusSearchNonceRef.current) {
        seenFocusSearchNonceRef.current = nextNonce;
        if (nextNonce > 0) ctx.in.focusSearchRequested();
      }
    },
    [
      effectiveActivePcPath,
      effectivePcPages,
      effectivePcSearchSymbols,
      props.focusFilesSearchNonce,
      props.onCreatePcPage,
      props.onPcRefactor,
    ],
  );
  const onConnectFilesNav = useCallback((ctx: FilesNavContextHandle) => {
    const group = filesNavGroupRef.current;
    if (!group) return;
    let alive = true;
    const unsub = group.bus.subscribe((fact, payload) => {
      const h = filesNavHandlersRef.current;
      if (fact === 'filesNav/fnFileSelected') {
        const path = String(payload.emitPath ?? '');
        if (path) h.onSelectPcPage?.(path);
      } else if (fact === 'filesNav/fnSearchSelected') {
        const path = String(payload.emitPath ?? '');
        const focusComponent = (payload.emitFocusComponent as string | null) ?? undefined;
        const mixinName = (payload.emitMixinName as string | null) ?? undefined;
        if (mixinName && path) {
          h.studio.contexts.stage.in.styleMixinSelected({
            mixin: { file: path, name: mixinName, activeVariant: null },
          });
          h.studio.contexts.studioShell.in.rightTabSelected({ tab: 'design' });
        } else if (path) {
          h.onSelectPcPage?.(path, focusComponent);
        }
      } else if (fact === 'filesNav/fnFileCreated') {
        const path = String(payload.emitPath ?? '');
        if (path) h.onCreatePcPage?.(path);
      } else if (fact === 'filesNav/fnRenameRequested' && h.onPcRefactor) {
        const fromFile = String(payload.emitPath ?? '');
        const toFile = String(payload.emitTargetPath ?? '');
        if (!fromFile || !toFile) return;
        void (async () => {
          const preview = await h.onPcRefactor!(
            { op: 'renameFile', fromFile, toFile },
            { dryRun: true },
          );
          if (!alive) return;
          if (
            preview &&
            ((preview.impact?.sites?.length ?? 0) > 0 ||
              (preview.changedFiles?.length ?? 0) > 1 ||
              preview.error)
          ) {
            ctx.in.refactorPreviewResolved({
              kind: 'rename',
              fromFile,
              toFile,
              impactCount: preview.impact?.sites?.length ?? 0,
              affectedFiles: preview.changedFiles?.length ?? 0,
              error: preview.error ?? null,
            });
            return;
          }
          const res = await h.onPcRefactor!({ op: 'renameFile', fromFile, toFile });
          if (alive && res?.ok && h.activePath === fromFile) {
            h.onSelectPcPage?.(toFile);
          }
        })();
      } else if (fact === 'filesNav/fnDeleteRequested' && h.onPcRefactor) {
        const file = String(payload.emitPath ?? '');
        if (!file) return;
        void (async () => {
          const preview = await h.onPcRefactor!(
            { op: 'deleteFile', file, policy: 'detachAndInline' },
            { dryRun: true },
          );
          if (!alive) return;
          if (preview && ((preview.impact?.sites?.length ?? 0) > 0 || preview.error)) {
            ctx.in.refactorPreviewResolved({
              kind: 'delete',
              fromFile: file,
              toFile: '',
              impactCount: preview.impact?.sites?.length ?? 0,
              affectedFiles: preview.changedFiles?.length ?? 0,
              error: preview.error ?? null,
            });
            return;
          }
          await h.onPcRefactor!({ op: 'deleteFile', file, policy: 'refuseIfUsed' });
        })();
      } else if (fact === 'filesNav/fnRefactorConfirmed' && h.onPcRefactor) {
        const kind = payload.emitRefactorKind as 'rename' | 'delete';
        const fromFile = String(payload.emitPath ?? '');
        const toFile = String(payload.emitTargetPath ?? '');
        const policy = (payload.emitDeletePolicy as LeftFileDeletePolicy) ?? 'detachAndInline';
        void (async () => {
          if (kind === 'rename' && fromFile && toFile) {
            const res = await h.onPcRefactor!({ op: 'renameFile', fromFile, toFile });
            if (alive && res?.ok && h.activePath === fromFile) {
              h.onSelectPcPage?.(toFile);
            }
          } else if (kind === 'delete' && fromFile) {
            await h.onPcRefactor!({ op: 'deleteFile', file: fromFile, policy });
          }
        })();
      }
    });
    return () => {
      alive = false;
      unsub();
    };
  }, []);

  // In full Interactive Preview Mode, hide the Left sidebar completely (including reveal pills)
  if (!project || previewMode) return null;

  const backHome =
    props.onBackHome ??
    (props.hideHome ? undefined : () => studio.actions.goHome());

  const activeTargetId = project.targetId ?? pcTree?.target ?? null;
  const activeCaps = activeTargetId
    ? props.engineRegistry?.get(activeTargetId)?.capabilities ?? null
    : null;
  const defaultRootTag = activeCaps?.defaultElementTag ?? 'div';

  const mutate = props.onPcLayerMutate;
  const activeLayerScope = scopeStack.length > 1 ? scopeStack[scopeStack.length - 1]! : null;
  // Component insertion resolves a real host ELEMENT (component rows → render root, never
  // `comp.id`; text/void leaves → nearest container) and commits one undoable, auto-selected batch.
  const insertComponentVia = (
    componentName: string,
    componentFile: string | undefined,
    placement: DropPlacement | null,
    targetParentId?: string,
  ) => {
    if (!mutate || activeLayerScope?.readOnly) return;
    const pcPath = pcTree?.entry ?? effectiveActivePcPath;
    const plan = planComponentDropOps({
      tree: pcTree,
      source: { name: componentName, target: activeTargetId ?? '' },
      placement,
      crossMount: false,
      insertPlan: resolveComponentInsertPlan(componentName, pcInterface, pcPath, componentFile),
      candidateIds: [targetParentId, selectedEntityId],
      sceneIndex: activeSceneIndex,
      editableFile: activeLayerScope?.sourceFile ?? pcPath,
      scopeRootId:
        activeLayerScope?.kind === 'component'
          ? (activeLayerScope.componentVirtId ?? activeLayerScope.componentSourceId ?? null)
          : null,
    });
    if (!plan) {
      studio.actions.insertPcComponent(componentName);
      return;
    }
    mutate(plan.ops, `Insert ${componentName}`, { select: plan.select });
  };
  const layerActions: LeftLayerTreeActions = {
    availableComponents,
    activeSceneIndex,
    onSelectSceneIndex: (sceneIndex) => studio.actions.tapScene(sceneIndex),
    onPreviewCanvas: (sceneIndex) => {
      studio.actions.tapScene(sceneIndex);
      studio.actions.togglePreview(true);
    },
    onCenterInCanvas: (nodeId) => {
      const runtimeId = findRuntimeIdForPcNode(pcTree, nodeId) ?? nodeId;
      const box = stageRects[runtimeId] ?? stageRects[nodeId];
      if (box) {
        studio.actions.centerBox(box, false);
      } else {
        studio.actions.focusTarget({ targetId: runtimeId, select: true });
      }
    },
    onGoToMainComponent: (componentSourceId, componentName, componentFile) => {
      enterComponentWorkshop({
        componentName,
        componentSourceId,
        componentFile,
        returnEntityId: selectedEntityId,
        activePcPath: effectiveActivePcPath,
        pcTree,
        pcInterface,
        entityRows: entities,
        project,
        stageRects,
        studio,
        onSelectPcPage: props.onSelectPcPage,
        fallbackSelectEntity: true,
      });
    },
    ...(mutate
      ? {
          onCreateComponent: (name, rootTag) =>
            mutate(
              {
                op: 'createComponent',
                name,
                isPublic: true,
                rootTag: rootTag ?? defaultRootTag,
              },
              `Create component ${name}`,
            ),
          onConvertToComponent: (nodeId, name) =>
            mutate(
              { op: 'convertToComponent', elementId: nodeId, name },
              `Create component ${name}`,
            ),
          onDetachInstance: (instanceId) =>
            mutate({ op: 'detachInstance', instanceId }, 'Detach instance'),
          onConvertToSlot: (nodeId, name) =>
            mutate(
              { op: 'convertToSlot', elementId: nodeId, name },
              `Convert to slot ${name}`,
            ),
          onUnwrapSlot: (slotId) =>
            mutate({ op: 'unwrapSlot', slotId }, 'Unwrap slot'),
          onAddSlot: (parentId, name) =>
            mutate({ op: 'addSlot', parentId, name }, `Add slot ${name}`),
          onInsertIntoSlot: (instanceId, slotName, componentName, componentFile) =>
            insertComponentVia(componentName, componentFile, {
              kind: 'inside',
              slot: slotName,
              owner: { targetId: '', surfaceId: 'main', mountPath: [], runtimeId: instanceId, sourceId: instanceId },
            }),
          onInsertComponent: (componentName, targetParentId, componentFile) =>
            insertComponentVia(componentName, componentFile, null, targetParentId),
          onInsertElement: (tag, targetParentId) => {
            // `targetParentId` is a Layers row `sourceId` (a component row's is `comp.id`, which
            // `insertChildElement` cannot target) and is absent for text rows, so resolve the
            // real parent ELEMENT from the selection via the shared insert planner.
            const activeScope =
              scopeStack.length > 1 ? scopeStack[scopeStack.length - 1]! : null;
            if (activeScope?.readOnly) return;
            const plan = planLayerElementInsert({
              tree: pcTree,
              tag: activeCaps?.defaultElementTag ?? tag,
              candidateIds: [targetParentId, selectedEntityId],
              sceneIndex: activeSceneIndex,
              editableFile: activeScope?.sourceFile ?? pcTree?.entry ?? effectiveActivePcPath,
              scopeRootId:
                activeScope?.kind === 'component'
                  ? (activeScope.componentVirtId ?? activeScope.componentSourceId ?? null)
                  : null,
            });
            if (!plan) return;
            mutate(plan.ops, plan.label, { select: plan.select });
          },
          onMoveLayerNode: (nodeId, targetId, position) =>
            mutate(
              { op: 'moveNode', nodeId, targetId, position },
              `Move layer ${position}`,
            ),
          onRenameLayerNode: (nodeId, name) => {
            const compNode = pcTree?.nodes.find(
              (n) => n.kind === 'component' && (n.sourceId === nodeId || n.virtId === nodeId),
            );
            const activeFile = pcTree?.entry ?? effectiveActivePcPath;
            if (compNode && activeFile && props.onPcRefactor && compNode.label !== name) {
              void props.onPcRefactor({
                op: 'renameComponent',
                file: activeFile,
                oldName: compNode.label,
                newName: name,
              });
              return;
            }
            mutate({ op: 'renameNode', nodeId, name }, `Rename to ${name}`);
          },
          onDuplicateLayerNode: (nodeId) =>
            mutate({ op: 'duplicateNode', nodeId }, 'Duplicate layer'),
          onDeleteLayerNode: (nodeId) =>
            mutate({ op: 'deleteNode', nodeId }, 'Delete layer'),
        }
      : {}),
  };

  return (
    <LeftEntitiesPanel
      open={open}
      width={width}
      onResize={(nextWidth) =>
        studio.contexts.studioShell.in.panelResized({ side: 'left', width: nextWidth })
      }
      projectTitle={project.title}
      focusedEntityName={focused?.name ?? null}
      entities={entities}
      astLayers={split.canvasLayers}
      componentDefinitions={split.components}
      activeComponentId={
        activeCompScope?.componentSourceId ??
        activeCompScope?.componentVirtId ??
        activeCompScope?.componentName ??
        null
      }
      onExitComponentIsolation={() => studio.contexts.selection.in.scopePopped()}
      revealedLayerId={revealedLayerId}
      previewProvider={props.previewProvider}
      previewRevision={effectivePreviewRevision}
      previewEnvironmentKey={activeDocVariants.length > 0 ? activeDocVariants.join(' ') : 'dark'}
      onComponentDragStart={props.onComponentDragStart}
      onComponentDragEnd={props.onComponentDragEnd}
      defaultCollapsedIds={split.defaultCollapsedIds}
      layerActions={layerActions}
      engines={props.engines}
      activeEngineId={props.activeEngineId}
      onSelectEngine={props.onSelectEngine}
      pcPages={effectivePcPages}
      filesNavigatorSlot={
        <MetalMount
          mount={mountFilesNavPanel}
          createRuntime={createFilesNavRuntime}
          onSync={onSyncFilesNav}
          onConnect={onConnectFilesNav}
        />
      }
      activePcPagePath={effectiveActivePcPath}
      pcSearchSymbols={effectivePcSearchSymbols}
      sections={styleSections.length > 0 ? styleSections : undefined}
      onSelectPcPage={props.onSelectPcPage}
      onSelectStyleMixin={(mixin) =>
        studio.contexts.stage.in.styleMixinSelected({
          mixin: mixin ? { file: mixin.file, name: mixin.name, activeVariant: null } : null,
        })
      }
      onCreatePcPage={props.onCreatePcPage}
      onPreviewRenamePcPage={
        props.onPcRefactor
          ? async (fromFile, toFile): Promise<LeftFileRefactorPreview | null> => {
              const res = await props.onPcRefactor!(
                { op: 'renameFile', fromFile, toFile },
                { dryRun: true },
              );
              if (!res) return null;
              return {
                impactCount: res.impact?.sites?.length ?? 0,
                affectedFiles: res.changedFiles?.length ?? 0,
                error: res.error,
              };
            }
          : undefined
      }
      onRenamePcPage={
        props.onPcRefactor
          ? async (fromFile, toFile) => {
              const res = await props.onPcRefactor!({ op: 'renameFile', fromFile, toFile });
              if (res?.ok && effectiveActivePcPath === fromFile) {
                props.onSelectPcPage?.(toFile);
              }
            }
          : undefined
      }
      onPreviewDeletePcPage={
        props.onPcRefactor
          ? async (file): Promise<LeftFileRefactorPreview | null> => {
              const res = await props.onPcRefactor!(
                { op: 'deleteFile', file, policy: 'detachAndInline' },
                { dryRun: true },
              );
              if (!res) return null;
              return {
                impactCount: res.impact?.sites?.length ?? 0,
                affectedFiles: res.changedFiles?.length ?? 0,
                error: res.error,
              };
            }
          : undefined
      }
      onDeletePcPage={
        props.onPcRefactor
          ? async (file, policy: LeftFileDeletePolicy) => {
              await props.onPcRefactor!({ op: 'deleteFile', file, policy });
            }
          : undefined
      }
      canvases={canvases}
      activeCanvasId={activeCanvasId}
      onAddCanvas={() => studio.actions.addCanvas()}
      onDuplicateCanvas={(canvasId) => studio.actions.duplicateCanvas(canvasId)}
      onSelectCanvas={(canvasId) => studio.actions.selectCanvas(canvasId)}
      onRemoveCanvas={(canvasId) => studio.actions.removeCanvas(canvasId)}
      onToggleCanvasLayer={(canvasId, layerId) =>
        studio.actions.toggleCanvasLayer(canvasId, layerId)
      }
      onActivateCanvasLayer={(canvasId, layerId) =>
        studio.actions.activateCanvasLayer(canvasId, layerId)
      }
      onToggleOpen={() => studio.contexts.studioShell.in.panelToggled({ side: 'left' })}
      onOpenQuickFind={props.onOpenQuickFind}
      onBackHome={backHome}
      onExitFocus={() => studio.contexts.selection.in.entityFocusExited()}
      onSelectEntity={(entityId, opts) => {
        const mode = opts?.additive ? 'toggle' : 'replace';
        const parsedMountChild = parseMountedChildLayerId(entityId);
        if (parsedMountChild) {
          const mountNode = resolvePcNodeByRuntimeId(pcTree, parsedMountChild.mountVirtId);
          const compName = mountNode?.componentRef ?? mountNode?.tagType ?? null;
          const matchedArt = findMountedArtifactEntry(mountedArtifacts, compName)?.[1] ?? null;
          const layerRow = split.canvasLayers?.find((l) => l.id === entityId) ?? null;
          // Select the exact scoped row (`<mount>::scene:N:hold:her`), not the bare runtime id,
          // so repeated runtime ids across scenes/mounts never alias. The engine still gets
          // `runtimeId`/`mountPath` via the ref.
          studio.actions.selectEntity(entityId, {
            ref: {
              targetId: matchedArt?.targetId ?? 'unknown',
              surfaceId: 'main',
              mountPath: [parsedMountChild.mountVirtId],
              runtimeId: parsedMountChild.childRuntimeId,
              virtId: entityId,
              sourceId: layerRow?.sourceId ?? parsedMountChild.childRuntimeId,
            },
            mode,
          });
          return;
        }
        studio.actions.selectEntity(entityId, { mode });
      }}
      onDeselectEntity={() => studio.actions.selectEntity(null)}
      onHoverEntity={(entityId) => studio.contexts.selection.in.entityHovered({ entityId })}
      onToggleFocus={(entityId) =>
        studio.contexts.selection.in.entityFocusToggled({ entityId, preserveSelection: false })
      }
      onToggleVisibility={(entityId) => studio.actions.toggleEntityVisibility(entityId)}
      onDeleteEntity={(entityId) => studio.actions.deleteEntity(entityId)}
    />
  );
}
