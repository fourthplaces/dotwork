import path from 'node:path';
import type {
  DraftOverlayController,
  MountRefIdentity,
  OverlayUpdateEvent,
} from '@dotwork/bundler-core';
import type { PcDepGraph } from './depGraph.ts';
import type { ViteDevServerLike, ViteModuleNodeLike } from './index.ts';
import {
  hashText,
  realpathSafe,
  resolveMountIdentity,
  VIRTUAL_PC_CSS_SUFFIX,
} from './moduleCompiler.ts';

export interface ServedJsEntry {
  hash: string;
  cssImportPath: string;
  isDirectPc: boolean;
  mountIdentity: MountRefIdentity;
  resolvedRef: string;
}

export interface HmrRouterHandle {
  enqueueSurgicalHmr(server: ViteDevServerLike, ev: OverlayUpdateEvent): Promise<void>;
}

function isCssLikeModule(mod: ViteModuleNodeLike): boolean {
  if (mod.type === 'css') return true;
  if (mod.url.includes('dotwork-pc.css')) return true;
  const cleanUrl = mod.url.split('?')[0] ?? '';
  return cleanUrl.endsWith('.css');
}

function collectModulesForAbsPaths(
  server: ViteDevServerLike,
  absPaths: string[],
): Set<ViteModuleNodeLike> {
  const result = new Set<ViteModuleNodeLike>();
  const canonTargets = new Set<string>();
  for (const p of absPaths) {
    const resolved = path.resolve(p);
    const canon = realpathSafe(resolved);
    canonTargets.add(resolved);
    canonTargets.add(canon);
    for (const candidate of [resolved, canon]) {
      const mods = server.moduleGraph.getModulesByFile(candidate);
      if (mods) {
        for (const m of mods) result.add(m);
      }
      const byId = server.moduleGraph.getModuleById(candidate);
      if (byId) result.add(byId);
    }
  }
  const idMap = server.moduleGraph.idToModuleMap;
  if (idMap) {
    for (const [id, mod] of idMap.entries()) {
      const cleanId = id.split('?')[0] ?? '';
      const cleanCanon = cleanId ? realpathSafe(cleanId) : '';
      const fileCanon = mod.file ? realpathSafe(mod.file) : '';
      if (
        (cleanId && canonTargets.has(cleanId)) ||
        (cleanCanon && canonTargets.has(cleanCanon)) ||
        (mod.file && canonTargets.has(mod.file)) ||
        (fileCanon && canonTargets.has(fileCanon))
      ) {
        result.add(mod);
      }
    }
  }
  return result;
}

/**
 * 4-identity-aware coalescing HMR router (Contract 5.2, Gates A21 & A22).
 *
 * Propagates `MountRefIdentity` (`'implicit-default' | 'explicit-main' | 'explicit-default-take' |
 * 'foreign-take'`) and `resolvedRef` so:
 * - Simultaneous implicit-default and explicit-default-take modules stay independent in disk mode.
 * - Transitive `.pc` dependency expansion is scoped strictly to `(resolvedRef, pcRel)`.
 */
