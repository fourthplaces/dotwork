// Zero-DOM portable BehaviorWorld <-> Brushwork live actor bridge.
// Translates `BehaviorCommand`s (`setActorTransform`, `snapThread`, `goToScene`, `fireCue`)
// into live per-frame Brushwork dot-cloud transforms + live `Thread` anchor tethering +
// updated normalized `ActorHitRect`s for accurate interactive hit-testing.

import type { CompiledBook, CompiledFrame } from '@dotwork/particle-shapes';
import type { BookDocument, BookHold } from './protocol.ts';
import { computeEntityNormRect } from './rendererCore.ts';

export interface BridgeActorTransform {
  x?: number;
  y?: number;
  z?: number;
  scale?: number;
  opacity?: number;
}

export interface BridgeActorHitRect {
  id: string;
  x: number;
  y: number;
  width: number;
  height: number;
}

export interface BridgeBehaviorInput {
  time: number;
  pointerX?: number;
  pointerY?: number;
  pointerDown?: boolean;
  scrollY?: number;
  viewportWidth?: number;
  viewportHeight?: number;
  keys?: string[];
}

export type BridgeBehaviorCommand =
  | { kind: 'setParam'; name: string; value: number | string | boolean }
  | { kind: 'setVariant'; name: string; active: boolean }
  | { kind: 'setHold'; name: string; active: boolean }
  | { kind: 'fireCue'; name: string; payload?: Record<string, unknown> }
  | { kind: 'snapThread'; id: string; x: number; y: number }
  | { kind: 'goToScene'; scene: string }
  | { kind: 'setActorTransform'; id: string; transform: BridgeActorTransform };

export interface BridgeBehaviorRunner {
  tick: (dt: number, input: BridgeBehaviorInput) => BridgeBehaviorCommand[];
  setActorSnapshot?: (
    actors: BridgeActorHitRect[],
    transforms?: Record<string, BridgeActorTransform>,
  ) => void;
}

export interface BehaviorBridgeCallbacks {
  onGoToScene?: (scene: string) => void;
  onFireCue?: (name: string, payload?: Record<string, unknown>) => void;
  onSetParam?: (name: string, value: number | string | boolean) => void;
  onSetVariant?: (name: string, active: boolean) => void;
  onSetHold?: (name: string, active: boolean) => void;
}

export interface ParticleBehaviorBridge {
  /** Update the active book / scene index (recomputes base actor rects & thread links). */
  setScene: (book: BookDocument, sceneIndex: number) => void;
  /** Step the behavior runner once with live actor hit rects, applying emitted commands. */
  step: (
    runner: BridgeBehaviorRunner,
    dt: number,
    input: BridgeBehaviorInput,
    callbacks?: BehaviorBridgeCallbacks,
  ) => BridgeBehaviorCommand[];
  /** Directly apply a batch of behavior commands (e.g. from `dispatchEvent`). */
  applyCommands: (
    commands: BridgeBehaviorCommand[],
    callbacks?: BehaviorBridgeCallbacks,
  ) => void;
  /** Apply live actor transforms & thread anchor tethering to a CPU `CompiledFrame`. */
  applyToFrame: (
    frame: CompiledFrame,
    compiledBook: CompiledBook,
    entityIds?: Int32Array,
  ) => CompiledFrame;
  /** Current normalized actor hit rects (reflecting live transforms). */
  getActorRects: () => BridgeActorHitRect[];
  /** Current live actor transforms by entity/hold id. */
  getActorTransforms: () => Record<string, BridgeActorTransform>;
  /** Reset all live actor transform overrides. */
  reset: () => void;
}

interface BaseActorInfo {
  id: string;
  baseCx: number;
  baseCy: number;
  baseW: number;
  baseH: number;
  follows: string[];
}

