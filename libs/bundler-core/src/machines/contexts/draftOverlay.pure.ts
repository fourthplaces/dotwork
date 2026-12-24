import {
  defineDraftOverlayPure,
  type DraftOverlayFlowData,
  type OverrideAcceptedEntry,
  type OverrideCacheEntry,
  type OverrideSubEntry,
} from './draftOverlay.gen.ts';

const MAX_OVERRIDE_CACHE_SIZE = 32;
const MAX_OVERRIDE_SUBS_SIZE = 512;
const REF_KEY_PREFIX = 'r:';

// Contract 5.3 (Gates G16 & G17):
// Prefix EVERY internal ref dictionary key with `"r:"` so:
// 1. Prototype-colliding ref names (`__proto__`, `constructor`, `toString`, `hasOwnProperty`)
//    survive Tinkertank snapshot/rollback serialization (`structuredClone` / `{...}`) safely.
// 2. Numeric ref names (`"0"`, `"1"`, `"2"`) are NEVER hoisted ahead of non-numeric keys in JS
//    `Object.keys()` insertion order, preserving exact LRU eviction order!
// At the public `views.state` boundary we decode back to null-prototype dictionaries so existing
// consumers indexing `views.state().overrideSubs[ref]` remain 100% compatible.
function keyFor(refName: string): string {
  return REF_KEY_PREFIX + refName;
}

function decodeKey(encoded: string): string {
  return encoded.startsWith(REF_KEY_PREFIX) ? encoded.slice(REF_KEY_PREFIX.length) : encoded;
}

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

function decodeRecord<T>(rec: Readonly<Record<string, T>>): Record<string, T> {
  const out = Object.create(null) as Record<string, T>;
  for (const k of Object.keys(rec)) {
    out[decodeKey(k)] = rec[k]!;
  }
  return out;
}

function releaseIdleRetired(data: DraftOverlayFlowData, encodedKey: string): void {
  const inFlight = getOwn(data.overrideInFlight, encodedKey) ?? 0;
  if (inFlight > 0) return;

  if (hasOwn(data.overrideInFlight, encodedKey)) {
    const nextInFlight = copyRecord(data.overrideInFlight);
    delete nextInFlight[encodedKey];
    data.overrideInFlight = nextInFlight;
  }

  const inCache = hasOwn(data.overrideCache, encodedKey);
  const isSub = hasOwn(data.overrideSubs, encodedKey);

  if (!inCache && hasOwn(data.overrideLastAccepted, encodedKey)) {
    const nextAcc = copyRecord(data.overrideLastAccepted);
    delete nextAcc[encodedKey];
    data.overrideLastAccepted = nextAcc;
  }

  if (!isSub && !inCache) {
    if (hasOwn(data.overrideReqSeq, encodedKey)) {
      const nextReq = copyRecord(data.overrideReqSeq);
      delete nextReq[encodedKey];
      data.overrideReqSeq = nextReq;
    }
    if (hasOwn(data.overrideAppliedSeq, encodedKey)) {
      const nextApp = copyRecord(data.overrideAppliedSeq);
      delete nextApp[encodedKey];
      data.overrideAppliedSeq = nextApp;
    }
  }
}

