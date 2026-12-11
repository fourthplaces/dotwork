import { useMemo } from 'react';
import type {
  ComponentPreviewProvider,
  DropSource,
  RenderEngineRegistry,
} from '@dotwork/stage-protocol';
import {
  IconButton,
  IconHome,
  IconPanelLeft,
  LeftEntitiesPanel,
  type LeftEngineOption,
  type LeftFileDeletePolicy,
  type LeftFileRefactorPreview,
  type LeftLayerTreeActions,
  type LeftPcPageEntry,
  type LeftPcSearchSymbol,
  type LeftSidebarSection,
} from '@dotwork/ui';
import { useDotwork, useSend } from '../app/hooks.ts';
import { enterComponentWorkshop } from '../app/componentWorkshop.ts';
import {
  selectActiveComponentScope,
  selectActiveProject,
  selectEntityRows,
  selectFocusedEntity,
} from '../app/selectors.ts';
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
import type { PcMutationOp, PcRefactorResult } from '../session/types.ts';

function nextElementId(prefix: string): string {
  return `${prefix}-${Math.random().toString(36).slice(2, 8)}`;
}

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
  onPcLayerMutate?: (op: PcMutationOp | PcMutationOp[], label?: string) => void;
  onPcRefactor?: (
    op: Record<string, unknown>,
    options?: { dryRun?: boolean },
  ) => Promise<PcRefactorResult | null>;
  pcPages?: LeftPcPageEntry[];
  activePcPagePath?: string | null;
  pcSearchSymbols?: LeftPcSearchSymbol[];
  focusFilesSearchNonce?: number;
  onSelectPcPage?: (path: string, focusComponent?: string, focusNodeId?: string) => void;
  onCreatePcPage?: (relPath: string) => void;
  onOpenQuickFind?: () => void;
};

/**
 * Outer visibility gate: when the Left panel is collapsed or in Preview mode, subscribes to ZERO
 * `pcTree`, `entities`, `stage.rects`, or `runtimeLayers` slices and skips `splitPcLayerTree`.
 */
export function LeftPanel(props: LeftPanelProps = {}) {
  const send = useSend();
  const hasProject = useDotwork((s) => Boolean(selectActiveProject(s)));
  const open = useDotwork((s) => s.workspace.leftPanelOpen);
  const previewMode = useDotwork((s) => s.workspace.previewMode);

  if (!hasProject || previewMode) return null;

  if (!open) {
    const backHome =
      props.onBackHome ??
      (props.hideHome ? undefined : () => send({ type: 'ui/homePressed' }));
    return (
      <div className="dw-panel-reveal dw-panel-reveal--left">
        {backHome ? (
          <IconButton title="Home" onClick={backHome}>
            <IconHome />
          </IconButton>
        ) : null}
        <IconButton
          title="Show layers (⌘[)"
          onClick={() => send({ type: 'ui/panelToggled', side: 'left' })}
        >
          <IconPanelLeft />
        </IconButton>
      </div>
    );
  }

  return <LeftPanelOpen {...props} />;
}

