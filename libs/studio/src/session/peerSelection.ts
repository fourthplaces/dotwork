// Pure collaborator canvas-selection box resolver shared by Canvas Follow mode and Stage overlays.
// Works identically for human peers and AI agents across both HTML DOM and normalized GPU/Brushwork engines.

import { normalizedBoxToStage, type Box, type Size } from '@dotwork/stage-protocol';
import type { SelectableAccentColor } from '@dotwork/ui';
import type { ParticipantPresence, PcLayerTree } from './types.ts';

export type PeerAccentColor = SelectableAccentColor;

const PEER_PALETTE: readonly SelectableAccentColor[] = [
  { stroke: '#6ee7b7', chipBg: '#6ee7b7', chipInk: '#062119', glow: 'rgba(110, 231, 183, 0.28)' },
  { stroke: '#7dd3fc', chipBg: '#7dd3fc', chipInk: '#082032', glow: 'rgba(125, 211, 252, 0.28)' },
  { stroke: '#c4b5fd', chipBg: '#c4b5fd', chipInk: '#1e1038', glow: 'rgba(196, 181, 253, 0.28)' },
  { stroke: '#fcd34d', chipBg: '#fcd34d', chipInk: '#2a1d04', glow: 'rgba(252, 211, 77, 0.28)' },
  { stroke: '#fda4af', chipBg: '#fda4af', chipInk: '#2d0a12', glow: 'rgba(253, 164, 175, 0.28)' },
];

/** Single source of truth for whether a project renders through a DOM surface engine (`target html`). */
export function isDomSurfaceProject(
  project?: { surfaceKind?: 'canvas' | 'dom'; engine?: string } | null,
): boolean {
  return project?.surfaceKind === 'dom' || (project?.surfaceKind === undefined && project?.engine === 'html');
}

/** Resolve the AST target ID (`@frame` owner) for a root HTML artboard selection (`frame:N`). */
export function resolveHtmlFrameTargetId(
  entityId: string | null | undefined,
  pcInterface: {
    entry?: string;
    components?: ReadonlyArray<{ file?: string; name: string; rootSourceId?: string | null }>;
  } | null,
  pcTree: PcLayerTree | null,
): string | null {
  if (!entityId) return null;
  const match = /^frame:(\d+)$/.exec(entityId);
  if (!match) return null;
  const frameIdx = Number(match[1]);
  const entryComps = (pcInterface?.components ?? []).filter(
    (c) => !c.file || !pcInterface?.entry || c.file === pcInterface.entry,
  );
  const comp = entryComps[frameIdx];
  if (comp) return comp.rootSourceId || comp.name;
  return pcTree?.nodes?.[frameIdx]?.sourceId ?? null;
}

/** Deterministic multiplayer collaborator color derived purely from peer ID (identical for humans & AI). */
export function peerAccentColor(peerId: string): SelectableAccentColor {
  let hash = 2166136261;
  for (let i = 0; i < peerId.length; i++) {
    hash ^= peerId.charCodeAt(i);
    hash = Math.imul(hash, 16777619);
  }
  return PEER_PALETTE[Math.abs(hash) % PEER_PALETTE.length]!;
}

export type ResolvedPeerSelection = {
  id: string;
  peerId: string;
  targetKey: string;
  entityId: string | null;
  label: string;
  box: Box;
  accentColor: SelectableAccentColor;
};

export function resolvePeerSelectionBoxes(params: {
  collaborators: readonly ParticipantPresence[];
  rects: Record<string, Box>;
  pcInterface: {
    entry?: string;
    components?: ReadonlyArray<{ file?: string; name: string; rootSourceId?: string | null }>;
  } | null;
  entities: ReadonlyArray<{ id: string; name: string }>;
  isSurfaceEngine: boolean;
  stageSize: Size;
}): ResolvedPeerSelection[] {
  const { collaborators, rects, pcInterface, entities, isSurfaceEngine, stageSize } = params;
  const entryComps = (pcInterface?.components ?? []).filter(
    (c) => !c.file || !pcInterface?.entry || c.file === pcInterface.entry,
  );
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
    } else if (entryComps.length > 0) {
      const idx = entryComps.findIndex(
        (c) =>
          c.name === rawTarget ||
          c.rootSourceId === rawTarget ||
          c.name.toLowerCase() === rawTarget.toLowerCase(),
      );
      if (idx >= 0) {
        const fk = `frame:${idx}`;
        if (rects[fk]) {
          rectKey = fk;
          displayTarget = entryComps[idx]!.name;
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
      accentColor: peerAccentColor(peer.id),
    });
  }

  return out;
}
