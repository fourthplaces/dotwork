import type { Recipe } from '@fourthplaces/machine';
import { centerTransformZoom, DEFAULT_TRANSFORM, type Box } from '@dotwork/stage-protocol';
import {
  isDomSurfaceProject,
  resolvePeerSelectionBoxes,
  resolveTargetSelectionBox,
} from '../../session/peerSelection.ts';
import type { DotworkState } from '../../app/state.ts';
import type { DotworkEvent } from '../../app/events.ts';

const MIN_ZOOM = 0.2;
const MAX_ZOOM = 6;
const ZOOM_EXP_SENSITIVITY = 0.01;
const ZOOM_STEP = 1.25;

const clampZoom = (z: number) => Math.min(MAX_ZOOM, Math.max(MIN_ZOOM, z));

function frameBoxIntoCanvas(
  cv: DotworkState['canvas'],
  box: Box,
  leftOpen = true,
  rightOpen = true,
): void {
  const w = Math.max(240, cv.size.width || 1000);
  const h = Math.max(200, cv.size.height || 700);
  // Frame into the unobstructed glass viewport between floating sidebars when open.
  const leftInset = leftOpen && w > 720 ? 268 : 24;
  const rightInset = rightOpen && w > 720 ? 320 : 24;
  const visibleW = Math.max(220, w - leftInset - rightInset);
  const visibleCenterX = leftInset + visibleW / 2;
  const fitZ = Math.min(
    1,
    box.width > 0 ? (visibleW * 0.86) / box.width : 1,
    box.height > 0 ? (h * 0.78) / box.height : 1,
  );
  const z = clampZoom(Math.min(cv.transform.z || 1, Number(fitZ.toFixed(3))));
  const centerX = box.x + box.width / 2;
  const centerY = box.y + box.height / 2;
  cv.transform = {
    x: Math.round(visibleCenterX - centerX * z),
    y: Math.round(h / 2 - centerY * z),
    z,
  };
}

function frameFollowedPeer(
  draft: DotworkState,
  collaborators: DotworkState['session']['collaborators'],
  rects: DotworkState['stage']['rects'],
  pcInterface: DotworkState['stage']['pcInterface'],
  followId: string | null,
): void {
  if (!followId) return;
  const peer = collaborators.find((p) => p.id === followId);
  if (!peer) return;
  const proj = draft.workspace.projects.find((p) => p.id === draft.workspace.openProjectId);
  const resolved = resolvePeerSelectionBoxes({
    collaborators,
    rects,
    pcInterface,
    entities: draft.stage.entities,
    isSurfaceEngine: isDomSurfaceProject(proj),
    stageSize: draft.canvas.size,
  }).find((p) => p.peerId === followId);
  if (resolved) {
    frameBoxIntoCanvas(
      draft.canvas,
      resolved.box,
      draft.workspace.leftPanelOpen,
      draft.workspace.rightPanelOpen,
    );
    return;
  }
  // When following a collaborator who is panning/zooming without a selection box on this page,
  // mirror their live viewport center + zoom into our canvas transform.
  const vp = peer.focus?.viewport;
  if (
    vp &&
    typeof vp.x === 'number' &&
    typeof vp.y === 'number' &&
    typeof vp.zoom === 'number' &&
    Number.isFinite(vp.x) &&
    Number.isFinite(vp.y) &&
    Number.isFinite(vp.zoom) &&
    vp.zoom > 0
  ) {
    const peerW = Math.max(240, vp.width || 1000);
    const peerH = Math.max(200, vp.height || 700);
    const worldCenterX = (peerW / 2 - vp.x) / vp.zoom;
    const worldCenterY = (peerH / 2 - vp.y) / vp.zoom;
    const myW = Math.max(240, draft.canvas.size.width || 1000);
    const myH = Math.max(200, draft.canvas.size.height || 700);
    const z = clampZoom(vp.zoom);
    draft.canvas.transform = {
      x: Math.round(myW / 2 - worldCenterX * z),
      y: Math.round(myH / 2 - worldCenterY * z),
      z,
    };
  }
}

