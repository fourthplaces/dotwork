import { useCallback, useMemo, useRef } from 'react';
import {
  DOTWORK_COMPONENT_DRAG_MIME,
  MetalMount,
  mountQuickFindModalView,
  type LeftPcPageEntry,
  type MetalDragSourceConfig,
  type QuickFindItem,
} from '@dotwork/ui';
import type { ComponentPreviewProvider, DropSource } from '@dotwork/stage-protocol';
import {
  resolveComponentInsertPlan,
  resolvePcNodeByRuntimeId,
} from '../session/pcLayerTree.ts';
import { buildInsertComponentOp } from '../session/pcInspector.ts';
import type { PcMutationOp, PcProjectIndex } from '../session/types.ts';
import {
  useAiStandardsView,
  useModalsView,
  useSelectionView,
  useSessionSlice,
  useStageSlice,
  useStudio,
  useStudioShellView,
} from '../app/hooks.ts';
import { createMachineGroup, type MachineGroup } from '../machines/runtime.ts';
import {
  createQuickFindContext,
  type QuickFindContextHandle,
} from '../machines/contexts/quickFind.gen.ts';
import { createQuickFindPure } from '../machines/contexts/quickFind.pure.ts';
import { studioQuickFindKernel } from '../machines/kernels.ts';
import { buildQuickFindCommands, runQuickFindCommand } from './quickFindCommands.ts';

function formatTokenJsonValue(val: unknown): string {
  if (val == null) return '';
  if (typeof val === 'string' || typeof val === 'number' || typeof val === 'boolean') {
    return String(val);
  }
  if (Array.isArray(val)) {
    return val.map(formatTokenJsonValue).filter(Boolean).join(', ');
  }
  if (typeof val === 'object') {
    const obj = val as Record<string, unknown>;
    if (typeof obj.kind === 'string') {
      const fnName = obj.kind;
      const args: string[] = [];
      for (let i = 0; i < 8; i += 1) {
        const key = `arg${i}`;
        if (!(key in obj)) break;
        args.push(formatTokenJsonValue(obj[key]));
      }
      if (args.length > 0) return `${fnName}(${args.join(', ')})`;
    }
    return Object.entries(obj)
      .map(([k, v]) => `${k}: ${formatTokenJsonValue(v)}`)
      .join(', ');
  }
  return '';
}

export type QuickFindHostProps = {
  activeEngineId?: string | null;
  previewProvider?: ComponentPreviewProvider | null;
  previewRevision?: number;
  pcPages?: LeftPcPageEntry[];
  activePcPagePath?: string | null;
  pcProjectIndex?: PcProjectIndex | null;
  onSelectPcPage?: (path: string, focusComponent?: string, focusNodeId?: string) => void;
  onPcLayerMutate?: (op: PcMutationOp | PcMutationOp[], label?: string) => void;
  onComponentDragStart?: (source: DropSource) => void;
  onComponentDragEnd?: () => void;
};

/**
 * Visibility-gated QuickFind (`⌘K` / `⌘/`) host: subscribes to ZERO `pcTree`, `pcInterface`,
 * `pcProjectIndex`, or selection slices while closed.
 */
export function QuickFindHost(props: QuickFindHostProps) {
  const open = useModalsView((v) => v.quickFind);
  if (!open) return null;
  return <QuickFindOpenHost {...props} />;
}

