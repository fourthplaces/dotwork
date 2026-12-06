import test from 'node:test';
import assert from 'node:assert/strict';
import { RenderEngineRegistry } from '@dotwork/stage-protocol';
import { createHtmlStageHost, htmlEnginePlugin, type HtmlCssOutput } from '../src/index.ts';

/** Minimal fake DOM element sufficient to exercise `HtmlPatchSurface` + `StageInteractionHost` in Node. */
class FakeEl {
  readonly nodeType = 1;
  readonly tagName: string;
  readonly attrs = new Map<string, string>();
  readonly children: FakeEl[] = [];
  readonly childNodes: FakeEl[] = [];
  parentElement: FakeEl | null = null;
  parentNode: FakeEl | null = null;
  style: Record<string, string> = {};
  className = '';
  textContent = '';
  offsetWidth = 800;
  offsetHeight = 600;
  rect = { left: 0, top: 0, width: 800, height: 600, right: 800, bottom: 600 };
  ownerDocument: FakeDoc;

  constructor(tag: string, doc: FakeDoc) {
    this.tagName = tag.toUpperCase();
    this.ownerDocument = doc;
  }

  get firstChild(): FakeEl | null {
    return this.childNodes[0] ?? null;
  }

  setAttribute(k: string, v: string) {
    this.attrs.set(k, v);
  }
  getAttribute(k: string): string | null {
    return this.attrs.get(k) ?? null;
  }
  hasAttribute(k: string): boolean {
    return this.attrs.has(k);
  }
  removeAttribute(k: string) {
    this.attrs.delete(k);
  }

  appendChild(child: FakeEl) {
    child.parentElement = this;
    child.parentNode = this;
    this.children.push(child);
    this.childNodes.push(child);
    return child;
  }

  removeChild(child: FakeEl) {
    const idx = this.childNodes.indexOf(child);
    if (idx >= 0) this.childNodes.splice(idx, 1);
    const cidx = this.children.indexOf(child);
    if (cidx >= 0) this.children.splice(cidx, 1);
    child.parentElement = null;
    child.parentNode = null;
    return child;
  }

  remove() {
    this.parentNode?.removeChild(this);
  }

  getBoundingClientRect() {
    return this.rect;
  }

  closest(sel: string): FakeEl | null {
    let cur: FakeEl | null = this;
    while (cur) {
      if (matchesSimpleSelector(cur, sel)) return cur;
      cur = cur.parentElement;
    }
    return null;
  }

  querySelectorAll(sel: string): FakeEl[] {
    const out: FakeEl[] = [];
    const walk = (n: FakeEl) => {
      for (const ch of n.children) {
        if (matchesSimpleSelector(ch, sel)) out.push(ch);
        walk(ch);
      }
    };
    walk(this);
    return out;
  }

  querySelector(sel: string): FakeEl | null {
    return this.querySelectorAll(sel)[0] ?? null;
  }
}

function matchesSimpleSelector(el: FakeEl, sel: string): boolean {
  const m = /^\[([^=\]]+)(?:="([^"]*)")?\]$/.exec(sel.trim());
  if (!m) return false;
  const [, attr, val] = m;
  if (val === undefined) return el.hasAttribute(attr!);
  return el.getAttribute(attr!) === val;
}

class FakeDoc {
  defaultView = {
    getComputedStyle: (el: FakeEl) => ({
      paddingTop: el.attrs.get('data-test-pad') ?? '0px',
      paddingRight: el.attrs.get('data-test-pad') ?? '0px',
      paddingBottom: el.attrs.get('data-test-pad') ?? '0px',
      paddingLeft: el.attrs.get('data-test-pad') ?? '0px',
      marginTop: '0px',
      marginRight: '0px',
      marginBottom: '0px',
      marginLeft: '0px',
      display: 'flex',
      flexDirection: 'column',
    }),
  };

  createElement(tag: string) {
    return new FakeEl(tag, this);
  }
  createTextNode(text: string) {
    const el = new FakeEl('#text', this);
    el.textContent = text;
    return el;
  }
}