export const canvasReducer: Recipe<DotworkState, DotworkEvent> = (draft, event) => {
  const cv = draft.canvas;
  switch (event.type) {
    case 'ui/canvasResized': {
      cv.size = event.size;
      return;
    }
    case 'ui/projectOpened': {
      cv.transform = { ...DEFAULT_TRANSFORM };
      cv.placingComment = false;
      cv.frames = [];
      cv.activeFrameId = null;
      return;
    }
    case 'ui/homePressed': {
      cv.frames = [];
      cv.activeFrameId = null;
      return;
    }
    case 'stage/boardSynced': {
      const prevById = new Map(cv.frames.map((f) => [f.id, f]));
      cv.frames = event.canvases.map((c) => {
        const prev = prevById.get(c.id);
        return {
          id: c.id,
          title: c.title,
          x: prev ? prev.x : Math.round(c.x),
          y: prev ? prev.y : Math.round(c.y),
          width: Math.round(c.width),
          height: Math.round(c.height),
          variantId: c.variantId ?? prev?.variantId ?? null,
        };
      });
      cv.activeFrameId = event.activeCanvasId || cv.frames[0]?.id || null;
      return;
    }
    case 'ui/canvasSelected': {
      if (cv.frames.some((f) => f.id === event.canvasId)) {
        cv.activeFrameId = event.canvasId;
      }
      return;
    }
    case 'ui/canvasMoved': {
      const target = cv.frames.find((f) => f.id === event.canvasId);
      if (target) {
        target.x = Math.round(event.x);
        target.y = Math.round(event.y);
      }
      return;
    }
    case 'ui/canvasPanned': {
      if (
        typeof event.zoomFactor === 'number' &&
        Number.isFinite(event.zoomFactor) &&
        event.zoomFactor > 0
      ) {
        const nextZoom = clampZoom(cv.transform.z * event.zoomFactor);
        cv.transform = centerTransformZoom(cv.transform, cv.size, nextZoom, event.mousePosition);
      } else if (event.metaKey || event.ctrlKey) {
        const clampedDy = Math.max(-80, Math.min(80, event.delta.y));
        const nextZoom = clampZoom(cv.transform.z * Math.exp(-clampedDy * ZOOM_EXP_SENSITIVITY));
        cv.transform = centerTransformZoom(cv.transform, cv.size, nextZoom, event.mousePosition);
      } else {
        cv.transform = {
          ...cv.transform,
          x: cv.transform.x - event.delta.x,
          y: cv.transform.y - event.delta.y,
        };
      }
      return;
    }
    case 'ui/canvasZoomStepped': {
      const factor = event.direction === 'in' ? ZOOM_STEP : 1 / ZOOM_STEP;
      const nextZoom = clampZoom(+(cv.transform.z * factor).toFixed(3));
      cv.transform = centerTransformZoom(cv.transform, cv.size, nextZoom);
      return;
    }
    case 'ui/canvasZoomReset': {
      cv.transform = { ...DEFAULT_TRANSFORM };
      return;
    }
    case 'ui/canvasCenterBox': {
      const box = event.box;
      if (event.fitZoom) {
        const w = Math.max(240, cv.size.width || 1000);
        const h = Math.max(200, cv.size.height || 700);
        const leftInset = draft.workspace.leftPanelOpen && w > 720 ? 268 : 24;
        const rightInset = draft.workspace.rightPanelOpen && w > 720 ? 320 : 24;
        const visibleW = Math.max(220, w - leftInset - rightInset);
        const visibleCenterX = leftInset + visibleW / 2;
        const fitZ = Math.min(
          1,
          box.width > 0 ? (visibleW * 0.86) / box.width : 1,
          box.height > 0 ? (h * 0.78) / box.height : 1,
        );
        const z = clampZoom(Number(fitZ.toFixed(3)));
        cv.transform = {
          x: Math.round(visibleCenterX - (box.x + box.width / 2) * z),
          y: Math.round(h / 2 - (box.y + box.height / 2) * z),
          z,
        };
      } else {
        frameBoxIntoCanvas(
          cv,
          box,
          draft.workspace.leftPanelOpen,
          draft.workspace.rightPanelOpen,
        );
      }
      return;
    }
    case 'session/followPeerToggled': {
      const nextFollowId =
        event.peerId === null || draft.session.followingPeerId === event.peerId
          ? null
          : event.peerId;
      frameFollowedPeer(
        draft,
        draft.session.collaborators,
        draft.stage.rects,
        draft.stage.pcInterface,
        nextFollowId,
      );
      return;
    }
    case 'session/collaboratorsUpdated': {
      frameFollowedPeer(
        draft,
        event.collaborators,
        draft.stage.rects,
        draft.stage.pcInterface,
        draft.session.followingPeerId,
      );
      return;
    }
    case 'stage/rectsCaptured': {
      frameFollowedPeer(
        draft,
        draft.session.collaborators,
        event.rects,
        draft.stage.pcInterface,
        draft.session.followingPeerId,
      );
      return;
    }
    case 'stage/pcInterfaceSynced': {
      frameFollowedPeer(
        draft,
        draft.session.collaborators,
        draft.stage.rects,
        event.pcInterface,
        draft.session.followingPeerId,
      );
      return;
    }
    case 'ui/commentModeToggled': {
      cv.placingComment = !cv.placingComment;
      return;
    }
    case 'canvas/targetFocused': {
      const proj = draft.workspace.projects.find((p) => p.id === draft.workspace.openProjectId);
      const resolved = resolveTargetSelectionBox({
        rawTarget: event.targetId,
        rects: draft.stage.rects,
        pcInterface: draft.stage.pcInterface,
        entities: draft.stage.entities,
        isSurfaceEngine: isDomSurfaceProject(proj),
        stageSize: draft.canvas.size,
      });
      if (resolved) {
        frameBoxIntoCanvas(
          draft.canvas,
          resolved.box,
          draft.workspace.leftPanelOpen,
          draft.workspace.rightPanelOpen,
        );
      }
      return;
    }
    case 'ui/canvasClicked': {
      if (cv.placingComment || event.altKey) {
        cv.placingComment = false;
      }
      return;
    }
    case 'ui/escapePressed': {
      if (draft.modals.doodle || draft.modals.newProject) return;
      if (cv.placingComment) {
        cv.placingComment = false;
      }
      return;
    }
  }
};
