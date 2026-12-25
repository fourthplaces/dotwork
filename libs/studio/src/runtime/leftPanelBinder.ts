// Pure zero-React Left Sidebar binder (`mountLeftSidebarView` + nested `mountFilesNavPanel`).

import type { DropPlacement } from '@dotwork/stage-protocol';
import {
  createLayerTreeInteractionsExtern,
  createNestedMountExtern,
  createPanelResizeGripExtern,
  createPanelRevealRail,
  mountFilesNavPanel,
  mountLeftSidebarView,
  type LeftLayerTreeActions,
  type LeftPcSearchSymbol,
  type LeftSidebarSection,
} from '@dotwork/ui/metal';
import { enterComponentWorkshop } from '../app/componentWorkshop.ts';
import {
  selectActiveProject,
  selectEntityRows,
  selectFocusedEntity,
} from '../app/selectors.ts';
import {
  resolveCanonicalLayerLockPath,
  resolveFieldLockStatus,
  resolveToggleLockTarget,
} from '../domains/session/fieldLocks.ts';
import {
  createFilesNavContext,
  type FilesNavContextHandle,
} from '../machines/contexts/filesNav.gen.ts';
import { filesNavIo } from '../machines/contexts/filesNav.io.ts';
import { createFilesNavPure } from '../machines/contexts/filesNav.pure.ts';
import {
  createLeftSidebarContext,
  type LeftSidebarContextHandle,
} from '../machines/contexts/leftSidebar.gen.ts';
import { leftSidebarPure } from '../machines/contexts/leftSidebar.pure.ts';
import { planComponentDropOps, planLayerElementInsert } from '../session/pcInsert.ts';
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
import type { StudioBinder, StudioMountEnv } from './studioBindingsTypes.ts';

