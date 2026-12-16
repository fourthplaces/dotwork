import test from 'node:test';
import assert from 'node:assert/strict';
import {
  attachDomCanvasBridge,
  buildExternalStageUrl,
  collectPcNodeRects,
  computeRevealOverrides,
  createWebSurfaceHost,
  getPcElementIdentity,
  hitTestPcDom,
  measureElementBounds,
  parseRevealAttribute,
} from '../src/index.ts';

interface FakeRect {
  left: number;
  top: number;
  width: number;
  height: number;
  right: number;
  bottom: number;
}

class FakeElement {
  tagName: string;
  attrs = new Map<string, string>();
  style: Record<string, string> = {};
  children: FakeElement[] = [];
  parentElement: FakeElement | null = null;
  private rect: FakeRect;

  constructor(
    tagName: string,
    attrs: Record<string, string>,
    rect: { left: number; top: number; width: number; height: number },
    style: Record<string, string> = {},
  ) {
    this.tagName = tagName.toUpperCase();
    for (const [k, v] of Object.entries(attrs)) {
      this.attrs.set(k, v);
    }
    this.style = style;
    this.rect = {
      ...rect,
      right: rect.left + rect.width,
      bottom: rect.top + rect.height,
    };
  }

  append(child: FakeElement): FakeElement {
    child.parentElement = this;
    this.children.push(child);
    return child;
  }

  getAttribute(name: string): string | null {
    return this.attrs.get(name) ?? null;
  }

  hasAttribute(name: string): boolean {
    return this.attrs.has(name);
  }

  getBoundingClientRect(): FakeRect {
    return this.rect;
  }

  matches(selector: string): boolean {
    if (selector.includes('data-pc-inst') && this.attrs.has('data-pc-inst')) return true;
    if (selector.includes('data-pc-virt-id') && this.attrs.has('data-pc-virt-id')) return true;
    if (selector.includes('data-pc-id') && this.attrs.has('data-pc-id')) return true;
    return false;
  }

  querySelectorAll(selector: string): FakeElement[] {
    const out: FakeElement[] = [];
    const walk = (node: FakeElement) => {
      for (const c of node.children) {
        if (c.matches(selector)) out.push(c);
        walk(c);
      }
    };
    walk(this);
    return out;
  }
}

test('measureElementBounds computes descendant union box for display: contents provenance wrappers', () => {
  const wrapper = new FakeElement(
    'span',
    { 'data-pc-inst': 'screen.pc#card_1', 'data-pc-external': 'Card' },
    { left: 0, top: 0, width: 0, height: 0 },
    { display: 'contents' },
  );
  wrapper.append(new FakeElement('div', {}, { left: 20, top: 30, width: 100, height: 40 }));
  wrapper.append(new FakeElement('div', {}, { left: 40, top: 70, width: 140, height: 50 }));

  const box = measureElementBounds(wrapper as unknown as Element);
  assert.deepEqual(box, { x: 20, y: 30, width: 160, height: 90 });

  const ident = getPcElementIdentity(wrapper as unknown as Element);
  assert.equal(ident?.runtimeId, 'screen.pc#card_1');
  assert.equal(ident?.sourceFile, 'screen.pc');
  assert.equal(ident?.sourceId, 'card_1');
  assert.equal(ident?.externalName, 'Card');
});

