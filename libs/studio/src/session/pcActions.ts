import type { DropSource, DropTarget, StageHost } from '@dotwork/stage-protocol';
import type { SaveColorTokenRequest, SaveColorTokenResult } from '@dotwork/ui';
import type { DotworkEvent } from '../app/events.ts';
import { selectActiveProject } from '../app/selectors.ts';
import type { DotworkState } from '../app/state.ts';
import type { PendingCanvasFit } from '../domains/canvas/state.ts';
import type { ProjectSummary } from '../domains/workspace/state.ts';
import type { DotworkSessionClient } from './client.ts';
import { buildSaveColorTokenPlan, resolveCanonicalColorTokenTarget } from './pcColorTokens.ts';
import {
  findRuntimeIdForPcNode,
  resolveComponentInsertPlan,
  resolvePcNodeByRuntimeId,
} from './pcLayerTree.ts';
import type {
  PcDiagnosticItem,
  PcMutationOp,
  PcRefactorResult,
  StudioRecentEdit,
  StudioSessionSnapshot,
} from './types.ts';

export interface PcActionsDeps {
  sessionClient: DotworkSessionClient | null;
  getState: () => DotworkState;
  dispatch: (event: DotworkEvent) => void;
  getProject: () => ProjectSummary;
  getHost: () => StageHost | null;
  getActiveEngineId: () => string | null | undefined;
  onSelectEngine?: (engineId: string) => void;
  syncSnapshot: (snap: StudioSessionSnapshot) => void;
  recordRecentEdit: (entry: Omit<StudioRecentEdit, 'at'>) => void;
  clearDragAndFlush: () => void;
}

