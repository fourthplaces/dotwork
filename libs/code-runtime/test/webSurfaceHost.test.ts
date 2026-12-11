import assert from 'node:assert/strict';
import test from 'node:test';

import {
  createCanvasBridgeEnvelope,
  RenderEngineRegistry,
  type RendererFact,
  type StudioToSurfaceMessage,
  type SurfaceToStudioMessage,
} from '@dotwork/stage-protocol';
import {
  buildIsolatedSurfaceUrl,
  createWebSurfaceHost,
  defineWebSurfacePlugin,
  generateBridgeToken,
} from '../src/index.ts';

function createMockSurfaceEnv() {
  const postedToIframe: Array<{ data: unknown; origin: string }> = [];
  const winListeners = new Map<string, Set<(ev: unknown) => void>>();
  let iframeFocused = 0;
  let parentFocused = 0;

  const contentWindow = {
    postMessage(data: unknown, origin: string) {
      postedToIframe.push({ data, origin });
    },
    focus() {
      iframeFocused += 1;
    },
  };

  const makeEl = (tagName: string) => {
    const attrs = new Map<string, string>();
    const el: Record<string, unknown> = {
      tagName,
      style: {} as Record<string, string>,
      children: [] as unknown[],
      src: '',
      removed: false,
      contentWindow: tagName === 'iframe' ? contentWindow : undefined,
      _textContent: '',
      get textContent() {
        return el._textContent as string;
      },
      set textContent(v: string) {
        el._textContent = v;
        if (v === '') (el.children as unknown[]).length = 0;
      },
      ownerDocument: null as unknown,
      setAttribute(k: string, v: string) {
        attrs.set(k, v);
      },
      getAttribute(k: string) {
        return attrs.get(k) ?? null;
      },
      appendChild(child: unknown) {
        (el.children as unknown[]).push(child);
        return child;
      },
      remove() {
        el.removed = true;
      },
    };
    return el;
  };

  const doc = {
    createElement(tag: string) {
      const el = makeEl(tag);
      el.ownerDocument = doc;
      return el;
    },
  };

  const container = doc.createElement('div');

  const dispatchRaw = (
    data: unknown,
    origin = 'http://dw-surface-main.localhost:8659',
    source: unknown = contentWindow,
  ) => {
    const ev = { source, origin, data };
    for (const fn of winListeners.get('message') ?? []) {
      fn(ev);
    }
  };

  const dispatchFromIframe = (
    sessionId: string,
    message: SurfaceToStudioMessage,
    token?: string,
    origin = 'http://dw-surface-main.localhost:8659',
  ) => {
    dispatchRaw(createCanvasBridgeEnvelope(sessionId, 1, message, token), origin);
  };

  return {
    container,
    contentWindow,
    postedToIframe,
    winListeners,
    dispatchRaw,
    dispatchFromIframe,
    getIframeFocusCount: () => iframeFocused,
    getParentFocusCount: () => parentFocused,
    markParentFocused: () => {
      parentFocused += 1;
    },
  };
}

test('buildIsolatedSurfaceUrl derives distinct dw-surface-<id>.localhost origin and pins parentOrigin + token', () => {
  const token = generateBridgeToken();
  assert.ok(token.length >= 16);
  const url = buildIsolatedSurfaceUrl({
    apiBase: 'http://127.0.0.1:8659',
    sessionId: 'sess-1',
    entryPath: 'engines/pixel-platformer/scene.pc',
    surfaceId: 'Main Stage',
    mode: 'design',
    parentOrigin: 'http://localhost:5185',
    bridgeToken: token,
  });
  const parsed = new URL(url);
  assert.equal(parsed.hostname, 'dw-surface-main-stage.localhost');
  assert.equal(parsed.port, '8659');
  assert.equal(
    parsed.pathname,
    '/api/dotwork/sessions/sess-1/surface/engines/pixel-platformer/scene.pc',
  );
  assert.equal(parsed.searchParams.get('mode'), 'design');
  assert.equal(parsed.searchParams.get('parentOrigin'), 'http://localhost:5185');
  assert.equal(parsed.searchParams.get('token'), token);
});

