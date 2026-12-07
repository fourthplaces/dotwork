// Page-global GPU context budget registry shared across all artboards and `HtmlPatchSurface` instances.
// Prevents WebGL/WebGPU context exhaustion (especially WKWebView's ~8 context limit) when mounting
// many live child engines (e.g. 20 cards with Brushwork or WGSL skins) on a single stage.

export interface GpuBudgetEntry {
  /** Stable per-instance identity (e.g. MountedTarget `virtId`). */
  id: string;
  /** Target engine id (e.g. `dotwork/brushwork`, `dotwork/skin`). */
  targetId: string;
  /**
   * True when this mount shares a single offscreen context pool for its engine
   * (e.g. `SharedWgslContextPool`), consuming at most 1 shared slot for the whole engine
   * regardless of how many instances are mounted.
   */
  sharedPool?: boolean;
  /** Higher priority entries resist eviction (e.g. drilled-in active scope = 100, visible = 10, offscreen = 0). */
  priority?: number;
  /** Whether this mount is currently visible in the viewport. */
  visible?: boolean;
  /**
   * Called when the budget must reclaim a GPU context slot.
   * Implementations should capture a poster/settled bitmap and release the WebGL context
   * (e.g. via `releaseWebGlContext(canvas)`).
   */
  onFreeze: () => Promise<string | null> | string | null;
  /**
   * Called when the mount becomes active again and needs its live GPU context restored.
   */
  onThaw: () => Promise<void> | void;
}

export interface GpuBudgetStats {
  maxActiveContexts: number;
  activeContexts: number;
  sharedPoolEngines: number;
  frozenCount: number;
  totalRegistered: number;
}

export interface GpuBudgetManager {
  readonly maxActiveContexts: number;
  register(entry: GpuBudgetEntry): () => void;
  touch(id: string, update?: { priority?: number; visible?: boolean }): Promise<void>;
  markVisible(id: string, visible: boolean): Promise<void>;
  freeze(id: string): Promise<string | null>;
  thaw(id: string): Promise<void>;
  isFrozen(id: string): boolean;
  getFrozenPoster(id: string): string | null;
  getStats(): GpuBudgetStats;
  setMaxActiveContexts(limit: number): Promise<void>;
  reset(): void;
}

interface InternalEntry extends GpuBudgetEntry {
  frozen: boolean;
  frozenPoster: string | null;
  lastUsedSeq: number;
  priority: number;
  visible: boolean;
}

/**
 * Explicitly release a canvas's WebGL/WebGL2 context via `WEBGL_lose_context` so the browser/WKWebView
 * frees its underlying GPU context slot immediately instead of waiting for GC.
 */
export function releaseWebGlContext(canvas: HTMLCanvasElement | null | undefined): boolean {
  if (!canvas || typeof canvas.getContext !== 'function') return false;
  try {
    const gl =
      (canvas.getContext('webgl2') as WebGL2RenderingContext | null) ??
      (canvas.getContext('webgl') as WebGLRenderingContext | null);
    if (!gl) return false;
    const ext = gl.getExtension('WEBGL_lose_context');
    if (ext && typeof ext.loseContext === 'function') {
      ext.loseContext();
      return true;
    }
  } catch {
    // Non-WebGL canvas (e.g. 2D blit target or test mock)
  }
  return false;
}

/**
 * Attach standard `webglcontextlost` (preventing default so restoration is allowed) and
 * `webglcontextrestored` listeners onto a canvas, returning an unsubscribe disposer.
 */
export function attachWebGlContextRecovery(
  canvas: HTMLCanvasElement | null | undefined,
  handlers: {
    onLost?: (event: Event) => void;
    onRestored?: (event: Event) => void;
  },
): () => void {
  if (!canvas || typeof canvas.addEventListener !== 'function') {
    return () => {};
  }
  const onLost = (ev: Event) => {
    if (typeof ev.preventDefault === 'function') {
      ev.preventDefault();
    }
    handlers.onLost?.(ev);
  };
  const onRestored = (ev: Event) => {
    handlers.onRestored?.(ev);
  };
  canvas.addEventListener('webglcontextlost', onLost, false);
  canvas.addEventListener('webglcontextrestored', onRestored, false);
  return () => {
    canvas.removeEventListener('webglcontextlost', onLost, false);
    canvas.removeEventListener('webglcontextrestored', onRestored, false);
  };
}

