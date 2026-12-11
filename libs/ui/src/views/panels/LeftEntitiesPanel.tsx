import { memo, useMemo, useReducer, useRef, useState } from 'react';
import type { LayerNode } from '@dotwork/stage-protocol';
import { FloatingPanel } from '../../primitives/FloatingPanel.tsx';
import { IconButton } from '../../primitives/IconButton.tsx';
import {
  IconCheck,
  IconChevron,
  IconEye,
  IconPlus,
  IconTrash,
} from '../../primitives/Icons.tsx';
import {
  KitBadge,
  KitIconButton,
  KitSegmentBar,
  KitSegmentItem,
  KitText,
} from '../../studio-ui.dotproj/pc/kit-atoms.pc.tsx';
import {
  KitPanelFooter,
  KitPanelHeader,
  KitTab,
  KitTabBar,
} from '../../studio-ui.dotproj/pc/kit-chrome.pc.tsx';
import {
  IconComponent,
  IconFolder,
  IconHome,
  IconLayers,
  IconPanelLeft,
  IconToken,
} from '../../studio-ui.dotproj/pc/kit-icons.pc.tsx';
import {
  BadgePill,
  MenuDivider,
  MenuHeading,
  MenuRow,
  PopoverSurface,
  SidebarSectionPanel,
} from '../../studio-ui.dotproj/pc/primitives.pc.tsx';
import {
  ComponentDrillBar,
  LayerRow,
  RowIconAction,
} from '../../studio-ui.dotproj/pc/left-sidebar.pc.tsx';
import { LeftFilesNavigator } from './LeftFilesNavigator.tsx';
import { ComponentsLibrarySection } from './left/ComponentsLibrarySection.tsx';
import {
  INITIAL_LEFT_ENTITIES_UI,
  LayerKindIcon,
  canAcceptInsideDrop,
  entitiesToLayerNodes,
  isDescendant,
  leftEntitiesUiReducer,
  toCamelIdentifier,
  toPascalIdentifier,
} from './left/helpers.tsx';
import { LayerMenus } from './left/LayerMenus.tsx';
import type {
  LeftAvailableComponent,
  LeftComponentDefinition,
  LeftComponentUsage,
  LeftEngineOption,
  LeftEntitiesPanelProps,
  LeftEntityItem,
  LeftLayerTreeActions,
  LeftSidebarSection,
  LeftSidebarSectionItem,
} from './left/types.ts';

export type {
  LeftAvailableComponent,
  LeftComponentDefinition,
  LeftComponentUsage,
  LeftEngineOption,
  LeftEntitiesPanelProps,
  LeftEntityItem,
  LeftLayerTreeActions,
  LeftSidebarSection,
  LeftSidebarSectionItem,
};