test('createWebSurfaceHost enforces distinct-origin & token validation, replays desired state on reload, proxies CanvasBridge, and restores Studio focus', async () => {
  const env = createMockSurfaceEnv();
  const prevWindow = (globalThis as Record<string, unknown>).window;
  (globalThis as Record<string, unknown>).window = {
    location: { href: 'http://localhost:5185/' },
    focus() {
      env.markParentFocused();
    },
    addEventListener(type: string, fn: (ev: unknown) => void) {
      let set = env.winListeners.get(type);
      if (!set) {
        set = new Set();
        env.winListeners.set(type, set);
      }
      set.add(fn);
    },
    removeEventListener(type: string, fn: (ev: unknown) => void) {
      env.winListeners.get(type)?.delete(fn);
    },
  };

  try {
    const facts: RendererFact[] = [];
    const logs: Array<{ level: string; text: string }> = [];
    const errors: string[] = [];
    const readyCaps: Array<{ supportsHotPatch?: boolean } | undefined> = [];
    let exitRequested = 0;

    const surfaceUrl = buildIsolatedSurfaceUrl({
      apiBase: 'http://127.0.0.1:8659',
      sessionId: 'sess-1',
      entryPath: 'card.pc',
      surfaceId: 'main',
      mode: 'design',
      parentOrigin: 'http://localhost:5185',
      bridgeToken: 'tok-secret-123',
    });

    const host = createWebSurfaceHost({
      targetId: 'html',
      surfaceUrl,
      sessionId: 'sess-1',
      bridgeToken: 'tok-secret-123',
      onReady: (caps) => readyCaps.push(caps),
      onLog: (level, text) => logs.push({ level, text }),
      onError: (diag) => errors.push(diag.message),
      onRequestExit: () => {
        exitRequested += 1;
      },
    });
    host.subscribe((fact) => facts.push(fact));

    // 1. Mount iframe -> starts in design mode with pointer-events: none and no allow-modals
    host.authoring?.attachSurfaceElement?.('main', env.container as unknown as HTMLElement);
    const iframe = (env.container.children as Array<Record<string, unknown>>)[0]!;
    assert.equal(iframe.tagName, 'iframe');
    assert.equal((iframe.style as Record<string, string>).pointerEvents, 'none');
    const sandbox = (iframe.getAttribute as (k: string) => string | null)('sandbox') ?? '';
    assert.ok(!sandbox.includes('allow-modals'));

    // Desired state queued BEFORE surface is ready
    host.send({ kind: 'applyPayload', payload: { css: ':root{}' } });
    host.authoring?.setControl?.('var.accent', '#52ffd8');
    host.send({ kind: 'setVariants', variants: { dark: true } });
    assert.equal(env.postedToIframe.length, 0);

    // 2. Spoofed origin or wrong token MUST be ignored
    env.dispatchFromIframe('sess-1', { type: 'ready' }, 'wrong-token');
    env.dispatchFromIframe('sess-1', { type: 'ready' }, 'tok-secret-123', 'http://evil.localhost:8659');
    assert.equal(readyCaps.length, 0);

    // 3. Valid ready -> replies with handshake + replays desired payload, vars, variants
    env.dispatchFromIframe(
      'sess-1',
      { type: 'ready', capabilities: { supportsHotPatch: true } },
      'tok-secret-123',
    );
    assert.equal(readyCaps.length, 1);
    assert.equal(readyCaps[0]?.supportsHotPatch, true);
    assert.equal(env.postedToIframe[0]?.origin, 'http://dw-surface-main.localhost:8659');
    const sentMessages = env.postedToIframe.map(
      (entry) => (entry.data as { message: StudioToSurfaceMessage }).message,
    );
    assert.equal(sentMessages[0]?.type, 'handshake');
    assert.equal(sentMessages[1]?.type, 'applyPayload');
    assert.deepEqual(sentMessages[2], { type: 'patchVars', vars: { accent: '#52ffd8' } });
    assert.deepEqual(sentMessages[3], { type: 'setVariants', variants: { dark: true } });

    // 4. rectsUpdated flows into StageHost facts
    env.dispatchFromIframe(
      'sess-1',
      {
        type: 'rectsUpdated',
        revision: 1,
        rects: { 'el-1': { x: 10, y: 20, width: 120, height: 48 } },
      },
      'tok-secret-123',
    );
    assert.ok(facts.some((f) => f.kind === 'rectsUpdated'));

    // 5. hitTest round-trips over CanvasBridge including surfaceId and deep flag
    const hitPromise = host.interaction!.hitTest({
      requestId: 7,
      surfaceId: 'main',
      point: { x: 40, y: 35 },
      intent: 'hover',
      deep: true,
    });
    const lastSent = (env.postedToIframe[env.postedToIframe.length - 1]!.data as {
      message: StudioToSurfaceMessage;
    }).message;
    assert.deepEqual(lastSent, {
      type: 'hitTest',
      requestId: 7,
      surfaceId: 'main',
      x: 40,
      y: 35,
      intent: 'hover',
      deep: true,
    });

    env.dispatchFromIframe(
      'sess-1',
      {
        type: 'hitTestResult',
        requestId: 7,
        revision: 1,
        target: {
          ref: {
            targetId: 'html',
            surfaceId: 'main',
            mountPath: [],
            runtimeId: 'el-1',
            virtId: 'el-1',
            sourceId: 'el-1',
          },
          label: 'Card',
          role: 'object',
          selectable: true,
          drillable: false,
          overlays: [],
        },
        path: [],
      },
      'tok-secret-123',
    );
    const hitRes = await hitPromise;
    assert.equal(hitRes.target?.ref.sourceId, 'el-1');

    // 6. Preview focuses iframe; returning to Design restores Studio window focus!
    host.send({ kind: 'setMode', mode: 'preview' });
    assert.equal((iframe.style as Record<string, string>).pointerEvents, 'auto');
    assert.equal(env.getIframeFocusCount(), 1);

    host.send({ kind: 'setMode', mode: 'design' });
    assert.equal((iframe.style as Record<string, string>).pointerEvents, 'none');
    assert.equal(env.getParentFocusCount(), 1);

    // 7. Malformed error payload is silently ignored; non-fatal error != loadFailed; fatal === loadFailed
    env.dispatchRaw({
      channel: 'dotwork.canvas-bridge/v1',
      sessionId: 'sess-1',
      revision: 1,
      token: 'tok-secret-123',
      message: { type: 'error' }, // missing diagnostic!
    });
    assert.equal(errors.length, 0);

    env.dispatchFromIframe(
      'sess-1',
      { type: 'log', level: 'log', text: 'Map loaded' },
      'tok-secret-123',
    );
    env.dispatchFromIframe(
      'sess-1',
      { type: 'error', diagnostic: { message: 'Tile timeout' }, fatal: false },
      'tok-secret-123',
    );
    assert.equal(facts.some((f) => f.kind === 'loadFailed'), false);

    env.dispatchFromIframe(
      'sess-1',
      { type: 'error', diagnostic: { message: 'Module missing' }, fatal: true },
      'tok-secret-123',
    );
    assert.equal(facts.some((f) => f.kind === 'loadFailed'), true);

    env.dispatchFromIframe('sess-1', { type: 'requestExit' }, 'tok-secret-123');
    assert.deepEqual(logs, [{ level: 'log', text: 'Map loaded' }]);
    assert.deepEqual(errors, ['Tile timeout', 'Module missing']);
    assert.equal(exitRequested, 1);

    // 8. Destructured send({ kind: 'dispose' }) cleans up cleanly
    const { send } = host;
    send({ kind: 'dispose' });
    assert.equal(iframe.removed, true);
    assert.equal(env.winListeners.get('message')?.size ?? 0, 0);

    // 9. Negative security check: refuse to mount an isolated surface on Studio's own origin!
    (globalThis as Record<string, unknown>).window = {
      location: { href: 'http://localhost:5185/', origin: 'http://localhost:5185' },
      addEventListener() {},
      removeEventListener() {},
    };
    const sameOriginFacts: RendererFact[] = [];
    const sameOriginHost = createWebSurfaceHost({
      targetId: 'html',
      surfaceUrl: 'http://localhost:5185/api/dotwork/sessions/sess-1/surface/card.pc',
      sessionId: 'sess-1',
    });
    sameOriginHost.subscribe((f) => sameOriginFacts.push(f));
    const sameOriginEnv = createMockSurfaceEnv();
    sameOriginHost.authoring?.attachSurfaceElement?.(
      'main',
      sameOriginEnv.container as unknown as HTMLElement,
    );
    assert.equal((sameOriginEnv.container.children as unknown[]).length, 0);
    assert.ok(sameOriginFacts.some((f) => f.kind === 'loadFailed' && /Studio origin/.test(f.message)));
    sameOriginHost.dispose();
  } finally {
    (globalThis as Record<string, unknown>).window = prevWindow;
  }
});