export function createGpuBudgetManager(opts?: { maxActiveContexts?: number }): GpuBudgetManager {
  let maxActive = Math.max(1, Math.floor(opts?.maxActiveContexts ?? 6));
  const entries = new Map<string, InternalEntry>();
  let seq = 0;

  const computeUsage = () => {
    let dedicated = 0;
    const sharedEngines = new Set<string>();
    let frozenCount = 0;
    for (const e of entries.values()) {
      if (e.frozen) {
        frozenCount += 1;
        continue;
      }
      if (e.sharedPool) {
        sharedEngines.add(e.targetId);
      } else {
        dedicated += 1;
      }
    }
    return {
      activeContexts: dedicated + sharedEngines.size,
      sharedPoolEngines: sharedEngines.size,
      frozenCount,
    };
  };

  const enforceBudget = async (protectId?: string): Promise<void> => {
    while (computeUsage().activeContexts > maxActive) {
      // Pick lowest-priority, non-visible-first, oldest-used unfrozen dedicated entry to freeze.
      let victim: InternalEntry | null = null;
      for (const e of entries.values()) {
        if (e.frozen || e.sharedPool || e.id === protectId) continue;
        if (!victim) {
          victim = e;
          continue;
        }
        // Evict invisible before visible, then lower priority, then LRU.
        if (e.visible !== victim.visible) {
          if (!e.visible) victim = e;
          continue;
        }
        if (e.priority !== victim.priority) {
          if (e.priority < victim.priority) victim = e;
          continue;
        }
        if (e.lastUsedSeq < victim.lastUsedSeq) {
          victim = e;
        }
      }
      if (!victim) break;
      await freezeEntry(victim);
    }
  };

  const freezeEntry = async (entry: InternalEntry): Promise<string | null> => {
    if (entry.frozen) return entry.frozenPoster;
    entry.frozen = true;
    try {
      const poster = await entry.onFreeze();
      entry.frozenPoster = poster ?? entry.frozenPoster;
    } catch {
      // Keep frozen state even if poster capture failed.
    }
    return entry.frozenPoster;
  };

  const thawEntry = async (entry: InternalEntry): Promise<void> => {
    entry.lastUsedSeq = ++seq;
    if (!entry.frozen) {
      await enforceBudget(entry.id);
      return;
    }
    entry.frozen = false;
    await enforceBudget(entry.id);
    try {
      await entry.onThaw();
    } catch {
      entry.frozen = true;
    }
  };

  return {
    get maxActiveContexts() {
      return maxActive;
    },
    register(entry: GpuBudgetEntry) {
      const internal: InternalEntry = {
        ...entry,
        frozen: false,
        frozenPoster: null,
        lastUsedSeq: ++seq,
        priority: entry.priority ?? 10,
        visible: entry.visible ?? true,
      };
      entries.set(entry.id, internal);
      // Enforce budget asynchronously if registering pushed us over the cap.
      if (computeUsage().activeContexts > maxActive) {
        void enforceBudget(entry.id);
      }
      return () => {
        entries.delete(entry.id);
      };
    },
    async touch(id: string, update?: { priority?: number; visible?: boolean }) {
      const entry = entries.get(id);
      if (!entry) return;
      if (update?.priority !== undefined) entry.priority = update.priority;
      if (update?.visible !== undefined) entry.visible = update.visible;
      entry.lastUsedSeq = ++seq;
      if (entry.visible && entry.frozen) {
        await thawEntry(entry);
      } else {
        await enforceBudget(id);
      }
    },
    async markVisible(id: string, visible: boolean) {
      const entry = entries.get(id);
      if (!entry) return;
      entry.visible = visible;
      if (visible) {
        await thawEntry(entry);
      } else {
        await enforceBudget();
      }
    },
    async freeze(id: string) {
      const entry = entries.get(id);
      if (!entry) return null;
      return freezeEntry(entry);
    },
    async thaw(id: string) {
      const entry = entries.get(id);
      if (!entry) return;
      await thawEntry(entry);
    },
    isFrozen(id: string) {
      return entries.get(id)?.frozen ?? false;
    },
    getFrozenPoster(id: string) {
      return entries.get(id)?.frozenPoster ?? null;
    },
    getStats(): GpuBudgetStats {
      const usage = computeUsage();
      return {
        maxActiveContexts: maxActive,
        activeContexts: usage.activeContexts,
        sharedPoolEngines: usage.sharedPoolEngines,
        frozenCount: usage.frozenCount,
        totalRegistered: entries.size,
      };
    },
    async setMaxActiveContexts(limit: number) {
      maxActive = Math.max(1, Math.floor(limit));
      await enforceBudget();
    },
    reset() {
      entries.clear();
      seq = 0;
    },
  };
}

/** Default page-global GPU budget shared across all artboards and mounted surfaces. */
export const globalGpuBudget: GpuBudgetManager = createGpuBudgetManager({ maxActiveContexts: 6 });