test('html-host StageInteractionHost supports hitTest, Option-measure with tokens, and slot drop targets', async () => {
  const doc = new FakeDoc();
  const container = doc.createElement('div');
  const registry = new RenderEngineRegistry().register(htmlEnginePlugin);

  const host = createHtmlStageHost({ registry }, { useShadowDom: false });
  assert.ok(host.interaction);

  host.authoring?.attachSurfaceElement?.('main', container as unknown as HTMLElement);

  const payload: HtmlCssOutput = {
    components: [
      {
        name: 'Card',
        isPublic: true,
        variants: [],
        frame: { x: 40, y: 60, width: 300, height: 200 },
        rootClass: 'card',
        root: {
          kind: 'element',
          sourceId: 'card-root',
          tag: 'div',
          name: 'cardRoot',
          className: 'card',
          attrs: { 'data-test-pad': '12px' },
          children: [
            {
              kind: 'element',
              sourceId: 'btn-1',
              tag: 'button',
              name: 'ctaBtn',
              className: 'btn',
            },
            {
              kind: 'slotPlaceholder',
              name: 'body',
              fallback: [],
            },
          ],
        },
      },
    ],
    frames: [],
    rules: [
      {
        selector: ':root',
        declarations: [['--space04', '12px']],
      },
    ],
    keyframes: [],
    css: '',
  };

  host.send({ kind: 'applyPayload', payload });

  // Assign deterministic layout rects to the rendered DOM nodes
  const rootEl = container.querySelector('[data-pc-stage-root="true"]')!;
  rootEl.rect = { left: 0, top: 0, width: 800, height: 600, right: 800, bottom: 600 };

  const cardEl = rootEl.querySelector('[data-pc-node-id="frame:0"]')!;
  cardEl.rect = { left: 40, top: 60, width: 300, height: 200, right: 340, bottom: 260 };

  const btnEl = rootEl.querySelector('[data-pc-node-id="frame:0/0"]')!;
  btnEl.rect = { left: 52, top: 72, width: 120, height: 36, right: 172, bottom: 108 };

  // Empty slot has 0x0 own rect (`display: contents`), verifying synthetic parent-inset drop box!
  const slotEl = rootEl.querySelector('[data-pc-slot="body"]')!;
  slotEl.rect = { left: 0, top: 0, width: 0, height: 0, right: 0, bottom: 0 };

  // 1. Clicking inside the button hits the button cleanly
  const hitBtn = await host.interaction.hitTest({
    requestId: 1,
    surfaceId: 'main',
    point: { x: 80, y: 90 },
    intent: 'select',
  });
  assert.equal(hitBtn.target?.ref.runtimeId, 'frame:0/0');
  assert.equal(hitBtn.target?.label, 'ctaBtn <button>');

  // 2. Clicking the artboard title strip (12px above cardEl) selects frame:0
  const hitStrip = await host.interaction.hitTest({
    requestId: 2,
    surfaceId: 'main',
    point: { x: 60, y: 48 },
    intent: 'select',
  });
  assert.equal(hitStrip.target?.ref.runtimeId, 'frame:0');
  assert.equal(hitStrip.target?.role, 'frame');
  assert.equal(hitStrip.target?.label, 'Card');

  // 3. Option-measure on cardEl emits padding bands matched to `--space04` token!
  const measures = await host.interaction.measure!({
    surfaceId: 'main',
    from: { targetId: 'html', surfaceId: 'main', mountPath: [], runtimeId: 'frame:0' },
  });
  assert.ok(measures.some((m) => m.tone === 'padding' && m.label === '12px · space04'));

  // 4. Dragging an HTML component over the empty `body` slot resolves an accepted slot drop target!
  const drops = await host.interaction.resolveDropTargets!({
    requestId: 3,
    surfaceId: 'main',
    point: { x: 180, y: 180 },
    documentRevision: 1,
    source: {
      kind: 'component',
      id: 'badge',
      file: 'primitives.pc',
      name: 'BadgePill',
      target: 'html',
      isPublic: true,
    },
  });
  assert.equal(drops.length, 1);
  assert.equal(drops[0].placement.kind, 'inside');
  if (drops[0].placement.kind === 'inside') {
    assert.equal(drops[0].placement.slot, 'body');
  }
  assert.equal(drops[0].acceptance.status, 'accepted');
  if (drops[0].acceptance.status === 'accepted') {
    assert.equal(drops[0].acceptance.composition, 'inline');
  }

  host.dispose();
});

