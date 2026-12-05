import { LeftEntitiesPanel, type LeftEngineOption } from '@dotwork/ui';
import { useDotwork, useSend } from '../app/hooks.ts';
import {
  selectActiveProject,
  selectEntityRows,
  selectFocusedEntity,
} from '../app/selectors.ts';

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

  if (!project) return null;

  const backHome = props.onBackHome ?? (props.hideHome ? undefined : () => send({ type: 'ui/homePressed' }));

  return (
    <LeftEntitiesPanel
      open={open}
      projectTitle={project.title}
      focusedEntityName={focused?.name ?? null}
      entities={entities}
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
