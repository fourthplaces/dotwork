import test from 'node:test';
import assert from 'node:assert/strict';
import {
  createLiveCssOverlayController,
  type LiveCssEnvelope,
} from '../src/session/pcSelfHostHmr.ts';

class MockStyleEl {
  tagName = 'STYLE';
  attrs = new Map<string, string>();
  textContent = '';
  disabled = false;
  removed = false;
  parent: MockHead | null = null;
  setAttribute(k: string, v: string) {
    this.attrs.set(k, v);
  }
  getAttribute(k: string) {
    return this.attrs.get(k) ?? null;
  }
  remove() {
    this.removed = true;
    if (this.parent) {
      this.parent.children = this.parent.children.filter((c) => c !== this);
    }
  }
}

class MockHead {
  children: MockStyleEl[] = [];
  appendChild(el: MockStyleEl) {
    el.parent = this;
    this.children.push(el);
    return el;
  }
}

class MockDoc {
  head = new MockHead();
  body = null;
  viteStyles: MockStyleEl[] = [];
  listeners = new Map<string, Array<(e: unknown) => void>>();

  createElement(_tag: string) {
    return new MockStyleEl();
  }
  querySelectorAll(sel: string) {
    if (sel === 'style[data-vite-dev-id]') return this.viteStyles;
    return [];
  }
  addEventListener(type: string, fn: (e: unknown) => void) {
    const arr = this.listeners.get(type) ?? [];
    arr.push(fn);
    this.listeners.set(type, arr);
  }
  removeEventListener(type: string, fn: (e: unknown) => void) {
    const arr = this.listeners.get(type) ?? [];
    this.listeners.set(
      type,
      arr.filter((f) => f !== fn),
    );
  }
  fireKey(ev: Record<string, unknown>) {
    for (const fn of this.listeners.get('keydown') ?? []) fn(ev);
  }
}

function makeEnv(partial: Partial<LiveCssEnvelope>): LiveCssEnvelope {
  return {
    protocolVersion: 1,
    target: 'html',
    file: 'tokens.pc',
    baseRev: 0,
    rev: 1,
    tier: 'styleOnly',
    structuralFingerprint: 'fp-1',
    styleHash: 'sh-1',
    stylePayload: ':root { --surface: #ffffff; }',
    ok: true,
    ...partial,
  };
}

