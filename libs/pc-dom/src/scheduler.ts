// ---------------------------------------------------------------------------
// 4. Top-Down Coalesced Mount-Tree Flush Scheduler
// ---------------------------------------------------------------------------

export interface PostFlushHook {
  read?(): void;
  write?(): void;
}

export interface MountTask {
  readonly depth: number;
  alive: boolean;
  preFlush?(): void;
  flush(): void;
}

export interface FlushScheduler {
  schedule(task: MountTask): void;
  schedulePost(hook: PostFlushHook): void;
  flushSync(): void;
  readonly pendingCount: number;
}

export function createScheduler(onError?: (err: unknown) => void): FlushScheduler {
  const dirty = new Set<MountTask>();
  const postHooks = new Set<PostFlushHook>();
  let scheduled = false;
  let flushing = false;

  const reportError = (err: unknown) => {
    if (onError) onError(err);
    else if (typeof console !== "undefined" && typeof console.error === "function") {
      console.error("[pc-dom] flush error:", err);
    }
  };

  function flushSync() {
    if (flushing) return;
    flushing = true;
    scheduled = false;
    try {
      while (dirty.size > 0 || postHooks.size > 0) {
        if (dirty.size > 0) {
          // Strict top-down order by mount depth so parent `when`/`match` ALWAYS reconciles
          // and sets `child.alive = false` BEFORE any child task can read stale views!
          const batch = Array.from(dirty).sort((a, b) => a.depth - b.depth);
          dirty.clear();
          // Phase 1 (Pre-Read): snapshot pre-mutation geometry on dirty tasks before any DOM writes.
          for (let i = 0; i < batch.length; i++) {
            const task = batch[i];
            if (!task.alive || !task.preFlush) continue;
            try {
              task.preFlush();
            } catch (err) {
              reportError(err);
            }
          }
          // Phase 2 (Write): apply all DOM mutations top-down with zero interleaved layout reads.
          for (let i = 0; i < batch.length; i++) {
            const task = batch[i];
            if (!task.alive) continue;
            try {
              task.flush();
            } catch (err) {
              reportError(err);
            }
            // Preserve strict top-down ordering if task.flush() reentrantly scheduled new tasks
            if (dirty.size > 0 && i + 1 < batch.length) {
              for (let j = i + 1; j < batch.length; j++) {
                if (batch[j].alive) dirty.add(batch[j]);
              }
              break;
            }
          }
          if (dirty.size > 0) continue;
        }
        // Phase 3 (Post-Read -> Post-Write): batch all post-DOM layout reads, then all writes
        // so M dirty scrollports incur at most 1 browser layout total per frame.
        if (postHooks.size > 0) {
          const hooks = Array.from(postHooks);
          postHooks.clear();
          for (let i = 0; i < hooks.length; i++) {
            try {
              hooks[i].read?.();
            } catch (err) {
              reportError(err);
            }
          }
          for (let i = 0; i < hooks.length; i++) {
            try {
              hooks[i].write?.();
            } catch (err) {
              reportError(err);
            }
          }
        }
      }
    } finally {
      flushing = false;
    }
  }

  function schedule(task: MountTask) {
    if (!task.alive) return;
    dirty.add(task);
    if (!scheduled && !flushing) {
      scheduled = true;
      queueMicrotask(flushSync);
    }
  }

  function schedulePost(hook: PostFlushHook) {
    postHooks.add(hook);
    if (!scheduled && !flushing) {
      scheduled = true;
      queueMicrotask(flushSync);
    }
  }

  return {
    schedule,
    schedulePost,
    flushSync,
    get pendingCount() {
      return dirty.size + postHooks.size;
    },
  };
}
