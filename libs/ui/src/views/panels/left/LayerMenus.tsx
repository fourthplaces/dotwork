import type { Dispatch } from 'react';
import type { LayerNode } from '@dotwork/stage-protocol';
import { IconEye } from '../../../primitives/Icons.tsx';
import {
  BadgePill,
  MenuDivider,
  MenuHeading,
  MenuRow,
  PopoverSurface,
} from '../../../studio-ui.dotproj/pc/primitives.pc.tsx';
import {
  LayerKindIcon,
  canAcceptInsideDrop,
  toCamelIdentifier,
  toPascalIdentifier,
  type LayerContextMenuState,
  type LeftEntitiesUiAction,
  type SlotFillMenuState,
} from './helpers.tsx';
import type { LeftAvailableComponent, LeftLayerTreeActions } from './types.ts';

export type LayerMenusProps = {
  slotFillMenu: SlotFillMenuState | null;
  contextMenu: LayerContextMenuState | null;
  actions?: LeftLayerTreeActions;
  availableComponents: LeftAvailableComponent[];
  dispatch: Dispatch<LeftEntitiesUiAction>;
  drillIntoComponent: (id: string, name: string, file?: string) => void;
  startRename: (frameId: string, layer: LayerNode) => void;
  onDeleteEntity: (id: string) => void;
};

