// Pure zero-React Top Bar binder (StageTopBar + nested WorkshopBar OR HistoryTopBanner).

import type { EngineModeSpec } from '@dotwork/stage-protocol';
import {
  createNestedMountExtern,
  mountHistoryTopBannerView,
  mountStageTopBarView,
  mountWorkshopBarView,
} from '@dotwork/ui/metal';
import { toVariantIdentifier } from '../app/componentWorkshop.ts';
import { selectActiveBranch, selectActiveProject } from '../app/selectors.ts';
import {
  createHistoryTopBannerContext,
  type HistoryTopBannerContextHandle,
} from '../machines/contexts/historyTopBanner.gen.ts';
import { historyTopBannerPure } from '../machines/contexts/historyTopBanner.pure.ts';
import {
  createStageTopBarContext,
  type StageTopBarContextHandle,
} from '../machines/contexts/stageTopBar.gen.ts';
import { stageTopBarPure } from '../machines/contexts/stageTopBar.pure.ts';
import {
  createWorkshopBarContext,
  type WorkshopBarContextHandle,
} from '../machines/contexts/workshopBar.gen.ts';
import { workshopBarPure } from '../machines/contexts/workshopBar.pure.ts';
import { buildStagePlaytestPills, type DerivedPlaytestPill } from '../session/focusAndPatch.ts';
import { resolveHistoryElementTarget } from '../session/pcLayerTree.ts';
import { peerNameColor } from '../session/peerSelection.ts';
import type { StudioBinder, StudioMountEnv } from './studioBindingsTypes.ts';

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

// ── 1. Top Bar Binder (StageTopBar + nested WorkshopBar OR HistoryTopBanner) ──

export function createTopBarBinder(hostEl: HTMLElement, env: StudioMountEnv): StudioBinder {
  const { studio, scheduler } = env;
  let activeMode: 'none' | 'normal' | 'history' = 'none';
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
    topCtx?.dispose();
    topCtx = null;
    wbCtx?.dispose();
    wbCtx = null;
    histCtx?.dispose();
    histCtx = null;
    hostEl.replaceChildren();
  };

  const mountNormal = () => {
    teardown();
    const tc = createStageTopBarContext({ pure: stageTopBarPure, group: studio.group });
    const wc = createWorkshopBarContext({ pure: workshopBarPure, group: studio.group });
    topCtx = tc;
    wbCtx = wc;

    unsubBus = studio.bus.subscribe((fact, payload) => {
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
          if (env.getSessionClient()) {
            void env.historyReel.actions.enterHistoryMode({ refName: last?.refName ?? 'main' });
          }
          break;
        }
        case 'stageTopBar/stbCompareToggled':
          env.compare.toggle();
          break;
        case 'stageTopBar/stbCompareDismissed':
          env.compare.dismiss();
          break;
        case 'stageTopBar/stbCodeExportRequested':
          env.codeExport.toggle();
          break;
        case 'stageTopBar/stbVariationsRequested':
          env.variations.toggle();
          break;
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
            stack: Boolean(payload.emitStack),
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
    const hc = createHistoryTopBannerContext({ pure: historyTopBannerPure, group: studio.group });
    histCtx = hc;

    unsubBus = studio.bus.subscribe((fact, payload) => {
      if (fact === 'historyTopBanner/htbRefSelected') {
        const refName = String(payload.emitRef ?? '');
        if (refName) void env.historyReel.actions.selectTakeRef(refName);
      } else if (fact === 'historyTopBanner/htbClearScopeRequested') {
        void env.historyReel.actions.clearElementTimeMachine();
      } else if (fact === 'historyTopBanner/htbStartScopeRequested') {
        const st = studio.getState();
        const hrSnap = env.historyReel.getSnapshot();
        const target = resolveHistoryElementTarget(
          st.session.pcTree,
          st.selection.entityId,
          env.getActivePcPagePath() ?? st.session.activePcPath ?? hrSnap.state.canvasPath ?? null,
          st.stage.sceneIndex,
        );
        if (target) void env.historyReel.actions.enterElementTimeMachine(target);
      } else if (fact === 'historyTopBanner/htbRefreshLiveRequested') {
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
    const compareUi = env.compare.getSnapshot();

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
      canCompare: compareUi.canCompare,
      comparing: compareUi.comparing,
      compareLoading: compareUi.loading,
      compareLabel: compareUi.bannerText,
      compareTitle: compareUi.buttonTitle,
      codeExportOpen: env.codeExport.isOpen(),
      variationsOpen: env.variations.isOpen(),
      hasStagedVariations: st.session.staging.proposals.some((p) => !p.private),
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

