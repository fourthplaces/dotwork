import type { Recipe } from '@fourthplaces/machine';
import {
  boxArea,
  boxIntersectsPoint,
  getScaledPoint,
  normalizedBoxToStage,
} from '@dotwork/particle-host/protocol';
import type { Point } from '@dotwork/particle-host/protocol';
import type { DotworkState } from '../../app/state.ts';
import type { DotworkEvent } from '../../app/events.ts';
import { isDomSurfaceProject, resolveTargetSelectionBox } from '../../session/peerSelection.ts';
import { resolvePcNodeByRuntimeId } from '../../session/pcLayerTree.ts';

function hitTestEntity(state: DotworkState, screenPoint: Point): { id: string; name: string } | null {
  const pid = state.workspace.openProjectId;
  const hidden = new Set(pid ? state.stage.overridesByProject[pid]?.hiddenEntityIds ?? [] : []);
  const stagePoint = getScaledPoint(screenPoint, state.canvas.transform);

  const activeFrame =
    state.canvas.frames.length > 0
      ? state.canvas.frames.find((f) => f.id === state.canvas.activeFrameId) ?? state.canvas.frames[0]
      : null;

  const hits: Array<{ id: string; name: string; area: number; isBackdrop: boolean }> = [];
  for (const ent of state.stage.entities) {
    if (hidden.has(ent.id)) continue;
    const normRect = state.stage.rects[ent.id] ?? ent.normRect;
    if (!normRect) continue;
    const stageBox = activeFrame
      ? {
          x: activeFrame.x + normRect.x * activeFrame.width,
          y: activeFrame.y + normRect.y * activeFrame.height,
          width: normRect.width * activeFrame.width,
          height: normRect.height * activeFrame.height,
        }
      : normalizedBoxToStage(normRect, state.canvas.size);
    if (boxIntersectsPoint(stageBox, stagePoint)) {
      const normArea = Math.max(0, normRect.width) * Math.max(0, normRect.height);
      const isAmbientField =
        ent.isBackdrop || (normArea > 0.68 && typeof ent.depth === 'number' && ent.depth > 0.05);
      hits.push({
        id: ent.id,
        name: ent.name,
        area: boxArea(stageBox),
        isBackdrop: isAmbientField,
      });
    }
  }

  if (hits.length === 0) return null;

  // Prefer foreground entities over full-bleed backdrops; among ties pick smallest bounding area.
  hits.sort((a, b) => {
    if (a.isBackdrop !== b.isBackdrop) return a.isBackdrop ? 1 : -1;
    return a.area - b.area;
  });

  // Clicking bare backdrop should clear selection unless no foreground entity exists.
  const best = hits[0];
  if (best.isBackdrop) return null;
  return { id: best.id, name: best.name };
}

