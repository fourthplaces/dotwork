// Sandboxed zero-DOM runner for portable ES2020 `behavior.js` scripts.
// Mirrors the exact same `onTick(world, input, dt)` / `onEvent(world, event, payload)`
// contract executed inside Apple's `JavaScriptCore` (`JSContext`) on iOS Metal.

import type {
  ActorHitRect,
  ActorTransform,
  BehaviorCommand,
  BehaviorInput,
  BehaviorRunner,
  BehaviorWorld,
} from './types.ts';

interface PortableBehaviorExports {
  onTick?: (world: BehaviorWorld, input: BehaviorInput, dt: number) => void;
  onEvent?: (world: BehaviorWorld, event: string, payload?: Record<string, unknown>) => void;
  default?: {
    onTick?: (world: BehaviorWorld, input: BehaviorInput, dt: number) => void;
    onEvent?: (world: BehaviorWorld, event: string, payload?: Record<string, unknown>) => void;
  };
}

/**
 * Evaluate a bundled portable `behavior.js` string (`var __dotworkBehavior = ...`) inside a
 * zero-DOM function scope where browser/host globals (`window`, `document`, `fetch`, etc.)
 * are shadowed to `undefined`.
 *
 * Security note: lexical shadowing enforces zero-DOM portability across web and iOS JSC,
 * NOT a hostile-code sandbox in the host JS realm (an untrusted script can still reach
 * host intrinsics via prototype chains). Callers MUST gate untrusted `.dotwork` bundles
 * behind an explicit `ScriptTrustPolicy` (refused by default in `@dotwork/player`) before
 * invoking `createBehaviorRunner`.
 */
export function createBehaviorRunner(behaviorJs: string): BehaviorRunner {
  let exportsObj: PortableBehaviorExports | null = null;
  let errorText: string | null = null;
  let paramSnapshot: Record<string, number | string | boolean> = {};
  let actorSnapshot: ActorHitRect[] = [];
  let actorTransforms: Record<string, ActorTransform> = {};
  let disposed = false;

  try {
    // Shadow DOM/network/host globals so portable scripts remain strictly zero-DOM on web AND iOS JSC
    const shadowedGlobals = [
      'window',
      'document',
      'fetch',
      'XMLHttpRequest',
      'WebSocket',
      'localStorage',
      'sessionStorage',
      'indexedDB',
      'caches',
      'navigator',
      'location',
      'parent',
      'top',
      'opener',
      'frames',
      'importScripts',
      'Worker',
      'SharedWorker',
      'ServiceWorker',
      'Function',
      'globalThis',
      'self',
      'process',
      'require',
    ] as const;
    const factory = new Function(
      ...shadowedGlobals,
      `"use strict";\n${behaviorJs}\nreturn typeof __dotworkBehavior !== "undefined" ? __dotworkBehavior : null;`,
    );
    const result = factory(
      ...shadowedGlobals.map(() => undefined),
    ) as PortableBehaviorExports | null;
    exportsObj = result?.onTick || result?.onEvent ? result : (result?.default ?? result);
  } catch (err) {
    errorText = err instanceof Error ? err.message : String(err);
  }

  const makeWorld = (out: BehaviorCommand[]): BehaviorWorld => ({
    setParam: (name, value) => {
      paramSnapshot[name] = value;
      out.push({ kind: 'setParam', name, value });
    },
    setVariant: (name, active) => {
      out.push({ kind: 'setVariant', name, active });
    },
    setHold: (name, active) => {
      out.push({ kind: 'setHold', name, active });
    },
    fireCue: (name, payload) => {
      out.push({ kind: 'fireCue', name, payload });
    },
    snapThread: (id, x, y) => {
      out.push({ kind: 'snapThread', id, x, y });
    },
    goToScene: (scene) => {
      out.push({ kind: 'goToScene', scene });
    },
    getParam: (name) => paramSnapshot[name],
    setActorTransform: (id, transform) => {
      const merged: ActorTransform = { ...(actorTransforms[id] ?? {}), ...transform };
      actorTransforms[id] = merged;
      out.push({ kind: 'setActorTransform', id, transform: { ...merged } });
    },
    getActorTransform: (id) => (actorTransforms[id] ? { ...actorTransforms[id] } : undefined),
    hitTest: (x, y) => {
      // Iterate in reverse paint order so topmost actor wins
      for (let i = actorSnapshot.length - 1; i >= 0; i -= 1) {
        const r = actorSnapshot[i];
        if (x >= r.x && x <= r.x + r.width && y >= r.y && y <= r.y + r.height) {
          return r.id;
        }
      }
      return null;
    },
    listActors: () => actorSnapshot.map((r) => ({ ...r })),
  });

  return {
    tick(dt, input) {
      if (disposed || errorText || !exportsObj?.onTick) return [];
      const commands: BehaviorCommand[] = [];
      try {
        exportsObj.onTick(makeWorld(commands), input, dt);
      } catch (err) {
        errorText = err instanceof Error ? err.message : String(err);
      }
      return commands;
    },
    dispatchEvent(event, payload) {
      if (disposed || errorText || !exportsObj?.onEvent) return [];
      const commands: BehaviorCommand[] = [];
      try {
        exportsObj.onEvent(makeWorld(commands), event, payload);
      } catch (err) {
        errorText = err instanceof Error ? err.message : String(err);
      }
      return commands;
    },
    setParamSnapshot(params) {
      paramSnapshot = { ...params };
    },
    setActorSnapshot(actors, transforms) {
      actorSnapshot = actors.map((r) => ({ ...r }));
      if (transforms) {
        actorTransforms = {};
        for (const [k, v] of Object.entries(transforms)) {
          actorTransforms[k] = { ...v };
        }
      }
    },
    lastError: () => errorText,
    dispose() {
      disposed = true;
      exportsObj = null;
    },
  };
}
