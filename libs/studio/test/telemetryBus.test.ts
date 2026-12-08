import { describe, it } from 'node:test';
import assert from 'node:assert/strict';
import {
  getStageTelemetrySnapshot,
  publishStageTelemetry,
  resetStageTelemetry,
  subscribeStageTelemetry,
} from '../src/app/telemetryBus.ts';

describe('stage telemetryBus (60fps out-of-band stats)', () => {
  it('publishes updates, deduplicates identical frames, and resets cleanly', () => {
    resetStageTelemetry();
    let notifications = 0;
    const unsub = subscribeStageTelemetry(() => {
      notifications += 1;
    });

    try {
      assert.deepEqual(getStageTelemetrySnapshot(), { fps: 0, dotCount: 0 });
      publishStageTelemetry({ fps: 60, dotCount: 1200 });
      assert.equal(notifications, 1);
      assert.deepEqual(getStageTelemetrySnapshot(), { fps: 60, dotCount: 1200 });

      // Identical frame must not wake subscribers.
      publishStageTelemetry({ fps: 60, dotCount: 1200 });
      assert.equal(notifications, 1);

      publishStageTelemetry({ fps: 120 });
      assert.equal(notifications, 2);
      assert.deepEqual(getStageTelemetrySnapshot(), { fps: 120, dotCount: 1200 });

      resetStageTelemetry();
      assert.equal(notifications, 3);
      assert.deepEqual(getStageTelemetrySnapshot(), { fps: 0, dotCount: 0 });
    } finally {
      unsub();
      resetStageTelemetry();
    }
  });
});
