// Dedicated 60fps stage telemetry bus (FPS, dotCount, frame time).
// Keeps high-frequency renderer stats out of the Immer/React state machine so
// Stage and Inspector never re-render on per-frame telemetry ticks.

export interface StageTelemetrySnapshot {
  fps: number;
  dotCount: number;
}

const INITIAL_SNAPSHOT: StageTelemetrySnapshot = { fps: 0, dotCount: 0 };

let current: StageTelemetrySnapshot = INITIAL_SNAPSHOT;
const listeners = new Set<() => void>();

function notify(): void {
  for (const listener of listeners) {
    listener();
  }
}

export function publishStageTelemetry(patch: Partial<StageTelemetrySnapshot>): void {
  const nextFps = patch.fps ?? current.fps;
  const nextDotCount = patch.dotCount ?? current.dotCount;
  if (nextFps === current.fps && nextDotCount === current.dotCount) {
    return;
  }
  current = { fps: nextFps, dotCount: nextDotCount };
  notify();
}

export function resetStageTelemetry(): void {
  if (current.fps === 0 && current.dotCount === 0) return;
  current = INITIAL_SNAPSHOT;
  notify();
}

export function getStageTelemetrySnapshot(): StageTelemetrySnapshot {
  return current;
}

export function subscribeStageTelemetry(listener: () => void): () => void {
  listeners.add(listener);
  return () => {
    listeners.delete(listener);
  };
}