test('collectPcNodeRects measures both direct and display: contents external wrappers', () => {
  const root = new FakeElement('div', {}, { left: 0, top: 0, width: 800, height: 600 });
  const cardWrapper = root.append(
    new FakeElement(
      'span',
      { 'data-pc-inst': 'screen.pc#card_1', 'data-pc-external': 'Card' },
      { left: 0, top: 0, width: 0, height: 0 },
      { display: 'contents' },
    ),
  );
  const cardSurface = cardWrapper.append(
    new FakeElement('div', {}, { left: 16, top: 24, width: 320, height: 180 }),
  );
  cardSurface.append(
    new FakeElement(
      'button',
      { 'data-pc-inst': 'screen.pc#btn_1', 'data-pc-external': 'Button' },
      { left: 32, top: 140, width: 96, height: 36 },
    ),
  );

  const rects = collectPcNodeRects(root as unknown as ParentNode);
  assert.deepEqual(rects['screen.pc#card_1'], { x: 16, y: 24, width: 320, height: 180 });
  assert.deepEqual(rects['card_1'], { x: 16, y: 24, width: 320, height: 180 });
  assert.deepEqual(rects['screen.pc#btn_1'], { x: 32, y: 140, width: 96, height: 36 });
});

test('repeated Paperclip component instances disambiguate inner external runtimeId and mountPath', () => {
  const root = new FakeElement('div', {}, { left: 0, top: 0, width: 800, height: 600 });
  const card1 = root.append(
    new FakeElement(
      'div',
      { 'data-pc-inst': 'screen.pc#card_1', 'data-pc-id': 'card.pc#root' },
      { left: 10, top: 10, width: 200, height: 100 },
    ),
  );
  const btn1 = card1.append(
    new FakeElement(
      'button',
      { 'data-pc-inst': 'card.pc#btn_1', 'data-pc-external': 'Button' },
      { left: 20, top: 40, width: 80, height: 30 },
    ),
  );
  const card2 = root.append(
    new FakeElement(
      'div',
      { 'data-pc-inst': 'screen.pc#card_2', 'data-pc-id': 'card.pc#root' },
      { left: 240, top: 10, width: 200, height: 100 },
    ),
  );
  const btn2 = card2.append(
    new FakeElement(
      'button',
      { 'data-pc-inst': 'card.pc#btn_1', 'data-pc-external': 'Button' },
      { left: 250, top: 40, width: 80, height: 30 },
    ),
  );

  const id1 = getPcElementIdentity(btn1 as unknown as Element);
  const id2 = getPcElementIdentity(btn2 as unknown as Element);
  assert.equal(id1?.runtimeId, 'screen.pc#card_1/card.pc#btn_1');
  assert.deepEqual(id1?.mountPath, ['screen.pc#card_1']);
  assert.equal(id2?.runtimeId, 'screen.pc#card_2/card.pc#btn_1');
  assert.deepEqual(id2?.mountPath, ['screen.pc#card_2']);
  assert.equal(id2?.rawId, 'card.pc#btn_1');
  assert.equal(id2?.sourceId, 'btn_1');

  const rects = collectPcNodeRects(root as unknown as ParentNode);
  assert.deepEqual(rects['screen.pc#card_1/card.pc#btn_1'], { x: 20, y: 40, width: 80, height: 30 });
  assert.deepEqual(rects['screen.pc#card_2/card.pc#btn_1'], { x: 250, y: 40, width: 80, height: 30 });

  const hit = hitTestPcDom(root as unknown as ParentNode, {
    surfaceId: 'main',
    targetId: 'html',
    x: 260,
    y: 50,
    intent: 'select',
    doc: { elementsFromPoint: () => [btn2, card2, root] } as unknown as Document,
  });
  assert.equal(hit.target?.ref.runtimeId, 'screen.pc#card_2/card.pc#btn_1');
  assert.deepEqual(hit.target?.ref.mountPath, ['screen.pc#card_2']);
  assert.equal(hit.target?.ref.sourceId, 'btn_1');
});

