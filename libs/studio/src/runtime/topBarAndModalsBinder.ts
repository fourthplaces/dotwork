// Pure zero-React binders for Top Bar (StageTopBar + WorkshopBar + HistoryTopBanner),
// QuickFind (with RAF-delayed drag source & bounded preview lease), StudioModals,
// HomeLibrary, and Session Overlays (AttentionOverlay + ImpactGallery + follow ring).

import type {
  ComponentPreviewProvider,
  DropSource,
  EngineModeSpec,
} from '@dotwork/stage-protocol';
import {
  createDoodleCanvasExtern,
  createNestedMountExtern,
  DOTWORK_COMPONENT_DRAG_MIME,
  mountAttentionOverlayView,
  mountHistoryTopBannerView,
  mountHomeLibraryView,
  mountImpactGalleryView,
  mountQuickFindModalView,
  mountStageTopBarView,
  mountStudioModalsView,
  mountWorkshopBarView,
  type DoodleCanvasController,
  type ImpactGraftStrategy,
  type QuickFindItem,
} from '@dotwork/ui/metal';
import { DEFAULT_WORKSPACE_AI_STANDARDS } from '../domains/workspace/state.ts';
import type { AiStandardsConfig } from '@dotwork/ui/metal';
import { toVariantIdentifier } from '../app/componentWorkshop.ts';
import { selectActiveBranch, selectActiveProject } from '../app/selectors.ts';
import { buildQuickFindCommands, runQuickFindCommand } from '../containers/quickFindCommands.ts';
import {
  createAttentionOverlayContext,
  type AttentionOverlayContextHandle,
} from '../machines/contexts/attentionOverlay.gen.ts';
import { attentionOverlayPure } from '../machines/contexts/attentionOverlay.pure.ts';
import {
  createHistoryTopBannerContext,
  type HistoryTopBannerContextHandle,
} from '../machines/contexts/historyTopBanner.gen.ts';
import { historyTopBannerPure } from '../machines/contexts/historyTopBanner.pure.ts';
import {
  createHomeLibraryContext,
  type HomeLibraryContextHandle,
} from '../machines/contexts/homeLibrary.gen.ts';
import { homeLibraryPure } from '../machines/contexts/homeLibrary.pure.ts';
import {
  createImpactGalleryContext,
  type ImpactGalleryContextHandle,
} from '../machines/contexts/impactGallery.gen.ts';
import { impactGalleryPure } from '../machines/contexts/impactGallery.pure.ts';
import {
  createQuickFindContext,
  type QuickFindContextHandle,
} from '../machines/contexts/quickFind.gen.ts';
import { createQuickFindPure } from '../machines/contexts/quickFind.pure.ts';
import {
  createStageTopBarContext,
  type StageTopBarContextHandle,
} from '../machines/contexts/stageTopBar.gen.ts';
import { stageTopBarPure } from '../machines/contexts/stageTopBar.pure.ts';
import {
  createStudioModalsContext,
  type StudioModalsContextHandle,
} from '../machines/contexts/studioModals.gen.ts';
import { studioModalsPure } from '../machines/contexts/studioModals.pure.ts';
import {
  createWorkshopBarContext,
  type WorkshopBarContextHandle,
} from '../machines/contexts/workshopBar.gen.ts';
import { workshopBarPure } from '../machines/contexts/workshopBar.pure.ts';
import { studioQuickFindKernel } from '../machines/kernels.ts';
import { createMachineGroup, type MachineGroup } from '../machines/runtime.ts';
import { buildStagePlaytestPills, type DerivedPlaytestPill } from '../session/focusAndPatch.ts';
import { buildInsertComponentOp } from '../session/pcInspector.ts';
import {
  resolveComponentInsertPlan,
  resolveHistoryElementTarget,
  resolvePcNodeByRuntimeId,
} from '../session/pcLayerTree.ts';
import { peerNameColor } from '../session/peerSelection.ts';
import { computeOffscreenEdgeIndicator } from '../session/smartFraming.ts';
import type { PcMutationOp } from '../session/types.ts';
import {
  attachDragSource,
  type StudioBinder,
  type StudioMountEnv,
} from './studioBindingsTypes.ts';

const DEFAULT_STAGE_MODES: readonly EngineModeSpec[] = [
  { id: 'design', label: 'Design', pointer: 'studio', clock: 'paused' },
  { id: 'preview', label: 'Preview', pointer: 'content', clock: 'running' },
];

function peerInitials(name: string, kind: string): string {
  const clean = name.trim();
  if (!clean) return kind === 'agent' ? 'AI' : 'ME';
  const words = clean.split(/[^a-zA-Z0-9]+/).filter(Boolean);
  if (words.length >= 2) {
    const first = words[0]![0] ?? '';
    const second = words[1]!;
    if (/^\d+$/.test(second)) return `${first}${second.slice(-2)}`.toUpperCase();
    return `${first}${second[0] ?? ''}`.toUpperCase();
  }
  return (words[0] ?? clean).slice(0, 2).toUpperCase();
}

