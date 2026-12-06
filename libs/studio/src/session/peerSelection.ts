// Pure collaborator canvas-selection box resolver shared by Canvas Follow mode and Stage overlays.
// Works identically for human peers and AI agents across both HTML DOM and normalized GPU/Brushwork engines.

import { normalizedBoxToStage, type Box, type Size } from '@dotwork/stage-protocol';
import type { ParticipantPresence } from './types.ts';

export type ResolvedPeerSelection = {
  id: string;
  peerId: string;
  targetKey: string;
  entityId: string | null;
  label: string;
  box: Box;
};

export function resolvePeerSelectionBoxes(params: {
  collaborators: readonly ParticipantPresence[];
  rects: Record<string, Box>;
  pcInterface: { components?: ReadonlyArray<{ name: string; rootSourceId?: string | null }> } | null;
  entities: ReadonlyArray<{ id: string; name: string }>;
  isSurfaceEngine: boolean;
  stageSize: Size;
}): ResolvedPeerSelection[] {
  const { collaborators, rects, pcInterface, entities, isSurfaceEngine, stageSize } = params;
  const out: ResolvedPeerSelection[] = [];

  for (const peer of collaborators) {
    const rawTarget =
      peer.focus?.selectedLayerId ??
      peer.focus?.selectedEntityId ??
      peer.activity?.targetScope ??
      null;
    if (!rawTarget) continue;

    let rectKey: string | null = null;
    let displayTarget = peer.focus?.selectedLayerName || rawTarget;
    let matchedEntityId: string | null = null;

    if (rects[rawTarget]) {
      rectKey = rawTarget;
      if (entities.some((e) => e.id === rawTarget)) matchedEntityId = rawTarget;
    } else if (pcInterface?.components) {
      const idx = pcInterface.components.findIndex(
        (c) =>
          c.name === rawTarget ||
          c.rootSourceId === rawTarget ||
          c.name.toLowerCase() === rawTarget.toLowerCase(),
      );
      if (idx >= 0) {
        const fk = `frame:${idx}`;
        if (rects[fk]) {
          rectKey = fk;
          displayTarget = pcInterface.components[idx]!.name;
        }
      }
    }

    if (!rectKey) {
      const matched = entities.find(
        (e) =>
          e.id === rawTarget ||
          e.name === rawTarget ||
          e.name.toLowerCase() === rawTarget.toLowerCase(),
      );
      if (matched && rects[matched.id]) {
        rectKey = matched.id;
        displayTarget = matched.name;
        matchedEntityId = matched.id;
      }
    }

    if (!rectKey) continue;
    const rawBox = rects[rectKey];
    if (!rawBox || rawBox.width <= 0 || rawBox.height <= 0) continue;

    const pixelBox: Box = isSurfaceEngine
      ? { x: rawBox.x, y: rawBox.y, width: rawBox.width, height: rawBox.height }
      : normalizedBoxToStage(rawBox, stageSize);
    const activityHint =
      peer.activity?.label && peer.activity.label !== displayTarget
        ? peer.activity.label
        : displayTarget;

    out.push({
      id: `${peer.id}:${rectKey}`,
      peerId: peer.id,
      targetKey: `${peer.id}:${rectKey}:${rawBox.x}:${rawBox.y}`,
      entityId: matchedEntityId,
      label: `${peer.name} · ${activityHint}`,
      box: pixelBox,
    });
  }

  return out;
}