test('hitTestPcDom walks ancestors through display: contents wrappers and honors trapsFocus', () => {
  const root = new FakeElement('div', {}, { left: 0, top: 0, width: 800, height: 600 });
  const selectWrapper = root.append(
    new FakeElement(
      'span',
      {
        'data-pc-inst': 'screen.pc#select_1',
        'data-pc-external': 'Select',
        'data-pc-traps-focus': 'true',
      },
      { left: 0, top: 0, width: 0, height: 0 },
      { display: 'contents' },
    ),
  );
  const innerInput = selectWrapper.append(
    new FakeElement(
      'input',
      { 'data-pc-inst': 'screen.pc#input_inner' },
      { left: 20, top: 20, width: 180, height: 32 },
    ),
  );

  // elementsFromPoint skips display: contents wrappers, returning only innerInput + root
  const fakeDoc = {
    elementsFromPoint: () => [innerInput, root],
  } as unknown as Document;

  const normalHit = hitTestPcDom(root as unknown as ParentNode, {
    surfaceId: 'main',
    targetId: 'html',
    x: 40,
    y: 30,
    intent: 'select',
    doc: fakeDoc,
  });
  assert.equal(normalHit.target?.ref.runtimeId, 'screen.pc#select_1');
  assert.equal(normalHit.target?.ref.virtId, 'select_1');
  assert.equal(normalHit.target?.ref.sourceId, 'select_1');
  assert.equal(normalHit.target?.label, 'Select');
  assert.equal(normalHit.path.length, 2);

  const deepHit = hitTestPcDom(root as unknown as ParentNode, {
    surfaceId: 'main',
    targetId: 'html',
    x: 40,
    y: 30,
    intent: 'deep-select',
    deep: true,
    doc: fakeDoc,
  });
  assert.equal(deepHit.target?.ref.runtimeId, 'screen.pc#input_inner');
});

test('buildExternalStageUrl builds validated stage URLs and rejects unsafe schemes/credentials', () => {
  const url = buildExternalStageUrl({
    stageUrl: 'http://localhost:5173/__dotwork/stage',
    sessionId: 'sess-42',
    entryPath: '/screens/SignalsWorkbench.pc',
    componentName: 'SignalsWorkbench',
    mode: 'design',
    parentOrigin: 'http://127.0.0.1:8659',
    bridgeToken: 'abc123',
    take: 'take/shadow-1',
  });
  const parsed = new URL(url);
  assert.equal(parsed.origin, 'http://localhost:5173');
  assert.equal(parsed.pathname, '/__dotwork/stage');
  assert.equal(parsed.searchParams.get('session'), 'sess-42');
  assert.equal(parsed.searchParams.get('entry'), 'screens/SignalsWorkbench.pc');
  assert.equal(parsed.searchParams.get('component'), 'SignalsWorkbench');
  assert.equal(parsed.searchParams.get('mode'), 'design');
  assert.equal(parsed.searchParams.get('parentOrigin'), 'http://127.0.0.1:8659');
  assert.equal(parsed.searchParams.get('token'), 'abc123');
  assert.equal(parsed.searchParams.get('take'), 'take/shadow-1');

  assert.throws(() =>
    buildExternalStageUrl({
      stageUrl: 'javascript:alert(1)',
      sessionId: 's',
      entryPath: 'a.pc',
    }),
  );
  assert.throws(() =>
    buildExternalStageUrl({
      stageUrl: 'http://user:pass@localhost:5173/__dotwork/stage',
      sessionId: 's',
      entryPath: 'a.pc',
    }),
  );
});