export function createPcActions(deps: PcActionsDeps) {
  const handlePcLayerMutate = (op: PcMutationOp | PcMutationOp[], label?: string) => {
    const { sessionClient } = deps;
    if (!sessionClient) return;
    const ops = Array.isArray(op) ? op : [op];
    if (ops.length === 0) return;
    const st = deps.getState();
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
    const pcPath = activeScope?.sourceFile ? activeScope.sourceFile : parentPcPath;
    void sessionClient
      .mutatePc(pcPath, ops, 'designer', label)
      .then((snap) => {
        deps.syncSnapshot(snap);
        if (snap.idRemap) {
          deps.dispatch({ type: 'ui/scopeRemapped', idRemap: snap.idRemap });
          const curSel = deps.getState().selection.entityId;
          if (curSel && snap.idRemap[curSel]) {
            deps.dispatch({ type: 'ui/entitySelected', entityId: snap.idRemap[curSel] });
          }
        }
        deps.recordRecentEdit({ kind: 'dial', target: label ?? ops[ops.length - 1]!.op });
        const postSt = deps.getState();
        const rawSelId = postSt.selection.focusedEntityId ?? postSt.selection.entityId ?? null;
        const resolvedSel =
          rawSelId && postSt.session.pcTree
            ? resolvePcNodeByRuntimeId(postSt.session.pcTree, rawSelId, postSt.stage.sceneIndex)
            : null;
        const inspectVirtId = resolvedSel?.virtId ?? rawSelId;
        const activeVariants = Array.from(
          new Set([
            ...postSt.stage.activeDocVariants,
            ...(postSt.stage.playtest?.variants ?? []).filter((v) => v.active).map((v) => v.id),
          ]),
        );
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
        ]).then(([iface, inspected]) => {
          if (iface) {
            deps.dispatch({ type: 'stage/pcInterfaceSynced', pcInterface: iface });
          }
          if (inspected) {
            deps.dispatch({ type: 'stage/pcInspectedSynced', pcInspectedNode: inspected });
          }
        });
      })
      .catch(() => {});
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

    const elId = `drop-${source.name.toLowerCase().replace(/[^a-z0-9]+/g, '')}-${Math.random().toString(36).slice(2, 6)}`;
    const isCrossMount = target.acceptance.composition === 'mount';
    const plan = !isCrossMount
      ? resolveComponentInsertPlan(source.name, st.stage.pcInterface, pcPath, source.file)
      : null;
    const element: Extract<PcMutationOp, { op: 'insertChildElement' }>['element'] = isCrossMount
      ? {
          id: elId,
          tag: 'Mount',
          name: null,
          args: [
            ['target', { kind: 'str', value: source.target }],
            ['component', { kind: 'str', value: source.name }],
          ],
          styles: [
            {
              variant_combo: [],
              declarations: [
                ['width', { kind: 'str', value: '320px' }],
                ['height', { kind: 'str', value: '180px' }],
              ],
            },
          ],
          overrides: [],
          children: [],
        }
      : {
          id: elId,
          ...(plan?.namespace ? { namespace: plan.namespace } : {}),
          tag: plan?.tag ?? source.name,
          name: null,
          args: [],
          styles: [],
          overrides: [],
          children: [],
        };

    const ops: PcMutationOp[] = [];
    if (plan?.ensureImport) {
      ops.push(plan.ensureImport);
    }
    const p = target.placement;
    if (p.kind === 'inside' && p.slot && p.owner.sourceId) {
      ops.push({
        op: 'insertIntoSlot',
        instanceId: p.owner.sourceId,
        slotName: p.slot,
        element,
      });
    } else if (p.kind === 'inside' && p.owner.sourceId) {
      ops.push({
        op: 'insertChildElement',
        parentId: p.owner.sourceId,
        element,
      });
    } else if ((p.kind === 'before' || p.kind === 'after') && p.owner.sourceId) {
      ops.push(
        {
          op: 'insertChildElement',
          parentId: p.owner.sourceId,
          element,
        },
        {
          op: 'moveNode',
          nodeId: elId,
          targetId: p.siblingSourceId,
          position: p.kind,
        },
      );
    } else {
      const firstRoot = st.session.pcTree?.nodes?.[0]?.sourceId;
      if (firstRoot) {
        ops.push({
          op: 'insertChildElement',
          parentId: firstRoot,
          element,
        });
      } else {
        deps.dispatch({ type: 'ui/pcComponentInserted', componentName: source.name });
        return;
      }
    }

    const label =
      p.kind === 'inside' && p.slot
        ? `Drop ${source.name} into slot "${p.slot}"`
        : `Drop ${source.name}`;

    void sessionClient
      .mutatePc(pcPath, ops, 'designer', label)
      .then((snap) => {
        deps.syncSnapshot(snap);
        deps.recordRecentEdit({ kind: 'dial', target: label });
        void sessionClient
          .getPcInterface(pcPath)
          .then((iface) => {
            if (iface) {
              deps.dispatch({ type: 'stage/pcInterfaceSynced', pcInterface: iface });
            }
          })
          .catch(() => {});
      })
      .catch((err) => {
        console.warn('[dotwork] drop commit failed:', err);
      });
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
    const selId = st.selection.entityId;
    const tree = st.session.pcTree;
    if (!selId || !tree) return false;
    const target = resolvePcNodeByRuntimeId(tree, selId);
    if (!target || target.isFallbackPreview || !target.sourceId) return false;
    handlePcLayerMutate({ op: 'deleteNode', nodeId: target.sourceId }, `Delete ${target.label}`);
    deps.dispatch({ type: 'ui/entitySelected', entityId: null });
    return true;
  };

  const duplicateSelectedPcNode = (): boolean => {
    if (!deps.sessionClient) return false;
    const st = deps.getState();
    const selId = st.selection.entityId;
    const tree = st.session.pcTree;
    if (!selId || !tree) return false;
    const target = resolvePcNodeByRuntimeId(tree, selId);
    if (!target || target.isFallbackPreview || !target.sourceId) return false;
    handlePcLayerMutate(
      { op: 'duplicateNode', nodeId: target.sourceId },
      `Duplicate ${target.label}`,
    );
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

    const st = deps.getState();
    const targetEntry = st.session.pcPages.find((e) => e.path === clean);
    const activeProj = selectActiveProject(st) ?? deps.getProject();
    const currentTarget = activeProj.targetId ?? deps.getActiveEngineId() ?? null;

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
          deps.getHost()?.send({ kind: 'applyPayload', payload: payloadWithPath });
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
    const activeTarget = (
      st.session.pcTree?.target ??
      deps.getProject().targetId ??
      'html'
    ).toLowerCase();
    const starter =
      activeTarget === 'swiftui'
        ? `target swiftui\n\npublic component ${compName} {\n  render VStack {\n    style {\n      width: 100%\n      height: 100%\n      padding: 20px\n      gap: 14px\n      background: #0b0e14\n    }\n    Text {\n      style {\n        color: #f8fafc\n        fontSize: 26px\n        fontWeight: 700\n      }\n      text "${compName}"\n    }\n    Spacer\n  }\n}\n`
        : activeTarget === 'compose'
          ? `target compose\n\npublic component ${compName} {\n  render Column {\n    style {\n      width: 100%\n      height: 100%\n      padding: 20px\n      gap: 14px\n      background: #0b0e14\n    }\n    Text {\n      style {\n        color: #f8fafc\n        fontSize: 26px\n        fontWeight: 700\n      }\n      text "${compName}"\n    }\n  }\n}\n`
          : `target html\n\n/**\n * @frame(x: 40, y: 40, width: 640, height: 420)\n */\npublic component ${compName} {\n  render div root {\n    style {\n      display: flex\n      flexDirection: column\n      gap: 12px\n      padding: 24px\n      background: #14161d\n      color: #f4f4f6\n      borderRadius: 12px\n    }\n    div title {\n      style {\n        fontSize: 18px\n        fontWeight: 600\n      }\n      text "${compName}"\n    }\n  }\n}\n`;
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
