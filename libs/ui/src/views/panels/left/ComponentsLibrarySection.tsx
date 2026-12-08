import type { Dispatch, RefObject } from 'react';
import type { ComponentPreviewProvider, DropSource } from '@dotwork/stage-protocol';
import { IconChevron, IconSearch } from '../../../primitives/Icons.tsx';
import { SidebarSectionPanel } from '../../../studio-ui.dotproj/pc/primitives.pc.tsx';
import {
  ComponentGroupHeading,
  FileNavSearch,
  RowIconAction,
} from '../../../studio-ui.dotproj/pc/left-sidebar.pc.tsx';
import { ComponentPreviewTile } from '../ComponentPreviewTile.tsx';
import type { LeftEntitiesUiAction, LeftEntitiesUiState } from './helpers.tsx';
import type { LeftComponentDefinition, LeftLayerTreeActions } from './types.ts';

export type ComponentsLibrarySectionProps = {
  ui: LeftEntitiesUiState;
  dispatch: Dispatch<LeftEntitiesUiAction>;
  componentSearchInputRef: RefObject<HTMLInputElement | null>;
  componentDefs: LeftComponentDefinition[];
  filteredComponents: LeftComponentDefinition[];
  localComponents: LeftComponentDefinition[];
  globalComponents: LeftComponentDefinition[];
  activeEngineId?: string | null;
  previewProvider?: ComponentPreviewProvider | null;
  previewRevision?: number;
  previewEnvironmentKey?: string;
  actions?: LeftLayerTreeActions;
  defaultInsertParentId?: string;
  selectedSignature: string;
  drillIntoComponent: (id: string, name: string, file?: string) => void;
  onComponentDragStart?: (source: DropSource) => void;
  onComponentDragEnd?: () => void;
};

