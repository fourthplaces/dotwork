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

test('roomEngine always persists main Chat messages to Room threadId "main" (solo, agent, or human peer)', async () => {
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

  // Unified Room Persistence: even solo messages persist to Room `main` so late-connecting MCP agents see full history.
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
  assert.equal(posted.length, 1);
  assert.equal(posted[0]!.threadId, 'main');
  assert.equal(posted[0]!.text, 'Hello built-in LLM');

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
  assert.equal(posted.length, 2);
  assert.equal(posted[1]!.threadId, 'main');
  assert.equal(posted[1]!.text, 'Make the inspector tighter');

  // Participant-neutral: a live human peer ALSO routes main Chat straight to threadId "main"
  collaborators = [{ id: 'sess-human-2', kind: 'human', name: 'Alice' }];
  const s2 = makeState();
  engine.handleEvent?.(
    {
      type: 'ui/messageSubmitted',
      id: '3',
      at: '2026-12-06T00:00:02Z',
      projectId: 'p1',
      text: 'Hey Alice, check the card spacing',
      entityId: null,
      pinId: null,
    } as never,
    s2,
    s2,
  );
  assert.equal(posted.length, 3);
  assert.equal(posted[2]!.threadId, 'main');
  assert.equal(posted[2]!.text, 'Hey Alice, check the card spacing');
});

test('canvas/targetFocused resolves direct artboards AND imported componentUsages and glides camera + selection', async () => {
  const { rootReducer } = await import('../src/app/reducer.ts');
  const { initialState } = await import('../src/app/state.ts');
  const { parsePcSourceAttr } = await import('../src/session/pcSelfHostHmr.ts');

  assert.deepEqual(parsePcSourceAttr('chat-room.pc:DiagnosticsBadge:abc-0'), {
    file: 'chat-room.pc',
    component: 'DiagnosticsBadge',
    sourceId: 'abc-0',
  });
  assert.equal(parsePcSourceAttr('../etc/passwd:Evil:0'), null);

  const base = {
    ...initialState,
    workspace: {
      ...initialState.workspace,
      openProjectId: 'studio-ui',
      projects: [
        {
          id: 'studio-ui',
          title: 'Studio UI',
          engine: 'html' as const,
          surfaceKind: 'dom' as const,
        } as never,
      ],
    },
    canvas: {
      ...initialState.canvas,
      size: { width: 1200, height: 800 },
    },
    stage: {
      ...initialState.stage,
      rects: {
        'frame:0': { x: 32, y: 32, width: 276, height: 396 },
        'frame:2': { x: 680, y: 32, width: 580, height: 220 },
      },
      pcInterface: {
        entry: 'studio-showcase.pc',
        target: 'html',
        components: [
          { name: 'LeftSidebarCanvas', file: 'studio-showcase.pc', isPublic: true, props: [], variants: [], slots: [] },
          { name: 'RightPanelCanvas', file: 'studio-showcase.pc', isPublic: true, props: [], variants: [], slots: [] },
          { name: 'StageChromeCanvas', file: 'studio-showcase.pc', isPublic: true, props: [], variants: [], slots: [] },
        ],
        componentUsages: {
          DiagnosticsBadge: [
            { file: 'studio-showcase.pc', inComponent: 'StageChromeCanvas', elementId: 'diag-1', line: 10 },
          ],
        },
      },
    },
  };

  // Focusing imported component "DiagnosticsBadge" resolves its host artboard StageChromeCanvas (frame:2)
  const next = rootReducer(base, {
    type: 'canvas/targetFocused',
    id: 'ev-1',
    at: '2026-12-06T00:00:00Z',
    targetId: 'DiagnosticsBadge',
    select: true,
  });
  assert.equal(next.selection.entityId, 'frame:2');
  assert.notDeepEqual(next.canvas.transform, base.canvas.transform, 'camera must glide to frame:2');
});