function extractBaseActors(
  book: BookDocument,
  sceneIndex: number,
): BaseActorInfo[] {
  const scenes = book.scenes ?? [];
  const sc = scenes[Math.max(0, Math.min(sceneIndex, Math.max(0, scenes.length - 1)))];
  if (!sc?.holds) return [];
  const out: BaseActorInfo[] = [];
  for (const [id, rawHold] of Object.entries(sc.holds)) {
    const hold = (rawHold ?? {}) as BookHold & { follows?: string[]; thread?: { follows?: string[] } };
    const rect = computeEntityNormRect(id, hold);
    const ent = (book.entities?.[id] ?? {}) as Record<string, unknown>;
    const forms = (ent.forms ?? {}) as Record<string, Record<string, unknown>>;
    const mainForm =
      typeof hold.as === 'string' ? forms[hold.as] : forms.main ?? Object.values(forms)[0];
    const entThread = (ent.thread ?? mainForm?.thread) as { follows?: string[] } | undefined;
    const follows = Array.isArray(hold.follows)
      ? hold.follows.map(String)
      : Array.isArray(hold.thread?.follows)
        ? hold.thread.follows.map(String)
        : Array.isArray(entThread?.follows)
          ? entThread.follows.map(String)
          : [];
    out.push({
      id,
      baseCx: rect.x + rect.width * 0.5,
      baseCy: rect.y + rect.height * 0.5,
      baseW: rect.width,
      baseH: rect.height,
      follows,
    });
  }
  return out;
}

