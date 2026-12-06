import type { Recipe } from '@fourthplaces/machine';
import { centerTransformZoom, DEFAULT_TRANSFORM, type Box } from '@dotwork/stage-protocol';
import { resolvePeerSelectionBoxes } from '../../session/peerSelection.ts';
import type { DotworkState } from '../../app/state.ts';
import type { DotworkEvent } from '../../app/events.ts';

const MIN_ZOOM = 0.25;
const MAX_ZOOM = 6;
const ZOOM_SENSITIVITY = 100;
const ZOOM_STEP = 1.25;

const clampZoom = (z: number) => Math.min(MAX_ZOOM, Math.max(MIN_ZOOM, z));

function frameBoxIntoCanvas(cv: DotworkState['canvas'], box: Box): void {
  const w = Math.max(200, cv.size.width || 1000);
  const h = Math.max(200, cv.size.height || 700);
  const z = cv.transform.z || 1;
  const centerX = box.x + box.width / 2;
  const centerY = box.y + box.height / 2;
  cv.transform = {
    ...cv.transform,
    x: Math.round(w / 2 - centerX * z),
    y: Math.round(h / 2 - centerY * z),
  };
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
      if (event.metaKey || event.ctrlKey) {
        const nextZoom = clampZoom(
          cv.transform.z + (cv.transform.z * -event.delta.y) / ZOOM_SENSITIVITY,
        );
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
    case 'session/followPeerToggled': {
      const nextFollowId =
        event.peerId === null || draft.session.followingPeerId === event.peerId
          ? null
          : event.peerId;
      if (!nextFollowId) return;
      const proj = draft.workspace.projects.find((p) => p.id === draft.workspace.openProjectId);
      const isSurfaceEngine =
        proj?.surfaceKind === 'dom' || (proj?.surfaceKind === undefined && proj?.engine === 'html');
      const resolved = resolvePeerSelectionBoxes({
        collaborators: draft.session.collaborators,
        rects: draft.stage.rects,
        pcInterface: draft.stage.pcInterface,
        entities: draft.stage.entities,
        isSurfaceEngine,
        stageSize: cv.size,
      }).find((p) => p.peerId === nextFollowId);
      if (resolved) frameBoxIntoCanvas(cv, resolved.box);
      return;
    }
    case 'session/collaboratorsUpdated': {
      const followId = draft.session.followingPeerId;
      if (!followId) return;
      const proj = draft.workspace.projects.find((p) => p.id === draft.workspace.openProjectId);
      const isSurfaceEngine =
        proj?.surfaceKind === 'dom' || (proj?.surfaceKind === undefined && proj?.engine === 'html');
      const resolved = resolvePeerSelectionBoxes({
        collaborators: event.collaborators,
        rects: draft.stage.rects,
        pcInterface: draft.stage.pcInterface,
        entities: draft.stage.entities,
        isSurfaceEngine,
        stageSize: cv.size,
      }).find((p) => p.peerId === followId);
      if (resolved) frameBoxIntoCanvas(cv, resolved.box);
      return;
    }
    case 'ui/commentModeToggled': {
      cv.placingComment = !cv.placingComment;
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
