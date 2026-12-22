// ---------------------------------------------------------------------------
// 6b. Reusable Rust `.machine` WASM <-> Paperclip Metal Context Bridge
// ---------------------------------------------------------------------------

export type WasmDirtySignal = number | bigint | readonly string[];

export interface WasmStepResult {
  readonly outcome: "accepted" | "rejected" | "ignoredStale";
  readonly commitRev: number;
  readonly dirtyViews: WasmDirtySignal;
}

export interface WasmCoreLike {
  dispatch(event: string, payloadJson: string): WasmDirtySignal | WasmStepResult;
  can_accept(event: string, key?: string): boolean;
  state_epoch(): number;
  commit_revision?(): number;
  dispose?(): void;
}

export interface WasmViewSpec<V = any> {
  bit: number | bigint;
  pull: () => V;
  /** Optional sparse delta updater for non-virtualized large arrays (receives cached value, returns next). */
  patch?: (prev: V) => V;
}

export interface WasmContextBridge {
  readonly views: Record<string, () => any>;
  subscribeView(name: string, listener: () => void): () => void;
  send(event: string, payload?: unknown): void;
  canAccept(event: string, key?: string): boolean;
  getStateEpoch(): number;
  getCommitRevision(): number;
  refresh(): void;
  dispose(): void;
}

function isViewDirty(signal: WasmDirtySignal, name: string, bit: number | bigint): boolean {
  if (typeof signal === "number") {
    if (typeof bit === "bigint") {
      return (BigInt(signal >>> 0) & bit) !== 0n;
    }
    return (signal & bit) !== 0;
  }
  if (typeof signal === "bigint") {
    const maskBit = typeof bit === "bigint" ? bit : BigInt(bit >>> 0);
    return (signal & maskBit) !== 0n;
  }
  return signal.includes(name);
}

export function createWasmContextBridge(
  core: WasmCoreLike,
  viewSpecs: Record<string, WasmViewSpec>,
): WasmContextBridge {
  const entries = Object.entries(viewSpecs);
  const cache: Record<string, any> = {};
  const subs: Record<string, Set<() => void>> = {};
  const views: Record<string, () => any> = {};
  let disposed = false;
  let commitRev = typeof core.commit_revision === "function" ? core.commit_revision() : 0;

  for (let i = 0; i < entries.length; i++) {
    const [name, spec] = entries[i];
    cache[name] = spec.pull();
    subs[name] = new Set();
    views[name] = () => cache[name];
  }

  function notify(signal: WasmDirtySignal) {
    if (disposed) return;
    // Phase 1: Pull ALL dirty view snapshots atomically BEFORE firing any listener,
    // so a listener on view A never observes a stale snapshot of view B.
    const dirtyNames: string[] = [];
    for (let i = 0; i < entries.length; i++) {
      const [name, spec] = entries[i];
      if (isViewDirty(signal, name, spec.bit)) {
        cache[name] = spec.patch ? spec.patch(cache[name]) : spec.pull();
        dirtyNames.push(name);
      }
    }
    // Phase 2: Deliver notifications in deterministic view order, guarding disposal mid-flush.
    for (let i = 0; i < dirtyNames.length; i++) {
      if (disposed) return;
      const listeners = [...subs[dirtyNames[i]]];
      for (let j = 0; j < listeners.length; j++) {
        if (disposed) return;
        listeners[j]();
      }
    }
  }

  return {
    views,
    subscribeView(name: string, listener: () => void) {
      if (disposed) return () => {};
      const set = subs[name];
      if (!set) return () => {};
      set.add(listener);
      return () => set.delete(listener);
    },
    send(event: string, payload?: unknown) {
      if (disposed) return;
      const res = core.dispatch(event, JSON.stringify(payload ?? {}));
      if (disposed) return;
      if (res !== null && typeof res === "object" && !Array.isArray(res) && "outcome" in res) {
        commitRev = res.commitRev;
        if (res.outcome !== "accepted") return;
        notify(res.dirtyViews);
        return;
      }
      if (typeof core.commit_revision === "function") {
        commitRev = core.commit_revision();
      } else {
        commitRev += 1;
      }
      notify(res as WasmDirtySignal);
    },
    canAccept(event: string, key?: string) {
      if (disposed) return false;
      return core.can_accept(event, key);
    },
    getStateEpoch() {
      return core.state_epoch();
    },
    getCommitRevision() {
      return typeof core.commit_revision === "function" ? core.commit_revision() : commitRev;
    },
    refresh() {
      if (disposed) return;
      for (let i = 0; i < entries.length; i++) {
        const [name, spec] = entries[i];
        cache[name] = spec.pull();
      }
      for (let i = 0; i < entries.length; i++) {
        if (disposed) return;
        const listeners = [...subs[entries[i][0]]];
        for (let j = 0; j < listeners.length; j++) {
          if (disposed) return;
          listeners[j]();
        }
      }
    },
    dispose() {
      if (disposed) return;
      disposed = true;
      for (let i = 0; i < entries.length; i++) {
        subs[entries[i][0]].clear();
      }
      core.dispose?.();
    },
  };
}