export function createLeftPanelBinder(hostEl: HTMLElement, env: StudioMountEnv): StudioBinder {
  const { studio, scheduler } = env;
  let mode: 'hidden' | 'collapsed' | 'open' = 'hidden';
  let leftCtx: LeftSidebarContextHandle | null = null;
  let leftMount: { destroy(): void } | null = null;
  let unsubLeftBus: (() => void) | null = null;
  let onLeftKeyDown: ((e: KeyboardEvent) => void) | null = null;

  let filesNavCtx: FilesNavContextHandle | null = null;
  let unsubFilesBus: (() => void) | null = null;

  let currentWidth = 260;
  let currentBackHome: (() => void) | undefined;
  let currentLayerActions: LeftLayerTreeActions = {};
  let currentStyleSections: LeftSidebarSection[] = [];
  let currentSelectEntity: (entityId: string, opts?: { additive?: boolean }) => void = () => {};
  let currentEffectivePcPages: ReturnType<typeof env.getPcPages> = [];
  let currentEffectiveActivePcPath: string | null | undefined = null;
  let currentEffectivePcSearchSymbols: LeftPcSearchSymbol[] = [];
  let currentLayerLockPaths = new Map<string, string>();
  let seenFocusSearchNonce = 0;

  const syncFilesNav = (focusSearchNonce = 0) => {
    if (!filesNavCtx) return;
    filesNavCtx.in.synced({
      entries: currentEffectivePcPages ?? [],
      activePath: currentEffectiveActivePcPath ?? null,
      symbols: currentEffectivePcSearchSymbols,
      embedded: true,
      canCreate: Boolean(env.onCreatePcPage),
      canRename: Boolean(env.onPcRefactor),
      canDelete: Boolean(env.onPcRefactor),
    });
    if (focusSearchNonce !== seenFocusSearchNonce) {
      seenFocusSearchNonce = focusSearchNonce;
      if (focusSearchNonce > 0) filesNavCtx.in.focusSearchRequested();
    }
  };

  const teardownOpen = () => {
    if (onLeftKeyDown && typeof window !== 'undefined') {
      window.removeEventListener('keydown', onLeftKeyDown, true);
      onLeftKeyDown = null;
    }
    leftMount?.destroy();
    leftMount = null;
    unsubFilesBus?.();
    unsubFilesBus = null;
    filesNavCtx?.dispose();
    filesNavCtx = null;
    unsubLeftBus?.();
    unsubLeftBus = null;
    leftCtx?.dispose();
    leftCtx = null;
    hostEl.replaceChildren();
  };

  const mountOpen = () => {
    teardownOpen();
    const ctx = createLeftSidebarContext({ pure: leftSidebarPure, group: studio.group });
    leftCtx = ctx;
    if (typeof window !== 'undefined') {
      onLeftKeyDown = (e: KeyboardEvent) => {
        if (e.key !== 'Escape') return;
        const ui = ctx.views.ui();
        if (ui.addMenuOpen || ui.engineMenuOpen || ui.slotFillOpen || ui.contextMenuOpen) {
          e.preventDefault();
          e.stopPropagation();
          ctx.in.closeMenusClicked();
        }
      };
      window.addEventListener('keydown', onLeftKeyDown, true);
    }

    unsubLeftBus = studio.bus.subscribe((fact, payload) => {
      if (fact === 'leftSidebar/lsHoverChanged') {
        studio.contexts.selection.in.entityHovered({
          entityId: (payload.emitHoverId as string | null) ?? null,
        });
        return;
      }
      if (fact !== 'leftSidebar/lsCommand') return;
      const cmd = String(payload.emitCmd ?? '');
      const a = String(payload.emitA ?? '');
      const b = String(payload.emitB ?? '');
      const c = String(payload.emitC ?? '');
      if (!cmd) return;
      const la = currentLayerActions;
      switch (cmd) {
        case 'backHome':
          currentBackHome?.();
          break;
        case 'openQuickFind':
          studio.contexts.studioShell.in.quickFindOpened({ initialQuery: '' });
          break;
        case 'toggleOpen':
          studio.contexts.studioShell.in.panelToggled({ side: 'left' });
          break;
        case 'exitFocus':
          studio.contexts.selection.in.entityFocusExited();
          break;
        case 'addCanvas':
          studio.actions.addCanvas();
          break;
        case 'duplicateCanvas':
          studio.actions.duplicateCanvas(a);
          break;
        case 'removeCanvas':
          studio.actions.removeCanvas(a);
          break;
        case 'selectCanvas':
          studio.actions.selectCanvas(a);
          break;
        case 'createComponent':
          la.onCreateComponent?.(a);
          break;
        case 'addSlot':
          la.onAddSlot?.(a, b || 'children');
          break;
        case 'insertElement':
          la.onInsertElement?.(a, b || undefined);
          break;
        case 'insertComponent':
          la.onInsertComponent?.(a, b || undefined, c || undefined);
          break;
        case 'insertIntoSlot': {
          const [compName, compFile] = c.split('\0');
          if (compName) la.onInsertIntoSlot?.(a, b, compName, compFile || undefined);
          break;
        }
        case 'exitComponentIsolation':
          studio.contexts.selection.in.scopePopped();
          break;
        case 'selectPcPage':
          env.onSelectPcPage?.(a);
          break;
        case 'sectionSelect': {
          const sec = currentStyleSections.find((s) => s.id === a);
          const item = sec?.items.find((i) => i.id === b);
          if (sec && item) sec.onSelect(item);
          break;
        }
        case 'sectionSpawn': {
          const sec = currentStyleSections.find((s) => s.id === a);
          const item = sec?.items.find((i) => i.id === b);
          if (sec && item) sec.onSpawnAsCanvas?.(item);
          break;
        }
        case 'selectLayer': {
          const [isRealStr, kind, sceneIdxStr, addStr] = c.split(':');
          const isReal = isRealStr === '1';
          const additive = addStr === '1';
          if (isReal) studio.actions.selectCanvas(a);
          if (!additive && kind === 'scene' && sceneIdxStr !== '') {
            la.onSelectSceneIndex?.(Number(sceneIdxStr));
          }
          if (kind === 'state') {
            studio.actions.activateCanvasLayer(a, b);
          } else {
            currentSelectEntity(b, { additive });
          }
          break;
        }
        case 'goToMainComponent':
          la.onGoToMainComponent?.(a, b, c || undefined);
          break;
        case 'previewCanvas':
          if (a !== '') la.onPreviewCanvas?.(Number(a));
          break;
        case 'toggleVisibility':
          studio.actions.toggleEntityVisibility(a);
          break;
        case 'toggleLockLayer': {
          const lockPath = currentLayerLockPaths.get(a) ?? (b ? currentLayerLockPaths.get(b) : undefined);
          if (lockPath && env.onToggleFieldLock && env.getSessionClient()) {
            const stNow = studio.getState();
            const resolved = resolveToggleLockTarget(stNow.session.fieldLocks, lockPath);
            if (resolved) {
              env.onToggleFieldLock(resolved.path, resolved.nextLocked, c || a);
            }
          }
          break;
        }
        case 'toggleCanvasLayer':
          studio.actions.toggleCanvasLayer(a, b);
          break;
        case 'deleteLayerNode':
          la.onDeleteLayerNode?.(a);
          break;
        case 'deleteEntity':
          studio.actions.deleteEntity(a);
          break;
        case 'renameLayerNode':
          la.onRenameLayerNode?.(a, b);
          break;
        case 'moveLayerNode':
          la.onMoveLayerNode?.(a, b, (c as 'before' | 'inside' | 'after') || 'inside');
          break;
        case 'selectEngine':
          env.onSelectEngine?.(a);
          break;
        case 'centerInCanvas':
          la.onCenterInCanvas?.(a);
          break;
        case 'convertToComponent':
          la.onConvertToComponent?.(a, b);
          break;
        case 'convertToSlot':
          la.onConvertToSlot?.(a, b);
          break;
        case 'unwrapSlot':
          la.onUnwrapSlot?.(a);
          break;
        case 'detachInstance':
          la.onDetachInstance?.(a);
          break;
        case 'duplicateLayerNode':
          la.onDuplicateLayerNode?.(a);
          break;
      }
    });

    leftMount = mountLeftSidebarView(hostEl, ctx, {
      scheduler,
      externs: {
        '@dotwork/ui/LeftResizeGrip': createPanelResizeGripExtern('left', () => ({
          width: currentWidth,
          minWidth: 200,
          maxWidth: 460,
          onResize: (nextWidth) =>
            studio.contexts.studioShell.in.panelResized({ side: 'left', width: nextWidth }),
        })),
        '@dotwork/ui/FilesNavSlot': createNestedMountExtern((slotEl) => {
          const fc = createFilesNavContext({
            pure: createFilesNavPure(),
            io: filesNavIo,
            ports: {
              refactorPort: {
                refactor: (req, opts) =>
                  env.onPcRefactor
                    ? env.onPcRefactor(req, opts)
                    : Promise.resolve(null),
              },
            },
            group: studio.group,
          });
          filesNavCtx = fc;
          const myInstance = fc.instanceKey;
          const myGeneration = fc.mountGeneration;
          syncFilesNav();
          unsubFilesBus = studio.bus.subscribe((fact, payload, meta) => {
            if (meta && (meta.sourceInstance !== myInstance || meta.mountGeneration !== myGeneration)) {
              return;
            }
            if (fact === 'filesNav/fnFileSelected') {
              const path = String(payload.emitPath ?? '');
              if (path) env.onSelectPcPage?.(path);
            } else if (fact === 'filesNav/fnSearchSelected') {
              const path = String(payload.emitPath ?? '');
              const focusComponent = (payload.emitFocusComponent as string | null) ?? undefined;
              const mixinName = (payload.emitMixinName as string | null) ?? undefined;
              if (mixinName && path) {
                studio.contexts.stage.in.styleMixinSelected({
                  mixin: { file: path, name: mixinName, activeVariant: null },
                });
                studio.contexts.studioShell.in.rightTabSelected({ tab: 'design' });
              } else if (path) {
                env.onSelectPcPage?.(path, focusComponent);
              }
            } else if (fact === 'filesNav/fnFileCreated') {
              const path = String(payload.emitPath ?? '');
              if (path) env.onCreatePcPage?.(path);
            }
          });
          const mounted = mountFilesNavPanel(slotEl, fc, { scheduler });
          return {
            destroy() {
              mounted.destroy();
              unsubFilesBus?.();
              unsubFilesBus = null;
              if (filesNavCtx === fc) filesNavCtx = null;
              fc.dispose();
            },
          };
        }),
        '@dotwork/ui/LayerTreeInteractions': createLayerTreeInteractionsExtern(() => ({
          onContextMenu: (frameId, layerId, x, y) =>
            leftCtx?.in.layerContextMenuOpened({ frameId, layerId, x, y }),
          onShiftSelect: (frameId, layerId) =>
            leftCtx?.in.layerShiftClicked({ frameId, layerId }),
          onSlotFillAnchor: (instanceId, slotName, x, y) =>
            leftCtx?.in.slotFillMenuOpened({ instanceId, slotName, x, y }),
          onDragStart: (frameId, layerId, sourceId) =>
            leftCtx?.in.layerDragStarted({ frameId, layerId, sourceId }),
          onDragOver: (frameId, targetId, position) =>
            leftCtx?.in.layerDragOver({ frameId, targetId, position }),
          onDragLeave: (targetId) => leftCtx?.in.layerDragLeft({ targetId }),
          onDrop: (frameId, targetId) => leftCtx?.in.layerDropped({ frameId, targetId }),
          onDragEnd: () => leftCtx?.in.layerDragEnded(),
        })),
      },
    });
  };

  let revealHandle: ReturnType<typeof createPanelRevealRail> | null = null;

  const mountCollapsed = (backHome?: () => void) => {
    teardownOpen();
    revealHandle?.destroy();
    const handle = createPanelRevealRail({
      toggleTitle: 'Show layers (⌘[)',
      toggleTestId: 'reveal-left-panel-btn',
      showHome: Boolean(backHome),
      sideRight: false,
      iconRight: false,
    });
    handle.onSignal?.('homeClicked', () => currentBackHome?.());
    handle.onSignal?.('toggleClicked', () =>
      studio.contexts.studioShell.in.panelToggled({ side: 'left' }),
    );
    revealHandle = handle;
    hostEl.replaceChildren(handle.root);
  };

  const sync = () => {
    const st = studio.getState();
    const project = selectActiveProject(st);
    const historyActive = env.historyReel.isActive();
    const open = st.workspace.leftPanelOpen;
    const previewMode = st.workspace.previewMode;
    const backHome = env.onBackHome ?? (env.getHideHome() ? undefined : () => studio.actions.goHome());
    currentBackHome = backHome;

    if (!project || previewMode || historyActive) {
      if (mode !== 'hidden') {
        revealHandle?.destroy();
        revealHandle = null;
        teardownOpen();
        mode = 'hidden';
      }
      return;
    }

    if (!open) {
      if (mode !== 'collapsed') {
        mountCollapsed(backHome);
        mode = 'collapsed';
      } else {
        revealHandle?.update({ showHome: Boolean(backHome) });
      }
      return;
    }

    if (mode !== 'open') {
      revealHandle?.destroy();
      revealHandle = null;
      mountOpen();
      mode = 'open';
    }
    if (!leftCtx) return;

    currentWidth = st.workspace.leftPanelWidth;
    const entities = selectEntityRows(st);
    const focused = selectFocusedEntity(st);
    const selectedEntityId = st.selection.entityId;
    const selectedEntityIds = st.selection.entityIds;
    const focusedEntityId = st.selection.focusedEntityId;
    const activeSceneIndex = st.stage.sceneIndex;
    const canvases = st.stage.canvases;
    const activeCanvasId = st.stage.activeCanvasId;
    const playtest = st.stage.playtest;
    const pcInterface = st.stage.pcInterface;
    const selectedStyleMixin = st.stage.selectedStyleMixin;
    const pcTree = st.session.pcTree;
    const scopeStack = st.selection.scopeStack;
    const mountedArtifacts = st.stage.mountedArtifacts;
    const runtimeLayers = st.stage.runtimeLayers;
    const stageRects = st.stage.rects;

    const topScope = scopeStack.length > 1 ? scopeStack[scopeStack.length - 1]! : null;
    const activeCompScope = topScope && topScope.kind === 'component' ? topScope : null;

    const effectivePcPages = env.getPcPages() ?? st.session.pcPages;
    const effectiveActivePcPath = env.getActivePcPagePath() ?? st.session.activePcPath;
    currentEffectivePcPages = effectivePcPages;
    currentEffectiveActivePcPath = effectiveActivePcPath;

    const explicitSymbols = env.getPcSearchSymbols();
    const storePcProjectIndex = st.session.pcProjectIndex;
    if (explicitSymbols) {
      currentEffectivePcSearchSymbols = explicitSymbols;
    } else if (storePcProjectIndex) {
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
      currentEffectivePcSearchSymbols = out;
    } else {
      currentEffectivePcSearchSymbols = [];
    }

    const styleEntries: Array<{ file: string; name: string; label: string }> = [];
    const seenMixins = new Set<string>();
    const pushMixin = (file: string, name: string, isPublic?: boolean) => {
      const key = `${file}::${name}`;
      if (seenMixins.has(key)) return;
      seenMixins.add(key);
      styleEntries.push({ file, name, label: isPublic ? name : `${name} (local)` });
    };
    for (const sm of pcInterface?.styleMixins ?? []) pushMixin(sm.file, sm.name, sm.isPublic);
    for (const sl of storePcProjectIndex?.styleLibraries ?? []) {
      for (const sName of sl.styles ?? []) pushMixin(sl.path, sName, true);
    }
    const styleSections: LeftSidebarSection[] =
      styleEntries.length > 0
        ? [
            {
              id: 'pc-styles',
              title: 'Styles',
              items: styleEntries.map((e) => ({
                id: `${e.file}::${e.name}`,
                label: e.label,
                active: selectedStyleMixin?.file === e.file && selectedStyleMixin?.name === e.name,
              })),
              onSelect: (item) => {
                const hit = styleEntries.find((e) => `${e.file}::${e.name}` === item.id);
                if (!hit) return;
                studio.contexts.stage.in.styleMixinSelected({
                  mixin: { file: hit.file, name: hit.name, activeVariant: null },
                });
              },
            },
          ]
        : [];
    currentStyleSections = styleSections;

    const engineScenes = (playtest?.variants ?? []).filter(
      (v) =>
        v.lifecycle !== 'ephemeral' &&
        v.kind !== 'flag' &&
        !v.group &&
        v.lifecycle !== 'saved',
    );

    const activeTargetId = project.targetId ?? pcTree?.target ?? null;
    const activeCaps = activeTargetId
      ? env.engineRegistry.get(activeTargetId)?.capabilities ?? null
      : null;
    const hiddenLayerTags = activeCaps?.hiddenLayerTags;
    const defaultRootTag = activeCaps?.defaultElementTag ?? 'div';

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

    const split =
      pcTree && pcTree.nodes.length > 0
        ? (() => {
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
          })()
        : (() => {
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
          })();

    const acceptsChildTargets = activeCaps?.supportsChildMounts
      ? activeCaps.composition?.acceptsChildTargets?.length
        ? activeCaps.composition.acceptsChildTargets
        : env.engineRegistry
            .capabilities()
            .filter((c) => c.targetId !== activeTargetId && Boolean(c.composition?.mountable))
            .map((c) => c.targetId)
      : undefined;

    const availableComponents = listAvailableComponents(pcTree, pcInterface, acceptsChildTargets);
    const revealedTarget = st.session.activeBeacon?.stop.target;
    const revealedLayerId = revealedTarget?.kind === 'layer' ? revealedTarget.id : null;

    const mutate = env.onPcLayerMutate;
    const activeLayerScope = scopeStack.length > 1 ? scopeStack[scopeStack.length - 1]! : null;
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
        if (box) studio.actions.centerBox(box, false);
        else studio.actions.focusTarget({ targetId: runtimeId, select: true });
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
          onSelectPcPage: env.onSelectPcPage,
          fallbackSelectEntity: true,
        });
      },
      ...(mutate
        ? {
            onCreateComponent: (name, rootTag) =>
              mutate(
                { op: 'createComponent', name, isPublic: true, rootTag: rootTag ?? defaultRootTag },
                `Create component ${name}`,
              ),
            onConvertToComponent: (nodeId, name) =>
              mutate({ op: 'convertToComponent', elementId: nodeId, name }, `Create component ${name}`),
            onDetachInstance: (instanceId) =>
              mutate({ op: 'detachInstance', instanceId }, 'Detach instance'),
            onConvertToSlot: (nodeId, name) =>
              mutate({ op: 'convertToSlot', elementId: nodeId, name }, `Convert to slot ${name}`),
            onUnwrapSlot: (slotId) => mutate({ op: 'unwrapSlot', slotId }, 'Unwrap slot'),
            onAddSlot: (parentId, name) => mutate({ op: 'addSlot', parentId, name }, `Add slot ${name}`),
            onInsertIntoSlot: (instanceId, slotName, componentName, componentFile) =>
              insertComponentVia(componentName, componentFile, {
                kind: 'inside',
                slot: slotName,
                owner: {
                  targetId: '',
                  surfaceId: 'main',
                  mountPath: [],
                  runtimeId: instanceId,
                  sourceId: instanceId,
                },
              }),
            onInsertComponent: (componentName, targetParentId, componentFile) =>
              insertComponentVia(componentName, componentFile, null, targetParentId),
            onInsertElement: (tag, targetParentId) => {
              const activeScope = scopeStack.length > 1 ? scopeStack[scopeStack.length - 1]! : null;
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
              mutate({ op: 'moveNode', nodeId, targetId, position }, `Move layer ${position}`),
            onRenameLayerNode: (nodeId, name) => {
              const compNode = pcTree?.nodes.find(
                (n) => n.kind === 'component' && (n.sourceId === nodeId || n.virtId === nodeId),
              );
              const activeFile = pcTree?.entry ?? effectiveActivePcPath;
              if (compNode && activeFile && env.onPcRefactor && compNode.label !== name) {
                void env.onPcRefactor({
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
            onDeleteLayerNode: (nodeId) => mutate({ op: 'deleteNode', nodeId }, 'Delete layer'),
          }
        : {}),
    };
    currentLayerActions = layerActions;

    currentSelectEntity = (entityId, opts) => {
      const selMode = opts?.additive ? 'toggle' : 'replace';
      const parsedMountChild = parseMountedChildLayerId(entityId);
      if (parsedMountChild) {
        const mountNode = resolvePcNodeByRuntimeId(pcTree, parsedMountChild.mountVirtId);
        const compName = mountNode?.componentRef ?? mountNode?.tagType ?? null;
        const matchedArt = findMountedArtifactEntry(mountedArtifacts, compName)?.[1] ?? null;
        const layerRow = split.canvasLayers?.find((l) => l.id === entityId) ?? null;
        studio.actions.selectEntity(entityId, {
          ref: {
            targetId: matchedArt?.targetId ?? 'unknown',
            surfaceId: 'main',
            mountPath: [parsedMountChild.mountVirtId],
            runtimeId: parsedMountChild.childRuntimeId,
            virtId: entityId,
            sourceId: layerRow?.sourceId ?? parsedMountChild.childRuntimeId,
          },
          mode: selMode,
        });
        return;
      }
      studio.actions.selectEntity(entityId, { mode: selMode });
    };

    const activeComponentId =
      activeCompScope?.componentSourceId ??
      activeCompScope?.componentVirtId ??
      activeCompScope?.componentName ??
      null;

    // Build canonical FieldLock path map for all visible layers (Paperclip + non-PC engines)
    const lockPathMap = new Map<string, string>();
    const lockedLayerIds: string[] = [];
    const activeLocks = st.session.fieldLocks;
    const defaultPcFile = pcTree?.entry ?? effectiveActivePcPath ?? project.pcPath ?? null;
    const designId = project.id || 'main';
    const registerLayerLock = (
      layerId: string,
      opts: {
        pcNode?: {
          sourceFile?: string | null;
          sourceId?: string | null;
          kind?: string | null;
          label?: string | null;
        } | null;
        sourceId?: string | null;
        kind?: string | null;
        name?: string | null;
        file?: string | null;
      },
    ) => {
      const lockPath = resolveCanonicalLayerLockPath({
        pcNode: opts.pcNode,
        fallbackSourceId: pcTree ? opts.sourceId : null,
        fallbackKind: opts.kind,
        fallbackName: opts.name,
        fallbackFilePath: opts.file ?? defaultPcFile,
        designId,
        entityId: layerId,
      });
      if (!lockPath) return;
      lockPathMap.set(layerId, lockPath);
      if (opts.sourceId) lockPathMap.set(opts.sourceId, lockPath);
      if (resolveFieldLockStatus(activeLocks, lockPath).locked) {
        lockedLayerIds.push(layerId);
        if (opts.sourceId && opts.sourceId !== layerId) lockedLayerIds.push(opts.sourceId);
      }
    };
    const walkAstForLocks = (
      nodes: ReadonlyArray<{
        id: string;
        sourceId?: string;
        kind?: string;
        name?: string;
        children?: ReadonlyArray<any>;
      }> | null,
    ) => {
      if (!nodes) return;
      for (const node of nodes) {
        const pcNode =
          resolvePcNodeByRuntimeId(pcTree, node.id, activeSceneIndex) ??
          (node.sourceId ? resolvePcNodeByRuntimeId(pcTree, node.sourceId, activeSceneIndex) : null);
        registerLayerLock(node.id, {
          pcNode,
          sourceId: node.sourceId ?? pcNode?.sourceId ?? null,
          kind: node.kind ?? pcNode?.kind ?? null,
          name: node.name ?? pcNode?.label ?? null,
          file: pcNode?.sourceFile ?? defaultPcFile,
        });
        if (node.children?.length) walkAstForLocks(node.children);
      }
    };
    const hasSessionClient = Boolean(env.getSessionClient());
    if (hasSessionClient) {
      walkAstForLocks(split.canvasLayers ?? null);
    }
    currentLayerLockPaths = lockPathMap;

    leftCtx.in.synced({
      width: currentWidth,
      projectTitle: project.title,
      focusedEntityName: focused?.name ?? null,
      entities,
      astLayers: split.canvasLayers ?? null,
      componentDefinitions: split.components,
      activeComponentId,
      revealedLayerId,
      defaultCollapsedIds: split.defaultCollapsedIds,
      availableComponents: layerActions.availableComponents ?? [],
      activeSceneIndex: layerActions.activeSceneIndex ?? null,
      engines: env.getEngines() ?? [],
      activeEngineId: env.getActiveEngineId() ?? null,
      sections: styleSections.map((s) => ({
        id: s.id,
        title: s.title,
        canSpawn: Boolean(s.onSpawnAsCanvas),
        items: s.items,
      })),
      canvases,
      activeCanvasId,
      activePcPagePath: effectiveActivePcPath ?? null,
      pcPageCount: effectivePcPages?.length ?? 0,
      focusFilesSearchNonce: 0,
      canBackHome: Boolean(backHome),
      canQuickFind: true,
      canAddCanvas: true,
      canDuplicateCanvas: true,
      canRemoveCanvas: true,
      canCreateComponent: Boolean(layerActions.onCreateComponent),
      canConvertToComponent: Boolean(layerActions.onConvertToComponent),
      canDetachInstance: Boolean(layerActions.onDetachInstance),
      canConvertToSlot: Boolean(layerActions.onConvertToSlot),
      canUnwrapSlot: Boolean(layerActions.onUnwrapSlot),
      canAddSlot: Boolean(layerActions.onAddSlot),
      canInsertIntoSlot: Boolean(layerActions.onInsertIntoSlot),
      canInsertComponent: Boolean(layerActions.onInsertComponent),
      canInsertElement: Boolean(layerActions.onInsertElement),
      canMoveLayerNode: Boolean(layerActions.onMoveLayerNode),
      canRenameLayerNode: Boolean(layerActions.onRenameLayerNode),
      canDuplicateLayerNode: Boolean(layerActions.onDuplicateLayerNode),
      canDeleteLayerNode: Boolean(layerActions.onDeleteLayerNode),
      canGoToMainComponent: Boolean(layerActions.onGoToMainComponent),
      canCenterInCanvas: Boolean(layerActions.onCenterInCanvas),
      canSelectSceneIndex: Boolean(layerActions.onSelectSceneIndex),
      canPreviewCanvas: Boolean(layerActions.onPreviewCanvas),
      canSelectPcPage: Boolean(env.onSelectPcPage),
      canLockLayer: Boolean(env.onToggleFieldLock && hasSessionClient && lockPathMap.size > 0),
      lockedLayerIds,
    });
    syncFilesNav();
  };

  return {
    sync,
    dispose() {
      teardownOpen();
      mode = 'hidden';
    },
  };
}
