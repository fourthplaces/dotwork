import {
  defineDraftOverlayPure,
  type DraftOverlayFlowData,
  type OverrideAcceptedEntry,
  type OverrideCacheEntry,
  type OverrideSubEntry,
} from './draftOverlay.gen.ts';

const MAX_OVERRIDE_CACHE_SIZE = 32;
const MAX_OVERRIDE_SUBS_SIZE = 512;

// C9 (`P2-05`): Use prototype-safe own-property accessors and null-prototype dictionaries so
// valid ref names like `constructor`, `toString`, or `__proto__` NEVER collide with `Object.prototype`!
function hasOwn<T>(rec: Readonly<Record<string, T>>, key: string): boolean {
  return Object.prototype.hasOwnProperty.call(rec, key);
}

function getOwn<T>(rec: Readonly<Record<string, T>>, key: string): T | undefined {
  return hasOwn(rec, key) ? rec[key] : undefined;
}

function copyRecord<T>(rec: Readonly<Record<string, T>>): Record<string, T> {
  return Object.assign(Object.create(null), rec) as Record<string, T>;
}

function emptyRecord<T>(): Record<string, T> {
  return Object.create(null) as Record<string, T>;
}

function releaseIdleRetired(data: DraftOverlayFlowData, refName: string): void {
  const inFlight = getOwn(data.overrideInFlight, refName) ?? 0;
  if (inFlight > 0) return;

  if (hasOwn(data.overrideInFlight, refName)) {
    const nextInFlight = copyRecord(data.overrideInFlight);
    delete nextInFlight[refName];
    data.overrideInFlight = nextInFlight;
  }

  const inCache = hasOwn(data.overrideCache, refName);
  const isSub = hasOwn(data.overrideSubs, refName);

  if (!inCache && hasOwn(data.overrideLastAccepted, refName)) {
    const nextAcc = copyRecord(data.overrideLastAccepted);
    delete nextAcc[refName];
    data.overrideLastAccepted = nextAcc;
  }

  if (!isSub && !inCache) {
    if (hasOwn(data.overrideReqSeq, refName)) {
      const nextReq = copyRecord(data.overrideReqSeq);
      delete nextReq[refName];
      data.overrideReqSeq = nextReq;
    }
    if (hasOwn(data.overrideAppliedSeq, refName)) {
      const nextApp = copyRecord(data.overrideAppliedSeq);
      delete nextApp[refName];
      data.overrideAppliedSeq = nextApp;
    }
  }
}

function evictIdleOverrideSubsToTarget(
  data: DraftOverlayFlowData,
  targetMax: number,
  keepRef?: string,
): void {
  const keys = Object.keys(data.overrideSubs);
  if (keys.length <= targetMax) return;
  const nextSubs = copyRecord(data.overrideSubs);
  let count = keys.length;
  const evictedIdle: string[] = [];
  for (const k of keys) {
    if (count <= targetMax) break;
    if (keepRef && k === keepRef) continue;
    if ((getOwn(data.overrideInFlight, k) ?? 0) > 0) continue;
    delete nextSubs[k];
    evictedIdle.push(k);
    count -= 1;
  }
  if (evictedIdle.length === 0) return;
  data.overrideSubs = nextSubs;
  for (const evicted of evictedIdle) {
    if (hasOwn(data.overrideCache, evicted)) {
      const nextCache = copyRecord(data.overrideCache);
      delete nextCache[evicted];
      data.overrideCache = nextCache;
      data.overrideCacheOrder = data.overrideCacheOrder.filter((k) => k !== evicted);
    }
    if (hasOwn(data.overrideLastAccepted, evicted)) {
      const nextAcc = copyRecord(data.overrideLastAccepted);
      delete nextAcc[evicted];
      data.overrideLastAccepted = nextAcc;
    }
    releaseIdleRetired(data, evicted);
  }
}

