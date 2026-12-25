// Single authority coordinating read-only live canvas preview overlays
// (`historyReel`, `compare`, `variations`) against live `wsSessionSync` updates.
// Guarantees that:
// 1. Live WS updates never paint over an active preview (and mark `liveDirty` instead).
// 2. Stale async preview compiles from an earlier lease token never overwrite the host.
// 3. Releasing a lease always reports whether live state advanced while previewing so
//    callers restore from authoritative live state (never a stale pre-preview snapshot).

export type CanvasPreviewOwner = 'historyReel' | 'compare' | 'variations';

export interface CanvasPreviewReleaseResult {
  readonly released: boolean;
  readonly wasLiveDirty: boolean;
}

export interface CanvasPreviewLease {
  acquire(owner: CanvasPreviewOwner): number;
  isCurrent(owner: CanvasPreviewOwner, token: number): boolean;
  isActive(): boolean;
  getOwner(): CanvasPreviewOwner | null;
  markLiveDirty(): void;
  isLiveDirty(): boolean;
  release(owner: CanvasPreviewOwner, token?: number): CanvasPreviewReleaseResult;
  reset(): void;
}

export function createCanvasPreviewLease(): CanvasPreviewLease {
  let owner: CanvasPreviewOwner | null = null;
  let token = 0;
  let liveDirty = false;

  return {
    acquire(nextOwner) {
      owner = nextOwner;
      token += 1;
      liveDirty = false;
      return token;
    },
    isCurrent(checkOwner, checkToken) {
      return owner === checkOwner && token === checkToken;
    },
    isActive() {
      return owner !== null;
    },
    getOwner() {
      return owner;
    },
    markLiveDirty() {
      if (owner !== null) {
        liveDirty = true;
      }
    },
    isLiveDirty() {
      return liveDirty;
    },
    release(releaseOwner, releaseToken) {
      if (owner !== releaseOwner) {
        return { released: false, wasLiveDirty: false };
      }
      if (releaseToken !== undefined && releaseToken !== token) {
        return { released: false, wasLiveDirty: false };
      }
      const wasLiveDirty = liveDirty;
      owner = null;
      liveDirty = false;
      token += 1;
      return { released: true, wasLiveDirty };
    },
    reset() {
      owner = null;
      liveDirty = false;
      token += 1;
    },
  };
}