function evictIdleOverrideSubsToTarget(
  data: DraftOverlayFlowData,
  targetMax: number,
  keepEncodedKey?: string,
): void {
  const keys = Object.keys(data.overrideSubs);
  if (keys.length <= targetMax) return;
  const nextSubs = copyRecord(data.overrideSubs);
  let count = keys.length;
  const evictedIdle: string[] = [];
  for (const k of keys) {
    if (count <= targetMax) break;
    if (keepEncodedKey && k === keepEncodedKey) continue;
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
  encodedKey: string,
  entry: OverrideCacheEntry,
): void {
  const nextCache = copyRecord(data.overrideCache);
  const nextOrder = data.overrideCacheOrder.filter((k) => hasOwn(nextCache, k));

  if (!hasOwn(nextCache, encodedKey)) {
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
    nextOrder.push(encodedKey);
  } else {
    // True LRU — promote refreshed existing entries to the most-recently-used tail!
    const existingIdx = nextOrder.indexOf(encodedKey);
    if (existingIdx >= 0) {
      nextOrder.splice(existingIdx, 1);
    }
    nextOrder.push(encodedKey);
  }
  nextCache[encodedKey] = entry;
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
        const rk = keyFor(refName);
        const existing = getOwn(data.overrideSubs, rk);
        if (!existing && Object.keys(data.overrideSubs).length >= MAX_OVERRIDE_SUBS_SIZE) {
          evictIdleOverrideSubsToTarget(data, MAX_OVERRIDE_SUBS_SIZE - 1, rk);
          if (Object.keys(data.overrideSubs).length >= MAX_OVERRIDE_SUBS_SIZE) {
            return;
          }
        }
        const nextSubs = copyRecord(data.overrideSubs);
        const gen = existing ? existing.gen : data.nextSubGen;
        if (!existing) {
          data.nextSubGen += 1;
        } else {
          // True read-promoting LRU on `overrideSubs` — delete & re-insert at MRU tail!
          // Safe for numeric ref names ("0", "1", "2") because `rk = "r:0"` is non-integer!
          delete nextSubs[rk];
        }
        const entry: OverrideSubEntry = {
          gen,
          knownPaths:
            ev.knownPaths.length > 0 ? [...ev.knownPaths] : (existing?.knownPaths ?? []),
          lastTreeSha:
            ev.treeSha256.length > 0 ? ev.treeSha256 : (existing?.lastTreeSha ?? ''),
        };
        nextSubs[rk] = entry;
        if (hasOwn(data.overrideCache, rk)) {
          const nextOrder = data.overrideCacheOrder.filter((k) => k !== rk);
          nextOrder.push(rk);
          data.overrideCacheOrder = nextOrder;
        }
        data.overrideSubs = nextSubs;
      },

      beginOverrideOp(_st, ev, data) {
        const refName = ev.refName.trim();
        if (!refName || refName === 'main') return;
        const rk = keyFor(refName);
        if (ev.bumpReqSeq) {
          const nextReq = copyRecord(data.overrideReqSeq);
          nextReq[rk] = (getOwn(nextReq, rk) ?? 0) + 1;
          data.overrideReqSeq = nextReq;
        }
        const nextInFlight = copyRecord(data.overrideInFlight);
        nextInFlight[rk] = (getOwn(nextInFlight, rk) ?? 0) + 1;
        data.overrideInFlight = nextInFlight;
      },

      endOverrideOp(_st, ev, data) {
        const refName = ev.refName.trim();
        if (!refName) return;
        const rk = keyFor(refName);
        const cur = getOwn(data.overrideInFlight, rk) ?? 0;
        const remaining = Math.max(0, cur - 1);
        const nextInFlight = copyRecord(data.overrideInFlight);
        if (remaining === 0) {
          delete nextInFlight[rk];
        } else {
          nextInFlight[rk] = remaining;
        }
        data.overrideInFlight = nextInFlight;
        if (remaining === 0) {
          releaseIdleRetired(data, rk);
          evictIdleOverrideSubsToTarget(data, MAX_OVERRIDE_SUBS_SIZE);
        }
      },

      commitOverrideManifest(_st, ev, data) {
        const refName = ev.refName.trim();
        if (!refName || refName === 'main') return;
        const rk = keyFor(refName);
        const sub = getOwn(data.overrideSubs, rk);
        if (!sub || ev.startGen === 0 || sub.gen !== ev.startGen) {
          return;
        }
        const issuedSeq = getOwn(data.overrideReqSeq, rk) ?? 0;
        const appliedSeq = getOwn(data.overrideAppliedSeq, rk) ?? 0;
        if (ev.seq <= 0 || ev.seq > issuedSeq || ev.seq < appliedSeq) {
          return;
        }
        const nextApp = copyRecord(data.overrideAppliedSeq);
        nextApp[rk] = ev.seq;
        data.overrideAppliedSeq = nextApp;

        setCacheEntry(data, rk, {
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
        nextAcc[rk] = acc;
        data.overrideLastAccepted = nextAcc;

        const nextSubs = copyRecord(data.overrideSubs);
        nextSubs[rk] = {
          gen: sub.gen,
          knownPaths: [...ev.knownPaths],
          lastTreeSha: ev.treeSha256,
        };
        data.overrideSubs = nextSubs;
      },

      fallbackCacheOverride(_st, ev, data) {
        const refName = ev.refName.trim();
        if (!refName || refName === 'main') return;
        const rk = keyFor(refName);
        const sub = getOwn(data.overrideSubs, rk);
        if (!sub || ev.startGen === 0 || sub.gen !== ev.startGen) {
          return;
        }
        const appliedSeq = getOwn(data.overrideAppliedSeq, rk) ?? 0;
        if (appliedSeq > ev.fallbackSeq) {
          return;
        }
        setCacheEntry(data, rk, {
          manifest: null,
          treeSha256: ev.treeSha256,
          changedPaths: [...ev.changedPaths],
          hasDraft: ev.hasDraft,
        });
      },

      unsubscribeOverride(_st, ev, data) {
        const refName = ev.refName.trim();
        if (!refName) return;
        const rk = keyFor(refName);
        if (hasOwn(data.overrideSubs, rk)) {
          const nextSubs = copyRecord(data.overrideSubs);
          delete nextSubs[rk];
          data.overrideSubs = nextSubs;
        }
        if (hasOwn(data.overrideCache, rk)) {
          const nextCache = copyRecord(data.overrideCache);
          delete nextCache[rk];
          data.overrideCache = nextCache;
          data.overrideCacheOrder = data.overrideCacheOrder.filter((k) => k !== rk);
        }
        if (hasOwn(data.overrideLastAccepted, rk)) {
          const nextAcc = copyRecord(data.overrideLastAccepted);
          delete nextAcc[rk];
          data.overrideLastAccepted = nextAcc;
        }
        releaseIdleRetired(data, rk);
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
        for (const rk of allTracked) {
          releaseIdleRetired(data, rk);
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
        for (const [rk, app] of Object.entries(after.flowData.overrideAppliedSeq)) {
          const issued = getOwn(after.flowData.overrideReqSeq, rk) ?? 0;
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
        for (const rk of seqKeys) {
          const isSub = hasOwn(d.overrideSubs, rk);
          const isCached = hasOwn(d.overrideCache, rk);
          const isInFlight = (getOwn(d.overrideInFlight, rk) ?? 0) > 0;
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
      const subscribedRefs = Object.keys(data.overrideSubs).map(decodeKey);
      const cachedRefs = Object.keys(data.overrideCache).map(decodeKey);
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
        overrideSubs: decodeRecord(data.overrideSubs),
        overrideCache: decodeRecord(data.overrideCache),
        overrideLastAccepted: decodeRecord(data.overrideLastAccepted),
        overrideReqSeq: decodeRecord(data.overrideReqSeq),
        overrideAppliedSeq: decodeRecord(data.overrideAppliedSeq),
        overrideInFlight: decodeRecord(data.overrideInFlight),
      };
    },
  },
});
