import type { RendererCommand } from '@dotwork/stage-protocol';
import type {
  DraftPick,
  ElementTimeMachineScope,
  GraftStrategy,
  HistoryBeat,
  HistoryPlaybackSpeed,
  PatchTapeStep,
  PatchTapeWindow,
} from './types.ts';

/**
 * Walk `parentId` ancestry from `tipBeatId` back to root, returning beat IDs in chronological order.
 * Falls back to all beats in order if `tipBeatId` is missing or detached.
 */
export function resolveRefLineage(beats: readonly HistoryBeat[], tipBeatId: string | null): string[] {
  if (beats.length === 0) return [];
  if (!tipBeatId) return beats.map((b) => b.id);
  const byId = new Map<string, HistoryBeat>();
  for (const b of beats) byId.set(b.id, b);
  if (!byId.has(tipBeatId)) {
    return beats.map((b) => b.id);
  }
  const chain: string[] = [];
  const visited = new Set<string>();
  let cursor: string | null | undefined = tipBeatId;
  while (cursor && !visited.has(cursor)) {
    const beat = byId.get(cursor);
    if (!beat) break;
    visited.add(cursor);
    chain.push(beat.id);
    cursor = beat.parentId ?? null;
  }
  chain.reverse();
  return chain;
}

/**
 * Resolve the exact `code/*` script hash map active at `index` inside a `PatchTapeWindow`.
 */
export function resolveTapeScriptHashesAt(
  index: number,
  tape: PatchTapeWindow,
): Record<string, string> {
  let active: Record<string, string> = { ...(tape.initialScriptHashes ?? {}) };
  const clamped = Math.max(0, Math.min(tape.steps.length, index));
  for (let i = 0; i < clamped; i += 1) {
    const step = tape.steps[i];
    if (step?.scriptHashes && Object.keys(step.scriptHashes).length > 0) {
      active = { ...step.scriptHashes };
    }
  }
  return active;
}

export interface TapeStepResult {
  commands: RendererCommand[];
  changedVirtIds: string[];
  finalIndex: number;
  scriptHashes?: Record<string, string>;
  scriptsChanged?: boolean;
}

/**
 * Compute the minimal ordered `RendererCommand[]` to scrub a single live `StageHost` from
 * `currentIndex` to `targetIndex` along a bidirectional `PatchTapeWindow` (zero server round-trips).
 *
 * When a traversal crosses one or more `snapshot` steps, any earlier patches before the LAST
 * hydrated snapshot are elided automatically for O(1) snapshot jumps.
 */
export function stepTapeTo(
  currentIndex: number,
  targetIndex: number,
  tape: PatchTapeWindow,
): TapeStepResult {
  const maxIdx = Math.max(0, tape.beatIds.length - 1);
  const from = Math.max(0, Math.min(maxIdx, currentIndex));
  const to = Math.max(0, Math.min(maxIdx, targetIndex));
  if (from === to || tape.steps.length === 0) {
    return { commands: [], changedVirtIds: [], finalIndex: to };
  }

  const forward = to > from;
  const traversed: Array<{ step: PatchTapeStep; dir: 'fwd' | 'rev' }> = [];
  if (forward) {
    for (let i = from; i < to; i += 1) {
      const step = tape.steps[i];
      if (step) traversed.push({ step, dir: 'fwd' });
    }
  } else {
    for (let i = from - 1; i >= to; i -= 1) {
      const step = tape.steps[i];
      if (step) traversed.push({ step, dir: 'rev' });
    }
  }

  // Find the last snapshot in the traversal that has a concrete payload so we skip wasted work before it.
  let startAt = 0;
  for (let i = traversed.length - 1; i >= 0; i -= 1) {
    const item = traversed[i]!;
    if (item.step.kind === 'snapshot') {
      const payload = item.dir === 'fwd' ? item.step.toOutput : item.step.fromOutput;
      if (payload) {
        startAt = i;
        break;
      }
    }
  }

  const commands: RendererCommand[] = [];
  const virtIdSet = new Set<string>();

  for (let i = startAt; i < traversed.length; i += 1) {
    const { step, dir } = traversed[i]!;
    if (step.kind === 'incremental') {
      const patches = dir === 'fwd' ? step.fwd : step.rev;
      if (patches.length > 0) {
        commands.push({ kind: 'applyPatches', patches });
      }
      if (Array.isArray(step.changedVirtIds)) {
        for (const vid of step.changedVirtIds) virtIdSet.add(vid);
      }
    } else {
      const payload = dir === 'fwd' ? step.toOutput : step.fromOutput;
      if (payload) {
        commands.push({ kind: 'applyPayload', payload });
      }
    }
  }

  const fromHashes = resolveTapeScriptHashesAt(from, tape);
  const toHashes = resolveTapeScriptHashesAt(to, tape);
  const fromKeys = Object.keys(fromHashes);
  const toKeys = Object.keys(toHashes);
  const scriptsChanged =
    fromKeys.length !== toKeys.length ||
    toKeys.some((k) => fromHashes[k] !== toHashes[k]);

  return {
    commands,
    changedVirtIds: Array.from(virtIdSet),
    finalIndex: to,
    scriptHashes: toKeys.length > 0 ? toHashes : undefined,
    scriptsChanged,
  };
}

/**
 * Smart timelapse pacing derived from `visualMagnitude` — minor tweaks play briskly while major
 * structural/layout beats linger so watching the Change Reel feels deliberate and readable.
 */
export function computeStepDelayMs(
  step: PatchTapeStep | undefined,
  speed: HistoryPlaybackSpeed,
): number {
  const mag = step?.visualMagnitude ?? 0;
  let baseMs: number;
  if (mag <= 1) {
    baseMs = 180;
  } else if (mag <= 5) {
    baseMs = 340;
  } else if (mag <= 15) {
    baseMs = 520;
  } else {
    baseMs = 740;
  }
  const minMs = speed >= 5 ? 16 : 80;
  return Math.max(minMs, Math.round(baseMs / speed));
}

/**
 * Derive per-beat visual magnitude array aligned with `beatIds` for scrubber tick sizing.
 */
export function deriveBeatMagnitudes(
  beatIds: readonly string[],
  tape: PatchTapeWindow | null,
): number[] {
  if (beatIds.length === 0) return [];
  const out = new Array<number>(beatIds.length).fill(0);
  if (!tape) return out;
  const idxByBeat = new Map<string, number>();
  for (let i = 0; i < beatIds.length; i += 1) {
    idxByBeat.set(beatIds[i]!, i);
  }
  for (const step of tape.steps) {
    const idx = idxByBeat.get(step.toBeatId);
    if (idx !== undefined) {
      out[idx] = step.visualMagnitude;
    }
  }
  return out;
}

/**
 * Construct the canonical `DraftPick` for the current History Mode selection.
 */
export function buildDraftPickForState(opts: {
  beatId: string;
  canvasPath: string | null;
  elementScope: ElementTimeMachineScope | null;
  strategy: GraftStrategy;
  fullGraph?: boolean;
}): DraftPick {
  if (opts.elementScope) {
    return {
      beatId: opts.beatId,
      scope: {
        kind: 'element',
        file: opts.elementScope.file,
        elementId: opts.elementScope.elementId,
        strategy: opts.strategy,
      },
    };
  }
  if (opts.fullGraph === false && opts.canvasPath) {
    return {
      beatId: opts.beatId,
      scope: {
        kind: 'view',
        path: opts.canvasPath,
        includeDependencies: true,
      },
    };
  }
  return {
    beatId: opts.beatId,
    scope: { kind: 'fullGraph' },
  };
}
