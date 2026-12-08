import assert from 'node:assert/strict';
import test from 'node:test';
import {
  createWebAttentionAdapter,
  dispatchStudioDeepLink,
} from '../src/session/webAttentionAdapter.ts';

test('dispatchStudioDeepLink routes dotwork:// URLs strictly to the matching mounted workspace adapter', () => {
  const listeners = new Map<string, Set<(evt: Event) => void>>();
  const fakeWindow = {
    location: { hash: '' },
    addEventListener(type: string, fn: (evt: Event) => void) {
      let set = listeners.get(type);
      if (!set) {
        set = new Set();
        listeners.set(type, set);
      }
      set.add(fn);
    },
    removeEventListener(type: string, fn: (evt: Event) => void) {
      listeners.get(type)?.delete(fn);
    },
    dispatchEvent(evt: Event) {
      for (const fn of listeners.get(evt.type) ?? []) fn(evt);
      return true;
    },
  };
  const fakeDocument = {
    visibilityState: 'visible',
    addEventListener() {},
    removeEventListener() {},
  };

  const prevWindow = (globalThis as Record<string, unknown>).window;
  const prevDocument = (globalThis as Record<string, unknown>).document;
  (globalThis as Record<string, unknown>).window = fakeWindow;
  (globalThis as Record<string, unknown>).document = fakeDocument;

  try {
    const receivedA: string[] = [];
    const receivedB: string[] = [];
    const noopCallbacks = (bucket: string[]) => ({
      onHashChange: () => {},
      onUrlNavigation: (url: string) => {
        bucket.push(url);
        return true;
      },
      onTabHandoffHash: () => {},
      onWindowSeen: () => {},
      onPointerDown: () => {},
      onPointerUp: () => {},
      onWheel: () => {},
      onBackShortcut: () => false,
      onTourStepShortcut: () => false,
    });

    const unsubA = createWebAttentionAdapter({ workspaceId: 'sess_A' }).mount(
      noopCallbacks(receivedA),
    );
    const unsubB = createWebAttentionAdapter({ workspaceId: 'sess_B' }).mount(
      noopCallbacks(receivedB),
    );

    const url = 'dotwork://session/sess_A?file=app.pc&node=HeroCard';
    assert.equal(dispatchStudioDeepLink(url, 'sess_A'), true);
    assert.deepEqual(receivedA, [url]);
    assert.deepEqual(receivedB, []);

    unsubA();
    unsubB();
  } finally {
    if (prevWindow === undefined) delete (globalThis as Record<string, unknown>).window;
    else (globalThis as Record<string, unknown>).window = prevWindow;
    if (prevDocument === undefined) delete (globalThis as Record<string, unknown>).document;
    else (globalThis as Record<string, unknown>).document = prevDocument;
  }
});