export function ComponentsLibrarySection(props: ComponentsLibrarySectionProps) {
  const {
    ui,
    dispatch,
    componentSearchInputRef,
    componentDefs,
    filteredComponents,
    localComponents,
    globalComponents,
    actions,
    defaultInsertParentId,
    selectedSignature,
    drillIntoComponent,
  } = props;

  return (
    <SidebarSectionPanel
      collapsed={ui.componentsCollapsed}
      fill={!ui.componentsCollapsed}
      flush
      root={{ 'data-testid': 'left-components-section' }}
      toggleBtn={{
        'aria-expanded': !ui.componentsCollapsed,
        'data-testid': 'left-tab-components',
        onClick: () => dispatch({ type: 'toggleComponents' }),
      }}
      chevron={<IconChevron open={!ui.componentsCollapsed} />}
      title="Components"
      actions={
        componentDefs.length > 0 ? (
          <RowIconAction
            root={{
              title:
                ui.componentSearchOpen || ui.componentSearch.trim().length > 0
                  ? 'Close search (Esc)'
                  : 'Search components',
              'aria-label':
                ui.componentSearchOpen || ui.componentSearch.trim().length > 0
                  ? 'Close component search'
                  : 'Search components',
              'aria-pressed': ui.componentSearchOpen || ui.componentSearch.trim().length > 0,
              'data-testid': 'components-search-toggle',
              onClick: (e) => {
                e.stopPropagation();
                const willOpen = !(ui.componentSearchOpen || ui.componentSearch.trim().length > 0);
                dispatch({ type: 'toggleComponentSearch' });
                if (willOpen) {
                  requestAnimationFrame(() => {
                    componentSearchInputRef.current?.focus();
                  });
                }
              },
            }}
          >
            <IconSearch />
          </RowIconAction>
        ) : null
      }
    >
      <div className="dw-comp-tab-body" data-testid="components-tab-list">
        {componentDefs.length > 0 &&
        (ui.componentSearchOpen || ui.componentSearch.trim().length > 0) ? (
          <div style={{ padding: '4px 12px 6px' }}>
            <FileNavSearch
              ref={componentSearchInputRef as React.Ref<HTMLElement>}
              root={{
                autoFocus: ui.componentSearchOpen,
                placeholder: 'Search components, slots, or files…',
                value: ui.componentSearch,
                'aria-label': 'Search components',
                'data-testid': 'components-search-input',
                style: { width: '100%', boxSizing: 'border-box' },
                onChange: (e) => dispatch({ type: 'setComponentSearch', value: e.target.value }),
                onKeyDown: (e) => {
                  if (e.key === 'Escape') {
                    dispatch({ type: 'closeComponentSearch' });
                    (e.currentTarget as HTMLInputElement).blur();
                  }
                },
              }}
            />
          </div>
        ) : null}

        <div
          className="dw-entity-list"
          style={{ display: 'flex', flexDirection: 'column', gap: 8, padding: '4px 12px 10px' }}
        >
          {filteredComponents.length === 0 ? (
            <div
              className="dw-comp-empty"
              style={{
                display: 'flex',
                flexDirection: 'column',
                alignItems: 'center',
                gap: 6,
                padding: '24px 14px',
                textAlign: 'center',
              }}
            >
              <svg
                width="20"
                height="20"
                viewBox="0 0 16 16"
                fill="none"
                stroke="currentColor"
                strokeWidth="1.4"
                strokeLinecap="round"
                strokeLinejoin="round"
                style={{ opacity: 0.46 }}
                aria-hidden="true"
              >
                <path d="M8 1.8 14.2 8 8 14.2 1.8 8 8 1.8Z" />
              </svg>
              <span style={{ fontWeight: 560, fontSize: 12, color: 'var(--dw-ink, var(--dw-prose))' }}>
                {componentDefs.length === 0 ? 'No components yet' : 'No matching components'}
              </span>
              <span style={{ fontSize: 11, opacity: 0.72, lineHeight: 1.4 }}>
                {componentDefs.length === 0
                  ? 'Press + or ⌥⌘K on any layer to turn it into a reusable component.'
                  : 'Try clearing or broadening the filter above.'}
              </span>
            </div>
          ) : (
            <>
              {localComponents.length > 0 ? (
                <>
                  <ComponentGroupHeading>This File</ComponentGroupHeading>
                  {localComponents.map((comp) => (
                    <ComponentPreviewTile
                      key={comp.id}
                      comp={comp}
                      defaultTargetId={props.activeEngineId ?? 'html'}
                      previewProvider={props.previewProvider}
                      previewRevision={props.previewRevision}
                      previewEnvironmentKey={props.previewEnvironmentKey}
                      onInspect={() => drillIntoComponent(comp.id, comp.name, comp.file)}
                      onQuickInsert={
                        actions?.onInsertComponent
                          ? () => {
                              actions.onInsertComponent!(
                                comp.name,
                                defaultInsertParentId,
                                comp.file,
                              );
                              dispatch({
                                type: 'expandLayers',
                                selectionSig: selectedSignature,
                              });
                            }
                          : undefined
                      }
                      onDragStart={props.onComponentDragStart}
                      onDragEnd={props.onComponentDragEnd}
                    />
                  ))}
                </>
              ) : null}

              {globalComponents.length > 0 ? (
                <>
                  <ComponentGroupHeading>Global Components</ComponentGroupHeading>
                  {globalComponents.map((comp) => (
                    <ComponentPreviewTile
                      key={comp.id}
                      comp={comp}
                      defaultTargetId={props.activeEngineId ?? 'html'}
                      previewProvider={props.previewProvider}
                      previewRevision={props.previewRevision}
                      previewEnvironmentKey={props.previewEnvironmentKey}
                      onInspect={() => drillIntoComponent(comp.id, comp.name, comp.file)}
                      onQuickInsert={
                        actions?.onInsertComponent
                          ? () => {
                              actions.onInsertComponent!(
                                comp.name,
                                defaultInsertParentId,
                                comp.file,
                              );
                              dispatch({
                                type: 'expandLayers',
                                selectionSig: selectedSignature,
                              });
                            }
                          : undefined
                      }
                      onDragStart={props.onComponentDragStart}
                      onDragEnd={props.onComponentDragEnd}
                    />
                  ))}
                </>
              ) : null}
            </>
          )}
        </div>
      </div>
    </SidebarSectionPanel>
  );
}
