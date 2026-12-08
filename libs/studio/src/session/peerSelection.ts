// Pure collaborator canvas-selection box resolver shared by Canvas Follow mode and Stage overlays.
// Works identically for human peers and AI agents across both HTML DOM and normalized GPU/Brushwork engines.

import {
  normalizedBoxToStage,
  type Box,
  type EngineSurfaceKind,
  type InstanceRect,
  type Size,
} from '@dotwork/stage-protocol';
import type { SelectableAccentColor } from '@dotwork/ui';
import type { ParticipantPresence, PcLayerTree } from './types.ts';

export type PeerAccentColor = SelectableAccentColor;

function hslToRgb(h: number, s: number, l: number): [number, number, number] {
  const c = (1 - Math.abs(2 * l - 1)) * s;
  const hp = ((h % 360) + 360) % 360 / 60;
  const x = c * (1 - Math.abs((hp % 2) - 1));
  let r1 = 0;
  let g1 = 0;
  let b1 = 0;
  if (hp < 1) [r1, g1, b1] = [c, x, 0];
  else if (hp < 2) [r1, g1, b1] = [x, c, 0];
  else if (hp < 3) [r1, g1, b1] = [0, c, x];
  else if (hp < 4) [r1, g1, b1] = [0, x, c];
  else if (hp < 5) [r1, g1, b1] = [x, 0, c];
  else [r1, g1, b1] = [c, 0, x];
  const m = l - c / 2;
  return [
    Math.round((r1 + m) * 255),
    Math.round((g1 + m) * 255),
    Math.round((b1 + m) * 255),
  ];
}

function rgbToHex(r: number, g: number, b: number): string {
  return `#${((1 << 24) | (r << 16) | (g << 8) | b).toString(16).slice(1)}`;
}

/** Single source of truth for whether a project renders through a DOM surface engine. */
export function isDomSurfaceProject(
  project?: { surfaceKind?: EngineSurfaceKind } | null,
): boolean {
  return project?.surfaceKind === 'dom';
}

/**
 * Deterministic, unique multiplayer collaborator color derived via FNV-1a hash of the peer's
 * display name (or ID fallback) mapped across 360 perceptually balanced hues so every named
 * participant gets a stable, distinct, high-contrast color across all sessions.
 */
export function peerAccentColor(nameOrId: string): SelectableAccentColor {
  const key = nameOrId.trim().toLowerCase() || 'peer';
  let hash = 2166136261;
  for (let i = 0; i < key.length; i++) {
    hash ^= key.charCodeAt(i);
    hash = Math.imul(hash, 16777619);
  }
  const u = hash >>> 0;
  // Golden-angle mixing spreads nearby strings (e.g. "Designer", "Designer (2)") far apart on the wheel.
  const hue = (Math.imul(u, 2654435761) >>> 0) % 360;
  const sat = 0.72 + ((u >>> 8) % 13) * 0.01; // 72%–84%
  // Keep yellow/green/cyan slightly deeper and blue/indigo/red slightly brighter for uniform contrast against dark ink.
  const light = hue >= 48 && hue <= 188 ? 0.64 : 0.71;
  const [r, g, b] = hslToRgb(hue, sat, light);
  const hex = rgbToHex(r, g, b);
  return {
    stroke: hex,
    chipBg: hex,
    chipInk: '#0b1018',
    glow: `rgba(${r}, ${g}, ${b}, 0.28)`,
  };
}

