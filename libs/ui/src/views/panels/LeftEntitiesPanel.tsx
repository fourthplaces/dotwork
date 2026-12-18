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
  KitIconButton,
  KitText,
} from '../../studio-ui.dotproj/pc/kit-atoms.pc.tsx';
import {
  KitPanelFooter,
  KitPanelHeader,
  KitTab,
  KitTabBar,
} from '../../studio-ui.dotproj/pc/kit-chrome.pc.tsx';
import {
  IconChevronDown,
  IconFolder,
  IconHome,
  IconLayers,
  IconPanelLeft,
  IconSearch,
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
    tab: 'layers' | 'files';
    seenFilesNonce: number;
  }>({ tab: 'layers', seenFilesNonce: props.focusFilesSearchNonce ?? 0 });
  const lastScrolledSigRef = useRef<string>('');
  const scrollContainerRef = useRef<HTMLDivElement | null>(null);
  const [layerScrollWindow, setLayerScrollWindow] = useState<{ top: number; height: number }>({
    top: 0,
    height: 900,
  });

  const filesNonce = props.focusFilesSearchNonce ?? 0;
  const leftTab: 'layers' | 'files' =
    filesNonce > tabSelection.seenFilesNonce ? 'files' : tabSelection.tab;
  const setLeftTab = (next: 'layers' | 'files') =>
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
              role="body"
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
          <>
            {props.onOpenQuickFind ? (
              <KitIconButton
                size="xs"
                tone="ghost"
                root={{
                  title: 'Quick Find (⌘/)',
                  'aria-label': 'Quick Find',
                  'data-testid': 'left-panel-quick-find-btn',
                  onClick: props.onOpenQuickFind,
                }}
              >
                <IconSearch size="xs" />
              </KitIconButton>
            ) : null}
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
          </>
        }
      />

      {/* Canonical 2-Tab Left Panel Bar: Layers | Files (Components & Tokens live in ⌘/ Quick Find) */}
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

      {/* TAB 2: FILES NAVIGATOR (compiled Paperclip Metal or fallback) */}
      {leftTab === 'files' ? (
        props.pcPages && props.pcPages.length > 0 && props.onSelectPcPage ? (
          <div style={{ flex: 1, minHeight: 0, display: 'flex', flexDirection: 'column', overflow: 'hidden' }}>
            {props.filesNavigatorSlot ? (
              (props.filesNavigatorSlot as React.ReactNode)
            ) : (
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
            )}
          </div>
        ) : (
          <div style={{ flex: 1, padding: 16, color: 'var(--dw-inkMuted, var(--dw-muted))', fontSize: 'var(--dw-textCaption, 13px)' }}>
            Single-file workspace
          </div>
        )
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
              height: 32,
              padding: '0 8px 0 12px',
              flexShrink: 0,
            }}
          >
            <KitText role="micro" tone="faint">
              LAYERS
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
          ref={scrollContainerRef}
          onScroll={(e) => {
            const el = e.currentTarget;
            const bucketTop = Math.floor(el.scrollTop / 120) * 120;
            const height = el.clientHeight || 900;
            setLayerScrollWindow((prev) =>
              prev.top === bucketTop && Math.abs(prev.height - height) < 60
                ? prev
                : { top: bucketTop, height },
            );
          }}
          style={{
            flex: 1,
            minHeight: 0,
            overflowY: 'auto',
            padding: '4px 8px 10px',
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
                fontSize: 'var(--dw-textSmall, 12px)',
                lineHeight: 1.45,
                color: 'var(--dw-muted, #8d8c88)',
              }}
            >
              {editingComponent.docText ? (
                <div style={{ color: 'var(--dw-prose, #d4d3ce)' }}>{editingComponent.docText}</div>
              ) : null}
              {editingComponent.usedIn && editingComponent.usedIn.length > 0 ? (
                <div style={{ display: 'flex', flexWrap: 'wrap', gap: 4, alignItems: 'center' }}>
                  <span style={{ fontSize: 'var(--dw-textMicro, 11px)', opacity: 0.75 }}>Used in:</span>
                  {editingComponent.usedIn.slice(0, 6).map((u, idx) => (
                    <BadgePill
                      key={`${u.file}:${u.line}:${idx}`}
                      root={{ title: `${u.file}:${u.line}` }}
                    >
                      {u.inComponent || u.file}:{u.line}
                    </BadgePill>
                  ))}
                  {editingComponent.usedIn.length > 6 ? (
                    <span style={{ fontSize: 'var(--dw-textMicro, 11px)', opacity: 0.7 }}>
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
          {(() => {
            const LAYER_ROW_STRIDE_PX = 30;
            const VIRTUALIZE_THRESHOLD = 100;
            const OVERSCAN_ROWS = 20;

            // Single O(N) memoized visibility pass per frame + cumulative global row offsets
            // so virtualization works uniformly for both single-frame AND multi-frame documents.
            let runningRow = 0;
            const preparedFrames = frames.map((frame) => {
              const canvasExpanded = !isSectionCollapsed(`canvas:${frame.id}`);
              const byId = new Map<string, LayerNode>();
              let hasAnyNested = false;
              let hasSelectedLayer = false;
              for (const l of frame.layers) {
                byId.set(l.id, l);
                if (!hasAnyNested && (l.hasChildren || (l.indent ?? 0) > 0)) hasAnyNested = true;
                if (!hasSelectedLayer && l.selected) hasSelectedLayer = true;
              }
              const canvasRowSelected = frame.selected && !hasSelectedLayer;

              const hiddenCache = new Map<string, boolean>();
              const isHiddenByCollapse = (layer: LayerNode): boolean => {
                const cached = hiddenCache.get(layer.id);
                if (cached !== undefined) return cached;
                const pid = layer.parentId ?? null;
                if (!pid) {
                  hiddenCache.set(layer.id, false);
                  return false;
                }
                if (isKeyCollapsed(frame.id, pid)) {
                  hiddenCache.set(layer.id, true);
                  return true;
                }
                const parent = byId.get(pid);
                if (!parent) {
                  hiddenCache.set(layer.id, false);
                  return false;
                }
                // Cycle guard before recursing once per unique parent
                hiddenCache.set(layer.id, false);
                const hidden = isHiddenByCollapse(parent);
                hiddenCache.set(layer.id, hidden);
                return hidden;
              };

              const visibleLayers: LayerNode[] = [];
              for (const l of frame.layers) {
                if (!isHiddenByCollapse(l)) visibleLayers.push(l);
              }
              const showCanvasWrapper = frames.length > 1 || visibleLayers.length === 0;
              const headerRows = showCanvasWrapper ? 1 : 0;
              const layerStartRow = runningRow + headerRows;
              const renderedLayerCount = canvasExpanded || !showCanvasWrapper ? visibleLayers.length : 0;
              runningRow = layerStartRow + renderedLayerCount;
              return {
                frame,
                canvasExpanded,
                byId,
                hasAnyNested,
                canvasRowSelected,
                visibleLayers,
                showCanvasWrapper,
                layerStartRow,
              };
            });

            const totalRows = runningRow;
            const shouldVirtualize = totalRows > VIRTUALIZE_THRESHOLD;
            const maxScrollTop = shouldVirtualize
              ? Math.max(0, totalRows * LAYER_ROW_STRIDE_PX - layerScrollWindow.height)
              : 0;
            const effectiveScrollTop = shouldVirtualize
              ? Math.min(layerScrollWindow.top, maxScrollTop)
              : 0;
            const globalWinStart = shouldVirtualize
              ? Math.max(0, Math.floor(effectiveScrollTop / LAYER_ROW_STRIDE_PX) - OVERSCAN_ROWS)
              : 0;
            const globalWinEnd = shouldVirtualize
              ? Math.min(
                  totalRows,
                  Math.ceil((effectiveScrollTop + layerScrollWindow.height) / LAYER_ROW_STRIDE_PX) +
                    OVERSCAN_ROWS,
                )
              : totalRows;

            return preparedFrames.map(
              ({
                frame,
                canvasExpanded,
                byId,
                hasAnyNested,
                canvasRowSelected,
                visibleLayers,
                showCanvasWrapper,
                layerStartRow,
              }) => {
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

                {(canvasExpanded || !showCanvasWrapper) && visibleLayers.length > 0 ? (() => {
                  const winStart = shouldVirtualize
                    ? Math.max(0, Math.min(visibleLayers.length, globalWinStart - layerStartRow))
                    : 0;
                  const winEnd = shouldVirtualize
                    ? Math.max(winStart, Math.min(visibleLayers.length, globalWinEnd - layerStartRow))
                    : visibleLayers.length;
                  const slicedLayers = shouldVirtualize
                    ? visibleLayers.slice(winStart, winEnd)
                    : visibleLayers;
                  const topSpacerPx = shouldVirtualize && winStart > 0 ? winStart * LAYER_ROW_STRIDE_PX - 2 : 0;
                  const bottomSpacerPx =
                    shouldVirtualize && winEnd < visibleLayers.length
                      ? (visibleLayers.length - winEnd) * LAYER_ROW_STRIDE_PX - 2
                      : 0;
                  const selectedIdx = shouldVirtualize
                    ? visibleLayers.findIndex((l) => l.selected)
                    : -1;
                  const selectedGlobalRow = selectedIdx >= 0 ? layerStartRow + selectedIdx : -1;
                  const selectedKey =
                    selectedIdx >= 0 ? `${frame.id}:${visibleLayers[selectedIdx]!.id}` : '';
                  const needsScrollIntoWindow =
                    shouldVirtualize &&
                    selectedIdx >= 0 &&
                    (selectedIdx < winStart || selectedIdx >= winEnd) &&
                    lastScrolledSigRef.current !== selectedKey;

                  return (
                  <div
                    className={showCanvasWrapper ? 'dw-layer-children' : 'dw-layer-flat'}
                    ref={
                      needsScrollIntoWindow
                        ? () => {
                            const scrollEl = scrollContainerRef.current;
                            if (!scrollEl) return;
                            const targetTop = Math.max(
                              0,
                              selectedGlobalRow * LAYER_ROW_STRIDE_PX - (scrollEl.clientHeight || 600) / 2,
                            );
                            const applyScroll = () => {
                              if (scrollEl.isConnected) scrollEl.scrollTop = targetTop;
                            };
                            if (typeof requestAnimationFrame === 'function') {
                              requestAnimationFrame(applyScroll);
                            } else {
                              applyScroll();
                            }
                          }
                        : undefined
                    }
                  >
                    {topSpacerPx > 0 ? (
                      <div style={{ height: topSpacerPx, flexShrink: 0 }} aria-hidden="true" />
                    ) : null}
                    {slicedLayers.map((layer, localIdx) => {
                      const layerIdx = winStart + localIdx;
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
                          guides={null}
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
                    {bottomSpacerPx > 0 ? (
                      <div style={{ height: bottomSpacerPx, flexShrink: 0 }} aria-hidden="true" />
                    ) : null}
                  </div>
                  );
                })() : null}
              </div>
            );
            });
          })()}
        </div>
        </div>
        {props.engines && props.engines.length > 1 ? (
          <section
            className="dw-left-section dw-engine-section"
            data-testid="left-engine-section"
            style={{
              position: 'relative',
              zIndex: 12,
              padding: '8px 10px',
              borderTop: '1px solid var(--dw-borderHairline, rgba(255,255,255,0.075))',
              flexShrink: 0,
            }}
          >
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
                      <span
                        aria-hidden="true"
                        style={{
                          display: 'inline-flex',
                          alignItems: 'center',
                          justifyContent: 'center',
                          color: 'var(--dw-inkMuted, var(--dw-muted))',
                          transform: engineMenuOpen ? 'rotate(180deg)' : 'rotate(0deg)',
                          transition: 'transform 120ms ease',
                          flexShrink: 0,
                        }}
                      >
                        <IconChevronDown size="xs" />
                      </span>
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
                          className="dw-states-menu dw-states-menu--up"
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
