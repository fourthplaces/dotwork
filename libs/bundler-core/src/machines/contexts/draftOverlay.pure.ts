import {
  defineDraftOverlayPure,
  type DraftOverlayFlowData,
  type OverrideAcceptedEntry,
  type OverrideCacheEntry,
  type OverrideSubEntry,
} from './draftOverlay.gen.ts';

const MAX_OVERRIDE_CACHE_SIZE = 32;
const MAX_OVERRIDE_SUBS_SIZE = 512;

function copyRecord<T>(rec: Readonly<Record<string, T>>): Record<string, T> {
  return { ...rec };
}

function releaseIdleRetired(data: DraftOverlayFlowData, refName: string): void {
  const inFlight = data.overrideInFlight[refName] ?? 0;
  if (inFlight > 0) return;

  if (refName in data.overrideInFlight) {
    const nextInFlight = copyRecord(data.overrideInFlight);
    delete nextInFlight[refName];
    data.overrideInFlight = nextInFlight;
  }

  const inCache = refName in data.overrideCache;
  const isSub = refName in data.overrideSubs;

  if (!inCache && refName in data.overrideLastAccepted) {
    const nextAcc = copyRecord(data.overrideLastAccepted);
    delete nextAcc[refName];
    data.overrideLastAccepted = nextAcc;
  }

  if (!isSub && !inCache) {
    if (refName in data.overrideReqSeq) {
      const nextReq = copyRecord(data.overrideReqSeq);
      delete nextReq[refName];
      data.overrideReqSeq = nextReq;
    }
    if (refName in data.overrideAppliedSeq) {
      const nextApp = copyRecord(data.overrideAppliedSeq);
      delete nextApp[refName];
      data.overrideAppliedSeq = nextApp;
    }
  }
}