test('LiveCssOverlayController replaces per-file sheets, disables Vite style, handles deletions, drift, errors, handoff & Safe Mode', () => {
  const doc = new MockDoc();
  const viteStyle = new MockStyleEl();
  viteStyle.setAttribute('data-vite-dev-id', '/repo/libs/ui/src/studio-ui.dotproj/pc/tokens.pc.css');
  doc.viteStyles.push(viteStyle);

  const ctrl = createLiveCssOverlayController({
    doc: doc as unknown as Document,
    showSafeModePill: false,
  });

  // 1. Apply initial rev 1 -> disables Vite sheet and mounts atomic whole-sheet overlay
  const r1 = ctrl.applyEnvelope(makeEnv({ rev: 1, baseRev: 0, styleHash: 'h1', stylePayload: ':root { --a: 1; --b: 2; }' }));
  assert.equal(r1.applied, true);
  assert.equal(viteStyle.disabled, true);
  assert.equal(doc.head.children.length, 1);
  assert.equal(doc.head.children[0]!.textContent, ':root { --a: 1; --b: 2; }');

  // 2. Apply rev 2 removing `--b` -> whole-sheet replaceSync deletes `--b` cleanly
  const r2 = ctrl.applyEnvelope(makeEnv({ rev: 2, baseRev: 1, styleHash: 'h2', stylePayload: ':root { --a: 1; }' }));
  assert.equal(r2.applied, true);
  assert.equal(doc.head.children[0]!.textContent, ':root { --a: 1; }');

  // 3. Mismatched baseRev triggers resync without mutating sheet
  const rDrift = ctrl.applyEnvelope(makeEnv({ rev: 4, baseRev: 3, styleHash: 'h4', stylePayload: ':root { --a: 9; }' }));
  assert.equal(rDrift.applied, false);
  assert.equal(rDrift.needsResync, true);
  assert.equal(doc.head.children[0]!.textContent, ':root { --a: 1; }');

  // 4. Parse/compile error preserves last-known-good sheet
  const rErr = ctrl.applyEnvelope(makeEnv({ ok: false, error: 'syntax error', rev: 2, baseRev: 2 }));
  assert.equal(rErr.applied, false);
  assert.equal(rErr.reason, 'compile_error');
  assert.equal(doc.head.children[0]!.textContent, ':root { --a: 1; }');

  // 5. Vite confirms matching styleHash -> drops overlay and re-enables Vite stylesheet!
  assert.equal(ctrl.confirmBundlerHash('tokens.pc', 'wrong-hash'), false);
  assert.equal(ctrl.confirmBundlerHash('tokens.pc', 'h2'), true);
  assert.equal(viteStyle.disabled, false);
  assert.equal(doc.head.children.length, 0);

  // 6. Safe mode via capture-phase keyboard chord (Cmd+Shift+.) immediately clears overlays & blocks future ones
  ctrl.applyEnvelope(makeEnv({ rev: 3, baseRev: 0, styleHash: 'h3', stylePayload: ':root { --broken: 1; }' }));
  assert.equal(ctrl.activeFileCount(), 1);
  doc.fireKey({ metaKey: true, shiftKey: true, key: '.', preventDefault() {}, stopPropagation() {} });
  assert.equal(ctrl.isSafeMode(), true);
  assert.equal(ctrl.activeFileCount(), 0);
  assert.equal(viteStyle.disabled, false);

  const rBlocked = ctrl.applyEnvelope(makeEnv({ rev: 4, baseRev: 0, styleHash: 'h4' }));
  assert.equal(rBlocked.applied, false);
  assert.equal(rBlocked.reason, 'safe_mode');

  ctrl.dispose();
});

test('roomEngine routes main Chat messages directly to Room threadId "main" when a live external agent is connected', async () => {
  const { roomEngine } = await import('../src/domains/notes/roomEngine.ts');
  const { initialState } = await import('../src/app/state.ts');

  const posted: Array<{ threadId: string; text: string; messageId: string }> = [];
  let collaborators: Array<{ id: string; kind: 'human' | 'agent'; name: string }> = [];

  const makeState = () => ({
    ...initialState,
    session: {
      ...initialState.session,
      collaborators: collaborators as typeof initialState.session.collaborators,
    },
  });

  const engine = roomEngine(
    {
      dispatch() {},
      getState: makeState,
    },
    {
      onRoomPostMessage: async (req) => {
        posted.push(req);
      },
    },
  );

  // Without a live external agent, plain main Chat message does not route to Room directly
  const s0 = makeState();
  engine.handleEvent?.(
    {
      type: 'ui/messageSubmitted',
      id: '1',
      at: '2026-12-06T00:00:00Z',
      projectId: 'p1',
      text: 'Hello built-in LLM',
      entityId: null,
      pinId: null,
    } as never,
    s0,
    s0,
  );
  assert.equal(posted.length, 0);

  // With a live external MCP agent connected, plain main Chat routes straight to threadId "main"
  collaborators = [{ id: 'mcp:antigravity', kind: 'agent', name: 'Antigravity' }];
  const s1 = makeState();
  engine.handleEvent?.(
    {
      type: 'ui/messageSubmitted',
      id: '2',
      at: '2026-12-06T00:00:01Z',
      projectId: 'p1',
      text: 'Make the inspector tighter',
      entityId: null,
      pinId: null,
    } as never,
    s1,
    s1,
  );
  assert.equal(posted.length, 1);
  assert.equal(posted[0]!.threadId, 'main');
  assert.equal(posted[0]!.text, 'Make the inspector tighter');
});
