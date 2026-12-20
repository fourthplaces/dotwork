// Pure zero-React QuickFind binder (⌘K / ⌘/ with RAF-delayed drag source & bounded preview lease).

import type { ComponentPreviewProvider, DropSource } from '@dotwork/stage-protocol';
import {
  DOTWORK_COMPONENT_DRAG_MIME,
  mountQuickFindModalView,
  type AiStandardsConfig,
  type QuickFindItem,
} from '@dotwork/ui/metal';
import { runQuickFindCommand } from '../containers/quickFindCommands.ts';
import { projectQuickFindItems } from '../containers/quickFindProjection.ts';
import { DEFAULT_WORKSPACE_AI_STANDARDS } from '../domains/workspace/state.ts';
import {
  createQuickFindContext,
  type QuickFindContextHandle,
} from '../machines/contexts/quickFind.gen.ts';
import { createQuickFindPure } from '../machines/contexts/quickFind.pure.ts';
import { studioQuickFindKernel } from '../machines/kernels.ts';
import { buildInsertComponentOp } from '../session/pcInspector.ts';
import { resolvePcInsertParent } from '../session/pcInsert.ts';
import { resolveComponentInsertPlan, resolvePcNodeByRuntimeId } from '../session/pcLayerTree.ts';
import type { PcMutationOp } from '../session/types.ts';
import {
  attachDragSource,
  type StudioBinder,
  type StudioMountEnv,
} from './studioBindingsTypes.ts';

// ── 2. QuickFind Binder (⌘K / ⌘/ with RAF-delayed drag & preview lease) ──