/** Resolve a deterministic color from a participant's display name (falling back to ID). */
export function peerNameColor(name?: string | null, fallbackId?: string | null): SelectableAccentColor {
  const clean = (name ?? '').trim();
  return peerAccentColor(clean || (fallbackId ?? 'peer'));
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

export type ResolvedTargetBox = {
  rectKey: string;
  entityId: string | null;
  label: string;
  box: Box;
  instanceIndex?: number;
  instanceCount?: number;
  allInstances?: InstanceRect[];
};

/** Resolve any target identifier (frame ID, component name, imported instance, sourceId, or entity) to a pixel Box. */
export function resolveTargetSelectionBox(params: {
  rawTarget: string;
  rects: Record<string, Box>;
  instanceRects?: Record<string, InstanceRect[]>;
  instanceIndex?: number | null;
  pcInterface: {
    entry?: string;
    components?: ReadonlyArray<{ file?: string; name: string; rootSourceId?: string | null }>;
    componentUsages?: Record<string, ReadonlyArray<{ inComponent?: string | null }>>;
  } | null;
  entities: ReadonlyArray<{ id: string; name: string }>;
  isSurfaceEngine: boolean;
  stageSize: Size;
}): ResolvedTargetBox | null {
  const {
    rawTarget,
    rects,
    instanceRects,
    instanceIndex,
    pcInterface,
    entities,
    isSurfaceEngine,
    stageSize,
  } = params;
  const entryComps = (pcInterface?.components ?? []).filter(
    (c) => !c.file || !pcInterface?.entry || c.file === pcInterface.entry,
  );

  let rectKey: string | null = null;
  let displayTarget = rawTarget;
  let matchedEntityId: string | null = null;

  if (rects[rawTarget]) {
    rectKey = rawTarget;
    matchedEntityId = rawTarget;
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
        matchedEntityId = fk;
        displayTarget = entryComps[idx]!.name;
      }
    }
  }

  // Exact imported component instance & nested named element resolution (`E9` / `PF7`)
  if (!rectKey && instanceRects) {
    const directList = instanceRects[rawTarget];
    const matchedKey =
      directList && directList.length > 0
        ? rawTarget
        : Object.keys(instanceRects).find(
            (k) => k.toLowerCase() === rawTarget.toLowerCase() && (instanceRects[k]?.length ?? 0) > 0,
          );
    const list = matchedKey ? instanceRects[matchedKey] : undefined;
    if (list && list.length > 0) {
      const clampedIdx =
        typeof instanceIndex === 'number' && instanceIndex >= 0
          ? instanceIndex % list.length
          : 0;
      const picked = list[clampedIdx]!;
      const pixelBox: Box = isSurfaceEngine
        ? { ...picked.bounds }
        : normalizedBoxToStage(picked.bounds, stageSize);
      return {
        rectKey: picked.nodeId,
        entityId: picked.nodeId,
        label: picked.componentName ?? matchedKey ?? rawTarget,
        box: pixelBox,
        instanceIndex: clampedIdx,
        instanceCount: list.length,
        allInstances: list,
      };
    }
  }

  // Fallback: if `rawTarget` is an imported component used inside an entry artboard, resolve that artboard!
  if (!rectKey && pcInterface?.componentUsages && entryComps.length > 0) {
    const usageKey = Object.keys(pcInterface.componentUsages).find(
      (k) => k === rawTarget || k.toLowerCase() === rawTarget.toLowerCase(),
    );
    const usages = usageKey ? pcInterface.componentUsages[usageKey] ?? [] : [];
    for (const u of usages) {
      const idx = entryComps.findIndex((c) => c.name === u.inComponent);
      if (idx >= 0 && rects[`frame:${idx}`]) {
        rectKey = `frame:${idx}`;
        matchedEntityId = rectKey;
        displayTarget = `${usageKey} in ${entryComps[idx]!.name}`;
        break;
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

  if (!rectKey) return null;
  const rawBox = rects[rectKey];
  if (!rawBox || rawBox.width <= 0 || rawBox.height <= 0) return null;

  const pixelBox: Box = isSurfaceEngine
    ? { x: rawBox.x, y: rawBox.y, width: rawBox.width, height: rawBox.height }
    : normalizedBoxToStage(rawBox, stageSize);

  return {
    rectKey,
    entityId: matchedEntityId,
    label: displayTarget,
    box: pixelBox,
  };
}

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
  /** PT-06: Active `.pc` document path — peers viewing a different document never bleed ghost boxes. */
  localActivePcPath?: string | null;
}): ResolvedPeerSelection[] {
  const {
    collaborators,
    rects,
    pcInterface,
    entities,
    isSurfaceEngine,
    stageSize,
    localActivePcPath,
  } = params;
  const activeDoc = (localActivePcPath ?? pcInterface?.entry ?? null)
    ?.replace(/^\/+/, '')
    .replace(/^pc\//, '');
  const entryComps = (pcInterface?.components ?? []).filter(
    (c) => !c.file || !pcInterface?.entry || c.file === pcInterface.entry,
  );
  const out: ResolvedPeerSelection[] = [];

  for (const peer of collaborators) {
    // PT-06: Filter peer selection outlines strictly to the local active document.
    const peerDoc = peer.focus?.activePcPath?.replace(/^\/+/, '').replace(/^pc\//, '') ?? null;
    if (activeDoc && peerDoc && peerDoc !== activeDoc) continue;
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
      accentColor: peerNameColor(peer.name, peer.id),
    });
  }

  return out;
}