function setCacheEntry(
  data: DraftOverlayFlowData,
  refName: string,
  entry: OverrideCacheEntry,
): void {
  const nextCache = copyRecord(data.overrideCache);
  const nextOrder = data.overrideCacheOrder.filter((k) => hasOwn(nextCache, k));

  if (!hasOwn(nextCache, refName)) {
    while (nextOrder.length >= MAX_OVERRIDE_CACHE_SIZE) {
      const oldest = nextOrder.shift();
      if (oldest === undefined) break;
      delete nextCache[oldest];
      if ((getOwn(data.overrideInFlight, oldest) ?? 0) === 0 && hasOwn(data.overrideLastAccepted, oldest)) {
        const nextAcc = copyRecord(data.overrideLastAccepted);
        delete nextAcc[oldest];
        data.overrideLastAccepted = nextAcc;
      }
      if (
        (getOwn(data.overrideInFlight, oldest) ?? 0) === 0 &&
        !hasOwn(data.overrideSubs, oldest)
      ) {
        if (hasOwn(data.overrideReqSeq, oldest)) {
          const nextReq = copyRecord(data.overrideReqSeq);
          delete nextReq[oldest];
          data.overrideReqSeq = nextReq;
        }
        if (hasOwn(data.overrideAppliedSeq, oldest)) {
          const nextApp = copyRecord(data.overrideAppliedSeq);
          delete nextApp[oldest];
          data.overrideAppliedSeq = nextApp;
        }
      }
    }
    nextOrder.push(refName);
  } else {
    // C6 (`P2-01`): True LRU — promote refreshed existing entries to the most-recently-used tail!
    const existingIdx = nextOrder.indexOf(refName);
    if (existingIdx >= 0) {
      nextOrder.splice(existingIdx, 1);
    }
    nextOrder.push(refName);
  }
  nextCache[refName] = entry;
  data.overrideCache = nextCache;
  data.overrideCacheOrder = nextOrder;
}

