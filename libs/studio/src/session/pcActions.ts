import type { BookDocument } from '@dotwork/particle-host/protocol';
import type { DropSource, DropTarget, RenderEnginePlugin, StageHost } from '@dotwork/stage-protocol';
import type { SaveColorTokenRequest, SaveColorTokenResult } from '@dotwork/ui';
import type { DotworkEvent } from '../app/events.ts';
import { selectActiveBranch, selectActiveProject } from '../app/selectors.ts';
import type { DotworkState } from '../app/state.ts';
import type { PendingCanvasFit } from '../domains/canvas/state.ts';
import { pruneNestedTransformRoots } from '../domains/stage/propResolution.ts';
import type { ProjectSummary } from '../domains/workspace/state.ts';
import type { DotworkSessionClient } from './client.ts';
import { buildSaveColorTokenPlan, resolveCanonicalColorTokenTarget } from './pcColorTokens.ts';
import {
  planComponentDropOps,
  waitForPcNode,
  type PcInsertSelection,
  type WaitForPcNodeOptions,
} from './pcInsert.ts';
import {
  findRuntimeIdForPcNode,
  resolveComponentInsertPlan,
  resolvePcNodeByRuntimeId,
  resolveScopedInspectVirtId,
} from './pcLayerTree.ts';
import type {
  PcDiagnosticItem,
  PcLayerNode,
  PcLayerTree,
  PcMutationOp,
  PcRefactorResult,
  StudioRecentEdit,
  StudioSessionSnapshot,
} from './types.ts';

export type EditableBatchPcTarget = {
  id: string;
  virtId: string;
  sourceId: string;
  label: string;
};

/**
 * Resolve ancestor-pruned, deduplicated, editable Paperclip targets from a selection set.
 * Automatically skips read-only shadow children, fallback previews, slots, and document roots,
 * and prunes nested descendants so parent + child selection never double-deletes or double-duplicates.
 */
export function resolveEditableBatchPcTargets(
  tree: PcLayerTree | null,
  selectedIds: readonly string[],
  sceneIndex = 0,
): { targets: EditableBatchPcTarget[]; skippedCount: number } {
  if (!tree || selectedIds.length === 0) return { targets: [], skippedCount: 0 };
  const parentByVirtId = new Map<string, string>();
  const walkParents = (nodes: readonly PcLayerNode[], parentVirtId?: string) => {
    for (const n of nodes) {
      if (parentVirtId) parentByVirtId.set(n.virtId, parentVirtId);
      if (n.children && n.children.length > 0) walkParents(n.children, n.virtId);
    }
  };
  walkParents(tree.nodes);

  const resolvedEditable = new Map<string, EditableBatchPcTarget>();
  let skippedCount = 0;
  for (const id of selectedIds) {
    const node = resolvePcNodeByRuntimeId(tree, id, sceneIndex);
    if (
      !node ||
      node.isFallbackPreview ||
      node.isDocumentRoot ||
      node.kind === 'slot' ||
      node.kind === 'insert' ||
      !node.sourceId
    ) {
      skippedCount += 1;
      continue;
    }
    if (!resolvedEditable.has(node.virtId)) {
      resolvedEditable.set(node.virtId, {
        id,
        virtId: node.virtId,
        sourceId: node.sourceId,
        label: node.label,
      });
    }
  }

  const prunedVirtIds = pruneNestedTransformRoots(
    Array.from(resolvedEditable.keys()),
    (vid) => parentByVirtId.get(vid) ?? null,
  );
  const seenSourceIds = new Set<string>();
  const targets: EditableBatchPcTarget[] = [];
  for (const vid of prunedVirtIds) {
    const t = resolvedEditable.get(vid);
    if (!t || seenSourceIds.has(t.sourceId)) continue;
    seenSourceIds.add(t.sourceId);
    targets.push(t);
  }
  return { targets, skippedCount };
}