export function createHmrRouter(params: {
  hmrProducerEpoch: string;
  getRootDir: () => string;
  getOverlay: () => DraftOverlayController | null;
  lastServedJs: Map<string, ServedJsEntry>;
  depGraph: PcDepGraph;
}): HmrRouterHandle {
  const { hmrProducerEpoch, getRootDir, getOverlay, lastServedJs, depGraph } = params;
  let hmrGeneration = 0;
  let lastHmrTimestamp = 0;
  let hmrDraining = false;
  let hmrDrainPromise: Promise<void> | null = null;
  type PendingHmrBatch = {
    server: ViteDevServerLike;
    ev: OverlayUpdateEvent;
    changedPaths: Set<string>;
    generation: number;
  };
  const pendingHmrByRef = new Map<string, PendingHmrBatch>();
  const latestGenByRef = new Map<string, number>();

  const pushSurgicalHmr = async (
    server: ViteDevServerLike,
    ev: OverlayUpdateEvent,
    myGen: number,
    refBucket: string,
  ): Promise<boolean> => {
    const overlay = getOverlay();
    if (!overlay || myGen !== (latestGenByRef.get(refBucket) ?? hmrGeneration)) return false;
    const isOverrideRefEvent = Boolean(ev.refName && ev.refName !== overlay.refName);
    const resolvedRef =
      ev.resolvedRef ??
      (isOverrideRefEvent ? ev.refName! : overlay.effectiveRefName());
    const timestamp = Math.max(Date.now(), lastHmrTimestamp + 1);
    lastHmrTimestamp = timestamp;
    const updates: Array<{
      type: 'js-update' | 'css-update';
      path: string;
      acceptedPath: string;
      timestamp: number;
    }> = [];
    const seenUpdates = new Set<string>();
    const invalidatedModules = new Set<ViteModuleNodeLike>();
    let needFullReload = false;

    const addUpdate = (type: 'js-update' | 'css-update', modUrl: string, acceptedUrl: string) => {
      const key = `${type}|${modUrl}|${acceptedUrl}`;
      if (seenUpdates.has(key)) return;
      seenUpdates.add(key);
      updates.push({
        type,
        path: modUrl,
        acceptedPath: acceptedUrl,
        timestamp,
      });
    };

    const propagateHmr = (
      mod: ViteModuleNodeLike,
      traversed: Set<ViteModuleNodeLike>,
    ): boolean => {
      if (traversed.has(mod)) return false;
      traversed.add(mod);
      server.moduleGraph.invalidateModule(mod, invalidatedModules, timestamp, true);

      if (mod.isSelfAccepting === true) {
        addUpdate(mod.type === 'css' ? 'css-update' : 'js-update', mod.url, mod.url);
        return false;
      }
      if (mod.isSelfAccepting === undefined && isCssLikeModule(mod)) {
        addUpdate(mod.type === 'css' ? 'css-update' : 'js-update', mod.url, mod.url);
        return false;
      }
      if (mod.importers.size === 0) {
        return true;
      }
      for (const importer of mod.importers) {
        if (importer.acceptedHmrDeps?.has(mod)) {
          addUpdate(importer.type === 'css' ? 'css-update' : 'js-update', importer.url, mod.url);
          continue;
        }
        if (propagateHmr(importer, traversed)) {
          return true;
        }
      }
      return false;
    };

    const changedPcRels = new Set<string>();
    const changedHostPaths: string[] = [];
    for (const wsPath of ev.changedPaths) {
      if (wsPath.startsWith('pc/')) {
        changedPcRels.add(wsPath.slice(3));
      } else {
        changedHostPaths.push(wsPath);
      }
    }
    const allAffectedPcRels = depGraph.expandTransitiveDependents(resolvedRef, changedPcRels);
    // P1-5 (Gate A21): In global `disk` mode (`resolvedRef === 'main'`), pinned `?take=<defaultRef>`
    // modules still depend on `overlay.refName`'s dependency graph! Expand both graphs cleanly so
    // pinned Take modules NEVER miss transitive dependency updates in disk mode.
    if (!isOverrideRefEvent && overlay.refName && overlay.refName !== resolvedRef) {
      for (const rel of depGraph.expandTransitiveDependents(overlay.refName, changedPcRels)) {
        allAffectedPcRels.add(rel);
      }
    }
    if (ev.kind === 'draft_discarded' && ev.refName) depGraph.clearRef(ev.refName);

    for (const rel of allAffectedPcRels) {
      const candidatePcAbs = overlay.resolvePcAbsPaths(rel);
      const targetPcDirs = overlay.pcDirs;
      for (let dirIdx = 0; dirIdx < candidatePcAbs.length; dirIdx++) {
        const pcAbs = candidatePcAbs[dirIdx]!;
        const pcBaseDir = targetPcDirs[dirIdx] ?? overlay.pcDir;
        const matchedMods = new Set<ViteModuleNodeLike>();
        if (isOverrideRefEvent && ev.refName) {
          const wantedTake = ev.refName;
          const targetBaseSet = new Set([
            pcAbs,
            `${pcAbs}.tsx`,
            `${pcAbs}.css`,
            realpathSafe(pcAbs),
            `${realpathSafe(pcAbs)}.tsx`,
            `${realpathSafe(pcAbs)}.css`,
          ]);
          for (const mod of server.moduleGraph.idToModuleMap?.values() ?? []) {
            const rawId = mod.id ?? '';
            const [cleanModId, rawQuery = ''] = rawId.split('?');
            if (!cleanModId || !rawQuery) continue;
            if (!targetBaseSet.has(cleanModId) && !targetBaseSet.has(realpathSafe(cleanModId))) {
              continue;
            }
            const modTake = new URLSearchParams(rawQuery).get('take')?.trim();
            if (modTake === wantedTake) {
              matchedMods.add(mod);
            }
          }
        } else {
          const rawMatched = collectModulesForAbsPaths(server, [
            pcAbs,
            `${pcAbs}.tsx`,
            `${pcAbs}.css`,
            `${pcAbs}${VIRTUAL_PC_CSS_SUFFIX}`,
          ]);
          const directCssById = server.moduleGraph.getModuleById(`${pcAbs}${VIRTUAL_PC_CSS_SUFFIX}`);
          if (directCssById) rawMatched.add(directCssById);
          for (const mod of rawMatched) {
            const rawQuery = (mod.id ?? '').split('?')[1] ?? '';
            const modTake = rawQuery ? new URLSearchParams(rawQuery).get('take')?.trim() : undefined;
            const modIdentity = resolveMountIdentity(modTake, overlay.refName);
            // When global compare mode is toggled (`compare_toggled`), ONLY invalidate
            // `'implicit-default'` modules — explicit `?take=<defaultRef>` modules stay pinned to
            // the Take and are unaffected by toggling global compare mode to disk!
            if (ev.kind === 'compare_toggled') {
              if (modIdentity === 'implicit-default') {
                matchedMods.add(mod);
              }
            } else if (
              modIdentity === 'implicit-default' ||
              modIdentity === 'explicit-default-take'
            ) {
              matchedMods.add(mod);
            }
          }
        }
        if (matchedMods.size === 0) continue;

        const cssMods: ViteModuleNodeLike[] = [];
        const jsMods: ViteModuleNodeLike[] = [];
        for (const m of matchedMods) {
          if (isCssLikeModule(m)) cssMods.push(m);
          else jsMods.push(m);
        }

        // P1-5 (Gate A21): Evaluate JS-unchanged optimization strictly PER mount identity!
        // When `explicit-default-take` (`?take=<defaultRef>`) and `implicit-default` are mounted
        // simultaneously in global `disk` mode, checking only `implicit-default`'s hash against
        // `main` would wrongly skip JS HMR for the pinned `explicit-default-take` module!
        const checkJsChangedForIdentity = async (
          identity: MountRefIdentity,
          targetRefOverride?: string,
        ): Promise<boolean> => {
          const prev = !isOverrideRefEvent
            ? (lastServedJs.get(`${identity}|${pcBaseDir}|${rel}`) ??
              (identity === 'implicit-default'
                ? (lastServedJs.get(`${pcBaseDir}|${rel}`) ?? lastServedJs.get(rel))
                : undefined))
            : undefined;
          if (!prev) return true;
          try {
            const recompiled = await overlay.compilePc(
              rel,
              prev.cssImportPath,
              true,
              targetRefOverride,
            );
            if (myGen !== (latestGenByRef.get(refBucket) ?? hmrGeneration)) return false;
            if (recompiled.ok) {
              const nextCode = prev.isDirectPc
                ? (recompiled.js ?? recompiled.tsx ?? '')
                : (recompiled.tsx ?? '');
              if (hashText(nextCode) === prev.hash) {
                return false;
              }
            }
          } catch {
            if (myGen !== (latestGenByRef.get(refBucket) ?? hmrGeneration)) return false;
            return true;
          }
          return true;
        };

        const jsModsByIdentity = new Map<MountRefIdentity, ViteModuleNodeLike[]>();
        for (const jsMod of jsMods) {
          const rawQuery = (jsMod.id ?? '').split('?')[1] ?? '';
          const modTake = rawQuery ? new URLSearchParams(rawQuery).get('take')?.trim() : undefined;
          const modIdentity = resolveMountIdentity(modTake, overlay.refName);
          const bucket = jsModsByIdentity.get(modIdentity) ?? [];
          bucket.push(jsMod);
          jsModsByIdentity.set(modIdentity, bucket);
        }

        const identityJsChanged = new Map<MountRefIdentity, boolean>();
        for (const identity of jsModsByIdentity.keys()) {
          const targetOverride =
            identity === 'explicit-default-take'
              ? overlay.refName
              : identity === 'explicit-main'
                ? 'main'
                : undefined;
          const changed = await checkJsChangedForIdentity(identity, targetOverride);
          if (myGen !== (latestGenByRef.get(refBucket) ?? hmrGeneration)) return false;
          identityJsChanged.set(identity, changed);
        }

        for (const cssMod of cssMods) {
          server.moduleGraph.invalidateModule(cssMod, invalidatedModules, timestamp, true);
          addUpdate(cssMod.type === 'css' ? 'css-update' : 'js-update', cssMod.url, cssMod.url);
        }

        for (const [identity, mods] of jsModsByIdentity.entries()) {
          if (identityJsChanged.get(identity) !== false) {
            for (const jsMod of mods) {
              if (propagateHmr(jsMod, new Set())) {
                needFullReload = true;
              }
            }
          }
        }
      }
    }

    if (!isOverrideRefEvent) {
      const diskPathByWsPath = new Map<string, string>();
      for (const item of overlay.getManifest()?.changedPaths ?? []) {
        if (typeof item.diskPath === 'string' && item.diskPath.trim().length > 0) {
          diskPathByWsPath.set(item.path, item.diskPath);
        }
      }
      const rootDir = getRootDir();
      for (const wsPath of changedHostPaths) {
        const authoritativeDisk = diskPathByWsPath.get(wsPath);
        const stripped = wsPath.startsWith('code/') ? wsPath.slice(5) : wsPath;
        const candidates = authoritativeDisk
          ? [authoritativeDisk]
          : [
              path.join(overlay.daemon.projectRoot, wsPath),
              path.join(overlay.daemon.projectRoot, stripped),
              path.join(rootDir, stripped),
            ];
        const hostMods = collectModulesForAbsPaths(server, candidates);
        for (const m of hostMods) {
          if (propagateHmr(m, new Set())) {
            needFullReload = true;
          }
        }
      }
    }

    if (myGen !== (latestGenByRef.get(refBucket) ?? hmrGeneration)) return false;
    const hasHotModuleUpdates = updates.length > 0 && !needFullReload;
    if (!isOverrideRefEvent && hasHotModuleUpdates) {
      const expectedUpdates = updates.map((u) => ({
        type: u.type,
        path: u.path,
        acceptedPath: u.acceptedPath,
        timestamp: u.timestamp,
      }));
      server.ws.send({
        type: 'custom',
        event: 'dotwork:hmr-settled',
        data: {
          kind: ev.kind,
          treeSha256: ev.treeSha256,
          mode: ev.mode,
          changedPaths: ev.changedPaths,
          liveCssPatch: ev.liveCssPatch,
          sessionId: ev.sessionId ?? overlay.daemon.sessionId,
          refName: ev.refName ?? overlay.refName,
          resolvedRef,
          epoch: hmrProducerEpoch,
          generation: myGen,
          awaitsBrowserApply: true,
          expectedUpdates,
        },
      });
    }
    if (needFullReload) {
      if (!isOverrideRefEvent) {
        server.ws.send({
          type: 'custom',
          event: 'dotwork:hmr-full-reload',
          data: {
            kind: ev.kind,
            treeSha256: ev.treeSha256,
            mode: ev.mode,
            changedPaths: ev.changedPaths,
            sessionId: ev.sessionId ?? overlay.daemon.sessionId,
            refName: ev.refName ?? overlay.refName,
            resolvedRef,
            epoch: hmrProducerEpoch,
            generation: myGen,
          },
        });
      }
      server.ws.send({ type: 'full-reload', path: '*' });
    } else if (updates.length > 0) {
      server.ws.send({ type: 'update', updates });
    } else if (!isOverrideRefEvent) {
      server.ws.send({
        type: 'custom',
        event: 'dotwork:hmr-settled',
        data: {
          kind: ev.kind,
          treeSha256: ev.treeSha256,
          mode: ev.mode,
          changedPaths: ev.changedPaths,
          liveCssPatch: ev.liveCssPatch,
          sessionId: ev.sessionId ?? overlay.daemon.sessionId,
          refName: ev.refName ?? overlay.refName,
          resolvedRef,
          epoch: hmrProducerEpoch,
          generation: myGen,
          awaitsBrowserApply: false,
        },
      });
    }
    return true;
  };

  const enqueueSurgicalHmr = (
    server: ViteDevServerLike,
    ev: OverlayUpdateEvent,
  ): Promise<void> => {
    const overlay = getOverlay();
    const refBucket = ev.refName ?? overlay?.refName ?? 'default';
    const gen = ++hmrGeneration;
    latestGenByRef.set(refBucket, gen);
    const existing = pendingHmrByRef.get(refBucket);
    if (existing) {
      for (const p of ev.changedPaths) {
        existing.changedPaths.add(p);
      }
      existing.server = server;
      const kind = ev.kind === 'compare_toggled' && existing.ev.kind !== 'compare_toggled' ? existing.ev.kind : ev.kind;
      existing.ev = { ...ev, kind, changedPaths: Array.from(existing.changedPaths) };
      existing.generation = gen;
    } else {
      const paths = new Set(ev.changedPaths);
      pendingHmrByRef.set(refBucket, {
        server,
        ev: { ...ev, changedPaths: Array.from(paths) },
        changedPaths: paths,
        generation: gen,
      });
    }
    if (hmrDraining) {
      return hmrDrainPromise ?? Promise.resolve();
    }
    hmrDraining = true;
    hmrDrainPromise = (async () => {
      try {
        while (pendingHmrByRef.size > 0) {
          const nextEntry = pendingHmrByRef.entries().next().value as
            | [string, PendingHmrBatch]
            | undefined;
          if (!nextEntry) break;
          const [bucket, batch] = nextEntry;
          pendingHmrByRef.delete(bucket);
          const completed = await pushSurgicalHmr(
            batch.server,
            batch.ev,
            batch.generation,
            bucket,
          );
          const nextPending = pendingHmrByRef.get(bucket);
          if (!completed && nextPending) {
            for (const p of batch.changedPaths) {
              nextPending.changedPaths.add(p);
            }
            nextPending.ev = {
              ...nextPending.ev,
              changedPaths: Array.from(nextPending.changedPaths),
            };
          }
        }
      } finally {
        hmrDraining = false;
      }
    })();
    return hmrDrainPromise;
  };

  return { enqueueSurgicalHmr };
}
