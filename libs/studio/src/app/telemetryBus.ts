// Dedicated 60fps stage telemetry bus (FPS, dotCount, frame time).
// Keeps high-frequency renderer stats out of the `.machine`/React state machine so
// Stage and Inspector never re-render on per-frame telemetry ticks.
// Each `StudioRuntime` owns an isolated `StageTelemetryBus` instance so multi-tab
// Desktop Studio sessions never clobber one another's telemetry.

export interface StageTelemetrySnapshot {
  fps: number;
  dotCount: number;
}

export interface StageTelemetryBus {
  readonly publish: (patch: Partial<StageTelemetrySnapshot>) => void;
  readonly reset: () => void;
  readonly getSnapshot: () => StageTelemetrySnapshot;
  readonly subscribe: (listener: () => void) => () => void;
}

const INITIAL_SNAPSHOT: StageTelemetrySnapshot = { fps: 0, dotCount: 0 };

export function createStageTelemetryBus(): StageTelemetryBus {
  let current: StageTelemetrySnapshot = INITIAL_SNAPSHOT;
  const listeners = new Set<() => void>();

  const notify = (): void => {
    for (const listener of listeners) {
      listener();
    }
  };

  return {
    publish(patch) {
      const nextFps = patch.fps ?? current.fps;
      const nextDotCount = patch.dotCount ?? current.dotCount;
      if (nextFps === current.fps && nextDotCount === current.dotCount) {
        return;
      }
      current = { fps: nextFps, dotCount: nextDotCount };
      notify();
    },
    reset() {
      if (current.fps === 0 && current.dotCount === 0) return;
      current = INITIAL_SNAPSHOT;
      notify();
    },
    getSnapshot() {
      return current;
    },
    subscribe(listener) {
      listeners.add(listener);
      return () => {
        listeners.delete(listener);
      };
    },
  };
}

export const defaultStageTelemetryBus: StageTelemetryBus = createStageTelemetryBus();

export function publishStageTelemetry(patch: Partial<StageTelemetrySnapshot>): void {
  defaultStageTelemetryBus.publish(patch);
}

export function resetStageTelemetry(): void {
  defaultStageTelemetryBus.reset();
}

export function getStageTelemetrySnapshot(): StageTelemetrySnapshot {
  return defaultStageTelemetryBus.getSnapshot();
}

export function subscribeStageTelemetry(listener: () => void): () => void {
  return defaultStageTelemetryBus.subscribe(listener);
}
