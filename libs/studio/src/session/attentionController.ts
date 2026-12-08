// Runtime Studio AttentionController: bridges platform-agnostic `PresencePointer`,
// `#hash` / `dotwork://` URIs, `FollowArbiter`, `computeSmartFraming`, cancellable rAF camera
// glide, visibility-aware ("Cmd-Tab") beacon expiry, Layers/Inspector pulses, and `<- Back` restore.

import { normalizedBoxToStage, type Box, type StageHost } from '@dotwork/stage-protocol';
import type { DotworkEvent } from '../app/events.ts';
import type { DotworkState } from '../app/state.ts';
import { selectInspectorSections } from '../app/selectors.ts';
import type {
  ActiveBeaconState,
  AttentionStop,
  PresencePointer,
  ViewRestoreSnapshot,
} from './attentionTypes.ts';
import { parseAttentionFromUrl, parseAttentionParams } from './attentionUri.ts';
import {
  createFollowArbiterMemory,
  evaluateFollowActivity,
} from './followArbiter.ts';
import {
  isDomSurfaceProject,
  peerNameColor,
  resolveTargetSelectionBox,
} from './peerSelection.ts';
import { computeSmartFraming, type ViewportTransform } from './smartFraming.ts';

export interface AttentionControllerDeps {
  getState: () => DotworkState;
  dispatch: (event: DotworkEvent) => void;
  getHost: () => StageHost | null;
  getMySessionId: () => string | null;
  getMyPrincipalId: () => string | null;
  getSessionWorkspaceId: () => string | null;
  getDraggingControls: () => ReadonlySet<string>;
  selectPcPage: (
    path: string,
    focusComponent?: string,
    focusNodeId?: string,
    opts?: { preserveFollow?: boolean },
  ) => void;
}

export interface StudioAttentionHandle {
  applyStops: (
    stops: AttentionStop[],
    author: { id: string; name: string; color?: string },
    options?: {
      stopIndex?: number;
      recordBack?: boolean;
      forceCenter?: boolean;
      ttlMs?: number;
      pointerId?: string;
    },
  ) => void;
  stepTour: (delta: number) => void;
  cycleInstance: (delta: number) => void;
  restoreBack: () => void;
  dismissBeacon: () => void;
  setBeaconHover: (hovering: boolean) => void;
  acceptNudge: () => void;
  dismissNudge: () => void;
  mutePeer: (peerId: string) => void;
  handleUrlNavigation: (url: string) => boolean;
  onCollaboratorsChanged: () => void;
  onRectsCaptured: () => void;
  cancelGlide: () => void;
  dispose: () => void;
}

const DEFAULT_SEEN_FADE_MS = 5_500;
const GLIDE_DURATION_MS = 260;

function prefersReducedMotion(): boolean {
  if (typeof window === 'undefined' || typeof window.matchMedia !== 'function') return false;
  try {
    return window.matchMedia('(prefers-reduced-motion: reduce)').matches;
  } catch {
    return false;
  }
}

function isWindowVisibleAndFocused(): boolean {
  if (typeof document === 'undefined') return true;
  const vis = document.visibilityState === 'visible';
  const focused = typeof document.hasFocus === 'function' ? document.hasFocus() : true;
  return vis && focused;
}

function pulseDomElement(el: Element | null, accentColor: string): boolean {
  if (!el || !(el instanceof HTMLElement)) return false;
  try {
    el.scrollIntoView({
      block: 'nearest',
      behavior: prefersReducedMotion() ? 'auto' : 'smooth',
    });
  } catch {
    // ignore in non-browser tests
  }
  el.style.setProperty('--dw-attention-accent', accentColor);
  el.classList.remove('dw-attention-target-pulse');
  // Force reflow so repeat triggers replay the animation
  void el.offsetWidth;
  el.classList.add('dw-attention-target-pulse');
  setTimeout(() => {
    el.classList.remove('dw-attention-target-pulse');
  }, 3600);
  return true;
}

