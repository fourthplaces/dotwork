// Pure zero-React binders for StudioModals, HomeLibrary, and Session Overlays
// (AttentionOverlay + ImpactGallery + follow ring + viewport file drop overlay).

import {
  createDoodleCanvasExtern,
  createViewportDropOverlay,
  mountAttentionOverlayView,
  mountHomeLibraryView,
  mountImpactGalleryView,
  mountStudioModalsView,
  type DoodleCanvasController,
  type ImpactGraftStrategy,
} from '@dotwork/ui/metal';
import {
  createAttentionOverlayContext,
  type AttentionOverlayContextHandle,
} from '../machines/contexts/attentionOverlay.gen.ts';
import { attentionOverlayPure } from '../machines/contexts/attentionOverlay.pure.ts';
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
  createStudioModalsContext,
  type StudioModalsContextHandle,
} from '../machines/contexts/studioModals.gen.ts';
import { studioModalsPure } from '../machines/contexts/studioModals.pure.ts';
import { peerNameColor } from '../session/peerSelection.ts';
import { computeOffscreenEdgeIndicator } from '../session/smartFraming.ts';
import type { StudioBinder, StudioMountEnv } from './studioBindingsTypes.ts';

// ── 3. StudioModals Binder (NewProject / Shortcuts / Doodle) ──

export function createModalsBinder(hostEl: HTMLElement, env: StudioMountEnv): StudioBinder {
  const { studio, scheduler } = env;
  let open = false;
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
    ctx?.dispose();
    ctx = null;
    hostEl.replaceChildren();
  };

  const mountOpen = () => {
    teardown();
    const c = createStudioModalsContext({ pure: studioModalsPure, group: studio.group });
    ctx = c;
    unsubBus = studio.bus.subscribe((fact, payload) => {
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
  let ctx: HomeLibraryContextHandle | null = null;
  let mounted: { destroy(): void } | null = null;
  let unsubBus: (() => void) | null = null;

  const teardown = () => {
    mounted?.destroy();
    mounted = null;
    unsubBus?.();
    unsubBus = null;
    ctx?.dispose();
    ctx = null;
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
      const c = createHomeLibraryContext({ pure: homeLibraryPure, group: studio.group });
      ctx = c;
      unsubBus = studio.bus.subscribe((fact, payload) => {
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
  const dropOverlayHandle = createViewportDropOverlay({ active: false });

  overlaysEl.appendChild(followRingEl);
  overlaysEl.appendChild(beaconHostEl);
  overlaysEl.appendChild(impactHostEl);
  overlaysEl.appendChild(dropOverlayHandle.root);

  // AttentionOverlay mount
  let aoCtx: AttentionOverlayContextHandle | null = null;
  let aoMount: { destroy(): void } | null = null;
  let unsubAoBus: (() => void) | null = null;

  // ImpactGallery mount
  let igCtx: ImpactGalleryContextHandle | null = null;
  let igMount: { destroy(): void } | null = null;
  let unsubIgBus: (() => void) | null = null;

  const teardownAo = () => {
    aoMount?.destroy();
    aoMount = null;
    unsubAoBus?.();
    unsubAoBus = null;
    aoCtx?.dispose();
    aoCtx = null;
    beaconHostEl.replaceChildren();
  };

  const teardownIg = () => {
    igMount?.destroy();
    igMount = null;
    unsubIgBus?.();
    unsubIgBus = null;
    igCtx?.dispose();
    igCtx = null;
    impactHostEl.replaceChildren();
  };

  const sync = () => {
    const st = studio.getState();
    const previewMode = st.workspace.previewMode;
    const shellUi = studio.contexts.studioShell.views.ui();

    // File drag overlay
    dropOverlayHandle.update({ active: Boolean(shellUi.isFileDragging) });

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
          const c = createAttentionOverlayContext({ pure: attentionOverlayPure, group: studio.group });
          aoCtx = c;
          unsubAoBus = studio.bus.subscribe((fact) => {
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
        const c = createImpactGalleryContext({ pure: impactGalleryPure, group: studio.group });
        igCtx = c;
        unsubIgBus = studio.bus.subscribe((fact, payload) => {
          if (fact === 'impactGallery/igStrategyChanged') {
            const strat = payload.emitStrategy as ImpactGraftStrategy | null;
            if (strat) void env.historyReel.actions.setPrepareStrategy(strat);
          } else if (fact === 'impactGallery/igCommitRequested') {
            void env.historyReel.actions.applyPrepared(Boolean(payload.emitAllowWarnings));
          } else if (fact === 'impactGallery/igCancelRequested') {
            if (!env.historyReel.getSnapshot().state.applying) {
              env.historyReel.actions.dismissPrepared();
            }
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
      dropOverlayHandle.destroy();
    },
  };
}