function QuickFindOpenHost(props: QuickFindHostProps) {
  const studio = useStudio();
  const initialQuery = useModalsView((v) => v.quickFindInitialQuery);
  const studioTheme = useStudioShellView((v) => v.studioTheme);
  const aiStandardsState = useAiStandardsView();
  const openProjectId = useStudioShellView((v) => v.openProjectId);
  const leftPanelOpen = useStudioShellView((v) => v.leftPanelOpen);
  const rightPanelOpen = useStudioShellView((v) => v.rightPanelOpen);
  const selectedEntityId = useSelectionView((v) => v.entityId);
  const pcTree = useSessionSlice((v) => v.pcTree);
  const pcInterface = useStageSlice((v) => v.pcInterface);
  const storePcPages = useSessionSlice((v) => v.pcPages);
  const storePcProjectIndex = useSessionSlice((v) => v.pcProjectIndex);
  const storeActivePcPath = useSessionSlice((v) => v.activePcPath);
  const storePreviewRevision = useSessionSlice((v) => v.previewRevision);
  const activeSceneIndex = useStageSlice((v) => v.sceneIndex);

  const effectivePcPages = props.pcPages ?? storePcPages;
  const effectivePcIndex = props.pcProjectIndex ?? storePcProjectIndex;
  const effectiveActivePcPath = props.activePcPagePath ?? storeActivePcPath;
  const effectivePreviewRevision = props.previewRevision ?? storePreviewRevision;
  const aiStandards = aiStandardsState.config;
  const onChangeStandards = useCallback(
    (next: typeof aiStandards) =>
      studio.contexts.studioShell.in.aiStandardsChanged({ standards: next }),
    [studio],
  );
  const onClose = useCallback(() => studio.contexts.studioShell.in.quickFindClosed(), [studio]);
  const onOpenSettings = useCallback(
    () => studio.contexts.studioShell.in.quickFindOpened({ initialQuery: 'AI Standards' }),
    [studio],
  );

  const quickFindItems = useMemo<QuickFindItem[]>(() => {
    const out: QuickFindItem[] = [];
    const seen = new Set<string>();
    const pushUnique = (item: QuickFindItem) => {
      const key = `${item.kind}:${item.id}`;
      if (seen.has(key)) return;
      seen.add(key);
      out.push(item);
    };

    const fileExportsMap = new Map<
      string,
      Array<{ kind: 'component' | 'token' | 'style'; name: string; detail?: string }>
    >();
    const addFileExport = (
      path: string,
      exp: { kind: 'component' | 'token' | 'style'; name: string; detail?: string },
    ) => {
      const list = fileExportsMap.get(path) ?? [];
      list.push(exp);
      fileExportsMap.set(path, list);
    };

    for (const c of effectivePcIndex?.canvases ?? []) {
      for (const compName of c.components ?? []) {
        addFileExport(c.path, { kind: 'component', name: compName });
        const baseFile = c.path.split('/').pop() ?? c.path;
        const usedHits = effectivePcIndex?.componentUsedBy?.[`${c.path}::${compName}`];
        pushUnique({
          id: `${c.path}#${compName}`,
          kind: 'component',
          name: compName,
          path: c.path,
          subtitle: baseFile,
          target: c.target,
          usageCount: usedHits ? usedHits.length : undefined,
        });
      }
    }

    for (const tf of effectivePcIndex?.tokenFiles ?? []) {
      for (const [tokName, tokVal] of Object.entries(tf.tokens ?? {})) {
        const valStr = formatTokenJsonValue(tokVal);
        addFileExport(tf.path, { kind: 'token', name: tokName, detail: valStr });
        pushUnique({
          id: `${tf.path}#${tokName}`,
          kind: 'token',
          name: tokName,
          path: tf.path,
          subtitle: valStr,
          target: 'any',
          tokenValue: valStr,
        });
      }
    }

    for (const sl of effectivePcIndex?.styleLibraries ?? []) {
      for (const styleName of sl.styles ?? []) {
        addFileExport(sl.path, { kind: 'style', name: styleName, detail: 'style' });
      }
    }

    const allFilePaths = new Map<string, { target?: string; isTokenFile?: boolean }>();
    for (const p of effectivePcPages ?? []) {
      allFilePaths.set(p.path, { target: p.target });
    }
    for (const c of effectivePcIndex?.canvases ?? []) {
      if (!allFilePaths.has(c.path)) allFilePaths.set(c.path, { target: c.target });
    }
    for (const tf of effectivePcIndex?.tokenFiles ?? []) {
      allFilePaths.set(tf.path, { target: 'any', isTokenFile: true });
    }

    const folderMap = new Map<
      string,
      Array<{ name: string; path: string; isTokenFile?: boolean; countLabel?: string }>
    >();

    for (const [filePath, info] of allFilePaths.entries()) {
      const parts = filePath.split('/');
      const fileName = parts[parts.length - 1] ?? filePath;
      const folderPath = parts.length > 1 ? parts.slice(0, -1).join('/') : '';
      const exportsList = fileExportsMap.get(filePath) ?? [];

      pushUnique({
        id: filePath,
        kind: 'file',
        name: fileName,
        path: filePath,
        subtitle: folderPath ? `${folderPath}/` : info.isTokenFile ? 'tokens' : undefined,
        target: info.target,
        fileExports: exportsList,
      });

      if (folderPath) {
        const list = folderMap.get(folderPath) ?? [];
        const compCount = exportsList.filter((e) => e.kind === 'component').length;
        const tokCount = exportsList.filter((e) => e.kind === 'token').length;
        list.push({
          name: fileName,
          path: filePath,
          isTokenFile: info.isTokenFile,
          countLabel:
            compCount > 0
              ? `${compCount} ${compCount === 1 ? 'comp' : 'comps'}`
              : tokCount > 0
                ? `${tokCount} tokens`
                : undefined,
        });
        folderMap.set(folderPath, list);
      }
    }

    for (const [folderPath, children] of folderMap.entries()) {
      pushUnique({
        id: `folder:${folderPath}`,
        kind: 'folder',
        name: folderPath,
        path: folderPath,
        subtitle: `${children.length} ${children.length === 1 ? 'file' : 'files'}`,
        folderChildren: children.sort((a, b) => a.name.localeCompare(b.name)),
      });
    }

    for (const cmd of buildQuickFindCommands({
      standards: aiStandards,
      leftPanelOpen,
      rightPanelOpen,
    })) {
      pushUnique(cmd);
    }

    return out;
  }, [aiStandards, effectivePcIndex, effectivePcPages, leftPanelOpen, rightPanelOpen]);

  const handleQuickFindGoToSource = useCallback(
    (item: QuickFindItem) => {
      if (item.kind === 'command') {
        runQuickFindCommand(item.id, aiStandards, {
          onOpenSettings,
          onChangeStandards,
          onOpenPropertiesInspector: () => {
            studio.group.batch(() => {
              if (!rightPanelOpen) studio.contexts.studioShell.in.panelToggled({ side: 'right' });
              studio.contexts.studioShell.in.rightTabSelected({ tab: 'design' });
            });
          },
          onToggleLeftPanel: () => studio.contexts.studioShell.in.panelToggled({ side: 'left' }),
          onOpenAiChat: () => {
            studio.group.batch(() => {
              if (!rightPanelOpen) studio.contexts.studioShell.in.panelToggled({ side: 'right' });
              studio.contexts.studioShell.in.rightTabSelected({ tab: 'chat' });
            });
          },
        });
        return;
      }
      if (item.kind === 'component') {
        props.onSelectPcPage?.(item.path, item.name);
        return;
      }
      if (item.kind === 'file' || item.kind === 'token') {
        props.onSelectPcPage?.(item.path);
        return;
      }
      if (item.kind === 'folder') {
        if (!leftPanelOpen) studio.contexts.studioShell.in.panelToggled({ side: 'left' });
      }
    },
    [aiStandards, leftPanelOpen, onChangeStandards, onOpenSettings, props, rightPanelOpen, studio],
  );

  const selectedPcNode = useMemo(
    () =>
      selectedEntityId
        ? resolvePcNodeByRuntimeId(pcTree, selectedEntityId, activeSceneIndex)
        : null,
    [activeSceneIndex, pcTree, selectedEntityId],
  );

  const handleQuickFindUseItem = useCallback(
    (item: QuickFindItem) => {
      if (item.kind === 'component') {
        if (props.onPcLayerMutate) {
          const plan = resolveComponentInsertPlan(
            item.name,
            pcInterface,
            pcTree?.entry ?? effectiveActivePcPath,
            item.path,
          );
          const parentId =
            selectedPcNode?.sourceId ??
            pcTree?.nodes?.[0]?.sourceId ??
            undefined;
          if (parentId) {
            const ops: PcMutationOp[] = [];
            if (plan.ensureImport) ops.push(plan.ensureImport);
            ops.push(
              buildInsertComponentOp(parentId, plan.tag, {
                namespace: plan.namespace,
              }),
            );
            props.onPcLayerMutate(ops, `Insert ${item.name}`);
            return;
          }
        }
        studio.actions.insertPcComponent(item.name);
        return;
      }
      if (item.kind === 'token') {
        const isColor = Boolean(
          item.tokenValue &&
            /^(#|rgb|hsl|oklch)/i.test(item.tokenValue.trim()),
        );
        if (isColor && selectedPcNode?.sourceId && props.onPcLayerMutate) {
          props.onPcLayerMutate(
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
    },
    [effectiveActivePcPath, pcInterface, pcTree, props, selectedPcNode, studio],
  );

  const handleQuickFindAskAi = useCallback(
    (promptText: string) => {
      const trimmed = promptText.trim();
      if (!trimmed) return;
      studio.group.batch(() => {
        if (!rightPanelOpen) studio.contexts.studioShell.in.panelToggled({ side: 'right' });
        studio.contexts.studioShell.in.rightTabSelected({ tab: 'chat' });
        if (openProjectId) {
          studio.actions.submitMessage({
            projectId: openProjectId,
            text: trimmed,
            isRule: false,
            entityId: selectedEntityId ?? null,
            pinId: null,
            attachments: [],
          });
        }
      });
    },
    [openProjectId, rightPanelOpen, selectedEntityId, studio],
  );

  const groupRef = useRef<MachineGroup | null>(null);
  const ctxRef = useRef<QuickFindContextHandle | null>(null);
  const syncPreviewLeaseRef = useRef<(() => void) | null>(null);
  const createQuickFindRuntime = useCallback(() => {
    const group = createMachineGroup();
    const ctx = createQuickFindContext({
      pure: createQuickFindPure(studioQuickFindKernel),
      kernels: { quickFindKernel: studioQuickFindKernel },
      group,
    });
    groupRef.current = group;
    ctxRef.current = ctx;
    return {
      ctx,
      dispose: () => {
        if (groupRef.current === group) groupRef.current = null;
        if (ctxRef.current === ctx) ctxRef.current = null;
        group.dispose();
      },
    };
  }, [initialQuery]);

  const handlersRef = useRef({
    onClose,
    onChangeStandards,
    onGoToSource: handleQuickFindGoToSource,
    onUseItem: handleQuickFindUseItem,
    onAskAi: handleQuickFindAskAi,
    onOpenInspector: () => {
      studio.group.batch(() => {
        if (!rightPanelOpen) studio.contexts.studioShell.in.panelToggled({ side: 'right' });
        studio.contexts.studioShell.in.rightTabSelected({ tab: 'design' });
      });
      onClose();
    },
    onComponentDragStart: props.onComponentDragStart,
    onComponentDragEnd: props.onComponentDragEnd,
    items: quickFindItems,
    previewProvider: props.previewProvider ?? null,
    previewRevision: effectivePreviewRevision,
    defaultTargetId: props.activeEngineId ?? 'html',
    isLightTheme: studioTheme === 'light',
  });
  handlersRef.current = {
    onClose,
    onChangeStandards,
    onGoToSource: handleQuickFindGoToSource,
    onUseItem: handleQuickFindUseItem,
    onAskAi: handleQuickFindAskAi,
    onOpenInspector: () => {
      studio.group.batch(() => {
        if (!rightPanelOpen) studio.contexts.studioShell.in.panelToggled({ side: 'right' });
        studio.contexts.studioShell.in.rightTabSelected({ tab: 'design' });
      });
      onClose();
    },
    onComponentDragStart: props.onComponentDragStart,
    onComponentDragEnd: props.onComponentDragEnd,
    items: quickFindItems,
    previewProvider: props.previewProvider ?? null,
    previewRevision: effectivePreviewRevision,
    defaultTargetId: props.activeEngineId ?? 'html',
    isLightTheme: studioTheme === 'light',
  };

  const dragSource = useMemo<MetalDragSourceConfig>(
    () => ({
      mime: DOTWORK_COMPONENT_DRAG_MIME,
      resolve: (dragId) => {
        const h = handlersRef.current;
        const item = h.items.find((i) => i.id === dragId && i.kind === 'component');
        if (!item) return null;
        const src: DropSource = {
          kind: 'component',
          id: item.id,
          file: item.path,
          name: item.name,
          target: item.target ?? h.defaultTargetId,
          isPublic: true,
        };
        return JSON.stringify(src);
      },
      onStart: (dragId) => {
        const h = handlersRef.current;
        const item = h.items.find((i) => i.id === dragId && i.kind === 'component');
        if (!item) return;
        ctxRef.current?.in.dragStateChanged({ dragging: true });
        h.onComponentDragStart?.({
          kind: 'component',
          id: item.id,
          file: item.path,
          name: item.name,
          target: item.target ?? h.defaultTargetId,
          isPublic: true,
        });
      },
      onEnd: () => {
        ctxRef.current?.in.dragStateChanged({ dragging: false });
        handlersRef.current.onComponentDragEnd?.();
        handlersRef.current.onClose();
      },
    }),
    [],
  );

  const lastPreviewProviderRef = useRef<ComponentPreviewProvider | null | undefined>(undefined);
  const previewProviderEpochRef = useRef(0);
  const onSync = useCallback(
    (ctx: QuickFindContextHandle) => {
      const nextProvider = props.previewProvider ?? null;
      if (lastPreviewProviderRef.current !== nextProvider) {
        lastPreviewProviderRef.current = nextProvider;
        previewProviderEpochRef.current += 1;
      }
      ctx.in.synced({
        items: quickFindItems,
        standards: aiStandards,
        tomlSnippet: aiStandardsState.tomlSnippet ?? null,
        saving: Boolean(aiStandardsState.saving),
        syncedToDisk: Boolean(aiStandardsState.syncedToDisk),
        isLightTheme: studioTheme === 'light',
        canUse: Boolean(props.onPcLayerMutate),
        initialQuery: initialQuery || null,
        previewRevision: effectivePreviewRevision,
        previewProviderEpoch: previewProviderEpochRef.current,
        defaultTargetId: props.activeEngineId ?? 'html',
      });
      syncPreviewLeaseRef.current?.();
    },
    [
      aiStandards,
      aiStandardsState.saving,
      aiStandardsState.syncedToDisk,
      aiStandardsState.tomlSnippet,
      effectivePreviewRevision,
      initialQuery,
      props.activeEngineId,
      props.onPcLayerMutate,
      props.previewProvider,
      quickFindItems,
      studioTheme,
    ],
  );

  const onConnect = useCallback((ctx: QuickFindContextHandle) => {
    const group = groupRef.current;
    const unsubBus = group
      ? group.bus.subscribe((fact, payload) => {
          const h = handlersRef.current;
          if (fact === 'quickFind/qfClosed') {
            h.onClose();
          } else if (fact === 'quickFind/qfOpenInspector') {
            h.onOpenInspector();
          } else if (fact === 'quickFind/qfStandardsChanged') {
            const standards = payload.emitStandards as typeof aiStandards | null;
            if (standards) h.onChangeStandards(standards);
          } else if (fact === 'quickFind/qfNavigatedToSource') {
            const item = payload.emitItem as QuickFindItem | null;
            const keepOpen = Boolean(payload.emitKeepOpen);
            if (item) {
              h.onGoToSource(item);
              if (!keepOpen) h.onClose();
            }
          } else if (fact === 'quickFind/qfItemUsed') {
            const item = payload.emitItem as QuickFindItem | null;
            const keepOpen = Boolean(payload.emitKeepOpen);
            const fallbackNav = Boolean(payload.emitFallbackNav);
            if (item) {
              if (fallbackNav) {
                h.onGoToSource(item);
              } else {
                h.onUseItem(item);
              }
              if (!keepOpen) h.onClose();
            }
          } else if (fact === 'quickFind/qfAiPromptSubmitted') {
            const prompt = String(payload.emitPrompt ?? '').trim();
            if (prompt) {
              h.onAskAi(prompt);
              h.onClose();
            }
          }
        })
      : () => {};

    // Bounded live component thumbnail lease keyed by (provider, previewKey) + lease generation
    // so revision, theme, provider swaps, removals, and empty frames never retain stale imagery.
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
      const pv = ctx.views.preview();
      const h = handlersRef.current;
      const provider = h.previewProvider;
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
      const envKey = h.isLightTheme ? 'light' : 'dark';
      activeLease = provider.acquire(
        {
          componentId: pv.itemId,
          file: pv.path,
          name: pv.name,
          targetId: pv.targetId || h.defaultTargetId,
          compiledRevision: h.previewRevision,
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
            activeProvider !== capturedProvider
          ) {
            return;
          }
          ctx.in.previewImageReady({ key: capturedKey, dataUrl: frame?.dataUrl ?? '' });
        },
      );
    };
    syncPreviewLeaseRef.current = syncPreviewLease;
    const unsubPreview = ctx.subscribeView('preview', syncPreviewLease);
    syncPreviewLease();

    return () => {
      if (syncPreviewLeaseRef.current === syncPreviewLease) syncPreviewLeaseRef.current = null;
      unsubBus();
      unsubPreview();
      activeKey = '';
      activeProvider = null;
      clearLease();
    };
  }, []);

  return (
    <MetalMount
      key={initialQuery}
      mount={mountQuickFindModalView}
      createRuntime={createQuickFindRuntime}
      onSync={onSync}
      onConnect={onConnect}
      dragSource={dragSource}
    />
  );
}