test('computeRevealOverrides opens ancestor @reveal overlays when selecting nested children and clears on deselect', () => {
  assert.deepEqual(parseRevealAttribute('isOpen=true'), ['isOpen', true]);
  assert.deepEqual(parseRevealAttribute('activeTab="claims"'), ['activeTab', 'claims']);

  const root = new FakeElement('div', {}, { left: 0, top: 0, width: 800, height: 600 });
  const dialogWrapper = root.append(
    new FakeElement(
      'span',
      {
        'data-pc-inst': 'modal.pc#dialog_1',
        'data-pc-external': 'Dialog',
        'data-pc-reveal': 'isOpen=true',
      },
      { left: 0, top: 0, width: 0, height: 0 },
      { display: 'contents' },
    ),
  );
  const footerBtn = dialogWrapper.append(
    new FakeElement(
      'span',
      {
        'data-pc-inst': 'modal.pc#confirm_btn',
        'data-pc-external': 'Button',
        'data-pc-traps-focus': 'true',
      },
      { left: 100, top: 200, width: 88, height: 32 },
    ),
  );
  assert.ok(footerBtn);

  // Selecting nested child button inside Dialog reveals ancestor Dialog { isOpen: true }
  const revealed = computeRevealOverrides(root as unknown as ParentNode, 'modal.pc#confirm_btn');
  assert.deepEqual(revealed, { 'modal.pc#dialog_1': { isOpen: true } });

  // Selecting Dialog directly by bare sourceId also reveals it
  const direct = computeRevealOverrides(root as unknown as ParentNode, 'dialog_1');
  assert.deepEqual(direct, { 'modal.pc#dialog_1': { isOpen: true } });

  // Clearing selection closes revealed overlays cleanly
  const cleared = computeRevealOverrides(root as unknown as ParentNode, null);
  assert.deepEqual(cleared, {});

  // Closed Dialog (unmounted children!) with data-pc-reveal-descendants reveals on Component::id selection
  const closedRoot = new FakeElement('div', {}, { left: 0, top: 0, width: 800, height: 600 });
  closedRoot.append(
    new FakeElement(
      'span',
      {
        'data-pc-inst': 'modal.pc#closed_dialog',
        'data-pc-external': 'Dialog',
        'data-pc-reveal': 'isOpen=true',
        'data-pc-reveal-descendants': 'body_copy,confirm_btn',
      },
      { left: 0, top: 0, width: 0, height: 0 },
      { display: 'contents' },
    ),
  );
  assert.deepEqual(
    computeRevealOverrides(closedRoot as unknown as ParentNode, 'SignalsWorkbench::confirm_btn'),
    { 'modal.pc#closed_dialog': { isOpen: true } },
  );
});

