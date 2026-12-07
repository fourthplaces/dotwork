import assert from 'node:assert/strict';
import test from 'node:test';
import {
  attachWebGlContextRecovery,
  createGpuBudgetManager,
  MOUNT_CONTROL_KINDS,
} from '../src/index.ts';

test('page-global GPU budget caps 20 dedicated mounts at 6 and preserves frozen posters', async () => {
  const budget = createGpuBudgetManager({ maxActiveContexts: 6 });
  const frozenIds: string[] = [];
  const thawedIds: string[] = [];

  for (let i = 0; i < 20; i++) {
    const id = `mount-${i}`;
    budget.register({
      id,
      targetId: 'dotwork/brushwork',
      priority: i === 0 ? 100 : 10, // mount-0 is drilled-in active scope!
      visible: true,
      onFreeze() {
        frozenIds.push(id);
        return `data:image/png;base64,poster-${i}`;
      },
      onThaw() {
        thawedIds.push(id);
      },
    });
    await budget.touch(id);
  }

  const stats = budget.getStats();
  assert.equal(stats.totalRegistered, 20);
  assert.ok(stats.activeContexts <= 6, `expected <= 6 active contexts, got ${stats.activeContexts}`);
  assert.equal(stats.frozenCount, 14);
  // High-priority drilled-in mount-0 must never be evicted!
  assert.equal(budget.isFrozen('mount-0'), false);
  // Frozen mounts retain their bitmap poster for instant zero-pop display & capture!
  assert.equal(budget.isFrozen('mount-1'), true);
  assert.equal(budget.getFrozenPoster('mount-1'), 'data:image/png;base64,poster-1');

  // Thawing mount-1 evicts another low-priority mount and keeps total <= 6.
  await budget.thaw('mount-1');
  assert.equal(budget.isFrozen('mount-1'), false);
  assert.ok(thawedIds.includes('mount-1'));
  assert.ok(budget.getStats().activeContexts <= 6);
});

test('shared-pool mounts (WGSL skins) consume at most 1 shared GPU slot across 20 instances', async () => {
  const budget = createGpuBudgetManager({ maxActiveContexts: 6 });
  for (let i = 0; i < 20; i++) {
    budget.register({
      id: `skin-${i}`,
      targetId: 'dotwork/skin',
      sharedPool: true,
      onFreeze: () => null,
      onThaw: () => {},
    });
  }
  const stats = budget.getStats();
  assert.equal(stats.totalRegistered, 20);
  assert.equal(stats.sharedPoolEngines, 1);
  assert.equal(stats.activeContexts, 1);
  assert.equal(stats.frozenCount, 0);
});

test('attachWebGlContextRecovery prevents default on webglcontextlost and dispatches callbacks', () => {
  const listeners = new Map<string, (ev: Event) => void>();
  const fakeCanvas = {
    addEventListener(type: string, fn: (ev: Event) => void) {
      listeners.set(type, fn);
    },
    removeEventListener(type: string) {
      listeners.delete(type);
    },
  } as unknown as HTMLCanvasElement;

  let lost = false;
  let restored = false;
  let prevented = false;
  const dispose = attachWebGlContextRecovery(fakeCanvas, {
    onLost: () => {
      lost = true;
    },
    onRestored: () => {
      restored = true;
    },
  });

  listeners.get('webglcontextlost')?.({
    preventDefault() {
      prevented = true;
    },
  } as unknown as Event);
  listeners.get('webglcontextrestored')?.({} as Event);

  assert.equal(prevented, true);
  assert.equal(lost, true);
  assert.equal(restored, true);

  dispose();
  assert.equal(listeners.size, 0);
});

test('MOUNT_CONTROL_KINDS matches canonical dotwork_schema::control::Control vocabulary', () => {
  assert.deepEqual([...MOUNT_CONTROL_KINDS], [
    'param',
    'clearParam',
    'role',
    'slot',
    'scene',
    'states',
    'cue',
    'driver',
    'roll',
    'playing',
    'calm',
    'surface',
  ]);
});