function formatTokenJsonValue(val: unknown): string {
  if (val == null) return '';
  if (typeof val === 'string' || typeof val === 'number' || typeof val === 'boolean') {
    return String(val);
  }
  if (Array.isArray(val)) return val.map(formatTokenJsonValue).filter(Boolean).join(', ');
  if (typeof val === 'object') {
    const obj = val as Record<string, unknown>;
    if (typeof obj.kind === 'string') {
      const args: string[] = [];
      for (let i = 0; i < 8; i += 1) {
        const key = `arg${i}`;
        if (!(key in obj)) break;
        args.push(formatTokenJsonValue(obj[key]));
      }
      if (args.length > 0) return `${obj.kind}(${args.join(', ')})`;
    }
    return Object.entries(obj)
      .map(([k, v]) => `${k}: ${formatTokenJsonValue(v)}`)
      .join(', ');
  }
  return '';
}

// ── 1. Top Bar Binder (StageTopBar + nested WorkshopBar OR HistoryTopBanner) ──

export function createTopBarBinder(hostEl: HTMLElement, env: StudioMountEnv): StudioBinder {
  const { studio, scheduler } = env;
  let activeMode: 'none' | 'normal' | 'history' = 'none';
  let group: MachineGroup | null = null;
  let topCtx: StageTopBarContextHandle | null = null;
  let wbCtx: WorkshopBarContextHandle | null = null;
  let histCtx: HistoryTopBannerContextHandle | null = null;
  let mounted: { destroy(): void } | null = null;
  let unsubBus: (() => void) | null = null;

  let currentPlaytestPills: DerivedPlaytestPill[] = [];
  let currentDrillSourceFile: string | null = null;
  let currentDrillLabel = '';
  let currentWorkshopName = '';
  let currentWorkshopCount = 0;

  const teardown = () => {
    mounted?.destroy();
    mounted = null;
    unsubBus?.();
    unsubBus = null;
    topCtx = null;
    wbCtx = null;
    histCtx = null;
    group?.dispose();
    group = null;
    hostEl.replaceChildren();
  };

  const mountNormal = () => {
    teardown();
    const g = createMachineGroup();
    const tc = createStageTopBarContext({ pure: stageTopBarPure, group: g });
    const wc = createWorkshopBarContext({ pure: workshopBarPure, group: g });
    group = g;
    topCtx = tc;
    wbCtx = wc;

    unsubBus = g.bus.subscribe((fact, payload) => {
      const st = studio.getState();
      switch (fact) {
        case 'stageTopBar/stbPopoverClosed':
          studio.contexts.studioShell.in.topBarPopoverClosed();
          break;
        case 'stageTopBar/stbFollowResumed':
          studio.actions.resumeFollow();
          break;
        case 'stageTopBar/stbFollowStopped':
          if (st.session.followMode.kind === 'auto') {
            studio.contexts.session.in.autoFollowToggled();
          } else {
            studio.actions.toggleFollowPeer(null);
          }
          break;
        case 'stageTopBar/stbDrillExited':
          studio.contexts.selection.in.scopePopped();
          break;
        case 'stageTopBar/stbDrillOpenSourceRequested':
          if (currentDrillSourceFile) {
            studio.contexts.selection.in.scopePopped();
            env.onSelectPcPage?.(currentDrillSourceFile, currentDrillLabel);
          }
          break;
        case 'stageTopBar/stbTourStepped':
          env.attention.stepTour(Number(payload.emitDelta ?? 1));
          break;
        case 'stageTopBar/stbTourDismissed':
          env.attention.dismissBeacon();
          break;
        case 'stageTopBar/stbBackRestored':
          env.attention.restoreBack();
          break;
        case 'stageTopBar/stbModeSelected': {
          const modeId = String(payload.emitModeId ?? 'design');
          studio.actions.togglePreview(modeId === 'preview');
          break;
        }
        case 'stageTopBar/stbPlaytestMenuToggled':
          studio.contexts.studioShell.in.topBarPopoverToggled({ kind: 'state', peerId: null });
          break;
        case 'stageTopBar/stbPlaytestPillSelected': {
          const id = String(payload.emitPillId ?? '');
          const pill = currentPlaytestPills.find((p) => p.id === id);
          studio.contexts.studioShell.in.topBarPopoverClosed();
          if (!pill) break;
          if (pill.kind === 'cue') {
            studio.actions.fireCue(pill.id);
          } else if (pill.kind === 'variant') {
            const matched = st.stage.playtest?.variants?.find((v) => v.id === pill.id);
            studio.actions.toggleVariant(pill.id, !pill.active, matched?.group ?? undefined);
          } else {
            const idx = Number(pill.id);
            if (Number.isFinite(idx)) studio.actions.tapScene(idx);
          }
          break;
        }
        case 'stageTopBar/stbHistoryToggled': {
          if (env.getSessionClient()) {
            studio.contexts.studioShell.in.topBarPopoverClosed();
            const hrSnap = env.historyReel.getSnapshot();
            const elementTarget = resolveHistoryElementTarget(
              st.session.pcTree,
              st.selection.entityId,
              env.getActivePcPagePath() ?? st.session.activePcPath ?? hrSnap.state.canvasPath ?? null,
              st.stage.sceneIndex,
            );
            void env.historyReel.actions.enterHistoryMode({ elementTarget });
          } else {
            studio.contexts.studioShell.in.topBarPopoverToggled({ kind: 'history', peerId: null });
          }
          break;
        }
        case 'stageTopBar/stbHistoryScrubbed':
          studio.actions.scrubHistory(Number(payload.emitStep ?? 0));
          break;
        case 'stageTopBar/stbTakesOpened': {
          const takes = env.historyReel.getSnapshot().activeTakes;
          const last = takes[takes.length - 1];
          if (last && env.getSessionClient()) {
            void env.historyReel.actions.enterHistoryMode({ refName: last.refName });
          }
          break;
        }
        case 'stageTopBar/stbPeerMenuToggled': {
          const peerId = String(payload.emitPeerId ?? '__self__');
          studio.contexts.studioShell.in.topBarPopoverToggled({ kind: 'peer', peerId });
          break;
        }
        case 'stageTopBar/stbPeerFollowToggled': {
          const peerId = String(payload.emitPeerId ?? '');
          if (peerId) {
            studio.actions.toggleFollowPeer(peerId);
            studio.contexts.studioShell.in.topBarPopoverClosed();
          }
          break;
        }
        case 'stageTopBar/stbThemeSelected':
          studio.contexts.studioShell.in.themeSelected({
            theme: payload.emitTheme as 'dark' | 'light' | 'atelier',
          });
          break;
        case 'stageTopBar/stbDensitySelected':
          studio.contexts.studioShell.in.densitySelected({
            density: payload.emitDensity as 'default' | 'compact',
          });
          break;

        // Nested WorkshopBar facts
        case 'workshopBar/wbBackRequested':
          studio.contexts.selection.in.scopePopped();
          break;
        case 'workshopBar/wbVariantsReset':
          studio.contexts.selection.in.componentVariantsReset();
          break;
        case 'workshopBar/wbVariantToggled': {
          const name = String(payload.emitName ?? '');
          if (!name) break;
          const states = (payload.emitExclusiveStates as string[] | null) ?? null;
          studio.contexts.selection.in.componentVariantToggled({
            name,
            stack: false,
            exclusiveGroupStates: states,
          });
          break;
        }
        case 'workshopBar/wbVariantAdded': {
          const rawLabel = String(payload.emitLabel ?? '');
          if (env.onPcLayerMutate && currentWorkshopName) {
            const ident = toVariantIdentifier(rawLabel, currentWorkshopCount);
            env.onPcLayerMutate(
              { op: 'addVariant', component: currentWorkshopName, name: ident },
              `Add variant ${ident}`,
            );
            studio.contexts.selection.in.componentVariantToggled({
              name: ident,
              exclusiveGroupStates: null,
              stack: false,
            });
          }
          break;
        }
        case 'workshopBar/wbViewModeChanged':
          studio.contexts.selection.in.componentScopeViewModeChanged({
            viewMode: payload.emitViewMode as 'context' | 'isolated',
          });
          break;
      }
    });

    mounted = mountStageTopBarView(hostEl, tc, {
      scheduler,
      externs: {
        '@dotwork/ui/WorkshopSlot': createNestedMountExtern((el) =>
          mountWorkshopBarView(el, wc, { scheduler }),
        ),
      },
    });
  };

  const mountHistory = () => {
    teardown();
    const g = createMachineGroup();
    const hc = createHistoryTopBannerContext({ pure: historyTopBannerPure, group: g });
    group = g;
    histCtx = hc;

    unsubBus = g.bus.subscribe((fact, payload) => {
      if (fact === 'historyTopBanner/htbRefSelected') {
        const refName = String(payload.emitRef ?? '');
        if (refName) void env.historyReel.actions.selectTakeRef(refName);
      } else if (fact === 'historyTopBanner/htbElementScopeCleared') {
        void env.historyReel.actions.clearElementTimeMachine();
      } else if (fact === 'historyTopBanner/htbElementScopeStarted') {
        const st = studio.getState();
        const hrSnap = env.historyReel.getSnapshot();
        const target = resolveHistoryElementTarget(
          st.session.pcTree,
          st.selection.entityId,
          env.getActivePcPagePath() ?? st.session.activePcPath ?? hrSnap.state.canvasPath ?? null,
          st.stage.sceneIndex,
        );
        if (target) void env.historyReel.actions.enterElementTimeMachine(target);
      } else if (fact === 'historyTopBanner/htbRefreshRequested') {
        void env.historyReel.actions.refreshLiveBeats();
      } else if (fact === 'historyTopBanner/htbCommentToggled') {
        studio.actions.toggleCommentMode();
      } else if (fact === 'historyTopBanner/htbExitRequested') {
        void env.historyReel.actions.exitHistoryMode();
      }
    });

    mounted = mountHistoryTopBannerView(hostEl, hc, { scheduler });
  };

  const sync = () => {
    const st = studio.getState();
    const hrSnap = env.historyReel.getSnapshot();
    const historyActive = hrSnap.state.active;
    const previewMode = st.workspace.previewMode;

    if (historyActive) {
      if (activeMode !== 'history') {
        mountHistory();
        activeMode = 'history';
      }
      if (!histCtx) return;
      const keys = Object.keys(hrSnap.state.refs);
      const availableRefs =
        keys.length === 0
          ? ['main']
          : keys.sort((a, b) => (a === 'main' ? -1 : b === 'main' ? 1 : a.localeCompare(b)));
      const selectedTarget = resolveHistoryElementTarget(
        st.session.pcTree,
        st.selection.entityId,
        env.getActivePcPagePath() ?? st.session.activePcPath ?? hrSnap.state.canvasPath ?? null,
        st.stage.sceneIndex,
      );
      histCtx.in.synced({
        activeRef: hrSnap.state.activeRef,
        availableRefs,
        elementScopeLabel: hrSnap.state.elementScope?.label ?? null,
        canClearElementScope: Boolean(hrSnap.state.elementScope),
        selectedTargetLabel: selectedTarget?.label ?? null,
        canStartElementScope: Boolean(selectedTarget),
        liveUpdatesBehind: hrSnap.state.liveUpdatesBehind,
        placingComment: st.canvas.placingComment,
        canComment: true,
      });
      return;
    }

    if (activeMode !== 'normal') {
      mountNormal();
      activeMode = 'normal';
    }
    if (!topCtx || !wbCtx) return;

    const project = selectActiveProject(st);
    const activeBranch = selectActiveBranch(st);
    const activePcPagePath = env.getActivePcPagePath() ?? st.session.activePcPath;
    const collaborators = st.session.collaborators;
    const followingPeerId = st.session.followingPeerId;
    const followMode = st.session.followMode;
    const activeBeacon = st.session.activeBeacon;
    const backStack = st.session.backStack;
    const pcInterface = st.stage.pcInterface;
    const scopeStack = st.selection.scopeStack;
    const topScope = scopeStack.length > 1 ? scopeStack[scopeStack.length - 1]! : null;
    const activeCompScope = topScope && topScope.kind === 'component' ? topScope : null;
    const activeDrillScope = topScope && topScope.kind !== 'component' ? topScope : null;

    const activeCaps = project?.targetId
      ? env.engineRegistry.get(project.targetId)?.capabilities ?? null
      : null;
    const stageModes = activeCaps?.modes?.length ? activeCaps.modes : DEFAULT_STAGE_MODES;

    const followedPeer = followingPeerId
      ? collaborators.find((p) => p.id === followingPeerId) ?? null
      : null;
    const isFollowMode = Boolean(followedPeer || followMode.kind === 'auto');

    // Workshop data
    let barMode: 'default' | 'follow' | 'workshop' | 'drill' | 'tour' = 'default';
    if (isFollowMode) {
      barMode = 'follow';
    } else if (activeCompScope?.componentName) {
      barMode = 'workshop';
      const compName = activeCompScope.componentName;
      const compIface =
        pcInterface?.components?.find((c) => c.name === compName && !c.isDocumentRoot) ?? null;
      const exclusiveGroups: Array<{ group: string; states: string[]; derived?: boolean }> = [];
      const flags: Array<{ name: string; derived?: boolean; triggers?: string[] }> = [];
      for (const v of compIface?.variants ?? []) {
        if (v.kind === 'exclusive' && v.states?.length) {
          exclusiveGroups.push({
            group: v.group ?? v.name,
            states: v.states,
            derived: v.derived,
          });
        } else {
          flags.push({ name: v.name, derived: v.derived, triggers: v.triggers });
        }
      }
      currentWorkshopName = compName;
      currentWorkshopCount = flags.length + exclusiveGroups.length;
      wbCtx.in.synced({
        inline: true,
        rootLabel: (scopeStack.length > 1 ? scopeStack[0]?.label : null) ?? project?.title ?? 'Scene',
        componentName: compName,
        usageCount: activeCompScope.usageCount ?? 0,
        readOnly: Boolean(activeCompScope.readOnly || compIface?.readOnly),
        exclusiveGroups,
        flags,
        activeVariants: activeCompScope.activeVariants ?? [],
        viewMode: activeCompScope.viewMode ?? 'context',
        supportsViewToggle: Boolean(
          activeCaps?.workshop?.dimInContext || activeCaps?.workshop?.isolate,
        ),
        canAddVariant: Boolean(env.onPcLayerMutate),
      });
    } else if (activeDrillScope) {
      barMode = 'drill';
    } else if (activeBeacon && activeBeacon.stops.length > 1) {
      barMode = 'tour';
    }

    // Follow display fields
    const followPeer =
      followedPeer ??
      (followMode.kind === 'auto' && followMode.activePeerId
        ? collaborators.find((c) => c.id === followMode.activePeerId) ?? null
        : null);
    const isPaused = followMode.kind !== 'off' && followMode.paused;
    const followAccent = followPeer
      ? peerNameColor(followPeer.name, followPeer.id)
      : {
          stroke: isPaused ? '#fbbf24' : '#38bdf8',
          chipBg: isPaused ? 'rgba(251, 191, 36, 0.18)' : 'rgba(56, 189, 248, 0.18)',
          chipInk: isPaused ? '#fde68a' : '#bae6fd',
        };
    const followPrefix =
      followMode.kind === 'auto' ? (isPaused ? 'Auto-Follow' : 'Auto-following') : 'Following';
    const followName =
      followMode.kind === 'auto'
        ? isPaused
          ? 'paused'
          : (followPeer?.name ?? 'active collaborator')
        : (followedPeer?.name ?? '');

    // Drill fields
    currentDrillSourceFile =
      activeDrillScope && !activeDrillScope.readOnly ? (activeDrillScope.sourceFile ?? null) : null;
    currentDrillLabel = activeDrillScope?.label ?? '';
    const drillText = activeDrillScope
      ? activeDrillScope.readOnly
        ? `Read-only external component · ${activeDrillScope.label}`
        : `Editing ${activeDrillScope.label} · ${activeDrillScope.usageCount} ${activeDrillScope.usageCount === 1 ? 'usage' : 'usages'}`
      : '';
    const drillOpenLabel =
      currentDrillSourceFile && env.onSelectPcPage
        ? `Open ${currentDrillSourceFile.split('/').pop()} →`
        : null;

    // Playtest pills
    const pills = buildStagePlaytestPills(st.stage.playtest, st.stage.lastCueFlash, 12);
    currentPlaytestPills = pills;

    // History
    const historyItems =
      st.stage.sessionHistory.length > 0
        ? st.stage.sessionHistory
        : activeBranch.history.map((e) => ({ id: e.id, label: e.label, by: e.by }));
    const historyTotal = historyItems.length;
    const historyCursor = Math.max(
      0,
      Math.min(
        historyTotal,
        st.stage.sessionHistory.length > 0 ? st.stage.sessionHistoryCursor : activeBranch.cursor,
      ),
    );
    const hasHistoryMode = Boolean(env.getSessionClient());
    const showHistory =
      hasHistoryMode || historyTotal > 1 || (historyTotal === 1 && historyCursor > 0);
    const historyTitle = hasHistoryMode
      ? `History Mode (${historyTotal > 0 ? `${historyCursor} of ${historyTotal}` : 'Change Reel'})`
      : `Revision history (step ${historyCursor} of ${historyTotal})`;

    // Deduplicated peers
    const byKey = new Map<string, (typeof collaborators)[number]>();
    for (const peer of collaborators) {
      if (peer.kind === 'human' && peer.principalId === 'p:local-owner' && peer.id !== followingPeerId) {
        continue;
      }
      const key =
        peer.principalId && peer.principalId.trim().length > 0
          ? `${peer.kind}:${peer.principalId}`
          : `${peer.kind}:${peer.name.trim().toLowerCase() || peer.id}`;
      const prev = byKey.get(key);
      if (
        !prev ||
        peer.id === followingPeerId ||
        (prev.id !== followingPeerId && (peer.updatedAtMs ?? 0) > (prev.updatedAtMs ?? 0))
      ) {
        byKey.set(key, peer);
      }
    }

    const activePageClean = activePcPagePath
      ? activePcPagePath.replace(/^\/+/, '').replace(/^pc\//, '').replace(/\.pc$/i, '')
      : null;
    const shellUi = studio.contexts.studioShell.views.ui();
    const openPopover = shellUi.topBarPopover ?? 'none';

    topCtx.in.synced({
      previewMode,
      barMode,
      followPaused: isPaused,
      followPrefix,
      followName,
      followFile: followPeer?.focus?.activePcPath ?? null,
      followInitials: followPeer ? peerInitials(followPeer.name, followPeer.kind) : 'AI',
      followAvatarBg: followAccent.chipBg,
      followAvatarInk: followAccent.chipInk,
      followAvatarBorder: followAccent.stroke,
      followStopLabel: isPaused ? 'Exit' : 'Stop Following',
      drillText,
      drillOpenLabel,
      tourProgress:
        activeBeacon && activeBeacon.stops.length > 1
          ? `${activeBeacon.stopIndex + 1} / ${activeBeacon.stops.length}`
          : '',
      tourLabel: activeBeacon?.label ?? '',
      backLabel: backStack.length > 0 ? backStack[backStack.length - 1]!.label : null,
      showBreadcrumb: !st.workspace.leftPanelOpen && Boolean(project?.title || activePcPagePath),
      projectTitle: project?.title ?? 'Studio',
      activePageLabel: activePageClean,
      breadcrumbTitle: activePcPagePath
        ? `${project?.title ?? 'Project'} / ${activePcPagePath}`
        : (project?.title ?? ''),
      modes: stageModes.map((m) => ({
        id: m.id,
        label: m.label,
        active: m.id === 'preview' ? previewMode : !previewMode,
      })),
      playtestPills: pills.map((p) => ({
        id: p.id,
        kind: p.kind,
        label: p.label,
        active: Boolean(p.active),
        flashing: Boolean(p.flashing),
      })),
      showHistory,
      historyTitle,
      historyCursor,
      historyTotal,
      historyItems: historyItems.map((item, i) => ({
        id: item.id,
        label: item.label,
        step: i + 1,
      })),
      takesCount: hasHistoryMode ? hrSnap.activeTakes.length : 0,
      takesTitle: hrSnap.activeTakes
        .map((t) => `${t.refName}${t.label ? `: ${t.label}` : ''}`)
        .join('\n'),
      studioTheme: shellUi.studioTheme,
      studioDensity: shellUi.studioDensity,
      openPopover,
      openPeerId: shellUi.topBarPopoverPeerId ?? null,
      peers: Array.from(byKey.values()).map((peer) => {
        const isFollowing = followingPeerId === peer.id;
        const accent = peerNameColor(peer.name, peer.id);
        return {
          id: peer.id,
          name: peer.name,
          initials: peerInitials(peer.name, peer.kind),
          isAgent: peer.kind === 'agent',
          isFollowing,
          statusText: peer.activity?.label || peer.activity?.status || 'Online',
          fileText: peer.focus?.activePcPath ?? null,
          scopeText:
            peer.focus?.selectedLayerName ||
            peer.activity?.targetScope ||
            peer.focus?.activeStateLabel ||
            null,
          bgColor: accent.chipBg,
          inkColor: accent.chipInk,
          borderColor: isFollowing ? '#ffffff' : accent.stroke,
        };
      }),
    });
  };

  return {
    sync,
    dispose() {
      teardown();
      activeMode = 'none';
    },
  };
}

// ── 2. QuickFind Binder (⌘K / ⌘/ with RAF-delayed drag & preview lease) ──

export function createQuickFindBinder(hostEl: HTMLElement, env: StudioMountEnv): StudioBinder {
  const { studio, scheduler } = env;
  let open = false;
  let lastInitialQuery = '';
  let group: MachineGroup | null = null;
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
    ctx = null;
    group?.dispose();
    group = null;
    hostEl.replaceChildren();
  };

  const buildItems = (): QuickFindItem[] => {
    const st = studio.getState();
    const aiStandards =
      studio.contexts.studioShell.views.ui().aiStandardsConfig ?? DEFAULT_WORKSPACE_AI_STANDARDS;
    const effectivePcIndex = env.getPcProjectIndex() ?? st.session.pcProjectIndex;
    const effectivePcPages = env.getPcPages() ?? st.session.pcPages;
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
    for (const p of effectivePcPages ?? []) allFilePaths.set(p.path, { target: p.target });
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
      leftPanelOpen: st.workspace.leftPanelOpen,
      rightPanelOpen: st.workspace.rightPanelOpen,
    })) {
      pushUnique(cmd);
    }
    return out;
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
        const plan = resolveComponentInsertPlan(
          item.name,
          st.stage.pcInterface,
          pcTree?.entry ?? env.getActivePcPagePath() ?? st.session.activePcPath,
          item.path,
        );
        const parentId = selectedPcNode?.sourceId ?? pcTree?.nodes?.[0]?.sourceId ?? undefined;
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
    const g = createMachineGroup();
    const c = createQuickFindContext({
      pure: createQuickFindPure(studioQuickFindKernel),
      kernels: { quickFindKernel: studioQuickFindKernel },
      group: g,
    });
    group = g;
    ctx = c;

    unsubBus = g.bus.subscribe((fact, payload) => {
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
      onStart: (dragId) => {
        const item = currentItems.find((i) => i.id === dragId && i.kind === 'component');
        if (!item) return;
        ctx?.in.dragStateChanged({ dragging: true });
        env.onComponentDragStart({
          kind: 'component',
          id: item.id,
          file: item.path,
          name: item.name,
          target: item.target ?? env.getActiveEngineId() ?? 'html',
          isPublic: true,
        });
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

// ── 3. StudioModals Binder (NewProject / Shortcuts / Doodle) ──

export function createModalsBinder(hostEl: HTMLElement, env: StudioMountEnv): StudioBinder {
  const { studio, scheduler } = env;
  let open = false;
  let group: MachineGroup | null = null;
  let ctx: StudioModalsContextHandle | null = null;
  let mounted: { destroy(): void } | null = null;
  let unsubBus: (() => void) | null = null;
  let doodleCtrl: DoodleCanvasController | null = null;

  const teardown = () => {
    mounted?.destroy();
    mounted = null;
    unsubBus?.();
    unsubBus = null;
    doodleCtrl = null;
    ctx = null;
    group?.dispose();
    group = null;
    hostEl.replaceChildren();
  };

  const mountOpen = () => {
    teardown();
    const g = createMachineGroup();
    const c = createStudioModalsContext({ pure: studioModalsPure, group: g });
    group = g;
    ctx = c;
    unsubBus = g.bus.subscribe((fact, payload) => {
      if (fact === 'studioModals/smModalClosed') {
        const modal = payload.emitModal as 'doodle' | 'newProject' | 'shortcuts';
        studio.contexts.studioShell.in.modalClosed({ modal });
      } else if (fact === 'studioModals/smNewProjectSubmitted') {
        studio.actions.submitNewProject({ title: String(payload.emitTitle ?? '') });
      } else if (fact === 'studioModals/smDoodleSaveRequested') {
        const dataUrl = doodleCtrl?.toDataUrl() ?? '';
        studio.actions.saveDoodle({ title: String(payload.emitTitle ?? ''), dataUrl });
      }
    });
    mounted = mountStudioModalsView(hostEl, c, {
      scheduler,
      externs: {
        '@dotwork/ui/DoodleCanvas': createDoodleCanvasExtern((ctrl) => {
          doodleCtrl = ctrl;
        }),
      },
    });
  };

  const sync = () => {
    const modals = studio.contexts.studioShell.views.modalsUi();
    const anyOpen = modals.doodle || modals.newProject || modals.shortcuts;
    if (!anyOpen) {
      if (open) {
        teardown();
        open = false;
      }
      return;
    }
    if (!open) {
      mountOpen();
      open = true;
    }
    if (!ctx) return;
    const commands = modals.shortcuts
      ? env.commandRegistry.list(studio.getState(), env.isMacPlatform)
      : [];
    ctx.in.synced({
      doodleOpen: modals.doodle,
      newProjectOpen: modals.newProject,
      shortcutsOpen: modals.shortcuts,
      commands,
    });
  };

  return {
    sync,
    dispose() {
      teardown();
      open = false;
    },
  };
}

// ── 4. HomeLibrary Binder ──

export function createHomeLibraryBinder(hostEl: HTMLElement, env: StudioMountEnv): StudioBinder {
  const { studio, scheduler } = env;
  let open = false;
  let group: MachineGroup | null = null;
  let ctx: HomeLibraryContextHandle | null = null;
  let mounted: { destroy(): void } | null = null;
  let unsubBus: (() => void) | null = null;

  const teardown = () => {
    mounted?.destroy();
    mounted = null;
    unsubBus?.();
    unsubBus = null;
    ctx = null;
    group?.dispose();
    group = null;
    hostEl.replaceChildren();
  };

  const sync = () => {
    const shell = studio.contexts.studioShell.views.ui();
    const shouldShow = shell.screen === 'home' && !env.getHideHome();
    if (!shouldShow) {
      if (open) {
        teardown();
        open = false;
      }
      return;
    }
    if (!open) {
      const g = createMachineGroup();
      const c = createHomeLibraryContext({ pure: homeLibraryPure, group: g });
      group = g;
      ctx = c;
      unsubBus = g.bus.subscribe((fact, payload) => {
        if (fact === 'homeLibrary/hlProjectOpened') {
          studio.actions.openProject(String(payload.emitId ?? ''));
        } else if (fact === 'homeLibrary/hlNewProjectRequested') {
          studio.contexts.studioShell.in.modalOpened({ modal: 'newProject' });
        }
      });
      mounted = mountHomeLibraryView(hostEl, c, { scheduler });
      open = true;
    }
    if (!ctx) return;
    ctx.in.synced({
      projects: shell.projects.map((p) => {
        const thumb = shell.thumbnails[p.id] ?? null;
        const ill = p.pipeline?.illustration ?? null;
        const sketch = p.pipeline?.sketch ?? null;
        const previewUrl = thumb ?? ill ?? sketch;
        const isSketchPreview = !thumb && !ill && Boolean(sketch);
        return {
          id: p.id,
          title: p.title,
          collectionTitle: p.collectionTitle,
          previewUrl,
          isSketchPreview,
          engineBadge: p.engineBadge,
        };
      }),
      workspace: [],
      workspaceOpening: null,
    });
  };

  return {
    sync,
    dispose() {
      teardown();
      open = false;
    },
  };
}

// ── 5. Session Overlays Binder (AttentionOverlay + ImpactGallery + Follow Ring + File Drop) ──

export function createSessionOverlaysBinder(
  overlaysEl: HTMLElement,
  env: StudioMountEnv,
): StudioBinder {
  const { studio, scheduler } = env;

  const followRingEl = document.createElement('div');
  followRingEl.className = 'dw-follow-viewport-ring';
  followRingEl.setAttribute('aria-hidden', 'true');
  followRingEl.style.display = 'none';

  const beaconHostEl = document.createElement('div');
  const impactHostEl = document.createElement('div');

  const dropOverlayEl = document.createElement('div');
  dropOverlayEl.className = 'dw-studio-drop-overlay';
  dropOverlayEl.style.display = 'none';
  const dropPill = document.createElement('div');
  dropPill.className = 'dw-studio-drop-pill';
  dropPill.textContent = 'Drop .dotwork file to import into this project';
  dropOverlayEl.appendChild(dropPill);

  overlaysEl.appendChild(followRingEl);
  overlaysEl.appendChild(beaconHostEl);
  overlaysEl.appendChild(impactHostEl);
  overlaysEl.appendChild(dropOverlayEl);

  // AttentionOverlay mount
  let aoGroup: MachineGroup | null = null;
  let aoCtx: AttentionOverlayContextHandle | null = null;
  let aoMount: { destroy(): void } | null = null;
  let unsubAoBus: (() => void) | null = null;

  // ImpactGallery mount
  let igGroup: MachineGroup | null = null;
  let igCtx: ImpactGalleryContextHandle | null = null;
  let igMount: { destroy(): void } | null = null;
  let unsubIgBus: (() => void) | null = null;

  const teardownAo = () => {
    aoMount?.destroy();
    aoMount = null;
    unsubAoBus?.();
    unsubAoBus = null;
    aoCtx = null;
    aoGroup?.dispose();
    aoGroup = null;
    beaconHostEl.replaceChildren();
  };

  const teardownIg = () => {
    igMount?.destroy();
    igMount = null;
    unsubIgBus?.();
    unsubIgBus = null;
    igCtx = null;
    igGroup?.dispose();
    igGroup = null;
    impactHostEl.replaceChildren();
  };

  const sync = () => {
    const st = studio.getState();
    const previewMode = st.workspace.previewMode;
    const shellUi = studio.contexts.studioShell.views.ui();

    // File drag overlay
    dropOverlayEl.style.display = shellUi.isFileDragging ? '' : 'none';

    // Follow ring
    const followedPeer = st.session.followingPeerId
      ? st.session.collaborators.find((p) => p.id === st.session.followingPeerId) ?? null
      : null;
    const autoFollowActive = st.session.followMode.kind === 'auto' && !st.session.followMode.paused;
    const followRingColor = followedPeer
      ? peerNameColor(followedPeer.name, followedPeer.id).stroke
      : autoFollowActive
        ? '#38bdf8'
        : null;
    if (!previewMode && followRingColor) {
      followRingEl.style.display = '';
      followRingEl.style.boxShadow = `inset 0 0 0 2px ${followRingColor}`;
    } else {
      followRingEl.style.display = 'none';
    }

    // Active Beacon spatial overlay
    const activeBeacon = st.session.activeBeacon;
    if (!activeBeacon) {
      if (aoMount) teardownAo();
    } else {
      const z = Math.max(0.05, st.canvas.transform.z || 1);
      const worldBox = activeBeacon.box
        ? activeBeacon.box
        : activeBeacon.point
          ? {
              x: activeBeacon.point[0] - 18,
              y: activeBeacon.point[1] - 18,
              width: 36,
              height: 36,
            }
          : null;
      const edge = worldBox
        ? computeOffscreenEdgeIndicator({
            worldPoint: [worldBox.x + worldBox.width / 2, worldBox.y + worldBox.height / 2],
            viewportSize: st.canvas.size,
            currentTransform: st.canvas.transform,
            panels: {
              leftOpen: st.workspace.leftPanelOpen,
              rightOpen: st.workspace.rightPanelOpen,
              leftWidth: st.workspace.leftPanelWidth,
              rightWidth: st.workspace.rightPanelWidth,
            },
          })
        : null;
      const halo =
        worldBox && !edge
          ? {
              x: Math.round(worldBox.x * z + st.canvas.transform.x),
              y: Math.round(worldBox.y * z + st.canvas.transform.y),
              width: Math.max(24, Math.round(worldBox.width * z)),
              height: Math.max(24, Math.round(worldBox.height * z)),
              authorName: activeBeacon.authorName,
              authorColor: activeBeacon.authorColor,
              label: activeBeacon.label,
              hiddenGhost: activeBeacon.hiddenGhost,
              instanceIndex: activeBeacon.instanceIndex,
              instanceCount: activeBeacon.instanceCount,
            }
          : null;
      const edgeArrow = edge
        ? {
            x: edge.x,
            y: edge.y,
            angleDeg: edge.angleDeg,
            authorName: activeBeacon.authorName,
            authorColor: activeBeacon.authorColor,
            label: activeBeacon.label,
          }
        : null;
      if (!halo && !edgeArrow) {
        if (aoMount) teardownAo();
      } else {
        if (!aoMount) {
          const g = createMachineGroup();
          const c = createAttentionOverlayContext({ pure: attentionOverlayPure, group: g });
          aoGroup = g;
          aoCtx = c;
          unsubAoBus = g.bus.subscribe((fact) => {
            if (fact === 'attentionOverlay/aoCenterRequested') env.attention.centerBeacon();
            else if (fact === 'attentionOverlay/aoCycleInstanceRequested') env.attention.cycleInstance(1);
            else if (fact === 'attentionOverlay/aoDismissRequested') env.attention.dismissBeacon();
          });
          aoMount = mountAttentionOverlayView(beaconHostEl, c, { scheduler });
        }
        aoCtx?.in.synced({ halo, edgeArrow });
      }
    }

    // Impact Gallery modal (History Mode commit review)
    const hrSnap = env.historyReel.getSnapshot();
    const showImpact =
      hrSnap.state.active && (hrSnap.state.prepared !== null || hrSnap.state.preparing);
    if (!showImpact) {
      if (igMount) teardownIg();
    } else {
      if (!igMount) {
        const g = createMachineGroup();
        const c = createImpactGalleryContext({ pure: impactGalleryPure, group: g });
        igGroup = g;
        igCtx = c;
        unsubIgBus = g.bus.subscribe((fact, payload) => {
          if (fact === 'impactGallery/igStrategyChanged') {
            const strat = payload.emitStrategy as ImpactGraftStrategy | null;
            if (strat) void env.historyReel.actions.setPrepareStrategy(strat);
          } else if (fact === 'impactGallery/igCommitRequested') {
            void env.historyReel.actions.applyPrepared(Boolean(payload.emitAllowWarnings));
          } else if (fact === 'impactGallery/igCancelled') {
            env.historyReel.actions.dismissPrepared();
          }
        });
        igMount = mountImpactGalleryView(impactHostEl, c, { scheduler });
      }
      igCtx?.in.synced({
        open: true,
        beatLabel: hrSnap.activeBeat?.label ?? 'Selected Revision',
        compatibility: hrSnap.state.prepared?.compatibility ?? 'clean',
        changedPaths: hrSnap.state.prepared?.changedPaths ?? [],
        affectedComponentCount: hrSnap.state.prepared?.affectedComponents.length ?? 0,
        elementScopeLabel: hrSnap.state.elementScope?.label ?? null,
        strategy: hrSnap.state.prepareStrategy,
        canChangeStrategy: true,
        canSelectCard: false,
        gateVerdict: hrSnap.state.prepared?.gateVerdict ?? null,
        cards: hrSnap.galleryCards,
        lockedConflicts: hrSnap.state.prepared?.lockedConflicts ?? [],
        compositionConflicts: hrSnap.state.prepared?.compositionConflicts ?? [],
        missingDependencyPaths: hrSnap.state.prepared?.missingDependencyPaths ?? [],
        diagnostics: (hrSnap.state.prepared?.diagnostics ?? []).map((d) => ({
          message: d.message,
          severity: d.severity ?? 'error',
          file: d.file ?? null,
        })),
        preparing: hrSnap.state.preparing,
        applying: hrSnap.state.applying,
        error: hrSnap.state.error,
      });
    }
  };

  return {
    sync,
    dispose() {
      teardownAo();
      teardownIg();
      followRingEl.remove();
      beaconHostEl.remove();
      impactHostEl.remove();
      dropOverlayEl.remove();
    },
  };
}