export const selectionReducer: Recipe<DotworkState, DotworkEvent> = (draft, event) => {
  const sel = draft.selection;
  switch (event.type) {
    case 'ui/projectOpened':
    case 'ui/homePressed':
    case 'ui/variationPicked':
    case 'ui/newProjectSubmitted': {
      sel.entityId = null;
      sel.selectedRef = null;
      sel.scopeStack = [];
      sel.focusedEntityId = null;
      sel.hoveredEntityId = null;
      sel.pinId = null;
      sel.draftPin = null;
      return;
    }
    case 'ui/nodeRefSelected': {
      sel.selectedRef = event.ref;
      sel.entityId = event.ref ? (event.ref.virtId ?? event.ref.runtimeId) : null;
      if (sel.focusedEntityId && sel.focusedEntityId !== sel.entityId) {
        sel.focusedEntityId = null;
      }
      sel.pinId = null;
      sel.draftPin = null;
      return;
    }
    case 'ui/scopePushed': {
      const top = sel.scopeStack[sel.scopeStack.length - 1];
      if (
        !top ||
        top.instanceVirtId !== event.scope.instanceVirtId ||
        top.sourceFile !== event.scope.sourceFile
      ) {
        sel.scopeStack.push(event.scope);
      }
      sel.entityId = null;
      sel.selectedRef = null;
      sel.focusedEntityId = null;
      sel.pinId = null;
      sel.draftPin = null;
      return;
    }
    case 'ui/scopePopped': {
      if (sel.scopeStack.length > 1) {
        const popped = sel.scopeStack.pop();
        sel.entityId = popped?.instanceVirtId ?? null;
        sel.selectedRef = null;
        sel.focusedEntityId = null;
      }
      return;
    }
    case 'ui/scopeReset': {
      sel.scopeStack = event.root ? [event.root] : [];
      return;
    }
    case 'ui/scopeRemapped': {
      const validSet = event.validVirtIds ? new Set(event.validVirtIds) : null;
      for (let i = 0; i < sel.scopeStack.length; i++) {
        const sc = sel.scopeStack[i]!;
        if (!sc.instanceVirtId) continue;
        const mapped = event.idRemap[sc.instanceVirtId];
        if (mapped) {
          sc.instanceVirtId = mapped;
        }
        // Auto-pop cleanly if the mounted instance was deleted while drilled in!
        if (validSet && !validSet.has(sc.instanceVirtId)) {
          sel.scopeStack.splice(i);
          sel.entityId = null;
          sel.selectedRef = null;
          break;
        }
      }
      if (sel.selectedRef?.virtId && event.idRemap[sel.selectedRef.virtId]) {
        sel.selectedRef = {
          ...sel.selectedRef,
          virtId: event.idRemap[sel.selectedRef.virtId],
        };
      }
      return;
    }
    case 'ui/entityHovered': {
      // Hover NEVER touches selection.entityId!
      sel.hoveredEntityId = event.entityId;
      return;
    }
    case 'ui/entitySelected': {
      sel.entityId = event.entityId;
      // Only one layer focused/selected at a time; selecting another or deselecting clears isolation
      if (sel.focusedEntityId && sel.focusedEntityId !== event.entityId) {
        sel.focusedEntityId = null;
      }
      sel.pinId = null;
      sel.draftPin = null;
      return;
    }
    case 'ui/canvasSelected': {
      // Selecting a canvas focuses that canvas and deselects any individual child layer
      sel.entityId = null;
      sel.focusedEntityId = null;
      sel.pinId = null;
      sel.draftPin = null;
      return;
    }
    case 'ui/entityFocusToggled': {
      const next = sel.focusedEntityId === event.entityId ? null : event.entityId;
      sel.focusedEntityId = next;
      if (next) sel.entityId = next;
      sel.pinId = null;
      sel.draftPin = null;
      return;
    }
    case 'ui/entityFocusExited': {
      sel.focusedEntityId = null;
      return;
    }
    case 'ui/entityIsolateStarted': {
      if (sel.entityId) {
        sel.focusedEntityId = sel.entityId;
      }
      return;
    }
    case 'ui/entityIsolateEnded': {
      sel.focusedEntityId = null;
      return;
    }
    case 'ui/entityDeleted': {
      if (sel.entityId === event.entityId) {
        sel.entityId = null;
        sel.selectedRef = null;
      }
      if (sel.focusedEntityId === event.entityId) sel.focusedEntityId = null;
      if (sel.hoveredEntityId === event.entityId) sel.hoveredEntityId = null;
      const scopeIdx = sel.scopeStack.findIndex((s) => s.instanceVirtId === event.entityId);
      if (scopeIdx > 0) {
        sel.scopeStack.splice(scopeIdx);
      }
      return;
    }
    case 'ui/pinSelected': {
      sel.pinId = event.pinId;
      sel.draftPin = null;
      if (event.pinId) {
        const pin = draft.notes.items.find((n) => n.id === event.pinId);
        if (pin?.entityId) sel.entityId = pin.entityId;
      }
      return;
    }
    case 'ui/draftPinDismissed': {
      sel.draftPin = null;
      return;
    }
    case 'ui/pinSubmitted': {
      sel.draftPin = null;
      return;
    }
    case 'ui/canvasClicked': {
      const stagePoint = getScaledPoint(event.point, draft.canvas.transform);
      const nx = Math.max(0.03, Math.min(0.97, stagePoint.x / Math.max(1, draft.canvas.size.width)));
      const ny = Math.max(0.08, Math.min(0.92, stagePoint.y / Math.max(1, draft.canvas.size.height)));
      const hit = hitTestEntity(draft, event.point);

      if (draft.canvas.placingComment) {
        const entityId = sel.entityId || hit?.id || null;
        const entityName = entityId
          ? draft.stage.entities.find((e) => e.id === entityId)?.name ??
            draft.stage.runtimeLayers.find((l) => l.id === entityId)?.name ??
            resolvePcNodeByRuntimeId(draft.session.pcTree, entityId, draft.stage.sceneIndex)?.label ??
            entityId
          : null;
        sel.draftPin = {
          x: nx,
          y: ny,
          worldX: stagePoint.x,
          worldY: stagePoint.y,
          entityId,
          entityName,
        };
        sel.pinId = null;
        return;
      }

      if (sel.draftPin) {
        sel.draftPin = null;
        return;
      }
      if (sel.pinId) {
        sel.pinId = null;
        return;
      }
      if (hit) {
        sel.entityId = hit.id;
        if (sel.focusedEntityId && sel.focusedEntityId !== hit.id) {
          sel.focusedEntityId = null;
        }
        return;
      }
      // Clicking empty space always deselects the active layer & exits isolation
      sel.entityId = null;
      sel.focusedEntityId = null;
      return;
    }
    case 'canvas/targetFocused': {
      if (event.select === false) return;
      const proj = draft.workspace.projects.find((p) => p.id === draft.workspace.openProjectId);
      const resolved = resolveTargetSelectionBox({
        rawTarget: event.targetId,
        rects: draft.stage.rects,
        pcInterface: draft.stage.pcInterface,
        entities: draft.stage.entities,
        isSurfaceEngine: isDomSurfaceProject(proj),
        stageSize: draft.canvas.size,
      });
      if (resolved?.entityId) {
        sel.entityId = resolved.entityId;
        sel.focusedEntityId = null;
      }
      return;
    }
    case 'ui/scopeBackPressed': {
      if (sel.pinId) {
        sel.pinId = null;
      } else if (sel.focusedEntityId) {
        sel.focusedEntityId = null;
      } else if (sel.entityId) {
        sel.entityId = null;
        sel.selectedRef = null;
      } else if (sel.scopeStack.length > 1) {
        const popped = sel.scopeStack.pop();
        sel.entityId = popped?.instanceVirtId ?? null;
      }
      return;
    }
    case 'ui/escapePressed': {
      if (
        draft.modals.doodle ||
        draft.modals.newProject ||
        draft.canvas.placingComment ||
        draft.workspace.designPopover ||
        draft.session.doodleMode !== 'off'
      ) {
        return;
      }
      if (sel.draftPin) {
        sel.draftPin = null;
      } else if (sel.pinId) {
        sel.pinId = null;
      } else if (sel.focusedEntityId) {
        sel.focusedEntityId = null;
      } else if (sel.entityId) {
        sel.entityId = null;
        sel.selectedRef = null;
      } else if (sel.scopeStack.length > 1) {
        const popped = sel.scopeStack.pop();
        sel.entityId = popped?.instanceVirtId ?? null;
      }
      return;
    }
  }
};