test('createWebSurfaceHost forwards inspectNodes -> selectNode and setControl -> patchNodeOverrides and replays on ready', async () => {
  const posted: Array<{ data: unknown; origin: string }> = [];
  const winListeners = new Map<string, Set<(ev: unknown) => void>>();

  const fakeContentWindow = {
    postMessage(data: unknown, origin: string) {
      posted.push({ data, origin });
    },
    focus() {},
  };
  const fakeIframe = {
    style: {} as Record<string, string>,
    src: '',
    contentWindow: fakeContentWindow,
    setAttribute() {},
    remove() {},
    blur() {},
  };
  const fakeDoc = {
    createElement: () => fakeIframe,
  };
  const fakeContainer = {
    ownerDocument: fakeDoc,
    innerHTML: '',
    appendChild() {},
  };

  const prevWindow = (globalThis as Record<string, unknown>).window;
  const prevDoc = (globalThis as Record<string, unknown>).document;
  (globalThis as Record<string, unknown>).window = {
    location: { href: 'http://127.0.0.1:8659/studio/', origin: 'http://127.0.0.1:8659' },
    addEventListener(type: string, fn: (ev: unknown) => void) {
      if (!winListeners.has(type)) winListeners.set(type, new Set());
      winListeners.get(type)!.add(fn);
    },
    removeEventListener(type: string, fn: (ev: unknown) => void) {
      winListeners.get(type)?.delete(fn);
    },
    focus() {},
  };
  (globalThis as Record<string, unknown>).document = fakeDoc;

  try {
    const host = createWebSurfaceHost({
      targetId: 'html',
      surfaceUrl: 'http://localhost:5173/__dotwork/stage?session=s1&entry=modal.pc',
      sessionId: 's1',
      bridgeToken: 'tok-99',
    });
    host.authoring?.attachSurfaceElement?.('main', fakeContainer as unknown as HTMLElement);

    // Queue selection + live override + docVariants BEFORE iframe announces ready -> must replay on ready!
    host.send({ kind: 'inspectNodes', nodeIds: ['modal.pc#confirm_btn'] });
    host.send({ kind: 'setControl', controlId: 'modal.pc#confirm_btn::variant', value: 'primary' });
    host.send({ kind: 'setControl', controlId: 'docVariants', value: 'dark page-sage' });

    for (const fn of winListeners.get('message') ?? []) {
      fn({
        source: fakeContentWindow,
        origin: 'http://localhost:5173',
        data: {
          channel: 'dotwork.canvas-bridge/v1',
          sessionId: 's1',
          revision: 0,
          token: 'tok-99',
          message: { type: 'ready', capabilities: { supportsHotPatch: true } },
        },
      });
    }

    const msgTypes = posted.map((p) => (p.data as { message: { type: string } }).message.type);
    assert.ok(msgTypes.includes('handshake'));
    assert.ok(msgTypes.includes('patchNodeOverrides'));
    assert.ok(msgTypes.includes('selectNode'));
    assert.ok(posted.every((p) => p.origin === 'http://localhost:5173'));

    const overrideMsg = posted.find(
      (p) => (p.data as { message: { type: string } }).message.type === 'patchNodeOverrides',
    )!.data as { message: { nodeId: string; overrides: Record<string, unknown> } };
    assert.equal(overrideMsg.message.nodeId, 'modal.pc#confirm_btn');
    assert.deepEqual(overrideMsg.message.overrides, { variant: 'primary' });

    const selectMsg = posted.find(
      (p) => (p.data as { message: { type: string } }).message.type === 'selectNode',
    )!.data as { message: { nodeId: string | null } };
    assert.equal(selectMsg.message.nodeId, 'modal.pc#confirm_btn');

    const variantsMsg = posted.find(
      (p) => (p.data as { message: { type: string } }).message.type === 'setVariants',
    )!.data as { message: { variants: Record<string, boolean> } };
    assert.deepEqual(variantsMsg.message.variants, { dark: true, 'page-sage': true });

    // `send('setControl', 'var.accent', ...)` must route to `patchVars` identically to `authoring.setControl`.
    host.send({ kind: 'setControl', controlId: 'var.accent', value: '#ff6600' });
    const varsMsg = posted.find(
      (p) => (p.data as { message: { type: string } }).message.type === 'patchVars',
    )?.data as { message: { vars: Record<string, string | number> } } | undefined;
    assert.deepEqual(varsMsg?.message.vars, { accent: '#ff6600' });

    // Populate rects, then switch `.pc` entry: stale rects from previous file must NOT answer hitTest!
    for (const fn of winListeners.get('message') ?? []) {
      fn({
        source: fakeContentWindow,
        origin: 'http://localhost:5173',
        data: {
          channel: 'dotwork.canvas-bridge/v1',
          sessionId: 's1',
          revision: 1,
          token: 'tok-99',
          message: {
            type: 'rectsUpdated',
            revision: 1,
            rects: { old_card: { x: 0, y: 0, width: 200, height: 100 } },
          },
        },
      });
    }
    host.send({ kind: 'applyPayload', payload: { pcPath: 'pc/SecondPage.pc' } });
    const staleHit = await host.interaction!.hitTest({
      requestId: 77,
      surfaceId: 'main',
      point: { x: 20, y: 20 },
      intent: 'select',
      deep: false,
    });
    assert.equal(staleHit.target, null);
    assert.equal(staleHit.path.length, 0);

    host.dispose();
  } finally {
    (globalThis as Record<string, unknown>).window = prevWindow;
    (globalThis as Record<string, unknown>).document = prevDoc;
  }
});