export function createParticleBehaviorBridge(): ParticleBehaviorBridge {
  let baseActors: BaseActorInfo[] = [];
  let baseById = new Map<string, BaseActorInfo>();
  const transforms: Record<string, BridgeActorTransform> = {};
  const threadSnaps: Record<string, { x: number; y: number }> = {};

  function computeLiveRects(): BridgeActorHitRect[] {
    return baseActors.map((a) => {
      const t = transforms[a.id];
      const cx = t?.x !== undefined ? t.x : a.baseCx;
      const cy = t?.y !== undefined ? t.y : a.baseCy;
      const scale = t?.scale !== undefined && t.scale > 0 ? t.scale : 1;
      const w = a.baseW * scale;
      const h = a.baseH * scale;
      return {
        id: a.id,
        x: cx - w * 0.5,
        y: cy - h * 0.5,
        width: w,
        height: h,
      };
    });
  }

  function applyCommands(
    commands: BridgeBehaviorCommand[],
    callbacks?: BehaviorBridgeCallbacks,
  ) {
    for (const cmd of commands) {
      switch (cmd.kind) {
        case 'setActorTransform':
          transforms[cmd.id] = { ...(transforms[cmd.id] ?? {}), ...cmd.transform };
          break;
        case 'snapThread':
          threadSnaps[cmd.id] = { x: cmd.x, y: cmd.y };
          break;
        case 'goToScene':
          callbacks?.onGoToScene?.(cmd.scene);
          break;
        case 'fireCue':
          callbacks?.onFireCue?.(cmd.name, cmd.payload);
          break;
        case 'setParam':
          callbacks?.onSetParam?.(cmd.name, cmd.value);
          break;
        case 'setVariant':
          callbacks?.onSetVariant?.(cmd.name, cmd.active);
          break;
        case 'setHold':
          callbacks?.onSetHold?.(cmd.name, cmd.active);
          break;
      }
    }
  }

  return {
    setScene(book, sceneIndex) {
      baseActors = extractBaseActors(book, sceneIndex);
      baseById = new Map(baseActors.map((a) => [a.id, a]));
    },
    step(runner, dt, input, callbacks) {
      runner.setActorSnapshot?.(computeLiveRects(), transforms);
      const commands = runner.tick(dt, input);
      applyCommands(commands, callbacks);
      return commands;
    },
    applyCommands,
    applyToFrame(frame, compiledBook, entityIds) {
      const hasTransforms = Object.keys(transforms).length > 0;
      const hasSnaps = Object.keys(threadSnaps).length > 0;
      if (!hasTransforms && !hasSnaps) return frame;

      const xArr = frame.x;
      const yArr = frame.y;
      const entArr = entityIds ?? (frame as { entity?: Int32Array }).entity;
      const zArr = (frame as { z?: Float32Array }).z;
      const n = Number(frame.n ?? 0);
      if (!xArr || !yArr || !entArr || n <= 0) return frame;

      // Map numeric entityId -> actor transform delta (in particle-shapes normalized space, where
      // x, y are centered on 0 with [-0.5..0.5] or [0..1] depending on frame space; we derive delta
      // in [0..1] canvas coordinates which matches particle-shapes unit width/height!)
      const actorDeltaByNumId = new Map<
        number,
        { dx: number; dy: number; dz: number; scale: number; cx: number; cy: number }
      >();

      for (const [id, t] of Object.entries(transforms)) {
        const base = baseById.get(id);
        if (!base) continue;
        const numId = compiledBook.entityId(id);
        const dx = t.x !== undefined ? t.x - base.baseCx : 0;
        const dy = t.y !== undefined ? t.y - base.baseCy : 0;
        const dz = t.z ?? 0;
        const scale = t.scale !== undefined && t.scale > 0 ? t.scale : 1;
        actorDeltaByNumId.set(numId, {
          dx,
          dy,
          dz,
          scale,
          cx: base.baseCx,
          cy: base.baseCy,
        });
      }

      // Compute smooth weighted anchor deltas for any `Thread` entity following moved actors
      const threadWarpByNumId = new Map<
        number,
        { avgDx: number; avgDy: number; anchors: Array<{ bx: number; by: number; dx: number; dy: number }> }
      >();
      for (const actor of baseActors) {
        if (actor.follows.length === 0 && !threadSnaps[actor.id]) continue;
        const anchors: Array<{ bx: number; by: number; dx: number; dy: number }> = [];
        let sumDx = 0;
        let sumDy = 0;
        for (const targetId of actor.follows) {
          const targetBase = baseById.get(targetId);
          if (!targetBase) continue;
          const t = transforms[targetId];
          const dx = t?.x !== undefined ? t.x - targetBase.baseCx : 0;
          const dy = t?.y !== undefined ? t.y - targetBase.baseCy : 0;
          anchors.push({ bx: targetBase.baseCx, by: targetBase.baseCy, dx, dy });
          sumDx += dx;
          sumDy += dy;
        }
        const snap = threadSnaps[actor.id];
        if (snap) {
          const dx = snap.x - actor.baseCx;
          const dy = snap.y - actor.baseCy;
          anchors.push({ bx: actor.baseCx, by: actor.baseCy, dx, dy });
          sumDx += dx;
          sumDy += dy;
        }
        if (anchors.some((a) => Math.abs(a.dx) > 1e-6 || Math.abs(a.dy) > 1e-6)) {
          threadWarpByNumId.set(compiledBook.entityId(actor.id), {
            avgDx: sumDx / Math.max(1, anchors.length),
            avgDy: sumDy / Math.max(1, anchors.length),
            anchors,
          });
        }
      }

      if (actorDeltaByNumId.size === 0 && threadWarpByNumId.size === 0) return frame;

      const outX = new Float32Array(xArr);
      const outY = new Float32Array(yArr);
      const outZ = zArr ? new Float32Array(zArr) : undefined;

      for (let i = 0; i < n; i += 1) {
        const eid = entArr[i];
        const delta = actorDeltaByNumId.get(eid);
        if (delta) {
          const lx = outX[i] - delta.cx;
          const ly = outY[i] - delta.cy;
          outX[i] = delta.cx + lx * delta.scale + delta.dx;
          outY[i] = delta.cy + ly * delta.scale + delta.dy;
          if (outZ && delta.dz !== 0) {
            outZ[i] += delta.dz;
          }
          continue;
        }
        const warp = threadWarpByNumId.get(eid);
        if (warp) {
          // Inverse-distance weighted smooth tether so thread endpoints track moved orbs seamlessly
          let wSum = 0;
          let wx = 0;
          let wy = 0;
          for (const a of warp.anchors) {
            const distSq = (outX[i] - a.bx) ** 2 + (outY[i] - a.by) ** 2 + 0.0025;
            const w = 1 / distSq;
            wSum += w;
            wx += a.dx * w;
            wy += a.dy * w;
          }
          if (wSum > 0) {
            outX[i] += wx / wSum;
            outY[i] += wy / wSum;
          } else {
            outX[i] += warp.avgDx;
            outY[i] += warp.avgDy;
          }
        }
      }

      return {
        ...frame,
        x: outX,
        y: outY,
        ...(outZ ? { z: outZ } : {}),
      };
    },
    getActorRects: computeLiveRects,
    getActorTransforms() {
      const copy: Record<string, BridgeActorTransform> = {};
      for (const [k, v] of Object.entries(transforms)) {
        copy[k] = { ...v };
      }
      return copy;
    },
    reset() {
      for (const k of Object.keys(transforms)) delete transforms[k];
      for (const k of Object.keys(threadSnaps)) delete threadSnaps[k];
    },
  };
}