export interface PcActionsDeps {
  sessionClient: DotworkSessionClient | null;
  getState: () => DotworkState;
  dispatch: (event: DotworkEvent) => void;
  getProject: () => ProjectSummary;
  getHost: () => StageHost | null;
  getActiveEngineId: () => string | null | undefined;
  getEnginePlugin?: (targetId: string) => RenderEnginePlugin | undefined;
  onSelectEngine?: (engineId: string) => void;
  syncSnapshot: (snap: StudioSessionSnapshot) => void;
  recordRecentEdit: (entry: Omit<StudioRecentEdit, 'at'>) => void;
  clearDragAndFlush: () => void;
  /** Test hook: overrides how long/often auto-select waits for the refreshed layer tree. */
  waitForInsertedNode?: WaitForPcNodeOptions;
}

export type PcLayerMutateOptions = {
  /** Select this inserted node once the live layer tree (refreshed after commit) contains it. */
  select?: PcInsertSelection | null;
};

export function createPcActions(deps: PcActionsDeps) {
  const handlePcLayerMutate = (
    op: PcMutationOp | PcMutationOp[],
    label?: string,
    options?: PcLayerMutateOptions,
  ) => {
    const { sessionClient } = deps;
    if (!sessionClient) return;
    const ops = Array.isArray(op) ? op : [op];
    if (ops.length === 0) return;
    const st = deps.getState();
    const autoSelect = options?.select ?? null;
    const selectionBefore = st.selection.entityId;
    const activePcPathBefore = st.session.activePcPath;
    const activeProj = selectActiveProject(st) ?? deps.getProject();
    const parentPcPath =
      st.session.pcTree?.entry ??
      st.stage.pcInterface?.entry ??
      activeProj.pcPath ??
      'scene.pc';
    const scopeStack = st.selection.scopeStack;
    const activeScope = scopeStack.length > 1 ? scopeStack[scopeStack.length - 1] : null;
    if (activeScope?.readOnly) {
      console.warn(
        `[dotwork] Blocked layer mutation on read-only external mount "${activeScope.sourceFile}".`,
      );
      return;
    }
    const isStyleMixinOp = ops.every(
      (o) => o.op === 'setStyleMixinNestedDecl' || o.op === 'removeStyleMixinNestedDecl',
    );
    const pcPath =
      isStyleMixinOp && st.stage.selectedStyleMixin?.file
        ? st.stage.selectedStyleMixin.file
        : activeScope?.sourceFile
          ? activeScope.sourceFile
          : parentPcPath;
    void sessionClient
      .mutatePc(pcPath, ops, 'designer', label)
      .then((snap) => {
        deps.syncSnapshot(snap);
        if (snap.idRemap) {
          deps.dispatch({ type: 'ui/scopeRemapped', idRemap: snap.idRemap });
        }
        deps.recordRecentEdit({ kind: 'dial', target: label ?? ops[ops.length - 1]!.op });
        const postSt = deps.getState();
        const rawSelId = postSt.selection.focusedEntityId ?? postSt.selection.entityId ?? null;
        const scopedSelId = resolveScopedInspectVirtId(
          postSt.session.pcTree,
          rawSelId,
          postSt.stage.sceneIndex,
          postSt.selection.selectedRef?.mountPath,
        );
        const resolvedSel =
          scopedSelId && postSt.session.pcTree
            ? resolvePcNodeByRuntimeId(postSt.session.pcTree, scopedSelId, postSt.stage.sceneIndex)
            : null;
        // When auto-selecting an inserted node, skip re-inspecting the outgoing selection so a
        // late response can never overwrite the Inspector after the new node is selected.
        const inspectVirtId = autoSelect
          ? null
          : scopedSelId && scopedSelId.includes('.')
            ? scopedSelId
            : resolvedSel?.virtId ?? scopedSelId;
        const activeVariants = Array.from(
          new Set([
            ...postSt.stage.activeDocVariants,
            ...(postSt.stage.playtest?.variants ?? []).filter((v) => v.active).map((v) => v.id),
          ]),
        );
        const selMixin = postSt.stage.selectedStyleMixin;
        const mixinVariants = selMixin
          ? [
              ...postSt.stage.activeDocVariants,
              ...(selMixin.activeVariant ? [selMixin.activeVariant] : []),
            ]
          : [];
        void Promise.all([
          sessionClient.getPcInterface(parentPcPath).catch(() => null),
          inspectVirtId
            ? sessionClient
                .inspectPcNode({
                  entry: parentPcPath,
                  virtId: inspectVirtId,
                  activeVariants: activeVariants.length > 0 ? activeVariants : undefined,
                })
                .catch(() => null)
            : Promise.resolve(null),
          selMixin
            ? sessionClient
                .inspectPcStyleMixin({
                  entry: parentPcPath,
                  file: selMixin.file,
                  name: selMixin.name,
                  activeVariants: mixinVariants.length > 0 ? mixinVariants : undefined,
                })
                .catch(() => null)
            : Promise.resolve(null),
        ]).then(([iface, inspected, inspectedMixin]) => {
          if (iface) {
            deps.dispatch({ type: 'stage/pcInterfaceSynced', pcInterface: iface });
          }
          if (inspected) {
            deps.dispatch({ type: 'stage/pcInspectedSynced', pcInspectedNode: inspected });
          }
          if (inspectedMixin) {
            deps.dispatch({
              type: 'stage/pcStyleMixinInspectedSynced',
              pcInspectedStyleMixin: inspectedMixin,
            });
          }
        });
        if (autoSelect) {
          const remappedBefore = selectionBefore ? snap.idRemap?.[selectionBefore] : undefined;
          void waitForPcNode(
            () => deps.getState().session.pcTree,
            autoSelect,
            deps.waitForInsertedNode,
          ).then((node) => {
            if (!node) return;
            const cur = deps.getState();
            // Never hijack a selection/page the user changed while the tree was refreshing
            // (an id-remapped or cleared selection still counts as unchanged).
            if (cur.session.activePcPath !== activePcPathBefore) return;
            const curSel = cur.selection.entityId;
            if (curSel !== null && curSel !== selectionBefore && curSel !== remappedBefore) {
              return;
            }
            deps.dispatch({ type: 'ui/entitySelected', entityId: node.virtId, mode: 'replace' });
          });
        }
      })
      .catch((err) => {
        if (autoSelect) console.warn('[dotwork] insert element failed:', err);
      });
  };

  const handleDropTargetCommit = (target: DropTarget, source: DropSource) => {
    deps.clearDragAndFlush();
    if (target.acceptance.status !== 'accepted') return;
    const { sessionClient } = deps;
    if (!sessionClient) {
      deps.dispatch({ type: 'ui/pcComponentInserted', componentName: source.name });
      return;
    }
    const st = deps.getState();
    const activeProj = selectActiveProject(st) ?? deps.getProject();
    const pcPath =
      st.session.pcTree?.entry ??
      st.stage.pcInterface?.entry ??
      activeProj.pcPath ??
      'scene.pc';

    const activeScope =
      st.selection.scopeStack.length > 1
        ? st.selection.scopeStack[st.selection.scopeStack.length - 1]!
        : null;
    const editableFile = activeScope?.sourceFile ?? pcPath;
    const planned = planComponentDropOps({
      tree: st.session.pcTree,
      source,
      placement: target.placement,
      crossMount: target.acceptance.composition === 'mount',
      insertPlan:
        target.acceptance.composition === 'mount'
          ? null
          : resolveComponentInsertPlan(source.name, st.stage.pcInterface, pcPath, source.file),
      selectedId: st.selection.entityId,
      sceneIndex: st.stage.sceneIndex,
      editableFile,
      scopeRootId:
        activeScope?.kind === 'component'
          ? (activeScope.componentVirtId ?? activeScope.componentSourceId ?? null)
          : null,
    });
    if (!planned) {
      console.warn(`[dotwork] drop of ${source.name} has no editable host element; ignored.`);
      return;
    }
    // Same guarded path as Layers edits: read-only scope block, scoped file, one undoable
    // batch, auto-select the dropped node after the tree refresh.
    handlePcLayerMutate(planned.ops, planned.label, { select: planned.select });
  };

  const handleOverridePcSlot = (instanceId: string, slotName: string) => {
    const { sessionClient } = deps;
    if (!sessionClient) return;
    const st = deps.getState();
    const activeProj = selectActiveProject(st) ?? deps.getProject();
    const pcPath =
      st.session.pcTree?.entry ??
      st.stage.pcInterface?.entry ??
      activeProj.pcPath ??
      'scene.pc';
    void sessionClient
      .overridePcSlot({ entry: pcPath, instanceId, slotName })
      .then((res) => {
        if (!res) return;
        deps.syncSnapshot(res.snapshot);
        if (res.idRemap) {
          deps.dispatch({ type: 'ui/scopeRemapped', idRemap: res.idRemap });
        }
        const curSel = deps.getState().selection.entityId;
        if (curSel && res.idRemap[curSel]) {
          deps.dispatch({ type: 'ui/entitySelected', entityId: res.idRemap[curSel] });
        }
        deps.recordRecentEdit({ kind: 'dial', target: `Override ${slotName}` });
        void sessionClient
          .getPcInterface(pcPath)
          .then((iface) => {
            if (iface) {
              deps.dispatch({ type: 'stage/pcInterfaceSynced', pcInterface: iface });
            }
          })
          .catch(() => {});
      })
      .catch(() => {});
  };

  const createComponentFromSelection = (): boolean => {
    if (!deps.sessionClient) return false;
    const st = deps.getState();
    const selectedId = st.selection.entityId;
    const tree = st.session.pcTree;
    if (!selectedId || !tree) return false;

    const target = resolvePcNodeByRuntimeId(tree, selectedId);
    if (
      !target ||
      target.isFallbackPreview ||
      !target.sourceId ||
      (target.kind !== 'element' && target.kind !== 'instance' && target.kind !== 'scene')
    ) {
      return false;
    }
    const rawName = (target.label || 'Component')
      .replace(/[^A-Za-z0-9]+/g, ' ')
      .trim()
      .split(/\s+/)
      .map((w) => (w ? w[0]!.toUpperCase() + w.slice(1) : ''))
      .join('');
    const componentName = rawName || 'NewComponent';
    handlePcLayerMutate(
      { op: 'convertToComponent', elementId: target.sourceId, name: componentName },
      `Create component ${componentName}`,
    );
    return true;
  };

  const centerSelectedInCanvas = (): boolean => {
    const st = deps.getState();
    const selId = st.selection.entityId;
    if (!selId) return false;
    const runtimeId = findRuntimeIdForPcNode(st.session.pcTree, selId) ?? selId;
    const box = st.stage.rects[runtimeId] ?? st.stage.rects[selId];
    if (!box) return false;
    deps.dispatch({ type: 'ui/canvasCenterBox', box, fitZoom: false });
    return true;
  };

  const handlePcRefactor = async (
    op: Record<string, unknown>,
    options: { dryRun?: boolean } = {},
  ): Promise<PcRefactorResult | null> => {
    const { sessionClient } = deps;
    if (!sessionClient) return null;
    try {
      const snap = (await sessionClient.refactorPc(op, {
        dryRun: options.dryRun,
      })) as StudioSessionSnapshot & { refactorResult?: PcRefactorResult };
      const res = snap.refactorResult ?? { ok: true, dryRun: options.dryRun };
      if (!options.dryRun) {
        deps.syncSnapshot(snap);
        deps.dispatch({ type: 'session/pcPagesRefreshRequested' });
        const st = deps.getState();
        const pcPath =
          st.session.pcTree?.entry ??
          st.session.activePcPath ??
          st.stage.pcInterface?.entry ??
          deps.getProject().pcPath ??
          undefined;
        if (pcPath) {
          void sessionClient
            .getPcInterface(pcPath)
            .then((iface) => {
              if (iface) {
                deps.dispatch({ type: 'stage/pcInterfaceSynced', pcInterface: iface });
              }
            })
            .catch((err) => console.warn('[dotwork] post-refactor getPcInterface failed:', err));
        }
        deps.recordRecentEdit({ kind: 'dial', target: `Refactor ${String(op.op ?? 'graph')}` });
      }
      return res;
    } catch (err) {
      return {
        ok: false,
        dryRun: options.dryRun,
        error: err instanceof Error ? err.message : String(err),
      };
    }
  };

  const deleteSelectedPcNode = (): boolean => {
    if (!deps.sessionClient) return false;
    const st = deps.getState();
    const selIds =
      st.selection.entityIds.length > 0
        ? st.selection.entityIds
        : st.selection.entityId
          ? [st.selection.entityId]
          : [];
    const tree = st.session.pcTree;
    if (selIds.length === 0 || !tree) return false;
    const { targets } = resolveEditableBatchPcTargets(tree, selIds, st.stage.sceneIndex);
    if (targets.length === 0) return false;
    const ops: PcMutationOp[] = targets.map((t) => ({ op: 'deleteNode', nodeId: t.sourceId }));
    const label =
      targets.length === 1 ? `Delete ${targets[0]!.label}` : `Delete ${targets.length} items`;
    handlePcLayerMutate(ops, label);
    deps.dispatch({ type: 'ui/entitySelected', entityId: null });
    return true;
  };

  const duplicateSelectedPcNode = (): boolean => {
    if (!deps.sessionClient) return false;
    const st = deps.getState();
    const selIds =
      st.selection.entityIds.length > 0
        ? st.selection.entityIds
        : st.selection.entityId
          ? [st.selection.entityId]
          : [];
    const tree = st.session.pcTree;
    if (selIds.length === 0 || !tree) return false;
    const { targets } = resolveEditableBatchPcTargets(tree, selIds, st.stage.sceneIndex);
    if (targets.length === 0) return false;
    const ops: PcMutationOp[] = targets.map((t) => ({ op: 'duplicateNode', nodeId: t.sourceId }));
    const label =
      targets.length === 1
        ? `Duplicate ${targets[0]!.label}`
        : `Duplicate ${targets.length} items`;
    handlePcLayerMutate(ops, label);
    return true;
  };

  const handleSelectPcPage = (
    path: string,
    focusComponent?: string,
    focusNodeId?: string,
    opts?: { preserveFollow?: boolean },
  ) => {
    const { sessionClient } = deps;
    if (!sessionClient) return;
    const clean = path.replace(/^\/+/, '').replace(/^pc\//, '');
    if (!opts?.preserveFollow && deps.getState().session.followingPeerId) {
      deps.dispatch({ type: 'session/followPeerToggled', peerId: null });
    }
    deps.dispatch({ type: 'session/activePcPathChanged', path: clean });
    deps.dispatch({ type: 'ui/entitySelected', entityId: focusNodeId ?? null });
    // Placements must never persist into the previously selected `.pc`: drop its Brushwork
    // route (and transient previews) now; it is re-established once this page compiles.
    if (deps.getState().stage.holdTransformRoute) {
      deps.dispatch({ type: 'stage/holdTransformRouteSynced', route: null });
    }

    const st = deps.getState();
    const targetEntry = st.session.pcPages.find((e) => e.path === clean);
    const activeProj = selectActiveProject(st) ?? deps.getProject();
    const projectId = activeProj.id;
    const currentTarget = deps.getActiveEngineId() ?? activeProj.targetId ?? null;

    void sessionClient
      .selectPcEntry(clean)
      .then((snap) => deps.syncSnapshot(snap))
      .catch(() => {});

    if (
      targetEntry &&
      targetEntry.target &&
      targetEntry.target !== 'any' &&
      currentTarget &&
      targetEntry.target !== currentTarget &&
      deps.onSelectEngine
    ) {
      deps.dispatch({ type: 'ui/canvasAutoFitRequested', target: { kind: 'all' } });
      deps.onSelectEngine(targetEntry.target);
      return;
    }

    void sessionClient
      .compilePcFile(clean)
      .then((compiled) => {
        if (compiled?.payload && deps.getState().session.activePcPath === clean) {
          let targetFrameId: string | null = null;
          let pendingTarget: PendingCanvasFit = { kind: 'all' };
          if (focusNodeId) {
            deps.dispatch({ type: 'ui/entitySelected', entityId: focusNodeId });
            pendingTarget = { kind: 'target', targetId: focusNodeId, fitZoom: false };
          } else if (focusComponent) {
            const payloadObj = compiled.payload as { components?: Array<{ name: string }> };
            const compIdx = (payloadObj.components ?? []).findIndex(
              (c) => c.name === focusComponent,
            );
            if (compIdx >= 0) {
              targetFrameId = `frame:${compIdx}`;
              deps.dispatch({ type: 'ui/entitySelected', entityId: targetFrameId });
              pendingTarget = { kind: 'target', targetId: targetFrameId, fitZoom: true };
            } else {
              const compNode = deps
                .getState()
                .session.pcTree?.nodes.find(
                  (n) => n.kind === 'component' && n.label === focusComponent,
                );
              if (compNode) {
                deps.dispatch({ type: 'ui/entitySelected', entityId: compNode.virtId });
              }
            }
          }
          if (compiled.mountedArtifacts && Object.keys(compiled.mountedArtifacts).length > 0) {
            deps.getHost()?.send({
              kind: 'updateMountedArtifacts',
              artifacts: compiled.mountedArtifacts,
            });
            deps.dispatch({
              type: 'stage/mountedArtifactsSynced',
              artifacts: compiled.mountedArtifacts,
            });
          }
          deps.dispatch({ type: 'ui/canvasAutoFitRequested', target: pendingTarget });
          const payloadWithPath =
            compiled.payload &&
            typeof compiled.payload === 'object' &&
            !Array.isArray(compiled.payload)
              ? { ...(compiled.payload as Record<string, unknown>), pcPath: clean }
              : compiled.payload;
          const cur = deps.getState();
          const currentPlugin = currentTarget ? deps.getEnginePlugin?.(currentTarget) : undefined;
          const described = currentPlugin?.describeCompiledPayload?.(compiled.payload, clean);
          if (
            described?.document &&
            (selectActiveProject(cur) ?? deps.getProject()).id === projectId
          ) {
            const doc = described.document as BookDocument;
            const scenesCount = Array.isArray(doc.scenes) ? doc.scenes.length : 0;
            deps.dispatch({
              type: 'catalog/bookLoaded',
              projectId,
              branchId: selectActiveBranch(cur).id,
              book: doc,
              sceneIndex:
                scenesCount > 0 ? Math.max(0, Math.min(cur.stage.sceneIndex, scenesCount - 1)) : 0,
              ...(described.suggestedLook ? { suggestedLook: described.suggestedLook } : {}),
            });
            deps.dispatch({
              type: 'stage/holdTransformRouteSynced',
              route: described.routePath ? { projectId, path: described.routePath } : null,
            });
          } else {
            deps.getHost()?.send({ kind: 'applyPayload', payload: payloadWithPath });
          }
          if (Array.isArray(compiled.diagnostics)) {
            deps.dispatch({
              type: 'stage/pcDiagnosticsSynced',
              diagnostics: compiled.diagnostics as PcDiagnosticItem[],
            });
          }
        }
      })
      .catch(() => {});
  };

  const handleCreatePcPage = (relPath: string) => {
    const { sessionClient } = deps;
    if (!sessionClient) return;
    const clean = relPath.replace(/^\/+/, '').replace(/^pc\//, '');
    const stem = (clean.split('/').pop() ?? 'Page').replace(/\.pc$/i, '');
    const compName =
      stem
        .replace(/[^a-zA-Z0-9]+/g, ' ')
        .trim()
        .split(/\s+/)
        .map((w) => w.charAt(0).toUpperCase() + w.slice(1))
        .join('') || 'NewPage';
    const st = deps.getState();
    const activeTarget =
      st.session.pcTree?.target ?? deps.getProject().targetId ?? 'html';
    const enginePlugin = deps.getEnginePlugin?.(activeTarget);
    const starter =
      enginePlugin?.buildStarterPage?.(compName) ??
      `target html\n\n/**\n * @frame(x: 40, y: 40, width: 640, height: 420)\n */\npublic component ${compName} {\n  render div root {\n    style {\n      display: flex\n      flexDirection: column\n      gap: 12px\n      padding: 24px\n      background: #14161d\n      color: #f4f4f6\n      borderRadius: 12px\n    }\n    div title {\n      style {\n        fontSize: 18px\n        fontWeight: 600\n      }\n      text "${compName}"\n    }\n  }\n}\n`;
    void sessionClient
      .writePcFile(clean, starter)
      .then((ok) => {
        if (!ok) return;
        deps.dispatch({ type: 'session/pcPagesRefreshRequested' });
        handleSelectPcPage(clean);
      })
      .catch(() => {});
  };

  const handleSaveColorToken = async (
    req: SaveColorTokenRequest,
  ): Promise<SaveColorTokenResult | void> => {
    const { sessionClient } = deps;
    if (!sessionClient) return;
    const st = deps.getState();
    const activePcPath =
      st.session.activePcPath ??
      st.session.pcTree?.entry ??
      st.stage.pcInterface?.entry ??
      deps.getProject().pcPath ??
      null;
    const target = resolveCanonicalColorTokenTarget(
      st.stage.pcInterface,
      st.session.pcPages,
      activePcPath,
    );
    if (!target) return;
    const plan = buildSaveColorTokenPlan({
      rawName: req.name,
      colorValue: req.value,
      target,
      iface: st.stage.pcInterface,
    });
    if (!plan) return;

    const snap = await sessionClient.mutatePc(
      target.filePath,
      [plan.tokenOp],
      'designer',
      `Save color token ${plan.tokenName}`,
    );
    deps.syncSnapshot(snap);

    if (plan.ensureImportOp && activePcPath && target.filePath !== activePcPath) {
      const importSnap = await sessionClient.mutatePc(
        activePcPath,
        [plan.ensureImportOp],
        'designer',
        `Import ${target.displayFile}`,
      );
      deps.syncSnapshot(importSnap);
    }

    if (activePcPath) {
      const refreshedIface = await sessionClient.getPcInterface(activePcPath).catch(() => null);
      if (refreshedIface) {
        deps.dispatch({
          type: 'stage/pcInterfaceSynced',
          pcInterface: refreshedIface,
        });
      }
    }

    if (req.controlId.startsWith('pc.') || req.controlId.startsWith('schemaArg.')) {
      deps.dispatch({
        type: 'ui/inspectorControlChanged',
        targetId: req.targetId,
        controlId: req.controlId,
        value: plan.varRef,
      });
    }

    deps.recordRecentEdit({ kind: 'dial', target: `Token ${plan.refPath}`, value: req.value });
    return {
      name: plan.refPath,
      ref: plan.varRef,
      file: target.displayFile,
    };
  };

  return {
    handleDropTargetCommit,
    handlePcLayerMutate,
    handleOverridePcSlot,
    createComponentFromSelection,
    centerSelectedInCanvas,
    handlePcRefactor,
    deleteSelectedPcNode,
    duplicateSelectedPcNode,
    handleSelectPcPage,
    handleCreatePcPage,
    handleSaveColorToken,
  };
}