function LeftEntitiesPanelInner(props: LeftEntitiesPanelProps) {
  const [ui, dispatch] = useReducer(leftEntitiesUiReducer, INITIAL_LEFT_ENTITIES_UI);
  const [tabSelection, setTabSelection] = useState<{
    tab: 'layers' | 'files' | 'system';
    seenFilesNonce: number;
  }>({ tab: 'layers', seenFilesNonce: props.focusFilesSearchNonce ?? 0 });
  const [systemSubTab, setSystemSubTab] = useState<'components' | 'styles' | 'tokens'>('components');
  const lastScrolledSigRef = useRef<string>('');
  const componentSearchInputRef = useRef<HTMLInputElement | null>(null);

  const filesNonce = props.focusFilesSearchNonce ?? 0;
  const leftTab: 'layers' | 'files' | 'system' =
    filesNonce > tabSelection.seenFilesNonce ? 'files' : tabSelection.tab;
  const setLeftTab = (next: 'layers' | 'files' | 'system') =>
    setTabSelection({ tab: next, seenFilesNonce: filesNonce });

  const componentDefs = props.componentDefinitions ?? [];
  const isControlledComponentScope = props.activeComponentId !== undefined;
  // Auto-enter Component Isolation when selection lands directly on a reusable component (uncontrolled fallback)
  const autoSelectedComponent = useMemo(() => {
    if (isControlledComponentScope) return null;
    if (ui.editingComponentId) return null;
    if (props.astLayers?.some((l) => l.selected)) return null;
    return (
      componentDefs.find((c) => c.scope !== 'global' && c.layers.some((l) => l.selected)) ?? null
    );
  }, [isControlledComponentScope, ui.editingComponentId, props.astLayers, componentDefs]);

  // Pure derivation: controlled `activeComponentId` (from `selection.scopeStack`) wins when supplied;
  // if the isolated component was deleted, editingComponent becomes null cleanly.
  const editingComponent = useMemo(() => {
    if (isControlledComponentScope) {
      if (!props.activeComponentId) return null;
      return (
        componentDefs.find(
          (c) =>
            c.id === props.activeComponentId ||
            c.name === props.activeComponentId ||
            c.layers[0]?.id === props.activeComponentId,
        ) ?? null
      );
    }
    return (
      (ui.editingComponentId
        ? componentDefs.find((c) => c.id === ui.editingComponentId) ?? null
        : null) ?? autoSelectedComponent
    );
  }, [
    isControlledComponentScope,
    props.activeComponentId,
    ui.editingComponentId,
    componentDefs,
    autoSelectedComponent,
  ]);

  const defaultCollapsedSet = useMemo(
    () => new Set(props.defaultCollapsedIds ?? []),
    [props.defaultCollapsedIds],
  );

  const useAstLayers = Boolean(props.astLayers && props.astLayers.length > 0);
  const hasRealCanvases = Boolean(props.canvases && props.canvases.length > 0);

  const frames = useMemo(() => {
    if (editingComponent) {
      return [
        {
          id: `comp:${editingComponent.id}`,
          title: editingComponent.name,
          isRealCanvas: false,
          selected: true,
          layers: editingComponent.layers,
        },
      ];
    }
    const entityOverlay = new Map(props.entities.map((e) => [e.id, e]));
    if (useAstLayers && (!hasRealCanvases || (props.canvases?.length ?? 0) <= 1)) {
      return [
        {
          id: 'ast:root',
          title: props.projectTitle,
          isRealCanvas: false,
          selected: true,
          layers: props.astLayers!,
        },
      ];
    }
    if (hasRealCanvases) {
      return props.canvases!.map((c) => {
        const isActive = c.id === props.activeCanvasId;
        const rawLayers = c.layers ?? [];
        const hasEntityLayers = rawLayers.some((l) => l.kind === 'entity' || l.kind === 'plane');
        const layers: LayerNode[] =
          isActive && useAstLayers
            ? props.astLayers!
            : isActive && props.entities.length > 0 && (hasEntityLayers || rawLayers.length === 0)
              ? entitiesToLayerNodes(props.entities)
              : rawLayers.map((l) => {
                  const ent = entityOverlay.get(l.id);
                  if (!ent) return l;
                  return {
                    ...l,
                    name: ent.name,
                    color: ent.color,
                    hidden: ent.hidden,
                    selected: isActive && ent.selected,
                    focused: isActive && ent.focused,
                    deletable: true,
                  };
                });
        return {
          id: c.id,
          title: c.title,
          isRealCanvas: true,
          selected: isActive,
          layers,
        };
      });
    }
    return [
      {
        id: 'scene:root',
        title: props.projectTitle,
        isRealCanvas: false,
        selected: true,
        layers: entitiesToLayerNodes(props.entities),
      },
    ];
  }, [
    editingComponent,
    useAstLayers,
    props.astLayers,
    hasRealCanvases,
    props.canvases,
    props.activeCanvasId,
    props.entities,
    props.projectTitle,
  ]);

  // Derive active selection/reveal signature and all ancestor keys so ancestors auto-expand purely
  // in render whenever selection or spatial-pointing layer target changes, while still allowing
  // the user to manually collapse an ancestor afterwards.
  const revealedLayerId = props.revealedLayerId ?? null;
  const { selectedSignature, selectedAncestors } = useMemo(() => {
    let sig = '';
    const ancestors = new Set<string>();
    const collectAncestors = (f: (typeof frames)[number], node: LayerNode) => {
      if (!sig) sig = `${f.id}:${node.id}`;
      ancestors.add(`canvas:${f.id}`);
      const byId = new Map(f.layers.map((l) => [l.id, l]));
      let pid = node.parentId ?? null;
      const seen = new Set<string>();
      while (pid && !seen.has(pid)) {
        seen.add(pid);
        ancestors.add(`${f.id}:${pid}`);
        pid = byId.get(pid)?.parentId ?? null;
      }
    };
    for (const f of frames) {
      const sel = f.layers.find((l) => l.selected);
      if (sel) collectAncestors(f, sel);
      if (revealedLayerId) {
        const revLower = revealedLayerId.trim().toLowerCase();
        const rev =
          f.layers.find(
            (l) =>
              l.id === revealedLayerId ||
              l.sourceId === revealedLayerId ||
              l.virtId === revealedLayerId,
          ) ??
          f.layers.find((l) => l.name.trim().toLowerCase() === revLower);
        if (rev) {
          sig = `${sig}|rev:${f.id}:${rev.id}`;
          collectAncestors(f, rev);
        }
      }
    }
    return { selectedSignature: sig, selectedAncestors: ancestors };
  }, [frames, revealedLayerId]);

  const isKeyCollapsed = (frameId: string, nodeId: string): boolean => {
    const key = `${frameId}:${nodeId}`;
    const entry = ui.userCollapsed[key];
    if (selectedSignature && selectedAncestors.has(key)) {
      return entry && entry.selectionSig === selectedSignature ? entry.collapsed : false;
    }
    if (entry) return entry.collapsed;
    return defaultCollapsedSet.has(nodeId);
  };

  const isSectionCollapsed = (key: string): boolean => {
    const entry = ui.userCollapsed[key];
    if (selectedSignature && selectedAncestors.has(key)) {
      return entry && entry.selectionSig === selectedSignature ? entry.collapsed : false;
    }
    return Boolean(entry?.collapsed);
  };

  const toggleCollapse = (frameId: string, nodeId: string) => {
    const key = `${frameId}:${nodeId}`;
    const cur = isKeyCollapsed(frameId, nodeId);
    dispatch({ type: 'setCollapsed', key, collapsed: !cur, selectionSig: selectedSignature });
  };

  const toggleSectionCollapse = (key: string) => {
    const cur = isSectionCollapsed(key);
    dispatch({ type: 'setCollapsed', key, collapsed: !cur, selectionSig: selectedSignature });
  };

  if (!props.open) {
    return (
      <div className="dw-panel-reveal dw-panel-reveal--left">
        {props.onBackHome ? (
          <IconButton title="Home" onClick={props.onBackHome}>
            <IconHome />
          </IconButton>
        ) : null}
        <IconButton title="Show layers (⌘[)" onClick={props.onToggleOpen}>
          <IconPanelLeft />
        </IconButton>
      </div>
    );
  }

  const engineMenuOpen = ui.openMenu?.kind === 'engine';
  const addMenu = ui.openMenu?.kind === 'add' ? ui.openMenu : null;
  const contextMenu = ui.openMenu?.kind === 'context' ? ui.openMenu.menu : null;
  const slotFillMenu = ui.openMenu?.kind === 'slotFill' ? ui.openMenu.menu : null;

  const actions = props.layerActions;
  const availableComponents = actions?.availableComponents ?? [];
  const hasAstAddMenu = Boolean(
    actions &&
      (actions.onCreateComponent ||
        actions.onAddSlot ||
        actions.onInsertComponent ||
        actions.onInsertElement),
  );
  const showSegmentedTabs = componentDefs.length > 0 || Boolean(actions?.onCreateComponent);

  const activeSelectedLayer: LayerNode | null = (() => {
    for (const f of frames) {
      const sel = f.layers.find((l) => l.selected);
      if (sel) return sel;
    }
    return null;
  })();

  const defaultSlotParentId = (() => {
    if (editingComponent) return editingComponent.id;
    if (
      activeSelectedLayer?.sourceId &&
      (activeSelectedLayer.kind === 'component' ||
        activeSelectedLayer.kind === 'element' ||
        activeSelectedLayer.kind === 'entity')
    ) {
      return activeSelectedLayer.sourceId;
    }
    for (const f of frames) {
      const comp = f.layers.find((l) => l.kind === 'component' && l.sourceId);
      if (comp?.sourceId) return comp.sourceId;
    }
    return componentDefs[0]?.id ?? null;
  })();

  const defaultInsertParentId = (() => {
    if (activeSelectedLayer?.kind === 'insert') return undefined;
    if (
      activeSelectedLayer?.sourceId &&
      canAcceptInsideDrop(activeSelectedLayer.kind)
    ) {
      return activeSelectedLayer.sourceId;
    }
    return undefined;
  })();

  const startRename = (frameId: string, layer: LayerNode) => {
    if (!actions?.onRenameLayerNode || !layer.sourceId || layer.kind === 'insert') return;
    dispatch({ type: 'startRename', key: `${frameId}:${layer.id}`, draft: layer.name });
  };

  const commitRename = (layer: LayerNode) => {
    const clean = (ui.renaming?.draft ?? '').trim();
    dispatch({ type: 'clearRename' });
    if (clean && clean !== layer.name && layer.sourceId && actions?.onRenameLayerNode) {
      actions.onRenameLayerNode(layer.sourceId, clean);
    }
  };

  const handleSubmitNewComponent = () => {
    const name = toPascalIdentifier((addMenu?.compName ?? '').trim(), 'Component');
    actions?.onCreateComponent?.(name);
    dispatch({ type: 'closeMenu' });
  };

  const handleSubmitNewSlot = () => {
    if (!defaultSlotParentId) return;
    const name = toCamelIdentifier((addMenu?.slotName ?? '').trim(), 'children');
    actions?.onAddSlot?.(defaultSlotParentId, name);
    dispatch({ type: 'closeMenu' });
  };

  const handleInsertComponentFromAddMenu = (componentName: string, componentFile?: string) => {
    if (
      activeSelectedLayer?.kind === 'insert' &&
      activeSelectedLayer.instanceId &&
      activeSelectedLayer.slotName &&
      actions?.onInsertIntoSlot
    ) {
      actions.onInsertIntoSlot(
        activeSelectedLayer.instanceId,
        activeSelectedLayer.slotName,
        componentName,
        componentFile,
      );
    } else {
      actions?.onInsertComponent?.(componentName, defaultInsertParentId, componentFile);
    }
    dispatch({ type: 'closeMenu' });
  };

  const drillIntoComponent = (
    componentSourceId: string,
    componentName?: string,
    componentFile?: string,
  ) => {
    const found =
      componentDefs.find((c) => c.id === componentSourceId) ??
      (componentName
        ? componentDefs.find(
            (c) => c.name === componentName && (!componentFile || c.file === componentFile),
          )
        : undefined);
    const resolvedFile = componentFile ?? found?.file;
    if (found && found.scope !== 'global') {
      dispatch({ type: 'setEditingComponent', id: found.id, selectionSig: selectedSignature });
    }
    actions?.onGoToMainComponent?.(
      componentSourceId,
      componentName ?? found?.name ?? '',
      resolvedFile,
    );
  };

  const filteredComponents = ui.componentSearch.trim()
    ? componentDefs.filter((c) => {
        const q = ui.componentSearch.trim().toLowerCase();
        return (
          c.name.toLowerCase().includes(q) ||
          Boolean(c.docText?.toLowerCase().includes(q)) ||
          Boolean(c.file?.toLowerCase().includes(q)) ||
          Boolean(c.packageName?.toLowerCase().includes(q)) ||
          c.slotNames.some((s) => s.toLowerCase().includes(q))
        );
      })
    : componentDefs;

  const localComponents = filteredComponents.filter((c) => c.scope !== 'global');
  const globalComponents = filteredComponents.filter((c) => c.scope === 'global');

  return (
    <FloatingPanel side="left" ariaLabel="Layers" width={props.width} onResize={props.onResize}>
      <KitPanelHeader
        left={
          <>
            {props.onBackHome ? (
              <KitIconButton
                size="xs"
                tone="ghost"
                root={{
                  title: 'Home',
                  'aria-label': 'Home',
                  'data-testid': 'home-btn',
                  onClick: props.onBackHome,
                }}
              >
                <IconHome />
              </KitIconButton>
            ) : null}
            <KitText
              role="title"
              tone="primary"
              weight="semibold"
              root={{
                style: {
                  overflow: 'hidden',
                  textOverflow: 'ellipsis',
                  whiteSpace: 'nowrap',
                },
              }}
            >
              {props.projectTitle}
            </KitText>
          </>
        }
        right={
          <KitIconButton
            size="xs"
            tone="ghost"
            root={{
              title: 'Hide layers (⌘[)',
              'aria-label': 'Hide layers',
              'data-testid': 'toggle-left-panel',
              onClick: props.onToggleOpen,
            }}
          >
            <IconPanelLeft />
          </KitIconButton>
        }
      />

      {/* Canonical 3-Tab Left Panel Bar: Layers | Files | System */}
      <KitTabBar
        spread="even"
        root={{
          role: 'tablist',
          'aria-label': 'Project navigator',
          'data-testid': 'left-panel-tabs',
        }}
      >
        <KitTab
          grow
          active={leftTab === 'layers'}
          root={{
            role: 'tab',
            'aria-selected': leftTab === 'layers',
            'data-testid': 'left-panel-tab-layers',
            onClick: () => setLeftTab('layers'),
          }}
          icon={<IconLayers size="xs" />}
        >
          Layers
        </KitTab>
        <KitTab
          grow
          active={leftTab === 'files'}
          root={{
            role: 'tab',
            'aria-selected': leftTab === 'files',
            'data-testid': 'left-panel-tab-files',
            onClick: () => setLeftTab('files'),
          }}
          icon={<IconFolder size="xs" />}
        >
          Files
        </KitTab>
        <KitTab
          grow
          active={leftTab === 'system'}
          root={{
            role: 'tab',
            'aria-selected': leftTab === 'system',
            'data-testid': 'left-panel-tab-system',
            onClick: () => setLeftTab('system'),
          }}
          icon={<IconToken size="xs" />}
        >
          System
        </KitTab>
      </KitTabBar>

      {props.focusedEntityName ? (
        <div className="dw-focus-banner" title="Release I to return to the full scene">
          <span style={{ overflow: 'hidden', textOverflow: 'ellipsis', whiteSpace: 'nowrap' }}>
            Isolated: {props.focusedEntityName}
          </span>
          <button type="button" className="dw-pill-btn" onClick={props.onExitFocus}>
            Exit
          </button>
        </div>
      ) : null}

      {/* TAB 2: FILES NAVIGATOR (full-height nested folders, fuzzy search, CRUD) */}
      {leftTab === 'files' ? (
        props.pcPages && props.pcPages.length > 0 && props.onSelectPcPage ? (
          <div style={{ flex: 1, minHeight: 0, display: 'flex', flexDirection: 'column', overflow: 'hidden' }}>
            <LeftFilesNavigator
              embedded
              entries={props.pcPages}
              activePath={props.activePcPagePath ?? null}
              symbols={props.pcSearchSymbols}
              focusSearchNonce={props.focusFilesSearchNonce}
              onSelectFile={props.onSelectPcPage}
              onSelectStyleMixin={props.onSelectStyleMixin}
              onCreateFile={props.onCreatePcPage}
              onPreviewRenameFile={props.onPreviewRenamePcPage}
              onRenameFile={props.onRenamePcPage}
              onPreviewDeleteFile={props.onPreviewDeletePcPage}
              onDeleteFile={props.onDeletePcPage}
            />
          </div>
        ) : (
          <div style={{ flex: 1, padding: 16, color: 'var(--dw-muted)', fontSize: 12 }}>
            Single-file workspace
          </div>
        )
      ) : null}

      {/* TAB 3: SYSTEM (Components · Styles · Tokens & Triggers) */}
      {leftTab === 'system' ? (
        <div
          data-testid="left-system-tab"
          style={{ flex: 1, minHeight: 0, display: 'flex', flexDirection: 'column', overflow: 'hidden' }}
        >
          <div style={{ padding: '8px 10px', borderBottom: '1px solid var(--dw-border-hairline, rgba(255,255,255,0.075))', flexShrink: 0 }}>
            <KitSegmentBar full>
              <KitSegmentItem
                grow
                active={systemSubTab === 'components'}
                root={{
                  'data-testid': 'left-system-sub-components',
                  onClick: () => setSystemSubTab('components'),
                }}
              >
                Components
              </KitSegmentItem>
              <KitSegmentItem
                grow
                active={systemSubTab === 'styles'}
                root={{
                  'data-testid': 'left-system-sub-styles',
                  onClick: () => setSystemSubTab('styles'),
                }}
              >
                Styles
              </KitSegmentItem>
              <KitSegmentItem
                grow
                active={systemSubTab === 'tokens'}
                root={{
                  'data-testid': 'left-system-sub-tokens',
                  onClick: () => setSystemSubTab('tokens'),
                }}
              >
                Tokens
              </KitSegmentItem>
            </KitSegmentBar>
          </div>

          <div style={{ flex: 1, minHeight: 0, display: 'flex', flexDirection: 'column', overflow: 'hidden' }}>
            {systemSubTab === 'components' && showSegmentedTabs ? (
              <ComponentsLibrarySection
                embedded
                ui={ui}
                dispatch={dispatch}
                componentSearchInputRef={componentSearchInputRef}
                componentDefs={componentDefs}
                filteredComponents={filteredComponents}
                localComponents={localComponents}
                globalComponents={globalComponents}
                activeEngineId={props.activeEngineId}
                previewProvider={props.previewProvider}
                previewRevision={props.previewRevision}
                previewEnvironmentKey={props.previewEnvironmentKey}
                actions={actions}
                defaultInsertParentId={defaultInsertParentId}
                selectedSignature={selectedSignature}
                drillIntoComponent={drillIntoComponent}
                onComponentDragStart={props.onComponentDragStart}
                onComponentDragEnd={props.onComponentDragEnd}
              />
            ) : null}

            {systemSubTab === 'styles' ? (
              (() => {
                const styleSections = (props.sections ?? []).filter(
                  (sec) => sec.items.length > 0 && /style/i.test(`${sec.id} ${sec.title}`),
                );
                if (styleSections.length === 0) {
                  return (
                    <div
                      style={{
                        flex: 1,
                        display: 'flex',
                        alignItems: 'center',
                        justifyContent: 'center',
                        padding: 20,
                        color: 'var(--dw-ink-muted, var(--dw-muted))',
                        fontSize: 11.5,
                      }}
                    >
                      No shared styles in this file
                    </div>
                  );
                }
                return (
                  <div
                    style={{
                      flex: 1,
                      minHeight: 0,
                      overflowY: 'auto',
                      padding: '6px 8px 10px',
                      display: 'flex',
                      flexDirection: 'column',
                      gap: 2,
                    }}
                  >
                    {styleSections.map((sec) => (
                      <div
                        key={sec.id}
                        role="listbox"
                        aria-label={sec.title}
                        data-testid={`left-section-list-${sec.id}`}
                        style={{ display: 'flex', flexDirection: 'column', gap: 1 }}
                      >
                        {sec.items.map((item) => (
                          <div
                            key={item.id}
                            role="option"
                            tabIndex={0}
                            aria-selected={item.active}
                            className={`dw-entity-row dw-nav-item-row${item.active ? ' dw-entity-row--selected dw-nav-item-row--active' : ''}`}
                            data-testid={`left-section-item-${sec.id}-${item.id}`}
                            title={item.label}
                            style={{ padding: '4px 8px', minHeight: 28 }}
                            onClick={() => sec.onSelect(item)}
                            onKeyDown={(e) => {
                              if (e.key === 'Enter' || e.key === ' ') {
                                e.preventDefault();
                                sec.onSelect(item);
                              }
                            }}
                          >
                            <IconComponent size="xs" />
                            <span className="dw-entity-name">{item.label}</span>
                            {item.modified ? (
                              <span className="dw-variant-modified-dot" title="Edited live" />
                            ) : null}
                          </div>
                        ))}
                      </div>
                    ))}
                  </div>
                );
              })()
            ) : null}

            {systemSubTab === 'tokens' ? (
              <div
                style={{
                  flex: 1,
                  minHeight: 0,
                  overflowY: 'auto',
                  padding: '6px 8px 10px',
                  display: 'flex',
                  flexDirection: 'column',
                  gap: 2,
                }}
              >
                {(() => {
                  const tokenSymbols = (props.pcSearchSymbols ?? []).filter(
                    (sym) => sym.kind === 'token' || sym.kind === 'mixin',
                  );
                  if (tokenSymbols.length === 0) {
                    return (
                      <div
                        style={{
                          padding: '20px 12px',
                          textAlign: 'center',
                          color: 'var(--dw-ink-muted, var(--dw-muted))',
                          fontSize: 11.5,
                        }}
                      >
                        No tokens or mixins indexed
                      </div>
                    );
                  }
                  return tokenSymbols.slice(0, 80).map((sym) => (
                    <button
                      key={`${sym.path}:${sym.kind}:${sym.name}`}
                      type="button"
                      className="dw-entity-row"
                      style={{
                        display: 'flex',
                        alignItems: 'center',
                        justifyContent: 'space-between',
                        gap: 8,
                        width: '100%',
                        minHeight: 28,
                        padding: '4px 8px',
                        border: 'none',
                        background: 'transparent',
                        cursor: 'pointer',
                        textAlign: 'left',
                      }}
                      onClick={() => {
                        if (sym.kind === 'mixin' && props.onSelectStyleMixin) {
                          props.onSelectStyleMixin({ file: sym.path, name: sym.name });
                        } else {
                          props.onSelectPcPage?.(sym.path, sym.name);
                        }
                      }}
                    >
                      <span style={{ display: 'inline-flex', alignItems: 'center', gap: 6, minWidth: 0 }}>
                        {sym.kind === 'token' ? (
                          <IconToken size="xs" />
                        ) : (
                          <IconComponent size="xs" />
                        )}
                        <span className="dw-entity-name">{sym.name}</span>
                      </span>
                      <KitBadge tone={sym.kind === 'token' ? 'accent' : 'neutral'}>
                        {sym.kind}
                      </KitBadge>
                    </button>
                  ));
                })()}
                {props.engines && props.engines.length > 1 ? (
                  <section className="dw-left-section dw-engine-section" data-testid="left-engine-section" style={{ marginTop: 8 }}>
                    <div className="dw-section-label">
                      <span>Engine</span>
                    </div>
                    <div
                      className="dw-states-dropdown"
                      onKeyDown={(e) => {
                        if (e.key === 'Escape' && engineMenuOpen) {
                          e.stopPropagation();
                          dispatch({ type: 'closeMenu' });
                        }
                      }}
                    >
                      {(() => {
                        const activeEngine =
                          props.engines.find((e) => e.id === props.activeEngineId) ?? props.engines[0];
                        return (
                          <>
                            <button
                              type="button"
                              className={`dw-states-trigger${engineMenuOpen ? ' dw-states-trigger--open' : ''}`}
                              aria-haspopup="listbox"
                              aria-expanded={engineMenuOpen}
                              aria-label="Rendering engine"
                              data-testid="left-engine-trigger"
                              onClick={() => dispatch({ type: 'toggleEngineMenu' })}
                            >
                              <span className="dw-states-trigger-left">
                                <span className="dw-variant-dot" />
                                <span className="dw-states-trigger-label">
                                  {activeEngine?.label ?? 'Engine'}
                                </span>
                              </span>
                              <svg
                                width="11"
                                height="11"
                                viewBox="0 0 16 16"
                                fill="none"
                                stroke="currentColor"
                                strokeWidth="1.6"
                                strokeLinecap="round"
                                strokeLinejoin="round"
                                aria-hidden="true"
                                style={{
                                  transform: engineMenuOpen ? 'rotate(180deg)' : 'rotate(0deg)',
                                  transition: 'transform 120ms ease',
                                  flexShrink: 0,
                                }}
                              >
                                <path d="M4 6.2L8 10.2L12 6.2" />
                              </svg>
                            </button>

                            {engineMenuOpen ? (
                              <>
                                <div
                                  aria-hidden="true"
                                  style={{
                                    position: 'fixed',
                                    inset: 0,
                                    zIndex: 'calc(var(--z-panels) + 5)' as unknown as number,
                                  }}
                                  onMouseDown={() => dispatch({ type: 'closeMenu' })}
                                />
                                <div
                                  className="dw-states-menu"
                                  role="listbox"
                                  aria-label="Rendering engines"
                                  data-testid="left-engine-menu"
                                >
                                  <div className="dw-states-menu-list">
                                    {props.engines.map((eng) => {
                                      const isActive = eng.id === activeEngine?.id;
                                      return (
                                        <button
                                          key={eng.id}
                                          type="button"
                                          role="option"
                                          aria-selected={isActive}
                                          className={`dw-states-menu-item${isActive ? ' dw-states-menu-item--active' : ''}`}
                                          data-testid={`left-engine-option-${eng.id}`}
                                          onClick={() => {
                                            dispatch({ type: 'closeMenu' });
                                            if (!isActive) props.onSelectEngine?.(eng.id);
                                          }}
                                        >
                                          <span className="dw-states-menu-item-main">
                                            <span className="dw-variant-dot" />
                                            <span className="dw-variant-label">{eng.label}</span>
                                          </span>
                                          {isActive ? (
                                            <span className="dw-states-menu-check">
                                              <IconCheck />
                                            </span>
                                          ) : null}
                                        </button>
                                      );
                                    })}
                                  </div>
                                </div>
                              </>
                            ) : null}
                          </>
                        );
                      })()}
                    </div>
                  </section>
                ) : null}
              </div>
            ) : null}
          </div>
        </div>
      ) : null}

      {/* TAB 1: NON-STYLE SCENE SECTIONS (e.g. Book pages) + UNIFIED LAYERS TREE */}
      {leftTab === 'layers' ? (
        <>
      {(props.sections ?? [])
        .filter((sec) => sec.items.length > 0 && !/style/i.test(`${sec.id} ${sec.title}`))
        .map((sec) => {
          const secCollapsed = isSectionCollapsed(`sec:${sec.id}`);
          return (
            <SidebarSectionPanel
              key={sec.id}
              collapsed={secCollapsed}
              flush
              root={{
                'data-testid': `left-section-${sec.id}`,
                'aria-label': sec.title,
              }}
              toggleBtn={{
                'aria-expanded': !secCollapsed,
                onClick: () => toggleSectionCollapse(`sec:${sec.id}`),
              }}
              chevron={<IconChevron open={!secCollapsed} />}
              title={sec.title}
            >
              <div
                className="dw-nav-section-list"
                role="listbox"
                aria-label={sec.title}
                data-testid={`left-section-list-${sec.id}`}
              >
                {sec.items.map((item, i) => (
                  <div
                    key={item.id}
                    role="option"
                    tabIndex={0}
                    aria-selected={item.active}
                    className={`dw-entity-row dw-nav-item-row${item.active ? ' dw-entity-row--selected dw-nav-item-row--active' : ''}`}
                    data-testid={`left-section-item-${sec.id}-${item.id}`}
                    title={item.label}
                    onClick={() => sec.onSelect(item)}
                    onKeyDown={(e) => {
                      if (e.key === 'Enter' || e.key === ' ') {
                        e.preventDefault();
                        sec.onSelect(item);
                      }
                    }}
                  >
                    <span className="dw-nav-item-index">{(item.index ?? i) + 1}</span>
                    <span className="dw-entity-name">{item.label}</span>
                    {item.modified ? (
                      <span className="dw-variant-modified-dot" title="Edited live" />
                    ) : null}
                    {sec.onSpawnAsCanvas ? (
                      <span className="dw-entity-actions">
                        <button
                          type="button"
                          className="dw-entity-eye"
                          title={`Open "${item.label}" as sibling canvas`}
                          aria-label={`Open ${item.label} as canvas`}
                          data-testid={`left-section-spawn-${sec.id}-${item.id}`}
                          onClick={(e) => {
                            e.stopPropagation();
                            sec.onSpawnAsCanvas!(item);
                          }}
                        >
                          <svg width="12" height="12" viewBox="0 0 16 16" fill="none" stroke="currentColor" strokeWidth="1.4" strokeLinecap="round" strokeLinejoin="round" aria-hidden="true">
                            <rect x="5.5" y="5.5" width="8" height="8" rx="1.6" />
                            <path d="M10.5 5.5V3.9A1.4 1.4 0 0 0 9.1 2.5H3.9A1.4 1.4 0 0 0 2.5 3.9v5.2a1.4 1.4 0 0 0 1.4 1.4h1.6" />
                          </svg>
                        </button>
                      </span>
                    ) : null}
                  </div>
                ))}
              </div>
            </SidebarSectionPanel>
          );
        })}

      {/* Full-Height Layers Tree (no redundant collapsible "Layers" header inside the Layers tab) */}
      <div
        data-testid="left-layers-section"
        style={{
          flex: 1,
          minHeight: 0,
          display: 'flex',
          flexDirection: 'column',
          overflow: 'hidden',
        }}
      >
        {hasAstAddMenu || (hasRealCanvases && props.onAddCanvas) ? (
          <div
            style={{
              display: 'flex',
              alignItems: 'center',
              justifyContent: 'space-between',
              padding: '5px 10px 4px 12px',
              flexShrink: 0,
            }}
          >
            <KitText role="micro" tone="faint">
              OUTLINE
            </KitText>
            {hasAstAddMenu ? (
              <div
                className="dw-layer-add-wrap"
                onKeyDown={(e) => {
                  if (e.key === 'Escape' && addMenu) {
                    e.stopPropagation();
                    dispatch({ type: 'closeMenu' });
                  }
                }}
              >
                <RowIconAction
                  root={{
                    title: 'Add component, slot, or element',
                    'aria-label': 'Add layer',
                    'aria-haspopup': 'menu',
                    'aria-expanded': Boolean(addMenu),
                    'data-testid': 'add-layer-btn',
                    onClick: (e) => {
                      e.stopPropagation();
                      dispatch({ type: 'toggleAddMenu', selectionSig: selectedSignature });
                    },
                  }}
                >
                  <IconPlus />
                </RowIconAction>

                {addMenu ? (
                  <>
                    <div
                      aria-hidden="true"
                      style={{ position: 'fixed', inset: 0, zIndex: 59 }}
                      onMouseDown={() => dispatch({ type: 'closeMenu' })}
                    />
                    <PopoverSurface
                      placement="absolute"
                      root={{ role: 'menu', 'data-testid': 'add-layer-menu' }}
                    >
                      {addMenu.mode === 'component' ? (
                        <form
                          className="dw-layer-popover-form"
                          onSubmit={(e) => {
                            e.preventDefault();
                            handleSubmitNewComponent();
                          }}
                        >
                          <div className="dw-layer-popover-label">New Component</div>
                          <input
                            type="text"
                            className="dw-layer-popover-input"
                            placeholder="e.g. GlowOrb"
                            value={addMenu.compName}
                            autoFocus
                            data-testid="new-component-name-input"
                            onChange={(e) =>
                              dispatch({ type: 'setAddCompName', value: e.target.value })
                            }
                          />
                          <div className="dw-layer-popover-actions">
                            <button
                              type="button"
                              className="dw-layer-popover-btn"
                              onClick={() => dispatch({ type: 'setAddMenuMode', mode: 'main' })}
                            >
                              Back
                            </button>
                            <button
                              type="submit"
                              className="dw-layer-popover-btn dw-layer-popover-btn--primary"
                              data-testid="confirm-new-component-btn"
                            >
                              Create
                            </button>
                          </div>
                        </form>
                      ) : addMenu.mode === 'slot' ? (
                        <form
                          className="dw-layer-popover-form"
                          onSubmit={(e) => {
                            e.preventDefault();
                            handleSubmitNewSlot();
                          }}
                        >
                          <div className="dw-layer-popover-label">Add Slot</div>
                          <input
                            type="text"
                            className="dw-layer-popover-input"
                            placeholder="e.g. children, header"
                            value={addMenu.slotName}
                            autoFocus
                            data-testid="new-slot-name-input"
                            onChange={(e) =>
                              dispatch({ type: 'setAddSlotName', value: e.target.value })
                            }
                          />
                          <div className="dw-layer-popover-actions">
                            <button
                              type="button"
                              className="dw-layer-popover-btn"
                              onClick={() => dispatch({ type: 'setAddMenuMode', mode: 'main' })}
                            >
                              Back
                            </button>
                            <button
                              type="submit"
                              className="dw-layer-popover-btn dw-layer-popover-btn--primary"
                              data-testid="confirm-new-slot-btn"
                            >
                              Add
                            </button>
                          </div>
                        </form>
                      ) : (
                        <>
                          {actions?.onCreateComponent ? (
                            <MenuRow
                              root={{
                                role: 'menuitem',
                                'data-testid': 'add-menu-new-component',
                                onClick: () =>
                                  dispatch({
                                    type: 'setAddMenuMode',
                                    mode: 'component',
                                    preset: '',
                                  }),
                              }}
                              icon={<LayerKindIcon kind="component" />}
                            >
                              New Component…
                            </MenuRow>
                          ) : null}

                          {actions?.onAddSlot && defaultSlotParentId ? (
                            <MenuRow
                              root={{
                                role: 'menuitem',
                                'data-testid': 'add-menu-add-slot',
                                onClick: () =>
                                  dispatch({
                                    type: 'setAddMenuMode',
                                    mode: 'slot',
                                    preset: 'children',
                                  }),
                              }}
                              icon={<LayerKindIcon kind="slot" />}
                            >
                              Add Slot…
                            </MenuRow>
                          ) : null}

                          {actions?.onInsertElement ? (
                            <MenuRow
                              root={{
                                role: 'menuitem',
                                'data-testid': 'add-menu-add-element',
                                onClick: () => {
                                  actions.onInsertElement?.('Entity', defaultInsertParentId);
                                  dispatch({ type: 'closeMenu' });
                                },
                              }}
                              icon={<LayerKindIcon kind="element" />}
                            >
                              Add Element
                            </MenuRow>
                          ) : null}

                          {hasRealCanvases && props.onAddCanvas ? (
                            <MenuRow
                              root={{
                                role: 'menuitem',
                                'data-testid': 'add-canvas-btn',
                                onClick: () => {
                                  props.onAddCanvas?.();
                                  dispatch({ type: 'closeMenu' });
                                },
                              }}
                              icon={<LayerKindIcon kind="entity" isFrame />}
                            >
                              Add Canvas
                            </MenuRow>
                          ) : null}

                          {availableComponents.length > 0 && actions?.onInsertComponent ? (
                            <>
                              <MenuDivider />
                              <MenuHeading>
                                {activeSelectedLayer?.kind === 'insert'
                                  ? `Fill ${activeSelectedLayer.slotName ?? 'slot'}`
                                  : 'Insert Component'}
                              </MenuHeading>
                              {availableComponents.slice(0, 8).map((comp) => (
                                <MenuRow
                                  key={comp.name}
                                  root={{
                                    role: 'menuitem',
                                    'data-testid': `add-menu-insert-${comp.name}`,
                                    onClick: () =>
                                      handleInsertComponentFromAddMenu(comp.name, comp.file),
                                  }}
                                  icon={<LayerKindIcon kind="instance" />}
                                  meta={
                                    comp.propCount > 0 ? (
                                      <BadgePill>{comp.propCount}p</BadgePill>
                                    ) : null
                                  }
                                >
                                  {comp.label}
                                </MenuRow>
                              ))}
                            </>
                          ) : null}
                        </>
                      )}
                    </PopoverSurface>
                  </>
                ) : null}
              </div>
            ) : hasRealCanvases && props.onAddCanvas ? (
              <button
                type="button"
                className="dw-section-add-btn"
                title="Add canvas"
                aria-label="Add canvas"
                data-testid="add-canvas-btn"
                onClick={props.onAddCanvas}
              >
                <IconPlus />
              </button>
            ) : null}
          </div>
        ) : null}
        <div
          style={{
            flex: 1,
            minHeight: 0,
            overflowY: 'auto',
            padding: '0 0 8px',
          }}
        >
        {/* Framer-style Component Isolation Drill-In Breadcrumb */}
        {editingComponent ? (
        <>
          <ComponentDrillBar
            root={{ 'data-testid': 'component-drill-bar' }}
            back={
              <RowIconAction
                root={{
                  title: 'Back to Canvases',
                  onClick: () => {
                    dispatch({ type: 'setEditingComponent', id: null });
                    if (props.onExitComponentIsolation) {
                      props.onExitComponentIsolation();
                    } else if (
                      autoSelectedComponent ||
                      editingComponent.layers.some((l) => l.selected)
                    ) {
                      props.onDeselectEntity?.();
                    }
                  },
                }}
              >
                ←
              </RowIconAction>
            }
            icon={<LayerKindIcon kind="component" />}
            title={editingComponent.name}
            action={
              actions?.onAddSlot ? (
                <button
                  type="button"
                  className="dw-comp-drill-slot-btn"
                  title="Add a Slot to this Component"
                  data-testid="drill-add-slot-btn"
                  onClick={() => actions.onAddSlot!(editingComponent.id, 'children')}
                >
                  + Slot
                </button>
              ) : null
            }
          />
          {editingComponent.docText || (editingComponent.usedIn && editingComponent.usedIn.length > 0) ? (
            <div
              data-testid="component-doc-card"
              style={{
                margin: '6px 10px 8px',
                padding: '8px 10px',
                borderRadius: 8,
                border: '1px solid var(--dw-border, #24242c)',
                background: 'rgba(255, 255, 255, 0.025)',
                display: 'flex',
                flexDirection: 'column',
                gap: 6,
                fontSize: 11,
                lineHeight: 1.45,
                color: 'var(--dw-muted, #8d8c88)',
              }}
            >
              {editingComponent.docText ? (
                <div style={{ color: 'var(--dw-prose, #d4d3ce)' }}>{editingComponent.docText}</div>
              ) : null}
              {editingComponent.usedIn && editingComponent.usedIn.length > 0 ? (
                <div style={{ display: 'flex', flexWrap: 'wrap', gap: 4, alignItems: 'center' }}>
                  <span style={{ fontSize: 10, opacity: 0.75 }}>Used in:</span>
                  {editingComponent.usedIn.slice(0, 6).map((u, idx) => (
                    <BadgePill
                      key={`${u.file}:${u.line}:${idx}`}
                      root={{ title: `${u.file}:${u.line}` }}
                    >
                      {u.inComponent || u.file}:{u.line}
                    </BadgePill>
                  ))}
                  {editingComponent.usedIn.length > 6 ? (
                    <span style={{ fontSize: 10, opacity: 0.7 }}>
                      +{editingComponent.usedIn.length - 6} more
                    </span>
                  ) : null}
                </div>
              ) : null}
            </div>
          ) : null}
        </>
      ) : null}

        <div
          className="dw-entity-list"
          data-testid={useAstLayers ? 'ast-layers-list' : hasRealCanvases ? 'canvases-list' : 'entities-list'}
          onClick={(e) => {
            if (e.target === e.currentTarget) {
              props.onDeselectEntity?.();
            }
          }}
        >
          {frames.map((frame) => {
            const canvasExpanded = !isSectionCollapsed(`canvas:${frame.id}`);
            const byId = new Map(frame.layers.map((l) => [l.id, l]));
            const hasAnyNested = frame.layers.some((l) => l.hasChildren || (l.indent ?? 0) > 0);
            const hasSelectedLayer = frame.layers.some((l) => Boolean(l.selected));
            const canvasRowSelected = frame.selected && !hasSelectedLayer;

            const isHiddenByCollapse = (layer: LayerNode): boolean => {
              let pid = layer.parentId ?? null;
              const seen = new Set<string>();
              while (pid && !seen.has(pid)) {
                seen.add(pid);
                if (isKeyCollapsed(frame.id, pid)) return true;
                pid = byId.get(pid)?.parentId ?? null;
              }
              return false;
            };

            const visibleLayers = frame.layers.filter((l) => !isHiddenByCollapse(l));
            const showCanvasWrapper = frames.length > 1 || visibleLayers.length === 0;

            return (
              <div key={frame.id} className="dw-canvas-group">
                {showCanvasWrapper ? (
                  <div
                    role="button"
                    tabIndex={0}
                    className={`dw-entity-row dw-canvas-row${canvasRowSelected ? ' dw-entity-row--selected' : ''}`}
                    data-testid={frame.isRealCanvas ? `canvas-row-${frame.id}` : 'scene-canvas-root'}
                    aria-selected={canvasRowSelected}
                    onClick={() => {
                      if (frame.isRealCanvas) {
                        props.onSelectCanvas?.(frame.id);
                        props.onDeselectEntity?.();
                      } else {
                        props.onDeselectEntity?.();
                      }
                    }}
                    onKeyDown={(e) => {
                      if (e.key === 'Enter' || e.key === ' ') {
                        e.preventDefault();
                        if (frame.isRealCanvas) {
                          props.onSelectCanvas?.(frame.id);
                          props.onDeselectEntity?.();
                        } else {
                          props.onDeselectEntity?.();
                        }
                      }
                    }}
                  >
                    {frame.layers.length > 0 ? (
                      <button
                        type="button"
                        className="dw-entity-chevron"
                        title={canvasExpanded ? 'Collapse canvas' : 'Expand canvas'}
                        aria-expanded={canvasExpanded}
                        onClick={(e) => {
                          e.stopPropagation();
                          toggleSectionCollapse(`canvas:${frame.id}`);
                        }}
                      >
                        <IconChevron open={canvasExpanded} />
                      </button>
                    ) : (
                      <span className="dw-entity-chevron-spacer" aria-hidden="true" />
                    )}
                    <LayerKindIcon kind="entity" isFrame />
                    <span className="dw-entity-name dw-canvas-name">{frame.title}</span>
                    {frame.isRealCanvas && props.onDuplicateCanvas ? (
                      <button
                        type="button"
                        className="dw-entity-eye"
                        title={`Duplicate ${frame.title}`}
                        aria-label={`Duplicate ${frame.title}`}
                        data-testid={`duplicate-canvas-${frame.id}`}
                        onClick={(e) => {
                          e.stopPropagation();
                          props.onDuplicateCanvas!(frame.id);
                        }}
                      >
                        <svg width="12" height="12" viewBox="0 0 16 16" fill="none" stroke="currentColor" strokeWidth="1.4" strokeLinecap="round" strokeLinejoin="round" aria-hidden="true">
                          <rect x="5.5" y="5.5" width="8" height="8" rx="1.6" />
                          <path d="M10.5 5.5V3.9A1.4 1.4 0 0 0 9.1 2.5H3.9A1.4 1.4 0 0 0 2.5 3.9v5.2a1.4 1.4 0 0 0 1.4 1.4h1.6" />
                        </svg>
                      </button>
                    ) : null}
                    {frame.isRealCanvas && frames.length > 1 && props.onRemoveCanvas ? (
                      <button
                        type="button"
                        className="dw-entity-del"
                        title={`Delete ${frame.title}`}
                        aria-label={`Delete ${frame.title}`}
                        data-testid={`delete-canvas-${frame.id}`}
                        onClick={(e) => {
                          e.stopPropagation();
                          props.onRemoveCanvas!(frame.id);
                        }}
                      >
                        <IconTrash />
                      </button>
                    ) : null}
                  </div>
                ) : null}

                {(canvasExpanded || !showCanvasWrapper) && visibleLayers.length > 0 ? (
                  <div className={showCanvasWrapper ? 'dw-layer-children' : 'dw-layer-flat'}>
                    {visibleLayers.map((layer, layerIdx) => {
                      const isEntityKind =
                        layer.kind === 'entity' || layer.kind === 'plane' || layer.kind === 'element';
                      const isSelectableAstKind =
                        isEntityKind ||
                        layer.kind === 'component' ||
                        layer.kind === 'instance' ||
                        layer.kind === 'slot' ||
                        layer.kind === 'insert' ||
                        layer.kind === 'scene' ||
                        layer.kind === 'text';
                      const isActiveScene =
                        layer.kind === 'scene' &&
                        (layer.badge === 'Active' ||
                          (typeof layer.sceneIndex === 'number' &&
                            typeof actions?.activeSceneIndex === 'number' &&
                            layer.sceneIndex === actions.activeSceneIndex));
                      const isEmptyInsert =
                        layer.kind === 'insert' &&
                        (layer.slotState === 'empty' ||
                          (!layer.slotState && !layer.hasChildren));
                      const isFallbackPreview = Boolean(layer.isFallbackPreview);
                      const nestedLevel =
                        typeof layer.indent === 'number'
                          ? layer.indent
                          : layer.parentId
                            ? 1
                            : 0;
                      const layerKey = `${frame.id}:${layer.id}`;
                      const layerExpanded = !isKeyCollapsed(frame.id, layer.id);
                      const isRenaming = ui.renaming?.key === layerKey;
                      const canDrag = Boolean(
                        actions?.onMoveLayerNode &&
                          layer.sourceId &&
                          layer.kind !== 'insert' &&
                          !isFallbackPreview &&
                          !isRenaming,
                      );
                      const dropPos =
                        ui.dropIndicator &&
                        ui.dropIndicator.frameId === frame.id &&
                        ui.dropIndicator.targetId === layer.id
                          ? ui.dropIndicator.position
                          : null;

                      const pcKind = layer.kind === 'scene' ? 'canvas' : layer.kind;

                      const handleRowClick = (e?: React.MouseEvent<HTMLElement>) => {
                        if (isRenaming) return;
                        const additive = Boolean(e?.shiftKey);
                        if (frame.isRealCanvas && !frame.selected) {
                          props.onSelectCanvas?.(frame.id);
                        }
                        if (
                          !additive &&
                          layer.kind === 'scene' &&
                          typeof layer.sceneIndex === 'number' &&
                          actions?.onSelectSceneIndex
                        ) {
                          actions.onSelectSceneIndex(layer.sceneIndex);
                          // Expand the newly activated Canvas cleanly
                          dispatch({
                            type: 'setCollapsed',
                            key: layerKey,
                            collapsed: false,
                            selectionSig: selectedSignature,
                          });
                        }
                        if (isSelectableAstKind) {
                          props.onSelectEntity(layer.id, { additive });
                        } else if (layer.kind === 'state' && props.onActivateCanvasLayer) {
                          props.onActivateCanvasLayer(frame.id, layer.id);
                        } else if (frame.isRealCanvas) {
                          props.onSelectCanvas?.(frame.id);
                        }
                      };

                      const handleDragOver = (e: React.DragEvent<HTMLElement>) => {
                        if (!ui.draggedLayer || !actions?.onMoveLayerNode) return;
                        if (layer.virtual) return;
                        if (ui.draggedLayer.frameId !== frame.id) return;
                        if (ui.draggedLayer.id === layer.id) return;
                        if (isDescendant(byId, layer.id, ui.draggedLayer.id)) return;
                        const targetRef =
                          layer.kind === 'insert' ? (layer.virtId ?? layer.id) : layer.sourceId;
                        if (!targetRef) return;

                        e.preventDefault();
                        e.dataTransfer.dropEffect = 'move';
                        const rect = e.currentTarget.getBoundingClientRect();
                        const relY = rect.height > 0 ? (e.clientY - rect.top) / rect.height : 0.5;
                        let position: 'before' | 'inside' | 'after';
                        if (layer.kind === 'insert') {
                          position = 'inside';
                        } else if (relY < 0.25) {
                          position = 'before';
                        } else if (relY > 0.75) {
                          position = 'after';
                        } else if (canAcceptInsideDrop(layer.kind)) {
                          position = 'inside';
                        } else {
                          position = relY < 0.5 ? 'before' : 'after';
                        }
                        dispatch({
                          type: 'setDropIndicator',
                          indicator: { frameId: frame.id, targetId: layer.id, position },
                        });
                      };

                      const handleDropOnRow = (e: React.DragEvent<HTMLElement>) => {
                        e.preventDefault();
                        if (!ui.draggedLayer || !ui.dropIndicator || !actions?.onMoveLayerNode || layer.virtual) {
                          dispatch({ type: 'endDrag' });
                          return;
                        }
                        if (
                          ui.draggedLayer.id !== layer.id &&
                          !isDescendant(byId, layer.id, ui.draggedLayer.id)
                        ) {
                          const targetRef =
                            layer.kind === 'insert'
                              ? (layer.virtId ?? layer.id)
                              : (layer.sourceId ?? layer.id);
                          actions.onMoveLayerNode(
                            ui.draggedLayer.sourceId,
                            targetRef,
                            ui.dropIndicator.position,
                          );
                        }
                        dispatch({ type: 'endDrag' });
                      };

                      const handleContextMenu = (e: React.MouseEvent<HTMLElement>) => {
                        if (!actions || (!layer.sourceId && layer.kind !== 'insert')) return;
                        e.preventDefault();
                        e.stopPropagation();
                        const menuW = 216;
                        const menuH = 260;
                        const x = Math.max(8, Math.min(e.clientX, window.innerWidth - menuW));
                        const y = Math.max(8, Math.min(e.clientY, window.innerHeight - menuH));
                        dispatch({
                          type: 'openContextMenu',
                          menu: { x, y, frameId: frame.id, layer },
                        });
                      };

                      return (
                        <LayerRow
                          key={layerKey}
                          ref={
                            layer.selected
                              ? (el) => {
                                  if (el && lastScrolledSigRef.current !== layerKey) {
                                    lastScrolledSigRef.current = layerKey;
                                    // Defer scrollIntoView out of React's commit phase to avoid forcing a
                                    // synchronous full-document layout flush on every canvas click.
                                    if (typeof requestAnimationFrame === 'function') {
                                      requestAnimationFrame(() => {
                                        if (el.isConnected) {
                                          el.scrollIntoView({
                                            block: 'nearest',
                                            behavior: 'instant',
                                          });
                                        }
                                      });
                                    } else {
                                      el.scrollIntoView({
                                        block: 'nearest',
                                        behavior: 'instant',
                                      });
                                    }
                                  }
                                }
                              : undefined
                          }
                          depth={nestedLevel}
                          kind={pcKind}
                          selected={Boolean(layer.selected)}
                          activeCanvas={isActiveScene}
                          emptySlot={isEmptyInsert}
                          dim={Boolean(layer.hidden)}
                          drop={dropPos ?? 'none'}
                          root={{
                            role: 'button',
                            tabIndex: 0,
                            draggable: canDrag,
                            'data-testid': frame.isRealCanvas
                              ? `canvas-layer-${frame.id}-${layer.id}`
                              : useAstLayers
                                ? `ast-layer-${layer.id}`
                                : undefined,
                            'data-entity-id': isEntityKind ? layer.id : undefined,
                            'data-layer-id': layer.id,
                            'data-indent': nestedLevel,
                            'data-layer-kind': layer.kind,
                            'aria-selected': Boolean(layer.selected),
                            style:
                              isFallbackPreview || (nestedLevel === 0 && layerIdx > 0)
                                ? {
                                    ...(isFallbackPreview
                                      ? { opacity: 0.62, fontStyle: 'italic' as const }
                                      : {}),
                                    ...(nestedLevel === 0 && layerIdx > 0 ? { marginTop: 6 } : {}),
                                  }
                                : undefined,
                            title: isFallbackPreview
                              ? `${layer.name} · Default slot content (read-only preview)`
                              : (layer.kind === 'instance' ||
                                    (layer.kind === 'component' && !layer.hasChildren)) &&
                                  layer.componentRef
                                ? `${layer.name} · Instance of ${layer.componentRef} (double-click to edit)`
                                : layer.kind === 'insert'
                                  ? `Slot "${layer.slotName ?? layer.name}" (${layer.slotState ?? 'slot'}) · Drop layers or click + to fill`
                                  : layer.kind === 'scene'
                                    ? `Canvas · ${layer.name}`
                                    : isEntityKind && layer.selected
                                      ? `${layer.name} · Hold I to isolate`
                                      : layer.tagType &&
                                          layer.tagType.toLowerCase() !== layer.name.toLowerCase()
                                        ? `${layer.name} (${layer.tagType})`
                                        : layer.name,
                            onMouseEnter:
                              layer.toggleable || isSelectableAstKind
                                ? () => props.onHoverEntity(layer.id)
                                : undefined,
                            onMouseLeave:
                              layer.toggleable || isSelectableAstKind
                                ? () => props.onHoverEntity(null)
                                : undefined,
                            onClick: handleRowClick,
                            onDoubleClick: (e) => {
                              e.stopPropagation();
                              if (
                                (layer.kind === 'instance' ||
                                  (layer.kind === 'component' && !layer.hasChildren)) &&
                                layer.componentSourceId
                              ) {
                                drillIntoComponent(
                                  layer.componentSourceId,
                                  layer.componentRef ?? undefined,
                                );
                              } else if (!isFallbackPreview) {
                                startRename(frame.id, layer);
                              }
                            },
                            onContextMenu: handleContextMenu,
                            onDragStart: canDrag
                              ? (e) => {
                                  e.dataTransfer.effectAllowed = 'move';
                                  e.dataTransfer.setData('text/plain', layer.sourceId ?? layer.id);
                                  dispatch({
                                    type: 'startDrag',
                                    layer: {
                                      frameId: frame.id,
                                      id: layer.id,
                                      sourceId: layer.sourceId!,
                                    },
                                  });
                                }
                              : undefined,
                            onDragOver: handleDragOver,
                            onDragLeave: () => {
                              dispatch({ type: 'clearDropIfTarget', targetId: layer.id });
                            },
                            onDrop: handleDropOnRow,
                            onDragEnd: () => {
                              dispatch({ type: 'endDrag' });
                            },
                            onKeyDown: (e) => {
                              if (isRenaming) return;
                              if (e.key === 'Enter' || e.key === ' ') {
                                e.preventDefault();
                                handleRowClick();
                              }
                            },
                          }}
                          guides={
                            nestedLevel > 0 ? (
                              <>
                                {Array.from({ length: nestedLevel }, (_, idx) => (
                                  <span
                                    key={idx}
                                    aria-hidden="true"
                                    style={{
                                      position: 'absolute',
                                      left: 12 + idx * 14 + 7,
                                      top: 0,
                                      bottom: 0,
                                      width: 1,
                                      background:
                                        'var(--dw-border-hairline, rgba(255,255,255,0.075))',
                                      pointerEvents: 'none',
                                    }}
                                  />
                                ))}
                              </>
                            ) : null
                          }
                          chevron={
                            hasAnyNested ? (
                              layer.hasChildren ? (
                                <button
                                  type="button"
                                  className="dw-entity-chevron"
                                  title={layerExpanded ? 'Collapse' : 'Expand'}
                                  aria-expanded={layerExpanded}
                                  onClick={(e) => {
                                    e.stopPropagation();
                                    toggleCollapse(frame.id, layer.id);
                                  }}
                                >
                                  <IconChevron open={layerExpanded} />
                                </button>
                              ) : (
                                <span className="dw-entity-chevron-spacer" aria-hidden="true" />
                              )
                            ) : null
                          }
                          icon={
                            <LayerKindIcon
                              kind={layer.kind}
                              color={layer.color}
                              isActiveScene={isActiveScene}
                              hasChildren={layer.hasChildren}
                              tagType={layer.tagType ?? layer.name}
                            />
                          }
                          extra={
                            layer.hasScript ? (
                              <span
                                className="dw-layer-script-badge"
                                title="Has attached script"
                                aria-label="Script attached"
                              >
                                ⚡
                              </span>
                            ) : null
                          }
                          badge={
                            isActiveScene ? (
                              <span
                                className="dw-canvas-active-dot"
                                title="Active Canvas"
                                aria-label="Active Canvas"
                              />
                            ) : layer.badge &&
                              layer.badge !== 'Active' &&
                              !/^\d+\s+slots?$/i.test(layer.badge) ? (
                              <>
                                {layer.modified ? (
                                  <span
                                    className="dw-layer-modified-dot"
                                    data-testid="layer-modified-dot"
                                    title="Has declarative .pc overrides"
                                    aria-label="Modified"
                                  />
                                ) : null}
                                <BadgePill
                                  tone={
                                    layer.kind === 'slot' || layer.kind === 'insert'
                                      ? 'slot'
                                      : layer.kind === 'component'
                                        ? 'component'
                                        : 'neutral'
                                  }
                                  root={{
                                    title:
                                      layer.kind === 'state'
                                        ? `Click to toggle ${layer.name} state`
                                        : layer.badge,
                                  }}
                                >
                                  {layer.badge}
                                </BadgePill>
                              </>
                            ) : layer.modified ? (
                              <span
                                className="dw-layer-modified-dot"
                                data-testid="layer-modified-dot"
                                title="Has declarative .pc overrides"
                                aria-label="Modified"
                              />
                            ) : null
                          }
                          actions={
                            <>
                              {/* Inline 1-click Preview button on Canvas rows */}
                              {layer.kind === 'scene' &&
                              typeof layer.sceneIndex === 'number' &&
                              actions?.onPreviewCanvas ? (
                                <RowIconAction
                                  root={{
                                    title: `Preview "${layer.name}" (⌘P)`,
                                    'aria-label': `Preview ${layer.name}`,
                                    'data-testid': `preview-canvas-${layer.sceneIndex}`,
                                    onClick: (e) => {
                                      e.stopPropagation();
                                      actions.onPreviewCanvas!(layer.sceneIndex!);
                                    },
                                  }}
                                >
                                  <svg width="10" height="10" viewBox="0 0 16 16" fill="currentColor" aria-hidden="true">
                                    <path d="M4.5 2.8 13 8l-8.5 5.2V2.8Z" />
                                  </svg>
                                </RowIconAction>
                              ) : null}

                              {/* Inline 1-click Fill Slot (+) button on Instance Slot rows */}
                              {layer.kind === 'insert' &&
                              layer.instanceId &&
                              layer.slotName &&
                              actions?.onInsertIntoSlot &&
                              availableComponents.length > 0 ? (
                                <RowIconAction
                                  tone="slot"
                                  root={{
                                    title: `Insert into ${layer.slotName} slot`,
                                    'aria-label': `Fill ${layer.slotName} slot`,
                                    'data-testid': `fill-slot-${layer.id}`,
                                      onClick: (e) => {
                                        e.stopPropagation();
                                        const rect = e.currentTarget.getBoundingClientRect();
                                        dispatch({
                                          type: 'openSlotFillMenu',
                                          menu: {
                                            x: Math.min(rect.right + 6, window.innerWidth - 210),
                                            y: Math.min(rect.top, window.innerHeight - 240),
                                            instanceId: layer.instanceId!,
                                            slotName: layer.slotName!,
                                          },
                                        });
                                      },
                                  }}
                                >
                                  <IconPlus />
                                </RowIconAction>
                              ) : null}

                              {layer.toggleable ? (
                                <RowIconAction
                                  root={{
                                    title: layer.hidden ? `Show ${layer.name}` : `Hide ${layer.name}`,
                                    'aria-label': layer.hidden
                                      ? `Show ${layer.name}`
                                      : `Hide ${layer.name}`,
                                    'data-testid': frame.isRealCanvas
                                      ? `toggle-layer-${frame.id}-${layer.id}`
                                      : undefined,
                                    onClick: (e) => {
                                      e.stopPropagation();
                                      if (isEntityKind && !layer.virtual) {
                                        props.onToggleVisibility(layer.id);
                                      } else {
                                        const targetCanvasId =
                                          frame.isRealCanvas
                                            ? frame.id
                                            : (props.activeCanvasId ?? props.canvases?.[0]?.id ?? 'main');
                                        props.onToggleCanvasLayer?.(targetCanvasId, layer.id);
                                      }
                                    },
                                  }}
                                >
                                  <IconEye hidden={Boolean(layer.hidden)} />
                                </RowIconAction>
                              ) : null}

                              {layer.deletable ? (
                                <RowIconAction
                                  tone="danger"
                                  root={{
                                    title: `Delete ${layer.name}`,
                                    'aria-label': `Delete ${layer.name}`,
                                    'data-testid': `delete-entity-${layer.id}`,
                                    onClick: (e) => {
                                      e.stopPropagation();
                                      if (layer.sourceId && actions?.onDeleteLayerNode) {
                                        actions.onDeleteLayerNode(layer.sourceId);
                                      } else {
                                        props.onDeleteEntity(layer.id);
                                      }
                                    },
                                  }}
                                >
                                  <IconTrash />
                                </RowIconAction>
                              ) : null}
                            </>
                          }
                        >
                          {isRenaming ? (
                            <input
                              type="text"
                              className="dw-layer-rename-input"
                              value={ui.renaming?.draft ?? ''}
                              autoFocus
                              onClick={(e) => e.stopPropagation()}
                              onChange={(e) =>
                                dispatch({ type: 'setRenameDraft', draft: e.target.value })
                              }
                              onBlur={() => commitRename(layer)}
                              onKeyDown={(e) => {
                                e.stopPropagation();
                                if (e.key === 'Enter') {
                                  commitRename(layer);
                                } else if (e.key === 'Escape') {
                                  dispatch({ type: 'clearRename' });
                                }
                              }}
                            />
                          ) : (
                            layer.name
                          )}
                        </LayerRow>
                      );
                    })}
                  </div>
                ) : null}
              </div>
            );
          })}
        </div>
        </div>
      </div>
        </>
      ) : null}

      <KitPanelFooter
        left={
          <KitText
            role="mono"
            tone="faint"
            root={{
              style: {
                minWidth: 0,
                overflow: 'hidden',
                textOverflow: 'ellipsis',
                whiteSpace: 'nowrap',
              },
              title: props.activePcPagePath
                ? props.activePcPagePath.replace(/^\/+/, '').replace(/^pc\//, '')
                : props.projectTitle,
            }}
          >
            {props.activePcPagePath
              ? props.activePcPagePath.replace(/^\/+/, '').replace(/^pc\//, '')
              : props.projectTitle}
          </KitText>
        }
        right={
          props.pcPages && props.pcPages.length > 0 ? (
            <KitText
              role="mono"
              tone="faint"
              root={{ style: { whiteSpace: 'nowrap', flexShrink: 0 } }}
            >
              {props.pcPages.length} files
            </KitText>
          ) : null
        }
      />

      <LayerMenus
        slotFillMenu={slotFillMenu}
        contextMenu={contextMenu}
        actions={actions}
        availableComponents={availableComponents}
        dispatch={dispatch}
        drillIntoComponent={drillIntoComponent}
        startRename={startRename}
        onDeleteEntity={props.onDeleteEntity}
      />
    </FloatingPanel>
  );
}

export const LeftEntitiesPanel = memo(LeftEntitiesPanelInner);