test('attachDomCanvasBridge reports truthful supportsHotPatch and applyPayload outcome', () => {
  const prevWindow = (globalThis as Record<string, unknown>).window;
  const prevDoc = (globalThis as Record<string, unknown>).document;
  const posted: Array<{ data: unknown; origin: string }> = [];
  const winListeners = new Map<string, Array<(ev: unknown) => void>>();
  const fakeParent = {
    postMessage: (data: unknown, origin: string) => posted.push({ data, origin }),
  };
  const fakeWindow = {
    parent: fakeParent,
    location: {
      search: '?session=s1&parentOrigin=http%3A%2F%2Flocalhost%3A4173&token=tok-1',
      origin: 'http://localhost:5173',
    },
    addEventListener: (type: string, fn: (ev: unknown) => void) => {
      const list = winListeners.get(type) ?? [];
      list.push(fn);
      winListeners.set(type, list);
    },
    removeEventListener: () => {},
  };
  const fakeDoc = {
    body: {
      setAttribute: () => {},
      getAttribute: () => null,
      querySelectorAll: () => [],
      inert: false,
    },
    head: { appendChild: () => {} },
    getElementById: () => null,
    createElement: () => ({ id: '', textContent: '', remove: () => {} }),
    addEventListener: () => {},
    removeEventListener: () => {},
  };
  (globalThis as Record<string, unknown>).window = fakeWindow;
  (globalThis as Record<string, unknown>).document = fakeDoc;

  try {
    // 1. Without `onApplyPayload`: must advertise `supportsHotPatch: false` and reply `outcome: 'failed'`.
    const bridgeNoHandler = attachDomCanvasBridge({ targetId: 'html' });
    const readyNoHandler = posted[0]!.data as {
      message: { type: string; capabilities?: { supportsHotPatch?: boolean } };
    };
    assert.equal(readyNoHandler.message.type, 'ready');
    assert.equal(readyNoHandler.message.capabilities?.supportsHotPatch, false);

    for (const fn of winListeners.get('message') ?? []) {
      fn({
        source: fakeParent,
        origin: 'http://localhost:4173',
        data: {
          channel: 'dotwork.canvas-bridge/v1',
          sessionId: 's1',
          revision: 5,
          token: 'tok-1',
          message: { type: 'applyPayload', payload: { pcPath: 'a.pc' }, revision: 5 },
        },
      });
    }
    const updNoHandler = posted.find(
      (p) => (p.data as { message: { type: string } }).message.type === 'updated',
    )?.data as { message: { outcome: string; revision: number } } | undefined;
    assert.equal(updNoHandler?.message.outcome, 'failed');
    bridgeNoHandler.dispose();

    // 2. With `onApplyPayload`: advertises `supportsHotPatch: true` and replies handler outcome.
    posted.length = 0;
    winListeners.clear();
    let seenPayload: unknown = null;
    const bridgeWithHandler = attachDomCanvasBridge({
      targetId: 'html',
      onApplyPayload: (payload: unknown) => {
        seenPayload = payload;
        return 'hot';
      },
    });
    const readyWithHandler = posted[0]!.data as {
      message: { type: string; capabilities?: { supportsHotPatch?: boolean } };
    };
    assert.equal(readyWithHandler.message.capabilities?.supportsHotPatch, true);
    for (const fn of winListeners.get('message') ?? []) {
      fn({
        source: fakeParent,
        origin: 'http://localhost:4173',
        data: {
          channel: 'dotwork.canvas-bridge/v1',
          sessionId: 's1',
          revision: 6,
          token: 'tok-1',
          message: { type: 'applyPayload', payload: { ok: 1 }, revision: 6 },
        },
      });
    }
    assert.deepEqual(seenPayload, { ok: 1 });
    const updWithHandler = posted.find(
      (p) => (p.data as { message: { type: string } }).message.type === 'updated',
    )?.data as { message: { outcome: string; revision: number } } | undefined;
    assert.equal(updWithHandler?.message.outcome, 'hot');
    bridgeWithHandler.dispose();
  } finally {
    (globalThis as Record<string, unknown>).window = prevWindow;
    (globalThis as Record<string, unknown>).document = prevDoc;
  }
});