export function LayerMenus(props: LayerMenusProps) {
  const {
    slotFillMenu,
    contextMenu,
    actions,
    availableComponents,
    dispatch,
    drillIntoComponent,
    startRename,
    onDeleteEntity,
  } = props;

  return (
    <>
      {/* Inline 1-click Slot Fill Picker */}
      {slotFillMenu && actions?.onInsertIntoSlot ? (
        <>
          <div
            aria-hidden="true"
            style={{ position: 'fixed', inset: 0, zIndex: 119 }}
            onMouseDown={() => dispatch({ type: 'closeMenu' })}
          />
          <PopoverSurface
            ref={(el) => {
              el?.focus();
            }}
            placement="fixed"
            style={{ left: `${slotFillMenu.x}px`, top: `${slotFillMenu.y}px`, outline: 'none' }}
            root={{
              role: 'menu',
              tabIndex: -1,
              'data-testid': 'slot-fill-menu',
              onKeyDown: (e) => {
                if (e.key === 'Escape') {
                  e.stopPropagation();
                  dispatch({ type: 'closeMenu' });
                }
              },
            }}
          >
            <MenuHeading>Fill "{slotFillMenu.slotName}"</MenuHeading>
            {availableComponents.slice(0, 10).map((comp) => (
              <MenuRow
                key={comp.name}
                root={{
                  role: 'menuitem',
                  onClick: () => {
                    actions.onInsertIntoSlot!(
                      slotFillMenu.instanceId,
                      slotFillMenu.slotName,
                      comp.name,
                    );
                    dispatch({ type: 'closeMenu' });
                  },
                }}
                icon={<LayerKindIcon kind="instance" />}
              >
                {comp.label}
              </MenuRow>
            ))}
          </PopoverSurface>
        </>
      ) : null}

      {/* Right-click AST Context Menu */}
      {contextMenu && actions ? (
        <>
          <div
            aria-hidden="true"
            style={{ position: 'fixed', inset: 0, zIndex: 119 }}
            onMouseDown={() => dispatch({ type: 'closeMenu' })}
          />
          <PopoverSurface
            ref={(el) => {
              el?.focus();
            }}
            placement="fixed"
            style={{ left: `${contextMenu.x}px`, top: `${contextMenu.y}px`, outline: 'none' }}
            root={{
              role: 'menu',
              tabIndex: -1,
              'data-testid': 'layer-context-menu',
              onKeyDown: (e) => {
                if (e.key === 'Escape') {
                  e.stopPropagation();
                  dispatch({ type: 'closeMenu' });
                }
              },
            }}
          >
            {actions.onCenterInCanvas ? (
              <MenuRow
                root={{
                  role: 'menuitem',
                  'data-testid': 'ctx-center-in-canvas',
                  onClick: () => {
                    actions.onCenterInCanvas!(contextMenu.layer.sourceId ?? contextMenu.layer.id);
                    dispatch({ type: 'closeMenu' });
                  },
                }}
                icon={<IconEye hidden={false} />}
              >
                Center in Canvas
              </MenuRow>
            ) : null}

            {contextMenu.layer.sourceId &&
            actions.onConvertToComponent &&
            (contextMenu.layer.kind === 'element' ||
              contextMenu.layer.kind === 'entity' ||
              contextMenu.layer.kind === 'instance' ||
              contextMenu.layer.kind === 'scene') ? (
              <MenuRow
                root={{
                  role: 'menuitem',
                  'data-testid': 'ctx-create-component',
                  onClick: () => {
                    const name = toPascalIdentifier(contextMenu.layer.name, 'Component');
                    actions.onConvertToComponent!(contextMenu.layer.sourceId!, name);
                    dispatch({ type: 'closeMenu' });
                  },
                }}
                icon={<LayerKindIcon kind="component" />}
                meta={<BadgePill>⌥⌘K</BadgePill>}
              >
                Create Component
              </MenuRow>
            ) : null}

            {contextMenu.layer.sourceId &&
            contextMenu.layer.inComponent &&
            actions.onConvertToSlot &&
            (contextMenu.layer.kind === 'element' ||
              contextMenu.layer.kind === 'entity' ||
              contextMenu.layer.kind === 'instance') ? (
              <MenuRow
                root={{
                  role: 'menuitem',
                  'data-testid': 'ctx-convert-to-slot',
                  onClick: () => {
                    const name = toCamelIdentifier(contextMenu.layer.name, 'children');
                    actions.onConvertToSlot!(contextMenu.layer.sourceId!, name);
                    dispatch({ type: 'closeMenu' });
                  },
                }}
                icon={<LayerKindIcon kind="slot" />}
              >
                Convert to Slot
              </MenuRow>
            ) : null}

            {contextMenu.layer.sourceId &&
            actions.onAddSlot &&
            (contextMenu.layer.kind === 'component' ||
              contextMenu.layer.kind === 'element' ||
              contextMenu.layer.kind === 'entity') ? (
              <MenuRow
                root={{
                  role: 'menuitem',
                  'data-testid': 'ctx-add-slot',
                  onClick: () => {
                    actions.onAddSlot!(contextMenu.layer.sourceId!, 'children');
                    dispatch({ type: 'closeMenu' });
                  },
                }}
                icon={<LayerKindIcon kind="slot" />}
              >
                Add Slot
              </MenuRow>
            ) : null}

            {contextMenu.layer.kind === 'slot' &&
            contextMenu.layer.sourceId &&
            actions.onUnwrapSlot ? (
              <MenuRow
                root={{
                  role: 'menuitem',
                  'data-testid': 'ctx-unwrap-slot',
                  onClick: () => {
                    actions.onUnwrapSlot!(contextMenu.layer.sourceId!);
                    dispatch({ type: 'closeMenu' });
                  },
                }}
                icon={<LayerKindIcon kind="slot" />}
              >
                Unwrap Slot
              </MenuRow>
            ) : null}

            {(contextMenu.layer.kind === 'instance' || contextMenu.layer.kind === 'component') &&
            !contextMenu.layer.isExternal &&
            contextMenu.layer.componentSourceId &&
            contextMenu.layer.componentRef ? (
              <MenuRow
                root={{
                  role: 'menuitem',
                  'data-testid': 'ctx-go-to-main',
                  onClick: () => {
                    drillIntoComponent(
                      contextMenu.layer.componentSourceId!,
                      contextMenu.layer.componentRef ?? contextMenu.layer.name,
                    );
                    dispatch({ type: 'closeMenu' });
                  },
                }}
                icon={<LayerKindIcon kind="component" />}
              >
                {contextMenu.layer.componentRef
                  ? `Go to Component (${contextMenu.layer.componentRef})`
                  : 'Go to Component'}
              </MenuRow>
            ) : null}

            {contextMenu.layer.kind === 'instance' &&
            !contextMenu.layer.isExternal &&
            contextMenu.layer.sourceId &&
            actions.onDetachInstance ? (
              <MenuRow
                root={{
                  role: 'menuitem',
                  'data-testid': 'ctx-detach-instance',
                  onClick: () => {
                    actions.onDetachInstance!(contextMenu.layer.sourceId!);
                    dispatch({ type: 'closeMenu' });
                  },
                }}
                icon={<LayerKindIcon kind="element" />}
              >
                Detach Instance
              </MenuRow>
            ) : null}

            {availableComponents.length > 0 &&
            canAcceptInsideDrop(contextMenu.layer.kind) &&
            (contextMenu.layer.kind === 'insert'
              ? Boolean(actions.onInsertIntoSlot && contextMenu.layer.instanceId && contextMenu.layer.slotName)
              : Boolean(actions.onInsertComponent)) ? (
              <>
                <MenuDivider />
                <MenuHeading>
                  {contextMenu.layer.kind === 'insert'
                    ? `Fill ${contextMenu.layer.slotName}`
                    : 'Insert Component'}
                </MenuHeading>
                {availableComponents.slice(0, 6).map((comp) => (
                  <MenuRow
                    key={comp.name}
                    root={{
                      role: 'menuitem',
                      onClick: () => {
                        if (
                          contextMenu.layer.kind === 'insert' &&
                          contextMenu.layer.instanceId &&
                          contextMenu.layer.slotName
                        ) {
                          actions.onInsertIntoSlot?.(
                            contextMenu.layer.instanceId,
                            contextMenu.layer.slotName,
                            comp.name,
                            comp.file,
                          );
                        } else {
                          actions.onInsertComponent?.(
                            comp.name,
                            contextMenu.layer.sourceId,
                            comp.file,
                          );
                        }
                        dispatch({ type: 'closeMenu' });
                      },
                    }}
                    icon={<LayerKindIcon kind="instance" />}
                  >
                    {comp.label}
                  </MenuRow>
                ))}
              </>
            ) : null}

            {contextMenu.layer.sourceId &&
            contextMenu.layer.kind !== 'insert' &&
            (actions.onRenameLayerNode || contextMenu.layer.deletable) ? (
              <MenuDivider />
            ) : null}

            {contextMenu.layer.sourceId &&
            contextMenu.layer.kind !== 'insert' &&
            !contextMenu.layer.isFallbackPreview &&
            actions.onDuplicateLayerNode ? (
              <MenuRow
                root={{
                  role: 'menuitem',
                  'data-testid': 'ctx-duplicate',
                  onClick: () => {
                    actions.onDuplicateLayerNode!(contextMenu.layer.sourceId!);
                    dispatch({ type: 'closeMenu' });
                  },
                }}
                meta={<BadgePill>⌘D</BadgePill>}
              >
                Duplicate
              </MenuRow>
            ) : null}

            {contextMenu.layer.sourceId &&
            contextMenu.layer.kind !== 'insert' &&
            actions.onRenameLayerNode ? (
              <MenuRow
                root={{
                  role: 'menuitem',
                  'data-testid': 'ctx-rename',
                  onClick: () => startRename(contextMenu.frameId, contextMenu.layer),
                }}
              >
                Rename
              </MenuRow>
            ) : null}

            {contextMenu.layer.deletable ? (
              <MenuRow
                danger
                root={{
                  role: 'menuitem',
                  'data-testid': 'ctx-delete',
                  onClick: () => {
                    if (contextMenu.layer.sourceId && actions.onDeleteLayerNode) {
                      actions.onDeleteLayerNode(contextMenu.layer.sourceId);
                    } else {
                      onDeleteEntity(contextMenu.layer.id);
                    }
                    dispatch({ type: 'closeMenu' });
                  },
                }}
              >
                Delete
              </MenuRow>
            ) : null}
          </PopoverSurface>
        </>
      ) : null}
    </>
  );
}