test('HtmlInteractionHost: instance-first selection stops at component boundary while slotted caller children stay directly selectable', async () => {
  const doc = new FakeDoc();
  const container = doc.createElement('div');
  const registry = new RenderEngineRegistry().register(htmlEnginePlugin);
  const host = createHtmlStageHost({ registry }, { useShadowDom: false });
  assert.ok(host.interaction);
  host.authoring?.attachSurfaceElement?.('main', container as unknown as HTMLElement);

  const payload: HtmlCssOutput = {
    components: [
      {
        name: 'Page',
        isPublic: true,
        variants: [],
        rootClass: 'Page_root',
        root: {
          kind: 'element',
          sourceId: 'page_root',
          virtId: 'page_root',
          sourceFile: 'page.pc',
          tag: 'main',
          className: 'Page_root',
          children: [
            {
              kind: 'element',
              sourceId: 'inst_card_1',
              virtId: 'inst_card_1',
              sourceFile: 'page.pc',
              componentRef: { file: 'ui.pc', name: 'Card' },
              tag: 'section',
              name: 'heroCard',
              className: 'Card_root',
              children: [
                {
                  kind: 'element',
                  sourceId: 'card_inner',
                  virtId: 'inst_card_1.card_inner',
                  sourceFile: 'ui.pc',
                  instancePath: ['inst_card_1'],
                  tag: 'div',
                  className: 'Card_inner',
                  children: [
                    {
                      kind: 'element',
                      sourceId: 'caller_badge',
                      virtId: 'caller_badge',
                      sourceFile: 'page.pc',
                      tag: 'span',
                      name: 'callerBadge',
                      className: 'Page_badge',
                    },
                  ],
                },
              ],
            },
          ],
        },
      },
    ],
    frames: [],
    rules: [],
    keyframes: [],
    css: '',
  };

  host.send({ kind: 'applyPayload', payload });

  const rootEl = container.querySelector('[data-pc-stage-root="true"]')!;
  rootEl.rect = { left: 0, top: 0, width: 800, height: 600, right: 800, bottom: 600 };

  const pageEl = rootEl.querySelector('[data-pc-node-id="frame:0"]')!;
  pageEl.rect = { left: 0, top: 0, width: 600, height: 400, right: 600, bottom: 400 };

  const cardInstEl = rootEl.querySelector('[data-pc-node-id="frame:0/0"]')!;
  cardInstEl.rect = { left: 20, top: 20, width: 320, height: 180, right: 340, bottom: 200 };

  const shadowInnerEl = rootEl.querySelector('[data-pc-node-id="frame:0/0.0"]')!;
  shadowInnerEl.rect = { left: 30, top: 30, width: 300, height: 160, right: 330, bottom: 190 };

  const slottedBadgeEl = rootEl.querySelector('[data-pc-node-id="frame:0/0.0.0"]')!;
  slottedBadgeEl.rect = { left: 40, top: 40, width: 80, height: 24, right: 120, bottom: 64 };

  // 1. Clicking shadow chrome inside `heroCard` stops at the outermost instance boundary (`inst_card_1`)
  const hitShadow = await host.interaction.hitTest({
    requestId: 10,
    surfaceId: 'main',
    point: { x: 250, y: 120 },
    intent: 'select',
  });
  assert.equal(hitShadow.target?.role, 'instance');
  assert.equal(hitShadow.target?.ref.sourceId, 'inst_card_1');
  assert.equal(hitShadow.target?.ref.sourceFile, 'page.pc');
  assert.deepEqual(hitShadow.target?.ref.componentRef, { file: 'ui.pc', name: 'Card' });

  // 2. Cmd-clicking (`deep-select`) reaches inside the shadow subtree with exact `instancePath`
  const hitDeep = await host.interaction.hitTest({
    requestId: 11,
    surfaceId: 'main',
    point: { x: 250, y: 120 },
    intent: 'deep-select',
  });
  assert.equal(hitDeep.target?.ref.sourceId, 'card_inner');
  assert.equal(hitDeep.target?.ref.sourceFile, 'ui.pc');
  assert.deepEqual(hitDeep.target?.ref.instancePath, ['inst_card_1']);

  // 3. Clicking a caller-slotted child (`callerBadge`, empty instancePath) selects it directly!
  const hitSlotted = await host.interaction.hitTest({
    requestId: 12,
    surfaceId: 'main',
    point: { x: 60, y: 50 },
    intent: 'select',
  });
  assert.equal(hitSlotted.target?.ref.sourceId, 'caller_badge');
  assert.equal(hitSlotted.target?.ref.sourceFile, 'page.pc');
  assert.equal(hitSlotted.target?.ref.instancePath, undefined);

  host.dispose();
});
