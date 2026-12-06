import {
  LeftEntitiesPanel,
  type LeftEngineOption,
  type LeftSidebarSection,
} from '@dotwork/ui';
import { useDotwork, useSend } from '../app/hooks.ts';
import {
  selectActiveProject,
  selectEntityRows,
  selectFocusedEntity,
} from '../app/selectors.ts';
import { buildComponentPaletteItems } from '../session/pcInspector.ts';

export function LeftPanel(
  props: {
    onBackHome?: () => void;
    hideHome?: boolean;
    engines?: LeftEngineOption[];
    activeEngineId?: string | null;
    onSelectEngine?: (engineId: string) => void;
  } = {},
) {
  const send = useSend();
  const project = useDotwork(selectActiveProject);
  const open = useDotwork((s) => s.workspace.leftPanelOpen);
  const entities = useDotwork(selectEntityRows);
  const focused = useDotwork(selectFocusedEntity);
  const canvases = useDotwork((s) => s.stage.canvases);
  const activeCanvasId = useDotwork((s) => s.stage.activeCanvasId);
  const playtest = useDotwork((s) => s.stage.playtest);
  const pcInterface = useDotwork((s) => s.stage.pcInterface);

  if (!project) return null;

  const backHome = props.onBackHome ?? (props.hideHome ? undefined : () => send({ type: 'ui/homePressed' }));

  // Build generic engine-exposed left sidebar sections (only shown when the active engine exposes >1 item)
  const sections: LeftSidebarSection[] = [];
  const engineScenes = (playtest?.variants ?? []).filter(
    (v) => v.lifecycle !== 'ephemeral' && v.kind !== 'flag' && !v.group && v.lifecycle !== 'saved',
  );
  if (engineScenes.length > 1) {
    sections.push({
      id: 'scenes',
      title: 'Scenes',
      items: engineScenes.map((v, index) => ({
        id: v.id,
        index,
        label: v.label,
        active: Boolean(v.active),
        modified: Boolean(v.modified),
      })),
      onSelect: (item) => send({ type: 'ui/sceneTapped', sceneIndex: item.index ?? 0 }),
      onSpawnAsCanvas: playtest?.supportsMultiSurface
        ? (item) => send({ type: 'ui/variantOpenedAsCanvas', variantId: item.id })
        : undefined,
    });
  }

  // Generic Paperclip Component Palette: instantiate any reusable `public component` via InsertChildElement
  const paletteComponents = buildComponentPaletteItems(pcInterface);
  if (paletteComponents.length > 0) {
    sections.push({
      id: 'components',
      title: 'Components',
      items: paletteComponents.map((comp) => ({
        id: comp.componentName,
        label:
          comp.propCount > 0
            ? `${comp.label} · ${comp.propCount}p`
            : comp.label,
        active: false,
      })),
      onSelect: (item) => send({ type: 'ui/pcComponentInserted', componentName: item.id }),
    });
  }

  return (
    <LeftEntitiesPanel
      open={open}
      projectTitle={project.title}
      focusedEntityName={focused?.name ?? null}
      entities={entities}
      engines={props.engines}
      activeEngineId={props.activeEngineId}
      onSelectEngine={props.onSelectEngine}
      sections={sections}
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