export function createQuickFindBinder(hostEl: HTMLElement, env: StudioMountEnv): StudioBinder {
  const { studio, scheduler } = env;
  let open = false;
  let lastInitialQuery = '';
  let ctx: QuickFindContextHandle | null = null;
  let mounted: { destroy(): void } | null = null;
  let unsubBus: (() => void) | null = null;
  let unsubPreview: (() => void) | null = null;
  let detachDrag: (() => void) | null = null;

  let currentItems: QuickFindItem[] = [];
  let lastPreviewProvider: ComponentPreviewProvider | null | undefined = undefined;
  let previewProviderEpoch = 0;

  // Bounded live component preview lease state
  let activeKey = '';
  let activeProvider: ComponentPreviewProvider | null = null;
  let activeLease: { release(): void } | null = null;
  let leaseGen = 0;

  const clearLease = () => {
    leaseGen += 1;
    activeLease?.release();
    activeLease = null;
  };

  const syncPreviewLease = () => {
    if (!ctx) return;
    const pv = ctx.views.preview();
    const provider = env.previewProvider;
    if (pv.kind.kind !== 'component' || !pv.itemId || !pv.previewKey || !provider) {
      if (activeKey || activeProvider) {
        activeKey = '';
        activeProvider = null;
        clearLease();
      }
      return;
    }
    if (pv.previewKey === activeKey && provider === activeProvider) return;
    activeKey = pv.previewKey;
    activeProvider = provider;
    clearLease();
    const capturedGen = leaseGen;
    const capturedKey = pv.previewKey;
    const capturedProvider = provider;
    const st = studio.getState();
    const shellUi = studio.contexts.studioShell.views.ui();
    const envKey = shellUi.studioTheme === 'light' ? 'light' : 'dark';
    const revision = env.getPreviewRevision() ?? st.session.previewRevision;
    activeLease = provider.acquire(
      {
        componentId: pv.itemId,
        file: pv.path,
        name: pv.name,
        targetId: pv.targetId || env.getActiveEngineId() || 'html',
        compiledRevision: revision,
        environmentKey: envKey,
        width: 340,
        height: 190,
        dpr: typeof window !== 'undefined' ? window.devicePixelRatio || 1 : 1,
        mode: 'thumbnail',
      },
      (frame) => {
        if (
          capturedGen !== leaseGen ||
          activeKey !== capturedKey ||
          activeProvider !== capturedProvider ||
          !ctx
        ) {
          return;
        }
        ctx.in.previewImageReady({ key: capturedKey, dataUrl: frame?.dataUrl ?? '' });
      },
    );
  };

  const teardown = () => {
    detachDrag?.();
    detachDrag = null;
    mounted?.destroy();
    mounted = null;
    unsubPreview?.();
    unsubPreview = null;
    unsubBus?.();
    unsubBus = null;
    activeKey = '';
    activeProvider = null;
    clearLease();
    ctx?.dispose();
    ctx = null;
    hostEl.replaceChildren();
  };

  const buildItems = (): QuickFindItem[] => {
    const st = studio.getState();
    const aiStandards =
      studio.contexts.studioShell.views.ui().aiStandardsConfig ?? DEFAULT_WORKSPACE_AI_STANDARDS;
    return projectQuickFindItems({
      pcIndex: env.getPcProjectIndex() ?? st.session.pcProjectIndex,
      pcPages: env.getPcPages() ?? st.session.pcPages,
      standards: aiStandards,
      leftPanelOpen: st.workspace.leftPanelOpen,
      rightPanelOpen: st.workspace.rightPanelOpen,
    });
  };

  const handleGoToSource = (item: QuickFindItem) => {
    const st = studio.getState();
    const aiStandards =
      studio.contexts.studioShell.views.ui().aiStandardsConfig ?? DEFAULT_WORKSPACE_AI_STANDARDS;
    if (item.kind === 'command') {
      runQuickFindCommand(item.id, aiStandards, {
        onOpenSettings: () =>
          studio.contexts.studioShell.in.quickFindOpened({ initialQuery: 'AI Standards' }),
        onChangeStandards: (standards) =>
          studio.contexts.studioShell.in.aiStandardsChanged({ standards }),
        onOpenPropertiesInspector: () => {
          studio.group.batch(() => {
            if (!st.workspace.rightPanelOpen) {
              studio.contexts.studioShell.in.panelToggled({ side: 'right' });
            }
            studio.contexts.studioShell.in.rightTabSelected({ tab: 'design' });
          });
        },
        onToggleLeftPanel: () => studio.contexts.studioShell.in.panelToggled({ side: 'left' }),
        onOpenAiChat: () => {
          studio.group.batch(() => {
            if (!st.workspace.rightPanelOpen) {
              studio.contexts.studioShell.in.panelToggled({ side: 'right' });
            }
            studio.contexts.studioShell.in.rightTabSelected({ tab: 'chat' });
          });
        },
      });
      return;
    }
    if (item.kind === 'component') {
      env.onSelectPcPage?.(item.path, item.name);
      return;
    }
    if (item.kind === 'file' || item.kind === 'token') {
      env.onSelectPcPage?.(item.path);
      return;
    }
    if (item.kind === 'folder' && !st.workspace.leftPanelOpen) {
      studio.contexts.studioShell.in.panelToggled({ side: 'left' });
    }
  };

  const handleUseItem = (item: QuickFindItem) => {
    const st = studio.getState();
    const pcTree = st.session.pcTree;
    const selectedPcNode = st.selection.entityId
      ? resolvePcNodeByRuntimeId(pcTree, st.selection.entityId, st.stage.sceneIndex)
      : null;
    if (item.kind === 'component') {
      if (env.onPcLayerMutate) {
        const activeFile = pcTree?.entry ?? env.getActivePcPagePath() ?? st.session.activePcPath;
        const plan = resolveComponentInsertPlan(
          item.name,
          st.stage.pcInterface,
          activeFile,
          item.path,
        );
        const host = pcTree
          ? resolvePcInsertParent(pcTree, [st.selection.entityId], {
              sceneIndex: st.stage.sceneIndex,
              editableFile: activeFile,
              fallback: true,
            })
          : null;
        const parentId =
          host?.parentId ??
          (selectedPcNode?.kind === 'component' ? selectedPcNode.virtId : selectedPcNode?.sourceId) ??
          pcTree?.nodes?.[0]?.virtId ??
          pcTree?.nodes?.[0]?.sourceId ??
          undefined;
        if (parentId) {
          const ops: PcMutationOp[] = [];
          if (plan.ensureImport) ops.push(plan.ensureImport);
          ops.push(buildInsertComponentOp(parentId, plan.tag, { namespace: plan.namespace }));
          env.onPcLayerMutate(ops, `Insert ${item.name}`);
          return;
        }
      }
      studio.actions.insertPcComponent(item.name);
      return;
    }
    if (item.kind === 'token') {
      const isColor = Boolean(
        item.tokenValue && /^(#|rgb|hsl|oklch)/i.test(item.tokenValue.trim()),
      );
      if (isColor && selectedPcNode?.sourceId && env.onPcLayerMutate) {
        env.onPcLayerMutate(
          {
            op: 'setElementStyleDecl',
            elementId: selectedPcNode.sourceId,
            property: selectedPcNode.kind === 'text' ? 'color' : 'background',
            value: { kind: 'raw', value: item.tokenValue ?? item.name },
          },
          `Apply ${item.name}`,
        );
        return;
      }
      studio.contexts.studioShell.in.textCopied({ text: item.name });
    }
  };

  const mountOpen = () => {
    teardown();
    const c = createQuickFindContext({
      pure: createQuickFindPure(studioQuickFindKernel),
      kernels: { quickFindKernel: studioQuickFindKernel },
      group: studio.group,
    });
    ctx = c;

    unsubBus = studio.bus.subscribe((fact, payload) => {
      const close = () => studio.contexts.studioShell.in.quickFindClosed();
      if (fact === 'quickFind/qfClosed') {
        close();
      } else if (fact === 'quickFind/qfOpenInspector') {
        const st = studio.getState();
        studio.group.batch(() => {
          if (!st.workspace.rightPanelOpen) {
            studio.contexts.studioShell.in.panelToggled({ side: 'right' });
          }
          studio.contexts.studioShell.in.rightTabSelected({ tab: 'design' });
        });
        close();
      } else if (fact === 'quickFind/qfStandardsChanged') {
        const standards = payload.emitStandards as AiStandardsConfig | null;
        if (standards) studio.contexts.studioShell.in.aiStandardsChanged({ standards });
      } else if (fact === 'quickFind/qfNavigatedToSource') {
        const item = payload.emitItem as QuickFindItem | null;
        if (item) {
          handleGoToSource(item);
          if (!payload.emitKeepOpen) close();
        }
      } else if (fact === 'quickFind/qfItemUsed') {
        const item = payload.emitItem as QuickFindItem | null;
        if (item) {
          if (payload.emitFallbackNav) handleGoToSource(item);
          else handleUseItem(item);
          if (!payload.emitKeepOpen) close();
        }
      } else if (fact === 'quickFind/qfAiPromptSubmitted') {
        const prompt = String(payload.emitPrompt ?? '').trim();
        if (prompt) {
          const st = studio.getState();
          studio.group.batch(() => {
            if (!st.workspace.rightPanelOpen) {
              studio.contexts.studioShell.in.panelToggled({ side: 'right' });
            }
            studio.contexts.studioShell.in.rightTabSelected({ tab: 'chat' });
            if (st.workspace.openProjectId) {
              studio.actions.submitMessage({
                projectId: st.workspace.openProjectId,
                text: prompt,
                isRule: false,
                entityId: st.selection.entityId ?? null,
                pinId: null,
                attachments: [],
              });
            }
          });
          close();
        }
      }
    });

    unsubPreview = c.subscribeView('preview', syncPreviewLease);
    mounted = mountQuickFindModalView(hostEl, c, { scheduler });
    detachDrag = attachDragSource(hostEl, {
      mime: DOTWORK_COMPONENT_DRAG_MIME,
      resolve: (dragId) => {
        const item = currentItems.find((i) => i.id === dragId && i.kind === 'component');
        if (!item) return null;
        const src: DropSource = {
          kind: 'component',
          id: item.id,
          file: item.path,
          name: item.name,
          target: item.target ?? env.getActiveEngineId() ?? 'html',
          isPublic: true,
        };
        return JSON.stringify(src);
      },
      onDragBegin: (dragId) => {
        const item = currentItems.find((i) => i.id === dragId && i.kind === 'component');
        if (!item) return;
        env.onComponentDragStart({
          kind: 'component',
          id: item.id,
          file: item.path,
          name: item.name,
          target: item.target ?? env.getActiveEngineId() ?? 'html',
          isPublic: true,
        });
      },
      onStart: (dragId) => {
        const item = currentItems.find((i) => i.id === dragId && i.kind === 'component');
        if (!item) return;
        ctx?.in.dragStateChanged({ dragging: true });
      },
      onEnd: () => {
        env.onComponentDragEnd();
        ctx?.in.dragEnded();
      },
    });
  };

  const sync = () => {
    const modals = studio.contexts.studioShell.views.modalsUi();
    if (!modals.quickFind) {
      if (open) {
        teardown();
        open = false;
      }
      return;
    }
    const q = modals.quickFindInitialQuery || '';
    if (!open || q !== lastInitialQuery) {
      lastInitialQuery = q;
      mountOpen();
      open = true;
    }
    if (!ctx) return;
    if (lastPreviewProvider !== env.previewProvider) {
      lastPreviewProvider = env.previewProvider;
      previewProviderEpoch += 1;
    }
    currentItems = buildItems();
    const st = studio.getState();
    const shellUi = studio.contexts.studioShell.views.ui();
    ctx.in.synced({
      items: currentItems,
      standards: shellUi.aiStandardsConfig ?? DEFAULT_WORKSPACE_AI_STANDARDS,
      tomlSnippet: shellUi.aiStandardsToml ?? null,
      saving: Boolean(shellUi.aiStandardsSaving),
      syncedToDisk: Boolean(shellUi.aiStandardsSynced),
      isLightTheme: shellUi.studioTheme === 'light',
      canUse: Boolean(env.onPcLayerMutate),
      initialQuery: q || null,
      previewRevision: env.getPreviewRevision() ?? st.session.previewRevision,
      previewProviderEpoch,
      defaultTargetId: env.getActiveEngineId() ?? 'html',
    });
    syncPreviewLease();
  };

  return {
    sync,
    dispose() {
      teardown();
      open = false;
    },
  };
}

