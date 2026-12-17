import { describe, it } from 'node:test';
import assert from 'node:assert/strict';
import {
  createStageTelemetryBus,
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

  it('isolates independent telemetry bus instances across multi-tab Studio sessions', () => {
    const tabA = createStageTelemetryBus();
    const tabB = createStageTelemetryBus();
    let notificationsA = 0;
    let notificationsB = 0;
    const unsubA = tabA.subscribe(() => {
      notificationsA += 1;
    });
    const unsubB = tabB.subscribe(() => {
      notificationsB += 1;
    });
    try {
      tabA.publish({ fps: 60, dotCount: 500 });
      tabB.publish({ fps: 120, dotCount: 9000 });
      assert.deepEqual(tabA.getSnapshot(), { fps: 60, dotCount: 500 });
      assert.deepEqual(tabB.getSnapshot(), { fps: 120, dotCount: 9000 });
      assert.equal(notificationsA, 1);
      assert.equal(notificationsB, 1);
      tabA.reset();
      assert.deepEqual(tabA.getSnapshot(), { fps: 0, dotCount: 0 });
      assert.deepEqual(tabB.getSnapshot(), { fps: 120, dotCount: 9000 });
    } finally {
      unsubA();
      unsubB();
    }
  });
});