function normalizePath(p?: string | null): string | null {
  if (!p) return null;
  const c = p.trim().replace(/^\/+/, '').replace(/^pc\//, '');
  return c.length > 0 ? c : null;
}

function stopFile(stop: AttentionStop): string | null {
  const t = stop.target;
  if ('file' in t) return normalizePath(t.file);
  return null;
}

function stopSummaryLabel(stop: AttentionStop): string {
  if (stop.caption) return stop.caption;
  const t = stop.target;
  switch (t.kind) {
    case 'node':
      return t.id;
    case 'layer':
      return t.id;
    case 'control':
      return t.id;
    case 'region':
      return 'Highlighted area';
    case 'file':
      return t.file;
  }
}

export function createStudioAttentionController(
  deps: AttentionControllerDeps,
): StudioAttentionHandle {
  const followMem = createFollowArbiterMemory();
  const seenPointerIds = new Set<string>();
  const lastImplicitFocusByPeer = new Map<string, string>();
  let pointerDown = false;
  let beaconHovered = false;
  let glideRafId: number | null = null;
  let fadeTimer: ReturnType<typeof setTimeout> | null = null;
  let dwellTimer: ReturnType<typeof setTimeout> | null = null;
  let pendingCrossFile: {
    file: string;
    stops: AttentionStop[];
    stopIndex: number;
    author: { id: string; name: string; color: string };
    ttlMs: number;
    pointerId: string;
    expiresAtMs: number;
  } | null = null;
  let lastBackPushAtMs = 0;
  let disposed = false;

  const isUserBusy = (): boolean => {
    if (pointerDown) return true;
    if (deps.getDraggingControls().size > 0) return true;
    const st = deps.getState();
    if (st.session.doodleMode !== 'off' && pointerDown) return true;
    if (typeof document !== 'undefined') {
      const ae = document.activeElement;
      if (
        ae instanceof HTMLInputElement ||
        ae instanceof HTMLTextAreaElement ||
        (ae instanceof HTMLElement && ae.isContentEditable)
      ) {
        return true;
      }
    }
    return false;
  };

  const cancelGlide = () => {
    if (glideRafId !== null && typeof cancelAnimationFrame === 'function') {
      cancelAnimationFrame(glideRafId);
      glideRafId = null;
    }
  };

  const clearFadeTimer = () => {
    if (fadeTimer !== null) {
      clearTimeout(fadeTimer);
      fadeTimer = null;
    }
  };

  const glideToTransform = (target: ViewportTransform) => {
    cancelGlide();
    const cur = deps.getState().canvas.transform;
    if (
      prefersReducedMotion() ||
      typeof requestAnimationFrame !== 'function' ||
      (Math.abs(cur.x - target.x) < 2 &&
        Math.abs(cur.y - target.y) < 2 &&
        Math.abs(cur.z - target.z) < 0.01)
    ) {
      deps.dispatch({ type: 'canvas/transformSet', transform: target });
      return;
    }
    const start = { ...cur };
    const startAt = performance.now();
    const tick = (now: number) => {
      if (disposed) {
        glideRafId = null;
        return;
      }
      const rawT = Math.min(1, (now - startAt) / GLIDE_DURATION_MS);
      const ease = 1 - Math.pow(1 - rawT, 3);
      deps.dispatch({
        type: 'canvas/transformSet',
        transform: {
          x: start.x + (target.x - start.x) * ease,
          y: start.y + (target.y - start.y) * ease,
          z: start.z + (target.z - start.z) * ease,
        },
      });
      if (rawT < 1) {
        glideRafId = requestAnimationFrame(tick);
      } else {
        glideRafId = null;
      }
    };
    glideRafId = requestAnimationFrame(tick);
  };

  const pushBackSnapshot = () => {
    const now = Date.now();
    // Deduplicate rapid tour-stepping so `<- Back` returns to the user's pre-tour working spot.
    if (now - lastBackPushAtMs < 1500) return;
    lastBackPushAtMs = now;
    const s = deps.getState();
    const snapshot: ViewRestoreSnapshot = {
      id: `back-${now}`,
      label: s.session.activePcPath || s.stage.canvases[0]?.title || 'previous view',
      activePcPath: s.session.activePcPath,
      transform: { ...s.canvas.transform },
      selectedEntityId: s.selection.entityId,
      leftPanelOpen: s.workspace.leftPanelOpen,
      rightPanelOpen: s.workspace.rightPanelOpen,
      rightPanelTab: s.workspace.rightPanelTab,
      previewPlayback: {
        playing: s.stage.playing,
        sceneIndex: s.stage.sceneIndex,
      },
    };
    deps.dispatch({ type: 'session/backSnapshotPushed', snapshot });
  };

  const armBeaconWithVisibility = (beacon: ActiveBeaconState) => {
    clearFadeTimer();
    const seen = isWindowVisibleAndFocused();
    const next: ActiveBeaconState = {
      ...beacon,
      visibilityPhase: seen ? 'visible' : 'armed_unseen',
      seenAtMs: seen ? Date.now() : null,
    };
    deps.dispatch({ type: 'session/attentionBeaconSet', beacon: next });
    // Tours stay open until the user clicks Done/Esc; single beacons fade calmly once seen (and unhovered).
    if (seen && next.stops.length <= 1 && !beaconHovered) {
      fadeTimer = setTimeout(() => {
        if (beaconHovered) return;
        const cur = deps.getState().session.activeBeacon;
        if (cur && cur.id === next.id) {
          deps.dispatch({ type: 'session/attentionBeaconSet', beacon: null });
        }
      }, next.ttlMs);
    }
  };

  const revealControlRow = (controlId: string, color: string): boolean => {
    const st = deps.getState();
    if (!st.workspace.rightPanelOpen) {
      deps.dispatch({ type: 'ui/panelToggled', side: 'right' });
    }
    if (st.workspace.rightPanelTab !== 'design') {
      deps.dispatch({ type: 'ui/rightTabSelected', tab: 'design' });
    }
    const bare = controlId.includes('.') ? controlId.split('.').pop() ?? controlId : controlId;
    const sections = selectInspectorSections(st);
    let resolvedId = controlId;
    for (const sec of sections) {
      const hit = sec.controls.find(
        (c) =>
          c.id === controlId ||
          c.id.toLowerCase() === controlId.toLowerCase() ||
          c.id.endsWith(`.${bare}`) ||
          c.label.toLowerCase() === controlId.toLowerCase(),
      );
      if (hit) {
        resolvedId = hit.id;
        break;
      }
    }
    const attempt = () => {
      if (typeof document === 'undefined') return false;
      const el =
        document.querySelector(`[data-testid="inspector-row-${CSS.escape(resolvedId)}"]`) ??
        document.querySelector(`[data-testid="inspector-row-${CSS.escape(controlId)}"]`);
      return pulseDomElement(el, color);
    };
    if (!attempt()) {
      setTimeout(attempt, 80);
    }
    return true;
  };

  const revealLayerRow = (layerId: string, color: string): boolean => {
    const st = deps.getState();
    if (!st.workspace.leftPanelOpen) {
      deps.dispatch({ type: 'ui/panelToggled', side: 'left' });
    }
    const attempt = () => {
      if (typeof document === 'undefined') return false;
      const el =
        document.querySelector(`[data-layer-id="${CSS.escape(layerId)}"]`) ??
        document.querySelector(`[data-entity-id="${CSS.escape(layerId)}"]`);
      return pulseDomElement(el, color);
    };
    if (!attempt()) {
      setTimeout(attempt, 80);
    }
    return true;
  };

  const applyPreviewHint = (stop: AttentionStop) => {
    const pv = stop.preview;
    const host = deps.getHost();
    if (!pv || !host) return;
    if (pv.scene && host.authoring?.setControl) {
      host.authoring.setControl('render.scene', pv.scene);
    }
    if (pv.cue) {
      host.send({ kind: 'fireCue', cueId: pv.cue });
    }
    if (typeof pv.t === 'number' && Number.isFinite(pv.t) && pv.t >= 0) {
      host.send({ kind: 'setPlaying', playing: false });
      host.send({ kind: 'seek', timeSeconds: pv.t });
    }
  };

  const resolveAndPresentStop = (
    stops: AttentionStop[],
    stopIndex: number,
    author: { id: string; name: string; color: string },
    opts: { recordBack: boolean; forceCenter: boolean; ttlMs: number; pointerId: string },
  ) => {
    const clampedIdx = Math.max(0, Math.min(stops.length - 1, stopIndex));
    const stop = stops[clampedIdx];
    if (!stop) return;

    const st = deps.getState();
    const wantedFile = stopFile(stop);
    const activeFile = normalizePath(st.session.activePcPath);

    if (opts.recordBack) {
      pushBackSnapshot();
    }

    // Cross-file switch: navigate to the file and finish once rects arrive (`1500ms` guard).
    if (wantedFile && activeFile && wantedFile !== activeFile) {
      pendingCrossFile = {
        file: wantedFile,
        stops,
        stopIndex: clampedIdx,
        author,
        ttlMs: opts.ttlMs,
        pointerId: opts.pointerId,
        expiresAtMs: Date.now() + 1800,
      };
      deps.selectPcPage(wantedFile, undefined, undefined, { preserveFollow: true });
      return;
    }

    applyPreviewHint(stop);

    const proj = st.workspace.projects.find((p) => p.id === st.workspace.openProjectId);
    const isSurface = isDomSurfaceProject(proj);
    const stageSize = st.canvas.size;
    let resolvedBox: Box | null = null;
    let resolvedPoint: [number, number] | null = null;
    let resolvedLabel = stopSummaryLabel(stop);
    let hiddenGhost = false;
    let instanceIndex = 0;
    let instanceCount = 1;
    let selectEntityId: string | null = null;

    const t = stop.target;
    if (t.kind === 'node') {
      const hit = resolveTargetSelectionBox({
        rawTarget: t.id,
        rects: st.stage.rects,
        instanceRects: st.stage.instanceRects,
        instanceIndex: t.instance,
        pcInterface: st.stage.pcInterface,
        entities: st.stage.entities,
        isSurfaceEngine: isSurface,
        stageSize,
      });
      if (hit) {
        resolvedBox = hit.box;
        resolvedLabel = stop.caption || hit.label;
        instanceIndex = hit.instanceIndex ?? 0;
        instanceCount = hit.instanceCount ?? 1;
        selectEntityId = hit.entityId;
      } else {
        // Check if target is a hidden runtime layer (ghost outline, zero doc mutation)
        const hiddenLayer = (st.stage.runtimeLayers ?? []).find(
          (l) =>
            (l.id === t.id || l.name.toLowerCase() === t.id.toLowerCase()) && l.hidden,
        );
        if (hiddenLayer?.normRect) {
          resolvedBox = normalizedBoxToStage(hiddenLayer.normRect, stageSize);
          resolvedLabel = stop.caption || `Layer "${hiddenLayer.name}" is hidden`;
          hiddenGhost = true;
        }
      }
      if (stop.select && selectEntityId) {
        deps.dispatch({ type: 'canvas/targetFocused', targetId: selectEntityId, select: true });
      }
    } else if (t.kind === 'region') {
      const space = t.space === 'world' ? 'world' : 'norm';
      if (t.rect.length >= 4) {
        const rawBox: Box = {
          x: t.rect[0] ?? 0,
          y: t.rect[1] ?? 0,
          width: Math.max(4, t.rect[2] ?? 40),
          height: Math.max(4, t.rect[3] ?? 40),
        };
        resolvedBox = space === 'world' ? rawBox : normalizedBoxToStage(rawBox, stageSize);
      } else if (t.rect.length >= 2) {
        const rx = t.rect[0] ?? 0.5;
        const ry = t.rect[1] ?? 0.5;
        const px = space === 'world' ? rx : rx * stageSize.width;
        const py = space === 'world' ? ry : ry * stageSize.height;
        resolvedPoint = [px, py];
        resolvedBox = { x: px - 24, y: py - 24, width: 48, height: 48 };
      }
    } else if (t.kind === 'layer') {
      revealLayerRow(t.id, author.color);
      const hit = resolveTargetSelectionBox({
        rawTarget: t.id,
        rects: st.stage.rects,
        instanceRects: st.stage.instanceRects,
        pcInterface: st.stage.pcInterface,
        entities: st.stage.entities,
        isSurfaceEngine: isSurface,
        stageSize,
      });
      if (hit) resolvedBox = hit.box;
    } else if (t.kind === 'control') {
      if (t.nodeId) {
        const hit = resolveTargetSelectionBox({
          rawTarget: t.nodeId,
          rects: st.stage.rects,
          instanceRects: st.stage.instanceRects,
          pcInterface: st.stage.pcInterface,
          entities: st.stage.entities,
          isSurfaceEngine: isSurface,
          stageSize,
        });
        if (hit) resolvedBox = hit.box;
      }
      revealControlRow(t.id, author.color);
    }

    if (resolvedBox) {
      const framing = computeSmartFraming({
        box: resolvedBox,
        viewportSize: st.canvas.size,
        currentTransform: st.canvas.transform,
        panels: {
          leftOpen: st.workspace.leftPanelOpen,
          rightOpen: st.workspace.rightPanelOpen,
          leftWidth: st.workspace.leftPanelWidth,
          rightWidth: st.workspace.rightPanelWidth,
        },
        forceCenter: opts.forceCenter,
      });
      if (framing.shouldMove) {
        glideToTransform(framing.targetTransform);
      }
    }

    armBeaconWithVisibility({
      id: `${opts.pointerId}:${clampedIdx}:${instanceIndex}`,
      authorId: author.id,
      authorName: author.name,
      authorColor: author.color,
      stop,
      stops,
      stopIndex: clampedIdx,
      visibilityPhase: isWindowVisibleAndFocused() ? 'visible' : 'armed_unseen',
      seenAtMs: isWindowVisibleAndFocused() ? Date.now() : null,
      ttlMs: opts.ttlMs,
      box: resolvedPoint ? null : resolvedBox,
      point: resolvedPoint,
      document: activeFile,
      label: resolvedLabel,
      hiddenGhost,
      instanceIndex,
      instanceCount,
    });
  };

  const applyStops: StudioAttentionHandle['applyStops'] = (stops, author, options) => {
    if (stops.length === 0) return;
    const color = author.color ?? peerNameColor(author.name, author.id).stroke;
    resolveAndPresentStop(stops, options?.stopIndex ?? 0, { ...author, color }, {
      recordBack: options?.recordBack ?? true,
      forceCenter: options?.forceCenter ?? false,
      ttlMs: options?.ttlMs ?? DEFAULT_SEEN_FADE_MS,
      pointerId: options?.pointerId ?? `local-${Date.now()}`,
    });
  };

  const handlePresencePointer = (peerId: string, peerName: string, pointer: PresencePointer) => {
    if (seenPointerIds.has(pointer.id)) return;
    seenPointerIds.add(pointer.id);
    if (seenPointerIds.size > 200) {
      const first = seenPointerIds.values().next().value;
      if (first) seenPointerIds.delete(first);
    }

    const st = deps.getState();
    const mySid = deps.getMySessionId();
    const myPid = deps.getMyPrincipalId();
    const color = peerNameColor(peerName, peerId).stroke;
    const firstStop = pointer.stops[0];
    if (!firstStop) return;

    // Universal 3-line routing rule (identical across Web, Desktop, Mac & iPad):
    const isDirectedAtMe =
      pointer.intent === 'show' &&
      (pointer.targetSessionId
        ? pointer.targetSessionId === mySid
        : Boolean(pointer.targetPrincipalId && pointer.targetPrincipalId === myPid));

    const isMuted = st.session.mutedSteeringPeers.includes(peerId);

    if (isDirectedAtMe && !isMuted) {
      if (isUserBusy()) {
        deps.dispatch({
          type: 'session/attentionNudgeSet',
          nudge: {
            id: pointer.id,
            peerId,
            authorName: peerName,
            authorColor: color,
            stop: firstStop,
            stops: pointer.stops,
            reason: 'user_busy',
            createdAtMs: Date.now(),
          },
        });
      } else {
        applyStops(pointer.stops, { id: peerId, name: peerName, color }, {
          pointerId: pointer.id,
          recordBack: true,
        });
      }
      return;
    }

    // Opt-in Auto-Follow / Peer-Follow via FollowArbiter
    const decision = evaluateFollowActivity({
      mode: st.session.followMode,
      memory: followMem,
      sample: {
        peerId,
        document: stopFile(firstStop),
        stop: firstStop,
        atMs: Date.now(),
      },
      currentDocument: st.session.activePcPath,
      isUserBusy: isUserBusy(),
      nowMs: Date.now(),
    });

    if (decision.kind === 'follow_stop') {
      deps.dispatch({ type: 'session/followModeUpdated', mode: decision.nextMode });
      applyStops(pointer.stops, { id: peerId, name: peerName, color }, {
        pointerId: pointer.id,
        recordBack: true,
      });
      return;
    }
    if (decision.kind === 'open_tour') {
      deps.dispatch({ type: 'session/followModeUpdated', mode: decision.nextMode });
      applyStops(decision.stops, { id: peerId, name: peerName, color }, {
        pointerId: pointer.id,
        recordBack: true,
      });
      return;
    }
    if (decision.kind === 'wait_dwell') {
      deps.dispatch({ type: 'session/followModeUpdated', mode: decision.nextMode });
      if (dwellTimer) clearTimeout(dwellTimer);
      dwellTimer = setTimeout(() => {
        if (disposed) return;
        const cur = deps.getState();
        const recheck = evaluateFollowActivity({
          mode: cur.session.followMode,
          memory: followMem,
          sample: {
            peerId,
            document: stopFile(firstStop),
            stop: firstStop,
            atMs: Date.now(),
          },
          currentDocument: cur.session.activePcPath,
          isUserBusy: isUserBusy(),
          nowMs: Date.now(),
        });
        if (recheck.kind === 'follow_stop') {
          applyStops([recheck.stop], { id: peerId, name: peerName, color }, {
            pointerId: pointer.id,
            recordBack: true,
          });
        }
      }, decision.dwellRemainingMs + 25);
      return;
    }

    // Auto-Follow is OFF: surface a quiet non-intrusive nudge pill (never yank camera!).
    deps.dispatch({
      type: 'session/attentionNudgeSet',
      nudge: {
        id: pointer.id,
        peerId,
        authorName: peerName,
        authorColor: color,
        stop: firstStop,
        stops: pointer.stops,
        reason:
          stopFile(firstStop) && stopFile(firstStop) !== normalizePath(st.session.activePcPath)
            ? 'cross_file'
            : 'auto_follow_off',
        createdAtMs: Date.now(),
      },
    });
  };

  const handleUrlNavigation = (url: string): boolean => {
    const parsed = parseAttentionFromUrl(url);
    if (!parsed) return false;
    applyStops(
      [parsed.stop],
      { id: 'link', name: parsed.by || 'Link' },
      { recordBack: true, pointerId: `url-${parsed.nonce || Date.now()}` },
    );
    return true;
  };

  const applyCurrentWindowHash = () => {
    if (typeof window === 'undefined') return;
    const raw = window.location.hash || '';
    if (!raw || raw.length < 2) return;
    const parsed = parseAttentionParams(raw);
    if (!parsed) return;
    applyStops(
      [parsed.stop],
      { id: 'url-hash', name: parsed.by || 'Link' },
      { recordBack: true, pointerId: `hash-${parsed.nonce || Date.now()}` },
    );
  };

  // Visibility-aware ("Cmd-Tab") activation listener
  const handleWindowSeen = () => {
    if (!isWindowVisibleAndFocused()) return;
    const cur = deps.getState().session.activeBeacon;
    if (cur && cur.visibilityPhase === 'armed_unseen') {
      armBeaconWithVisibility({ ...cur, visibilityPhase: 'visible', seenAtMs: Date.now() });
    }
  };

  const handlePointerDown = () => {
    pointerDown = true;
    cancelGlide();
  };
  const handlePointerUp = () => {
    pointerDown = false;
  };
  const handleWheel = () => {
    cancelGlide();
  };

  // Intercept same-origin `/studio/#...` and `dotwork://session/...` links inside Studio (zero reload!)
  const handleDocumentClick = (e: MouseEvent) => {
    const target = e.target;
    if (!(target instanceof Element)) return;
    const anchor = target.closest('a[href]');
    if (!anchor) return;
    const href = anchor.getAttribute('href') || '';
    if (!href) return;
    const isDotworkScheme = /^dotwork:\/\/session\//i.test(href);
    const isStudioHash =
      href.startsWith('#') ||
      (href.includes('/studio/') && href.includes('#'));
    if (!isDotworkScheme && !isStudioHash) return;
    if (handleUrlNavigation(href)) {
      e.preventDefault();
    }
  };

  // Optional Web-only BroadcastChannel tab handoff when an external focus link opens a duplicate tab
  let bc: BroadcastChannel | null = null;
  if (typeof window !== 'undefined' && typeof BroadcastChannel !== 'undefined') {
    const wsId = deps.getSessionWorkspaceId();
    if (wsId) {
      try {
        bc = new BroadcastChannel(`dotwork-studio-focus:${wsId}`);
        bc.onmessage = (evt) => {
          const data = evt.data as { kind?: string; hash?: string } | null;
          if (data?.kind === 'handoff' && typeof data.hash === 'string') {
            bc?.postMessage({ kind: 'claimed' });
            const parsed = parseAttentionParams(data.hash);
            if (parsed) {
              applyStops(
                [parsed.stop],
                { id: 'handoff', name: parsed.by || 'Link' },
                { recordBack: true, pointerId: `handoff-${Date.now()}` },
              );
            }
          }
        };
      } catch {
        bc = null;
      }
    }
  }

  const handleKeyDown = (e: KeyboardEvent) => {
    if (isUserBusy()) return;
    // Alt+[ -> Return to previous view (`<- Back`)
    if (e.altKey && !e.metaKey && !e.ctrlKey && e.key === '[') {
      if (deps.getState().session.backStack.length > 0) {
        e.preventDefault();
        handle.restoreBack();
      }
      return;
    }
    // ArrowLeft / ArrowRight -> step active multi-stop guided tour (`1 / N`)
    const beacon = deps.getState().session.activeBeacon;
    if (beacon && beacon.stops.length > 1 && !e.metaKey && !e.ctrlKey && !e.altKey) {
      if (e.key === 'ArrowRight') {
        e.preventDefault();
        handle.stepTour(1);
      } else if (e.key === 'ArrowLeft') {
        e.preventDefault();
        handle.stepTour(-1);
      }
    }
  };

  if (typeof window !== 'undefined') {
    window.addEventListener('hashchange', applyCurrentWindowHash);
    window.addEventListener('focus', handleWindowSeen);
    document.addEventListener('visibilitychange', handleWindowSeen);
    window.addEventListener('pointerdown', handlePointerDown, { passive: true });
    window.addEventListener('pointerup', handlePointerUp, { passive: true });
    window.addEventListener('wheel', handleWheel, { passive: true });
    window.addEventListener('keydown', handleKeyDown);
    document.addEventListener('click', handleDocumentClick, true);
    // Apply any initial focus hash once Studio has mounted rects
    setTimeout(applyCurrentWindowHash, 350);
  }

  const handle: StudioAttentionHandle = {
    applyStops,
    stepTour(delta) {
      const cur = deps.getState().session.activeBeacon;
      if (!cur || cur.stops.length <= 1) return;
      const nextIdx = (cur.stopIndex + delta + cur.stops.length) % cur.stops.length;
      resolveAndPresentStop(
        cur.stops,
        nextIdx,
        { id: cur.authorId, name: cur.authorName, color: cur.authorColor },
        { recordBack: false, forceCenter: true, ttlMs: cur.ttlMs, pointerId: cur.id.split(':')[0] ?? 'tour' },
      );
    },
    cycleInstance(delta) {
      const cur = deps.getState().session.activeBeacon;
      if (!cur || cur.instanceCount <= 1 || cur.stop.target.kind !== 'node') return;
      const nextInst = (cur.instanceIndex + delta + cur.instanceCount) % cur.instanceCount;
      const updatedStop: AttentionStop = {
        ...cur.stop,
        target: { ...cur.stop.target, instance: nextInst },
      };
      const nextStops = cur.stops.map((s, i) => (i === cur.stopIndex ? updatedStop : s));
      resolveAndPresentStop(
        nextStops,
        cur.stopIndex,
        { id: cur.authorId, name: cur.authorName, color: cur.authorColor },
        { recordBack: false, forceCenter: true, ttlMs: cur.ttlMs, pointerId: cur.id.split(':')[0] ?? 'inst' },
      );
    },
    restoreBack() {
      const st = deps.getState();
      const stack = st.session.backStack;
      const snap = stack[stack.length - 1];
      if (!snap) return;
      deps.dispatch({ type: 'session/backSnapshotPopped' });
      deps.dispatch({ type: 'session/attentionBeaconSet', beacon: null });
      const curPath = normalizePath(st.session.activePcPath);
      const snapPath = normalizePath(snap.activePcPath);
      if (snapPath && snapPath !== curPath) {
        deps.selectPcPage(snapPath, undefined, undefined, { preserveFollow: true });
      }
      if (st.workspace.leftPanelOpen !== snap.leftPanelOpen) {
        deps.dispatch({ type: 'ui/panelToggled', side: 'left' });
      }
      if (st.workspace.rightPanelOpen !== snap.rightPanelOpen) {
        deps.dispatch({ type: 'ui/panelToggled', side: 'right' });
      }
      if (st.workspace.rightPanelTab !== snap.rightPanelTab) {
        deps.dispatch({ type: 'ui/rightTabSelected', tab: snap.rightPanelTab });
      }
      if (st.selection.entityId !== snap.selectedEntityId) {
        deps.dispatch({ type: 'ui/entitySelected', entityId: snap.selectedEntityId });
      }
      if (snap.previewPlayback) {
        if (st.stage.sceneIndex !== snap.previewPlayback.sceneIndex) {
          deps.dispatch({ type: 'ui/sceneTapped', sceneIndex: snap.previewPlayback.sceneIndex });
        }
        const host = deps.getHost();
        host?.send({ kind: 'setPlaying', playing: snap.previewPlayback.playing });
      }
      glideToTransform(snap.transform);
    },
    dismissBeacon() {
      beaconHovered = false;
      clearFadeTimer();
      deps.dispatch({ type: 'session/attentionBeaconSet', beacon: null });
    },
    setBeaconHover(hovering) {
      beaconHovered = hovering;
      if (hovering) {
        clearFadeTimer();
      } else {
        const cur = deps.getState().session.activeBeacon;
        if (cur && cur.visibilityPhase === 'visible' && cur.stops.length <= 1) {
          fadeTimer = setTimeout(() => {
            if (beaconHovered) return;
            const latest = deps.getState().session.activeBeacon;
            if (latest && latest.id === cur.id) {
              deps.dispatch({ type: 'session/attentionBeaconSet', beacon: null });
            }
          }, Math.min(cur.ttlMs, 2500));
        }
      }
    },
    acceptNudge() {
      const nudge = deps.getState().session.attentionNudge;
      if (!nudge) return;
      deps.dispatch({ type: 'session/attentionNudgeSet', nudge: null });
      applyStops(
        nudge.stops,
        { id: nudge.peerId, name: nudge.authorName, color: nudge.authorColor },
        { recordBack: true, forceCenter: true, pointerId: nudge.id },
      );
    },
    dismissNudge() {
      deps.dispatch({ type: 'session/attentionNudgeSet', nudge: null });
    },
    mutePeer(peerId) {
      deps.dispatch({ type: 'session/steeringPeerMuted', peerId });
      deps.dispatch({ type: 'session/attentionNudgeSet', nudge: null });
    },
    handleUrlNavigation,
    onCollaboratorsChanged() {
      const st = deps.getState();
      const mySid = deps.getMySessionId();
      const followActive = st.session.followMode.kind !== 'off' && !st.session.followMode.paused;
      for (const peer of st.session.collaborators) {
        if (mySid && peer.id === mySid) continue;
        if (peer.pointer && peer.pointer.stops.length > 0) {
          handlePresencePointer(peer.id, peer.name, peer.pointer);
          continue;
        }
        // Unify Auto-Follow across implicit edit/selection presence (not just explicit `presence.point`).
        const doc = normalizePath(peer.focus?.activePcPath);
        const targetId =
          peer.focus?.selectedEntityId ??
          peer.focus?.selectedLayerId ??
          peer.activity?.targetScope ??
          null;
        const sig = `${doc ?? ''}|${targetId ?? ''}`;
        const prevSig = lastImplicitFocusByPeer.get(peer.id);
        if (sig === '|' || sig === prevSig) continue;
        lastImplicitFocusByPeer.set(peer.id, sig);
        if (!followActive || st.session.followMode.kind !== 'auto') continue;
        const implicitStop: AttentionStop = targetId
          ? {
              target: { kind: 'node', ...(doc ? { file: doc } : {}), id: targetId },
              ...(peer.activity?.label ? { caption: peer.activity.label } : {}),
            }
          : {
              target: { kind: 'file', file: doc! },
              ...(peer.activity?.label ? { caption: peer.activity.label } : {}),
            };
        const decision = evaluateFollowActivity({
          mode: st.session.followMode,
          memory: followMem,
          sample: { peerId: peer.id, document: doc, stop: implicitStop, atMs: Date.now() },
          currentDocument: st.session.activePcPath,
          isUserBusy: isUserBusy(),
          nowMs: Date.now(),
        });
        const color = peerNameColor(peer.name, peer.id).stroke;
        if (decision.kind === 'follow_stop') {
          deps.dispatch({ type: 'session/followModeUpdated', mode: decision.nextMode });
          applyStops([decision.stop], { id: peer.id, name: peer.name, color }, {
            pointerId: `implicit:${peer.id}:${sig}`,
            recordBack: true,
          });
        } else if (decision.kind === 'open_tour') {
          deps.dispatch({ type: 'session/followModeUpdated', mode: decision.nextMode });
          applyStops(decision.stops, { id: peer.id, name: peer.name, color }, {
            pointerId: `implicit-tour:${peer.id}:${Date.now()}`,
            recordBack: true,
          });
        } else if (decision.kind === 'wait_dwell') {
          deps.dispatch({ type: 'session/followModeUpdated', mode: decision.nextMode });
          if (dwellTimer) clearTimeout(dwellTimer);
          dwellTimer = setTimeout(() => {
            if (disposed) return;
            const cur = deps.getState();
            const recheck = evaluateFollowActivity({
              mode: cur.session.followMode,
              memory: followMem,
              sample: { peerId: peer.id, document: doc, stop: implicitStop, atMs: Date.now() },
              currentDocument: cur.session.activePcPath,
              isUserBusy: isUserBusy(),
              nowMs: Date.now(),
            });
            if (recheck.kind === 'follow_stop') {
              applyStops([recheck.stop], { id: peer.id, name: peer.name, color }, {
                pointerId: `implicit:${peer.id}:${sig}`,
                recordBack: true,
              });
            }
          }, decision.dwellRemainingMs + 25);
        }
      }
    },
    onRectsCaptured() {
      if (!pendingCrossFile) return;
      const pend = pendingCrossFile;
      if (Date.now() > pend.expiresAtMs) {
        pendingCrossFile = null;
        return;
      }
      const curFile = normalizePath(deps.getState().session.activePcPath);
      if (curFile === pend.file) {
        pendingCrossFile = null;
        resolveAndPresentStop(pend.stops, pend.stopIndex, pend.author, {
          recordBack: false,
          forceCenter: true,
          ttlMs: pend.ttlMs,
          pointerId: pend.pointerId,
        });
      }
    },
    cancelGlide,
    dispose() {
      disposed = true;
      cancelGlide();
      clearFadeTimer();
      if (dwellTimer) clearTimeout(dwellTimer);
      bc?.close();
      if (typeof window !== 'undefined') {
        window.removeEventListener('hashchange', applyCurrentWindowHash);
        window.removeEventListener('focus', handleWindowSeen);
        document.removeEventListener('visibilitychange', handleWindowSeen);
        window.removeEventListener('pointerdown', handlePointerDown);
        window.removeEventListener('pointerup', handlePointerUp);
        window.removeEventListener('wheel', handleWheel);
        window.removeEventListener('keydown', handleKeyDown);
        document.removeEventListener('click', handleDocumentClick, true);
      }
    },
  };
  return handle;
}