test('defineWebSurfacePlugin registers into RenderEngineRegistry cleanly with zero Studio awareness', () => {
  const env = createMockSurfaceEnv();
  const prevWindow = (globalThis as Record<string, unknown>).window;
  (globalThis as Record<string, unknown>).window = {
    location: { href: 'http://localhost:5185/', origin: 'http://localhost:5185' },
    addEventListener(type: string, fn: (ev: unknown) => void) {
      let set = env.winListeners.get(type);
      if (!set) {
        set = new Set();
        env.winListeners.set(type, set);
      }
      set.add(fn);
    },
    removeEventListener(type: string, fn: (ev: unknown) => void) {
      env.winListeners.get(type)?.delete(fn);
    },
  };

  try {
    const plugin = defineWebSurfacePlugin({
      targetId: 'ext/vite-react',
      label: 'Vite React App',
      resolveSurface: () => ({
        surfaceUrl: buildIsolatedSurfaceUrl({
          apiBase: 'http://127.0.0.1:8659',
          sessionId: 'sess-ext',
          entryPath: 'app.pc',
          surfaceId: 'vite-1',
          mode: 'design',
          parentOrigin: 'http://localhost:5185',
          bridgeToken: 'tok-ext',
        }),
        sessionId: 'sess-ext',
        bridgeToken: 'tok-ext',
      }),
    });

    const registry = new RenderEngineRegistry();
    registry.register(plugin);
    assert.equal(registry.get('ext/vite-react')?.capabilities.surfaceKind, 'dom');
    assert.equal(registry.get('ext/vite-react')?.capabilities.supportsNodeRects, true);

    const host = registry.createHost('ext/vite-react');
    assert.ok(host);
    host.authoring?.attachSurfaceElement?.('main', env.container as unknown as HTMLElement);
    const iframe = (env.container.children as Array<Record<string, unknown>>)[0]!;
    assert.equal(iframe.tagName, 'iframe');
    assert.match(String(iframe.src), /^http:\/\/dw-surface-vite-1\.localhost:8659\//);
    host.dispose();
  } finally {
    (globalThis as Record<string, unknown>).window = prevWindow;
  }
});
