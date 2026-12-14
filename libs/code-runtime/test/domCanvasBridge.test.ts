import test from 'node:test';
import assert from 'node:assert/strict';
import {
  buildExternalStageUrl,
  collectPcNodeRects,
  getPcElementIdentity,
  hitTestPcDom,
  measureElementBounds,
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