export const draftOverlayPure = defineDraftOverlayPure({
  flow: {
    ready: {
      setMode(_st, ev, data) {
        data.mode = ev.mode;
      },

      markWatchingExplicitMain(_st, _ev, data) {
        if (!data.watchingExplicitMain || data.explicitMainGen === 0) {
          data.watchingExplicitMain = true;
          data.explicitMainGen = data.nextSubGen;
          data.nextSubGen += 1;
        }
      },

      beginMainFetch(_st, _ev, data) {
        data.manifestReqSeq += 1;
      },

      commitMainManifest(_st, ev, data) {
        if (
          ev.seq > 0 &&
          ev.seq <= data.manifestReqSeq &&
          ev.seq >= data.appliedManifestReqSeq
        ) {
          data.appliedManifestReqSeq = ev.seq;
          data.manifest = ev.manifest;
        }
      },

      subscribeOverride(_st, ev, data) {
        const refName = ev.refName.trim();
        if (!refName || refName === 'main') return;
        const existing = getOwn(data.overrideSubs, refName);
        if (!existing && Object.keys(data.overrideSubs).length >= MAX_OVERRIDE_SUBS_SIZE) {
          // C9 (`P2-04`): Enforce `MAX_OVERRIDE_SUBS_SIZE` UNCONDITIONALLY — make room from idle
          // LRU entries first, and if all 512 slots are simultaneously in-flight, refuse to
          // exceed the hard bound instead of transiently growing past 512!
          evictIdleOverrideSubsToTarget(data, MAX_OVERRIDE_SUBS_SIZE - 1, refName);
          if (Object.keys(data.overrideSubs).length >= MAX_OVERRIDE_SUBS_SIZE) {
            return;
          }
        }
        const nextSubs = copyRecord(data.overrideSubs);
        const gen = existing ? existing.gen : data.nextSubGen;
        if (!existing) {
          data.nextSubGen += 1;
        } else {
          // C6 (`P2-02`): True read-promoting LRU on `overrideSubs` — delete & re-insert at MRU tail!
          delete nextSubs[refName];
        }
        const entry: OverrideSubEntry = {
          gen,
          knownPaths:
            ev.knownPaths.length > 0 ? [...ev.knownPaths] : (existing?.knownPaths ?? []),
          lastTreeSha:
            ev.treeSha256.length > 0 ? ev.treeSha256 : (existing?.lastTreeSha ?? ''),
        };
        nextSubs[refName] = entry;
        // C6 (`P2-02`): Also promote cached entry in `overrideCacheOrder` on read/touch!
        if (hasOwn(data.overrideCache, refName)) {
          const nextOrder = data.overrideCacheOrder.filter((k) => k !== refName);
          nextOrder.push(refName);
          data.overrideCacheOrder = nextOrder;
        }
        data.overrideSubs = nextSubs;
      },

      beginOverrideOp(_st, ev, data) {
        const refName = ev.refName.trim();
        if (!refName || refName === 'main') return;
        if (ev.bumpReqSeq) {
          const nextReq = copyRecord(data.overrideReqSeq);
          nextReq[refName] = (getOwn(nextReq, refName) ?? 0) + 1;
          data.overrideReqSeq = nextReq;
        }
        const nextInFlight = copyRecord(data.overrideInFlight);
        nextInFlight[refName] = (getOwn(nextInFlight, refName) ?? 0) + 1;
        data.overrideInFlight = nextInFlight;
      },

      endOverrideOp(_st, ev, data) {
        const refName = ev.refName.trim();
        if (!refName) return;
        const cur = getOwn(data.overrideInFlight, refName) ?? 0;
        const remaining = Math.max(0, cur - 1);
        const nextInFlight = copyRecord(data.overrideInFlight);
        if (remaining === 0) {
          delete nextInFlight[refName];
        } else {
          nextInFlight[refName] = remaining;
        }
        data.overrideInFlight = nextInFlight;
        if (remaining === 0) {
          releaseIdleRetired(data, refName);
          evictIdleOverrideSubsToTarget(data, MAX_OVERRIDE_SUBS_SIZE);
        }
      },

      commitOverrideManifest(_st, ev, data) {
        const refName = ev.refName.trim();
        if (!refName || refName === 'main') return;
        const sub = getOwn(data.overrideSubs, refName);
        if (!sub || ev.startGen === 0 || sub.gen !== ev.startGen) {
          return;
        }
        const issuedSeq = getOwn(data.overrideReqSeq, refName) ?? 0;
        const appliedSeq = getOwn(data.overrideAppliedSeq, refName) ?? 0;
        if (ev.seq <= 0 || ev.seq > issuedSeq || ev.seq < appliedSeq) {
          return;
        }
        const nextApp = copyRecord(data.overrideAppliedSeq);
        nextApp[refName] = ev.seq;
        data.overrideAppliedSeq = nextApp;

        setCacheEntry(data, refName, {
          manifest: ev.manifest,
          treeSha256: ev.treeSha256,
          changedPaths: [...ev.changedPaths],
          hasDraft: ev.hasDraft,
        });

        const nextAcc = copyRecord(data.overrideLastAccepted);
        const acc: OverrideAcceptedEntry = {
          manifest: ev.manifest,
          treeSha256: ev.treeSha256,
          changedPaths: [...ev.changedPaths],
        };
        nextAcc[refName] = acc;
        data.overrideLastAccepted = nextAcc;

        const nextSubs = copyRecord(data.overrideSubs);
        nextSubs[refName] = {
          gen: sub.gen,
          knownPaths: [...ev.knownPaths],
          lastTreeSha: ev.treeSha256,
        };
        data.overrideSubs = nextSubs;
      },

      fallbackCacheOverride(_st, ev, data) {
        const refName = ev.refName.trim();
        if (!refName || refName === 'main') return;
        const sub = getOwn(data.overrideSubs, refName);
        if (!sub || ev.startGen === 0 || sub.gen !== ev.startGen) {
          return;
        }
        const appliedSeq = getOwn(data.overrideAppliedSeq, refName) ?? 0;
        if (appliedSeq > ev.fallbackSeq) {
          return;
        }
        setCacheEntry(data, refName, {
          manifest: null,
          treeSha256: ev.treeSha256,
          changedPaths: [...ev.changedPaths],
          hasDraft: ev.hasDraft,
        });
      },

      unsubscribeOverride(_st, ev, data) {
        const refName = ev.refName.trim();
        if (!refName) return;
        if (hasOwn(data.overrideSubs, refName)) {
          const nextSubs = copyRecord(data.overrideSubs);
          delete nextSubs[refName];
          data.overrideSubs = nextSubs;
        }
        if (hasOwn(data.overrideCache, refName)) {
          const nextCache = copyRecord(data.overrideCache);
          delete nextCache[refName];
          data.overrideCache = nextCache;
          data.overrideCacheOrder = data.overrideCacheOrder.filter((k) => k !== refName);
        }
        if (hasOwn(data.overrideLastAccepted, refName)) {
          const nextAcc = copyRecord(data.overrideLastAccepted);
          delete nextAcc[refName];
          data.overrideLastAccepted = nextAcc;
        }
        releaseIdleRetired(data, refName);
      },

      clearOverrideSubscriptions(_st, _ev, data) {
        data.watchingExplicitMain = false;
        data.explicitMainGen = 0;
        data.overrideSubs = emptyRecord();
        data.overrideCache = emptyRecord();
        data.overrideCacheOrder = [];
        data.overrideLastAccepted = emptyRecord();
        const allTracked = new Set<string>([
          ...Object.keys(data.overrideReqSeq),
          ...Object.keys(data.overrideAppliedSeq),
          ...Object.keys(data.overrideInFlight),
        ]);
        for (const refName of allTracked) {
          releaseIdleRetired(data, refName);
        }
      },
    },

    properties: {
      'override cache never exceeds 32 entries'(_before, after) {
        const keys = Object.keys(after.flowData.overrideCache);
        return (
          keys.length <= MAX_OVERRIDE_CACHE_SIZE &&
          after.flowData.overrideCacheOrder.length === keys.length
        );
      },
      'override subscriptions never exceed 512 entries'(_before, after) {
        return Object.keys(after.flowData.overrideSubs).length <= MAX_OVERRIDE_SUBS_SIZE;
      },
      'applied main sequence never exceeds issued main sequence'(_before, after) {
        return after.flowData.appliedManifestReqSeq <= after.flowData.manifestReqSeq;
      },
      'override applied sequence never exceeds issued sequence'(_before, after) {
        for (const [ref, app] of Object.entries(after.flowData.overrideAppliedSeq)) {
          const issued = getOwn(after.flowData.overrideReqSeq, ref) ?? 0;
          if (app > issued) return false;
        }
        return true;
      },
      'idle retired override ref retains zero sequence or cache bookkeeping'(_before, after) {
        const d = after.flowData;
        const seqKeys = new Set<string>([
          ...Object.keys(d.overrideReqSeq),
          ...Object.keys(d.overrideAppliedSeq),
        ]);
        for (const ref of seqKeys) {
          const isSub = hasOwn(d.overrideSubs, ref);
          const isCached = hasOwn(d.overrideCache, ref);
          const isInFlight = (getOwn(d.overrideInFlight, ref) ?? 0) > 0;
          if (!isSub && !isCached && !isInFlight) {
            return false;
          }
        }
        return true;
      },
    },
  },

  views: {
    state(_st, data) {
      const subscribedRefs = Object.keys(data.overrideSubs);
      const cachedRefs = Object.keys(data.overrideCache);
      return {
        mode: data.mode,
        manifest: data.manifest,
        manifestReqSeq: data.manifestReqSeq,
        appliedManifestReqSeq: data.appliedManifestReqSeq,
        watchingExplicitMain: data.watchingExplicitMain,
        explicitMainGen: data.explicitMainGen,
        nextSubGen: data.nextSubGen,
        subscribedCount: subscribedRefs.length,
        cachedCount: cachedRefs.length,
        subGenCount: subscribedRefs.length,
        reqSeqCount: Object.keys(data.overrideReqSeq).length,
        appliedSeqCount: Object.keys(data.overrideAppliedSeq).length,
        inFlightCount: Object.keys(data.overrideInFlight).length,
        subscribedRefs,
        cachedRefs,
        overrideSubs: data.overrideSubs,
        overrideCache: data.overrideCache,
        overrideLastAccepted: data.overrideLastAccepted,
        overrideReqSeq: data.overrideReqSeq,
        overrideAppliedSeq: data.overrideAppliedSeq,
        overrideInFlight: data.overrideInFlight,
      };
    },
  },
});
