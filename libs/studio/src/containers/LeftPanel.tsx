import { useMemo } from 'react';
import {
  LeftEntitiesPanel,
  type LeftEngineOption,
  type LeftLayerTreeActions,
} from '@dotwork/ui';
import { useDotwork, useSend } from '../app/hooks.ts';
import {
  selectActiveProject,
  selectEntityRows,
  selectFocusedEntity,
} from '../app/selectors.ts';
import {
  buildFallbackSceneLayers,
  listAvailableComponents,
  splitPcLayerTree,
} from '../session/pcLayerTree.ts';
import type { PcMutationOp } from '../session/types.ts';

function nextElementId(prefix: string): string {
  return `${prefix}-${Math.random().toString(36).slice(2, 8)}`;
}

export function LeftPanel(
  props: {
    onBackHome?: () => void;
    hideHome?: boolean;
    engines?: LeftEngineOption[];
    activeEngineId?: string | null;
    onSelectEngine?: (engineId: string) => void;
    onPcLayerMutate?: (op: PcMutationOp, label?: string) => void;
  } = {},
) {
  const send = useSend();
  const project = useDotwork(selectActiveProject);
  const open = useDotwork((s) => s.workspace.leftPanelOpen);
  const previewMode = useDotwork((s) => s.workspace.previewMode);
  const entities = useDotwork(selectEntityRows);
  const focused = useDotwork(selectFocusedEntity);
  const selectedEntityId = useDotwork((s) => s.selection.entityId);
  const focusedEntityId = useDotwork((s) => s.selection.focusedEntityId);
  const activeSceneIndex = useDotwork((s) => s.stage.sceneIndex);
  const canvases = useDotwork((s) => s.stage.canvases);
  const activeCanvasId = useDotwork((s) => s.stage.activeCanvasId);
  const playtest = useDotwork((s) => s.stage.playtest);
  const pcInterface = useDotwork((s) => s.stage.pcInterface);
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

  // Framer-grade split AST projection:
  // - `Layers` tab puts Canvases at indent 0 (unwrapping Book/Skin), active Canvas expanded
  // - `Components` tab lists reusable component definitions with usage/slot badges & drill-in
  const split = useMemo(() => {
    if (pcTree && pcTree.nodes.length > 0) {
      return splitPcLayerTree(pcTree, pcInterface, {
        entities,
        selectedEntityId,
        focusedEntityId,
        activeSceneIndex,
      });
    }
    const fallback = buildFallbackSceneLayers(entities, engineScenes, activeSceneIndex);
    return {
      canvasLayers: fallback,
      components: [],
      defaultCollapsedIds: [],
      canvases: [],
    };
  }, [pcTree, pcInterface, entities, selectedEntityId, focusedEntityId, activeSceneIndex, engineScenes]);

  const availableComponents = useMemo(
    () => listAvailableComponents(pcTree, pcInterface),
    [pcTree, pcInterface],
  );

  // In full Interactive Preview Mode, hide the Left sidebar completely (including reveal pills)
  if (!project || previewMode) return null;

  const backHome =
    props.onBackHome ??
    (props.hideHome ? undefined : () => send({ type: 'ui/homePressed' }));

  const defaultRootTag =
    pcTree?.target === 'html'
      ? 'div'
      : pcTree?.target?.includes('skin')
        ? 'Layer'
        : 'Entity';

  const mutate = props.onPcLayerMutate;
  const layerActions: LeftLayerTreeActions = {
    availableComponents,
    activeSceneIndex,
    onSelectSceneIndex: (sceneIndex) => send({ type: 'ui/sceneTapped', sceneIndex }),
    onPreviewCanvas: (sceneIndex) => {
      send({ type: 'ui/sceneTapped', sceneIndex });
      send({ type: 'ui/previewToggled', active: true });
    },
    onGoToMainComponent: (componentSourceId) =>
      send({ type: 'ui/entitySelected', entityId: componentSourceId }),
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
          onAddSlot: (parentId, name) =>
            mutate({ op: 'addSlot', parentId, name }, `Add slot ${name}`),
          onInsertIntoSlot: (instanceId, slotName, componentName) =>
            mutate(
              {
                op: 'insertIntoSlot',
                instanceId,
                slotName,
                element: {
                  id: nextElementId(componentName.toLowerCase()),
                  tag: componentName,
                  name: null,
                  args: [],
                  styles: [],
                  overrides: [],
                  children: [],
                },
              },
              `Insert ${componentName} into ${slotName}`,
            ),
          onInsertComponent: (componentName, targetParentId) => {
            if (targetParentId) {
              mutate(
                {
                  op: 'insertChildElement',
                  parentId: targetParentId,
                  element: {
                    id: nextElementId(componentName.toLowerCase()),
                    tag: componentName,
                    name: null,
                    args: [],
                    styles: [],
                    overrides: [],
                    children: [],
                  },
                },
                `Insert ${componentName}`,
              );
            } else {
              send({ type: 'ui/pcComponentInserted', componentName });
            }
          },
          onInsertElement: (tag, targetParentId) => {
            const resolvedTag = pcTree?.target === 'html' ? 'div' : tag;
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
          onRenameLayerNode: (nodeId, name) =>
            mutate({ op: 'renameNode', nodeId, name }, `Rename to ${name}`),
          onDeleteLayerNode: (nodeId) =>
            mutate({ op: 'deleteNode', nodeId }, 'Delete layer'),
        }
      : {}),
  };

  return (
    <LeftEntitiesPanel
      open={open}
      projectTitle={project.title}
      focusedEntityName={focused?.name ?? null}
      entities={entities}
      astLayers={split.canvasLayers}
      componentDefinitions={split.components}
      defaultCollapsedIds={split.defaultCollapsedIds}
      layerActions={layerActions}
      engines={props.engines}
      activeEngineId={props.activeEngineId}
      onSelectEngine={props.onSelectEngine}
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
      onBackHome={backHome}
      onExitFocus={() => send({ type: 'ui/entityFocusExited' })}
      onSelectEntity={(entityId) => send({ type: 'ui/entitySelected', entityId })}
      onDeselectEntity={() => send({ type: 'ui/entitySelected', entityId: null })}
      onHoverEntity={(entityId) => send({ type: 'ui/entityHovered', entityId })}
      onToggleFocus={(entityId) => send({ type: 'ui/entityFocusToggled', entityId })}
      onToggleVisibility={(entityId) => send({ type: 'ui/entityVisibilityToggled', entityId })}
      onDeleteEntity={(entityId) => send({ type: 'ui/entityDeleted', entityId })}
    />
  );
}