function LeftPanelOpen(props: LeftPanelProps) {
  const send = useSend();
  const project = useDotwork(selectActiveProject);
  const activeCompScope = useDotwork(selectActiveComponentScope);
  const open = true;
  const width = useDotwork((s) => s.workspace.leftPanelWidth);
  const previewMode = false;
  const entities = useDotwork(selectEntityRows);
  const focused = useDotwork(selectFocusedEntity);
  const selectedEntityId = useDotwork((s) => s.selection.entityId);
  const selectedEntityIds = useDotwork((s) => s.selection.entityIds);
  const focusedEntityId = useDotwork((s) => s.selection.focusedEntityId);
  const activeSceneIndex = useDotwork((s) => s.stage.sceneIndex);
  const canvases = useDotwork((s) => s.stage.canvases);
  const activeCanvasId = useDotwork((s) => s.stage.activeCanvasId);
  const playtest = useDotwork((s) => s.stage.playtest);
  const pcInterface = useDotwork((s) => s.stage.pcInterface);
  const selectedStyleMixin = useDotwork((s) => s.stage.selectedStyleMixin);
  const storePcPages = useDotwork((s) => s.session.pcPages);
  const storeActivePcPath = useDotwork((s) => s.session.activePcPath);
  const storePcProjectIndex = useDotwork((s) => s.session.pcProjectIndex);
  const storePreviewRevision = useDotwork((s) => s.session.previewRevision);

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
          send({ type: 'ui/styleMixinSelected', mixin: { file: hit.file, name: hit.name } });
        },
      },
    ];
  }, [pcInterface?.styleMixins, storePcProjectIndex?.styleLibraries, selectedStyleMixin, send]);

  const activeDocVariants = useDotwork((s) => s.stage.activeDocVariants);
  const mountedArtifacts = useDotwork((s) => s.stage.mountedArtifacts);
  const runtimeLayers = useDotwork((s) => s.stage.runtimeLayers);
  const stageRects = useDotwork((s) => s.stage.rects);
  const pcTree = useDotwork((s) => s.session.pcTree);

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

  const revealedLayerId = useDotwork((s) => {
    const t = s.session.activeBeacon?.stop.target;
    return t?.kind === 'layer' ? t.id : null;
  });

  // In full Interactive Preview Mode, hide the Left sidebar completely (including reveal pills)
  if (!project || previewMode) return null;

  const backHome =
    props.onBackHome ??
    (props.hideHome ? undefined : () => send({ type: 'ui/homePressed' }));

  const activeTargetId = project.targetId ?? pcTree?.target ?? null;
  const activeCaps = activeTargetId
    ? props.engineRegistry?.get(activeTargetId)?.capabilities ?? null
    : null;
  const defaultRootTag = activeCaps?.defaultElementTag ?? 'div';

  const mutate = props.onPcLayerMutate;
  const layerActions: LeftLayerTreeActions = {
    availableComponents,
    activeSceneIndex,
    onSelectSceneIndex: (sceneIndex) => send({ type: 'ui/sceneTapped', sceneIndex }),
    onPreviewCanvas: (sceneIndex) => {
      send({ type: 'ui/sceneTapped', sceneIndex });
      send({ type: 'ui/previewToggled', active: true });
    },
    onCenterInCanvas: (nodeId) => {
      const runtimeId = findRuntimeIdForPcNode(pcTree, nodeId) ?? nodeId;
      const box = stageRects[runtimeId] ?? stageRects[nodeId];
      if (box) {
        send({ type: 'ui/canvasCenterBox', box, fitZoom: false });
      } else {
        send({ type: 'canvas/targetFocused', targetId: runtimeId, select: true });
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
        send,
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
          onInsertIntoSlot: (instanceId, slotName, componentName, componentFile) => {
            const plan = resolveComponentInsertPlan(
              componentName,
              pcInterface,
              pcTree?.entry ?? effectiveActivePcPath,
              componentFile,
            );
            const ops: PcMutationOp[] = [];
            if (plan.ensureImport) ops.push(plan.ensureImport);
            ops.push({
              op: 'insertIntoSlot',
              instanceId,
              slotName,
              element: {
                id: nextElementId(componentName.toLowerCase()),
                ...(plan.namespace ? { namespace: plan.namespace } : {}),
                tag: plan.tag,
                name: null,
                args: [],
                styles: [],
                overrides: [],
                children: [],
              },
            });
            mutate(ops, `Insert ${componentName} into ${slotName}`);
          },
          onInsertComponent: (componentName, targetParentId, componentFile) => {
            const plan = resolveComponentInsertPlan(
              componentName,
              pcInterface,
              pcTree?.entry ?? effectiveActivePcPath,
              componentFile,
            );
            const fallbackParentId =
              targetParentId ??
              split.canvasLayers?.find((l) => l.kind === 'component' && Boolean(l.sourceId))
                ?.sourceId ??
              pcTree?.nodes?.[0]?.sourceId ??
              undefined;
            if (fallbackParentId) {
              const ops: PcMutationOp[] = [];
              if (plan.ensureImport) ops.push(plan.ensureImport);
              ops.push({
                op: 'insertChildElement',
                parentId: fallbackParentId,
                element: {
                  id: nextElementId(componentName.toLowerCase()),
                  ...(plan.namespace ? { namespace: plan.namespace } : {}),
                  tag: plan.tag,
                  name: null,
                  args: [],
                  styles: [],
                  overrides: [],
                  children: [],
                },
              });
              mutate(ops, `Insert ${componentName}`);
            } else {
              send({ type: 'ui/pcComponentInserted', componentName });
            }
          },
          onInsertElement: (tag, targetParentId) => {
            const resolvedTag = activeCaps?.defaultElementTag ?? tag;
            const parent =
              targetParentId ??
              split.canvasLayers?.find(
                (l) =>
                  l.kind === 'scene' &&
                  l.sceneIndex === activeSceneIndex &&
                  Boolean(l.sourceId),
              )?.sourceId ??
              split.canvasLayers?.find((l) => l.kind === 'component' && Boolean(l.sourceId))
                ?.sourceId;
            if (!parent) return;
            mutate(
              {
                op: 'insertChildElement',
                parentId: parent,
                element: {
                  id: nextElementId(resolvedTag.toLowerCase()),
                  tag: resolvedTag,
                  name: resolvedTag === 'Entity' ? 'layer' : null,
                  args: [],
                  styles: [],
                  overrides: [],
                  children: [],
                },
              },
              `Add ${resolvedTag}`,
            );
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
      onResize={(nextWidth) => send({ type: 'ui/panelResized', side: 'left', width: nextWidth })}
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
      onExitComponentIsolation={() => send({ type: 'ui/scopePopped' })}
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
      activePcPagePath={effectiveActivePcPath}
      pcSearchSymbols={effectivePcSearchSymbols}
      sections={styleSections.length > 0 ? styleSections : undefined}
      focusFilesSearchNonce={props.focusFilesSearchNonce}
      onSelectPcPage={props.onSelectPcPage}
      onSelectStyleMixin={(mixin) => send({ type: 'ui/styleMixinSelected', mixin })}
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
      onAddCanvas={() => send({ type: 'ui/canvasAdded' })}
      onDuplicateCanvas={(canvasId) => send({ type: 'ui/canvasDuplicated', canvasId })}
      onSelectCanvas={(canvasId) => send({ type: 'ui/canvasSelected', canvasId })}
      onRemoveCanvas={(canvasId) => send({ type: 'ui/canvasRemoved', canvasId })}
      onToggleCanvasLayer={(canvasId, layerId) =>
        send({ type: 'ui/canvasLayerToggled', canvasId, layerId })
      }
      onActivateCanvasLayer={(canvasId, layerId) =>
        send({ type: 'ui/canvasLayerActivated', canvasId, layerId })
      }
      onToggleOpen={() => send({ type: 'ui/panelToggled', side: 'left' })}
      onOpenQuickFind={props.onOpenQuickFind}
      onBackHome={backHome}
      onExitFocus={() => send({ type: 'ui/entityFocusExited' })}
      onSelectEntity={(entityId, opts) => {
        const mode = opts?.additive ? 'toggle' : 'replace';
        const parsedMountChild = parseMountedChildLayerId(entityId);
        if (parsedMountChild) {
          const mountNode = resolvePcNodeByRuntimeId(pcTree, parsedMountChild.mountVirtId);
          const compName = mountNode?.componentRef ?? mountNode?.tagType ?? null;
          const matchedArt = findMountedArtifactEntry(mountedArtifacts, compName)?.[1] ?? null;
          const layerRow = split.canvasLayers?.find((l) => l.id === entityId) ?? null;
          send({
            type: 'ui/entitySelected',
            entityId: parsedMountChild.childRuntimeId,
            ref: {
              targetId: matchedArt?.targetId ?? 'unknown',
              surfaceId: 'main',
              mountPath: [parsedMountChild.mountVirtId],
              runtimeId: parsedMountChild.childRuntimeId,
              sourceId: layerRow?.sourceId ?? parsedMountChild.childRuntimeId,
            },
            mode,
          });
          return;
        }
        send({ type: 'ui/entitySelected', entityId, mode });
      }}
      onDeselectEntity={() => send({ type: 'ui/entitySelected', entityId: null })}
      onHoverEntity={(entityId) => send({ type: 'ui/entityHovered', entityId })}
      onToggleFocus={(entityId) => send({ type: 'ui/entityFocusToggled', entityId })}
      onToggleVisibility={(entityId) => send({ type: 'ui/entityVisibilityToggled', entityId })}
      onDeleteEntity={(entityId) => send({ type: 'ui/entityDeleted', entityId })}
    />
  );
}