function evictIdleOverrideSubsOverLimit(
  data: DraftOverlayFlowData,
  keepRef?: string,
): void {
  const keys = Object.keys(data.overrideSubs);
  if (keys.length <= MAX_OVERRIDE_SUBS_SIZE) return;
  const nextSubs = copyRecord(data.overrideSubs);
  let count = keys.length;
  const evictedIdle: string[] = [];
  for (const k of keys) {
    if (count <= MAX_OVERRIDE_SUBS_SIZE) break;
    if (keepRef && k === keepRef) continue;
    if ((data.overrideInFlight[k] ?? 0) > 0) continue;
    delete nextSubs[k];
    evictedIdle.push(k);
    count -= 1;
  }
  if (evictedIdle.length === 0) return;
  data.overrideSubs = nextSubs;
  for (const evicted of evictedIdle) {
    if (evicted in data.overrideCache) {
      const nextCache = copyRecord(data.overrideCache);
      delete nextCache[evicted];
      data.overrideCache = nextCache;
      data.overrideCacheOrder = data.overrideCacheOrder.filter((k) => k !== evicted);
    }
    if (evicted in data.overrideLastAccepted) {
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
  const nextOrder = data.overrideCacheOrder.filter((k) => k in nextCache);

  if (!(refName in nextCache)) {
    while (nextOrder.length >= MAX_OVERRIDE_CACHE_SIZE) {
      const oldest = nextOrder.shift();
      if (oldest === undefined) break;
      delete nextCache[oldest];
      if ((data.overrideInFlight[oldest] ?? 0) === 0 && oldest in data.overrideLastAccepted) {
        const nextAcc = copyRecord(data.overrideLastAccepted);
        delete nextAcc[oldest];
        data.overrideLastAccepted = nextAcc;
      }
      if (
        (data.overrideInFlight[oldest] ?? 0) === 0 &&
        !(oldest in data.overrideSubs)
      ) {
        if (oldest in data.overrideReqSeq) {
          const nextReq = copyRecord(data.overrideReqSeq);
          delete nextReq[oldest];
          data.overrideReqSeq = nextReq;
        }
        if (oldest in data.overrideAppliedSeq) {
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
        const existing = data.overrideSubs[refName];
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
        if (refName in data.overrideCache) {
          const nextOrder = data.overrideCacheOrder.filter((k) => k !== refName);
          nextOrder.push(refName);
          data.overrideCacheOrder = nextOrder;
        }
        // C6 (`P2-02`) + C7 (`P2-01`): Bound historical `overrideSubs` bookkeeping to
        // `MAX_OVERRIDE_SUBS_SIZE` across BOTH sequential and concurrent bursts!
        data.overrideSubs = nextSubs;
        evictIdleOverrideSubsOverLimit(data, refName);
      },

      beginOverrideOp(_st, ev, data) {
        const refName = ev.refName.trim();
        if (!refName || refName === 'main') return;
        if (ev.bumpReqSeq) {
          const nextReq = copyRecord(data.overrideReqSeq);
          nextReq[refName] = (nextReq[refName] ?? 0) + 1;
          data.overrideReqSeq = nextReq;
        }
        const nextInFlight = copyRecord(data.overrideInFlight);
        nextInFlight[refName] = (nextInFlight[refName] ?? 0) + 1;
        data.overrideInFlight = nextInFlight;
      },

      endOverrideOp(_st, ev, data) {
        const refName = ev.refName.trim();
        if (!refName) return;
        const cur = data.overrideInFlight[refName] ?? 0;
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
          // C7 (`P2-01`): Retry idle subscription eviction after concurrent in-flight bursts settle!
          evictIdleOverrideSubsOverLimit(data);
        }
      },

      commitOverrideManifest(_st, ev, data) {
        const refName = ev.refName.trim();
        if (!refName || refName === 'main') return;
        const sub = data.overrideSubs[refName];
        if (!sub || ev.startGen === 0 || sub.gen !== ev.startGen) {
          return;
        }
        const issuedSeq = data.overrideReqSeq[refName] ?? 0;
        const appliedSeq = data.overrideAppliedSeq[refName] ?? 0;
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
        const sub = data.overrideSubs[refName];
        if (!sub || ev.startGen === 0 || sub.gen !== ev.startGen) {
          return;
        }
        const appliedSeq = data.overrideAppliedSeq[refName] ?? 0;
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
        if (refName in data.overrideSubs) {
          const nextSubs = copyRecord(data.overrideSubs);
          delete nextSubs[refName];
          data.overrideSubs = nextSubs;
        }
        if (refName in data.overrideCache) {
          const nextCache = copyRecord(data.overrideCache);
          delete nextCache[refName];
          data.overrideCache = nextCache;
          data.overrideCacheOrder = data.overrideCacheOrder.filter((k) => k !== refName);
        }
        if (refName in data.overrideLastAccepted) {
          const nextAcc = copyRecord(data.overrideLastAccepted);
          delete nextAcc[refName];
          data.overrideLastAccepted = nextAcc;
        }
        releaseIdleRetired(data, refName);
      },

      clearOverrideSubscriptions(_st, _ev, data) {
        data.watchingExplicitMain = false;
        data.explicitMainGen = 0;
        data.overrideSubs = {};
        data.overrideCache = {};
        data.overrideCacheOrder = [];
        data.overrideLastAccepted = {};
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
      'applied main sequence never exceeds issued main sequence'(_before, after) {
        return after.flowData.appliedManifestReqSeq <= after.flowData.manifestReqSeq;
      },
      'override applied sequence never exceeds issued sequence'(_before, after) {
        for (const [ref, app] of Object.entries(after.flowData.overrideAppliedSeq)) {
          const issued = after.flowData.overrideReqSeq[ref] ?? 0;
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
          const isSub = ref in d.overrideSubs;
          const isCached = ref in d.overrideCache;
          const isInFlight = (d.overrideInFlight[ref] ?? 0) > 0;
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
