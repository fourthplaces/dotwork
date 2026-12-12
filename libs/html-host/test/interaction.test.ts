import test from 'node:test';
import assert from 'node:assert/strict';
import { RenderEngineRegistry } from '@dotwork/stage-protocol';
import { createHtmlStageHost, htmlEnginePlugin, type HtmlCssOutput } from '../src/index.ts';

class FakeNode {
  readonly nodeType: number;
  parentElement: FakeEl | null = null;
  parentNode: FakeEl | null = null;
  textContent = '';
  nodeValue = '';
  rect: { left: number; top: number; width: number; height: number; right: number; bottom: number } | null = null;
  ownerDocument: FakeDoc;

  constructor(nodeType: number, doc: FakeDoc, text = '') {
    this.nodeType = nodeType;
    this.ownerDocument = doc;
    this.textContent = text;
    this.nodeValue = text;
  }

  remove() {
    this.parentNode?.removeChild(this);
  }
}

/** Minimal fake DOM element sufficient to exercise `HtmlPatchSurface` + `StageInteractionHost` in Node. */
class FakeEl extends FakeNode {
  readonly tagName: string;
  readonly attrs = new Map<string, string>();
  readonly children: FakeEl[] = [];
  readonly childNodes: FakeNode[] = [];
  style: Record<string, string> = {};
  className = '';
  offsetWidth = 800;
  offsetHeight = 600;
  override rect = { left: 0, top: 0, width: 800, height: 600, right: 800, bottom: 600 };

  constructor(tag: string, doc: FakeDoc) {
    super(1, doc);
    this.tagName = tag.toUpperCase();
  }

  get firstChild(): FakeNode | null {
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

  appendChild(child: FakeNode) {
    child.parentElement = this;
    child.parentNode = this;
    if (child instanceof FakeEl) {
      this.children.push(child);
    }
    this.childNodes.push(child);
    return child;
  }

  removeChild(child: FakeNode) {
    const idx = this.childNodes.indexOf(child);
    if (idx >= 0) this.childNodes.splice(idx, 1);
    if (child instanceof FakeEl) {
      const cidx = this.children.indexOf(child);
      if (cidx >= 0) this.children.splice(cidx, 1);
    }
    child.parentElement = null;
    child.parentNode = null;
    return child;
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
      transform: el.style.transform ?? 'none',
      transformOrigin: el.style.transformOrigin ?? '0px 0px',
    }),
  };

  createElement(tag: string) {
    return new FakeEl(tag, this);
  }
  createTextNode(text: string) {
    return new FakeNode(3, this, text);
  }
  createComment(text: string) {
    return new FakeNode(8, this, text);
  }
  createRange() {
    let startNode: FakeNode | null = null;
    let endNode: FakeNode | null = null;
    return {
      setStartAfter(n: FakeNode) {
        startNode = n;
      },
      setEndBefore(n: FakeNode) {
        endNode = n;
      },
      getBoundingClientRect() {
        const parent = startNode?.parentElement;
        if (!parent || !startNode || !endNode) {
          return { left: 0, top: 0, width: 0, height: 0, right: 0, bottom: 0 };
        }
        const si = parent.childNodes.indexOf(startNode);
        const ei = parent.childNodes.indexOf(endNode);
        let minX = Number.POSITIVE_INFINITY;
        let minY = Number.POSITIVE_INFINITY;
        let maxX = Number.NEGATIVE_INFINITY;
        let maxY = Number.NEGATIVE_INFINITY;
        for (let i = si + 1; i < ei; i++) {
          const ch = parent.childNodes[i];
          const r = ch?.rect;
          if (!r || (r.width === 0 && r.height === 0)) continue;
          minX = Math.min(minX, r.left);
          minY = Math.min(minY, r.top);
          maxX = Math.max(maxX, r.right);
          maxY = Math.max(maxY, r.bottom);
        }
        if (!Number.isFinite(minX)) {
          return { left: 0, top: 0, width: 0, height: 0, right: 0, bottom: 0 };
        }
        return {
          left: minX,
          top: minY,
          width: maxX - minX,
          height: maxY - minY,
          right: maxX,
          bottom: maxY,
        };
      },
    };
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
              kind: 'slotStart',
              virtId: 'slot-body-0',
              sourceId: 'slot-body-0',
              name: 'body',
              state: 'empty',
            },
            {
              kind: 'slotEnd',
              virtId: 'slot-body-0',
              name: 'body',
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

  // Empty slot uses Comment anchors (SlotStart/SlotEnd) with zero wrapper div -> parent content-box fallback!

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

test('comment-anchor slots measure bare DOM Text fallbacks, select unfilled slots directly, and support drill-in on filled slots', async () => {
  const doc = new FakeDoc();
  const container = doc.createElement('div');
  const registry = new RenderEngineRegistry().register(htmlEnginePlugin);
  const host = createHtmlStageHost({ registry }, { useShadowDom: false });
  assert.ok(host.interaction);

  let latestBoxes: Record<string, { x: number; y: number; width: number; height: number }> = {};
  host.subscribe((fact) => {
    if (fact.kind === 'rectsUpdated') {
      latestBoxes = fact.rects;
    }
  });

  host.authoring?.attachSurfaceElement?.('main', container as unknown as HTMLElement);

  const payload: HtmlCssOutput = {
    components: [
      {
        name: 'InspectorPane',
        isPublic: true,
        variants: [],
        frame: { x: 0, y: 0, width: 320, height: 260 },
        rootClass: 'pane',
        root: {
          kind: 'element',
          sourceId: 'pane_root',
          virtId: 'pane_root',
          sourceFile: 'panes.pc',
          tag: 'div',
          className: 'pane',
          children: [
            {
              kind: 'element',
              sourceId: 'sec_inst',
              virtId: 'sec_inst',
              sourceFile: 'panes.pc',
              componentRef: { file: 'controls.pc', name: 'InspectorSection' },
              tag: 'div',
              name: 'lookSection',
              className: 'sec',
              children: [
                {
                  kind: 'element',
                  sourceId: 'sec_hdr',
                  virtId: 'sec_inst.sec_hdr',
                  sourceFile: 'controls.pc',
                  instancePath: ['sec_inst'],
                  tag: 'div',
                  className: 'sec-hdr',
                  children: [
                    {
                      kind: 'element',
                      sourceId: 'chev_wrap',
                      virtId: 'sec_inst.chev_wrap',
                      sourceFile: 'controls.pc',
                      instancePath: ['sec_inst'],
                      tag: 'span',
                      className: 'chev',
                      children: [
                        {
                          kind: 'slotStart',
                          virtId: 'sec_inst.slot_chev',
                          name: 'chevron',
                          ownerVirtId: 'sec_inst',
                          state: 'fallback',
                        },
                        {
                          kind: 'text',
                          sourceId: 'chev_txt',
                          virtId: 'sec_inst.chev_txt',
                          sourceFile: 'controls.pc',
                          instancePath: ['sec_inst'],
                          value: '▾',
                        },
                        {
                          kind: 'slotEnd',
                          virtId: 'sec_inst.slot_chev',
                          name: 'chevron',
                        },
                      ],
                    },
                    {
                      kind: 'slotStart',
                      virtId: 'sec_inst.slot_title',
                      sourceId: 'ins_title',
                      name: 'title',
                      ownerVirtId: 'sec_inst',
                      state: 'filled',
                    },
                    {
                      kind: 'element',
                      sourceId: 'caller_title',
                      virtId: 'caller_title',
                      sourceFile: 'panes.pc',
                      tag: 'span',
                      name: 'lookTitle',
                      className: 'title-el',
                    },
                    {
                      kind: 'slotEnd',
                      virtId: 'sec_inst.slot_title',
                      name: 'title',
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

  const paneEl = rootEl.querySelector('[data-pc-virt-id="pane_root"]')!;
  paneEl.rect = { left: 0, top: 0, width: 320, height: 260, right: 320, bottom: 260 };

  const secEl = rootEl.querySelector('[data-pc-virt-id="sec_inst"]')!;
  secEl.rect = { left: 10, top: 10, width: 300, height: 200, right: 310, bottom: 210 };

  const hdrEl = rootEl.querySelector('[data-pc-virt-id="sec_inst.sec_hdr"]')!;
  hdrEl.rect = { left: 10, top: 10, width: 300, height: 32, right: 310, bottom: 42 };

  const chevWrap = rootEl.querySelector('[data-pc-virt-id="sec_inst.chev_wrap"]')!;
  chevWrap.rect = { left: 16, top: 16, width: 16, height: 16, right: 32, bottom: 32 };
  // Assign layout rect to the bare DOM Text node ("▾") inside chevWrap!
  const bareTextNode = chevWrap.childNodes[1]!;
  assert.equal(bareTextNode.nodeType, 3);
  bareTextNode.rect = { left: 18, top: 18, width: 12, height: 12, right: 30, bottom: 30 };

  const titleEl = rootEl.querySelector('[data-pc-virt-id="caller_title"]')!;
  titleEl.rect = { left: 40, top: 14, width: 80, height: 20, right: 120, bottom: 34 };

  // Re-measure via setVariants no-op or direct inspect to check Range rects for both slots
  host.send({ kind: 'setVariants', variants: {} });
  assert.deepEqual(latestBoxes['sec_inst.slot_chev'], { x: 18, y: 18, width: 12, height: 12 });
  assert.deepEqual(latestBoxes['sec_inst.slot_title'], { x: 40, y: 14, width: 80, height: 20 });

  // Tier 2: Single-clicking the bare DOM Text "▾" inside unfilled fallback slot selects the InstanceSlot directly!
  const hitChev = await host.interaction.hitTest({
    requestId: 20,
    surfaceId: 'main',
    point: { x: 24, y: 24 },
    intent: 'select',
  });
  assert.equal(hitChev.target?.role, 'slot');
  assert.equal(hitChev.target?.ref.virtId, 'sec_inst.slot_chev');
  assert.equal(hitChev.target?.ref.slotName, 'chevron');
  assert.equal(hitChev.target?.ref.slotState, 'fallback');
  assert.equal(hitChev.target?.ref.ownerVirtId, 'sec_inst');

  // Tier 1: Single-clicking caller-inserted title inside filled slot selects caller child directly!
  const hitTitle = await host.interaction.hitTest({
    requestId: 21,
    surfaceId: 'main',
    point: { x: 70, y: 24 },
    intent: 'select',
  });
  assert.equal(hitTitle.target?.ref.virtId, 'caller_title');
  assert.equal(hitTitle.target?.ref.sourceId, 'caller_title');

  // Tier 3: Single-clicking header background (shadow chrome outside slots) selects outer Instance!
  const hitChrome = await host.interaction.hitTest({
    requestId: 22,
    surfaceId: 'main',
    point: { x: 250, y: 24 },
    intent: 'select',
  });
  assert.equal(hitChrome.target?.role, 'instance');
  assert.equal(hitChrome.target?.ref.virtId, 'sec_inst');

  // Tier 4: Double-clicking (drill-in) from `sec_inst.sec_hdr` over filled title slot steps into `sec_inst.slot_title`!
  const hitDrill = await host.interaction.hitTest({
    requestId: 23,
    surfaceId: 'main',
    point: { x: 70, y: 24 },
    intent: 'drill-in',
    currentSelection: {
      targetId: 'html',
      surfaceId: 'main',
      mountPath: [],
      runtimeId: 'frame:0/0.0',
      virtId: 'sec_inst.sec_hdr',
    },
  });
  assert.equal(hitDrill.target?.role, 'slot');
  assert.equal(hitDrill.target?.ref.virtId, 'sec_inst.slot_title');
  assert.equal(hitDrill.target?.ref.slotState, 'filled');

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

  // 2b. Hovering with `deep: true` (AI comment mode) bypasses the instance boundary to outline every nested rect
  const hitDeepHover = await host.interaction.hitTest({
    requestId: 110,
    surfaceId: 'main',
    point: { x: 250, y: 120 },
    intent: 'hover',
    deep: true,
    currentSelection: null,
  });
  assert.equal(hitDeepHover.target?.ref.sourceId, 'card_inner');
  assert.equal(hitDeepHover.target?.ref.sourceFile, 'ui.pc');
  assert.deepEqual(hitDeepHover.target?.ref.instancePath, ['inst_card_1']);
  assert.deepEqual(hitDeepHover.target?.overlays[0]?.shape, {
    kind: 'rect',
    box: { x: 30, y: 30, width: 300, height: 160 },
  });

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

test('HtmlInteractionHost passes hits through transparent scroll overlays and pointer-events:none scrims to background <Mount> while keeping foreground cards selectable', async () => {
  const doc = new FakeDoc();
  const stylesByEl = new WeakMap<object, Record<string, string>>();
  (doc as unknown as { defaultView: unknown }).defaultView = {
    getComputedStyle: (el: object) => ({
      zIndex: '0',
      pointerEvents: 'auto',
      backgroundColor: 'rgba(0, 0, 0, 0)',
      backgroundImage: 'none',
      boxShadow: 'none',
      backdropFilter: 'none',
      borderTopWidth: '0px',
      borderRightWidth: '0px',
      borderBottomWidth: '0px',
      borderLeftWidth: '0px',
      ...(stylesByEl.get(el) ?? {}),
    }),
  };

  const container = doc.createElement('div');
  const registry = new RenderEngineRegistry().register(htmlEnginePlugin);
  const host = createHtmlStageHost({ registry }, { useShadowDom: false });
  host.authoring?.attachSurfaceElement?.('main', container as unknown as HTMLElement);

  const payload: HtmlCssOutput = {
    css: '',
    rules: [],
    keyframes: [],
    components: [
      {
        name: 'VoyageSite',
        isPublic: true,
        variants: [],
        rootClass: 'shell',
        root: {
          kind: 'element',
          sourceId: 'shell',
          virtId: 'shell',
          tag: 'section',
          className: 'shell',
          children: [
            {
              kind: 'element',
              sourceId: 'backdrop',
              virtId: 'backdrop',
              tag: 'div',
              className: 'backdrop',
              children: [
                {
                  kind: 'mountedTarget',
                  virtId: 'mount_ship',
                  sourceId: 'mount_ship',
                  target: 'dotwork/brushwork',
                  componentName: 'TheBoatAndTheGull',
                  sourceFile: 'brushwork.pc',
                  className: 'ship',
                },
                {
                  kind: 'element',
                  sourceId: 'scrim',
                  virtId: 'scrim',
                  tag: 'div',
                  className: 'scrim',
                  children: [],
                },
              ],
            },
            {
              kind: 'element',
              sourceId: 'scroller',
              virtId: 'scroller',
              tag: 'div',
              className: 'scroller',
              children: [
                {
                  kind: 'element',
                  sourceId: 'ch0',
                  virtId: 'ch0',
                  tag: 'section',
                  className: 'ch0',
                  children: [
                    {
                      kind: 'element',
                      sourceId: 'hero_card',
                      virtId: 'hero_card',
                      tag: 'div',
                      className: 'hero-card',
                      children: [],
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
  };
  host.send({ kind: 'applyPayload', payload });

  const rootEl = container.querySelector('[data-pc-stage-root="true"]')!;
  rootEl.offsetWidth = 1200;
  rootEl.offsetHeight = 760;
  rootEl.rect = { left: 0, top: 0, width: 1200, height: 760, right: 1200, bottom: 760 };
  const setBox = (sel: string, rect: { left: number; top: number; width: number; height: number }, style?: Record<string, string>) => {
    const el = rootEl.querySelector(sel)!;
    el.rect = { ...rect, right: rect.left + rect.width, bottom: rect.top + rect.height };
    if (style) stylesByEl.set(el, style);
    return el;
  };

  setBox('[data-pc-source-id="shell"]', { left: 0, top: 0, width: 1200, height: 760 }, { backgroundColor: 'rgb(29, 34, 48)' });
  setBox('[data-pc-source-id="backdrop"]', { left: 0, top: 0, width: 1200, height: 760 }, { zIndex: '1' });
  setBox('[data-pc-source-id="mount_ship"]', { left: 0, top: 0, width: 1200, height: 760 }, { zIndex: '1' });
  setBox('[data-pc-source-id="scrim"]', { left: 0, top: 0, width: 1200, height: 760 }, { zIndex: '1', pointerEvents: 'none', backgroundImage: 'linear-gradient(black, transparent)' });
  setBox('[data-pc-source-id="scroller"]', { left: 0, top: 0, width: 1200, height: 760 }, { zIndex: '2' });
  setBox('[data-pc-source-id="ch0"]', { left: 0, top: 0, width: 1200, height: 760 }, { zIndex: '2' });
  setBox('[data-pc-source-id="hero_card"]', { left: 56, top: 440, width: 460, height: 240 }, { zIndex: '2', backgroundColor: 'rgba(16, 20, 32, 0.65)', borderTopWidth: '1px' });

  // 1. Clicking open ocean passes cleanly through transparent `ch0` / `scroller` & `pointer-events: none` `scrim` to `<Mount>`!
  const hitOcean = await host.interaction!.hitTest({
    requestId: 20,
    surfaceId: 'main',
    point: { x: 800, y: 300 },
    intent: 'select',
  });
  assert.equal(hitOcean.target?.role, 'mount');
  assert.equal(hitOcean.target?.ref.sourceId, 'mount_ship');

  // 2. Clicking the opaque frosted glass hero card selects `hero_card` — background mount never hijacks foreground UI!
  const hitCard = await host.interaction!.hitTest({
    requestId: 21,
    surfaceId: 'main',
    point: { x: 200, y: 540 },
    intent: 'select',
  });
  assert.equal(hitCard.target?.ref.sourceId, 'hero_card');

  host.dispose();
});

test('HtmlInteractionHost: root-is-instance wrapper keeps selection inside shadow subtree once drilled/deep-selected and stops at nested sub-instances', async () => {
  const doc = new FakeDoc();
  const container = doc.createElement('div');
  const registry = new RenderEngineRegistry().register(htmlEnginePlugin);
  const host = createHtmlStageHost({ registry }, { useShadowDom: false });
  assert.ok(host.interaction);
  host.authoring?.attachSurfaceElement?.('main', container as unknown as HTMLElement);

  // Mirrors `public component Density01_Current { render DensityColumn(...) }` where the frame root IS an instance
  const payload: HtmlCssOutput = {
    components: [
      {
        name: 'Density01_Current',
        isPublic: true,
        variants: [],
        rootClass: 'DensityColumn_col',
        root: {
          kind: 'element',
          sourceId: 'inst_root',
          virtId: 'inst_root',
          sourceFile: 'spacing-variations.pc',
          componentRef: { file: 'spacing-variations.pc', name: 'DensityColumn' },
          tag: 'div',
          name: 'col',
          className: 'DensityColumn_col',
          children: [
            {
              kind: 'element',
              sourceId: 'src_stageBg',
              virtId: 'inst_root.src_stageBg',
              sourceFile: 'spacing-variations.pc',
              instancePath: ['inst_root'],
              tag: 'div',
              name: 'stageBg',
              className: 'DensityColumn_stageBg',
              children: [
                {
                  kind: 'element',
                  sourceId: 'src_prose',
                  virtId: 'inst_root.src_prose',
                  sourceFile: 'spacing-variations.pc',
                  instancePath: ['inst_root'],
                  tag: 'span',
                  name: 'prose',
                  className: 'DensityColumn_prose',
                },
                {
                  kind: 'element',
                  sourceId: 'src_icon_inst',
                  virtId: 'inst_root.src_icon_inst',
                  sourceFile: 'spacing-variations.pc',
                  instancePath: ['inst_root'],
                  componentRef: { file: 'icons.pc', name: 'IconPlus' },
                  tag: 'svg',
                  name: 'icon',
                  className: 'IconPlus_svg',
                  children: [
                    {
                      kind: 'element',
                      sourceId: 'src_icon_path',
                      virtId: 'inst_root.src_icon_inst.src_icon_path',
                      sourceFile: 'icons.pc',
                      instancePath: ['inst_root', 'src_icon_inst'],
                      tag: 'path',
                      className: '',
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
  rootEl.querySelector('[data-pc-node-id="frame:0"]')!.rect = { left: 0, top: 0, width: 680, height: 600, right: 680, bottom: 600 };
  rootEl.querySelector('[data-pc-node-id="frame:0/0"]')!.rect = { left: 20, top: 60, width: 640, height: 500, right: 660, bottom: 560 };
  rootEl.querySelector('[data-pc-node-id="frame:0/0.0"]')!.rect = { left: 40, top: 80, width: 300, height: 40, right: 340, bottom: 120 };
  rootEl.querySelector('[data-pc-node-id="frame:0/0.1"]')!.rect = { left: 40, top: 140, width: 24, height: 24, right: 64, bottom: 164 };
  rootEl.querySelector('[data-pc-node-id="frame:0/0.1.0"]')!.rect = { left: 44, top: 144, width: 16, height: 16, right: 60, bottom: 160 };

  // 1. Fresh single-click over `prose` selects the outer instance (`Density01_Current` / `inst_root`)
  const hitOuter = await host.interaction.hitTest({
    requestId: 30,
    surfaceId: 'main',
    point: { x: 100, y: 100 },
    intent: 'select',
  });
  assert.equal(hitOuter.target?.role, 'instance');
  assert.equal(hitOuter.target?.ref.virtId, 'inst_root');

  // 2. Once drilled/deep-selected inside `inst_root` (e.g. `stageBg`), clicking `prose` stays inside and selects `prose`
  const stageBgRef = {
    targetId: 'html',
    surfaceId: 'main',
    mountPath: [],
    runtimeId: 'frame:0/0',
    virtId: 'inst_root.src_stageBg',
    sourceId: 'src_stageBg',
    instancePath: ['inst_root'],
  };
  const hitProseInside = await host.interaction.hitTest({
    requestId: 31,
    surfaceId: 'main',
    point: { x: 100, y: 100 },
    intent: 'select',
    currentSelection: stageBgRef,
  });
  assert.equal(hitProseInside.target?.ref.virtId, 'inst_root.src_prose');
  assert.deepEqual(hitProseInside.target?.ref.instancePath, ['inst_root']);

  // 3. Clicking a nested sub-instance (`IconPlus`) while inside `inst_root` stops cleanly at the sub-instance root
  const hitSubInst = await host.interaction.hitTest({
    requestId: 32,
    surfaceId: 'main',
    point: { x: 52, y: 152 },
    intent: 'select',
    currentSelection: stageBgRef,
  });
  assert.equal(hitSubInst.target?.role, 'instance');
  assert.equal(hitSubInst.target?.ref.virtId, 'inst_root.src_icon_inst');
  assert.equal(hitSubInst.target?.ref.componentRef?.name, 'IconPlus');

  host.dispose();
});

test('HtmlStageHost caches hit-test geometry per layout epoch and clears inspector sections on empty inspectNodes', async () => {
  const doc = new FakeDoc();
  const container = doc.createElement('div');
  const registry = new RenderEngineRegistry().register(htmlEnginePlugin);
  const host = createHtmlStageHost({ registry }, { useShadowDom: false });
  assert.ok(host.interaction);
  host.authoring?.attachSurfaceElement?.('main', container as unknown as HTMLElement);

  const inspectorEvents: Array<number> = [];
  host.subscribe((fact) => {
    if (fact.kind === 'inspectorUpdated') {
      inspectorEvents.push(fact.sections.length);
    }
  });

  const payload: HtmlCssOutput = {
    components: [
      {
        name: 'Card',
        isPublic: true,
        variants: [],
        rootClass: 'Card_root',
        root: {
          kind: 'element',
          sourceId: 'src_card',
          virtId: 'card_0',
          tag: 'div',
          className: 'Card_root',
          children: [],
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
  const frameEl = rootEl.querySelector('[data-pc-node-id="frame:0"]')!;
  frameEl.rect = { left: 20, top: 20, width: 200, height: 120, right: 220, bottom: 140 };

  let queryCount = 0;
  const origQsa = rootEl.querySelectorAll.bind(rootEl);
  rootEl.querySelectorAll = ((sel: string) => {
    if (sel === '[data-pc-node-id]') queryCount += 1;
    return origQsa(sel);
  }) as typeof rootEl.querySelectorAll;

  // Multiple hit-tests within the same layout epoch should reuse the cached rect index (1 querySelectorAll)
  const hit1 = await host.interaction.hitTest({
    requestId: 1,
    surfaceId: 'main',
    point: { x: 80, y: 60 },
    intent: 'hover',
  });
  const hit2 = await host.interaction.hitTest({
    requestId: 2,
    surfaceId: 'main',
    point: { x: 350, y: 260 },
    intent: 'select',
  });
  assert.equal(hit1.target?.ref.runtimeId, 'frame:0');
  assert.equal(hit2.target, null);
  assert.equal(queryCount, 1);

  // Bumping layout (e.g. setVariants) invalidates the cache so fresh geometry is read on next hitTest
  host.send({ kind: 'setVariants', variants: { hover: true } });
  const beforeHit3 = queryCount;
  const hit3 = await host.interaction.hitTest({
    requestId: 3,
    surfaceId: 'main',
    point: { x: 80, y: 60 },
    intent: 'select',
  });
  const hit4 = await host.interaction.hitTest({
    requestId: 4,
    surfaceId: 'main',
    point: { x: 350, y: 260 },
    intent: 'hover',
  });
  assert.equal(hit3.target?.ref.runtimeId, 'frame:0');
  assert.equal(hit4.target, null);
  assert.equal(queryCount, beforeHit3 + 1);

  // Inspecting a node emits sections, then inspecting [] (empty stage deselect) explicitly emits sections: []
  inspectorEvents.length = 0;
  host.send({ kind: 'inspectNodes', nodeIds: ['frame:0'], selectionRev: 1 });
  host.send({ kind: 'inspectNodes', nodeIds: [], selectionRev: 2 });
  assert.equal(inspectorEvents[inspectorEvents.length - 1], 0);

  host.dispose();
});

test('HtmlStageHost interaction.hitTestBox resolves artboards, excludes enclosing containers, and deep-selects leaves via cached hit index', async () => {
  const doc = new FakeDoc();
  const container = doc.createElement('div');
  const registry = new RenderEngineRegistry().register(htmlEnginePlugin);
  const host = createHtmlStageHost({ registry }, { useShadowDom: false });
  assert.ok(host.interaction?.hitTestBox);
  host.authoring?.attachSurfaceElement?.('main', container as unknown as HTMLElement);

  const payload: HtmlCssOutput = {
    components: [
      {
        name: 'Card',
        isPublic: true,
        variants: [],
        rootClass: 'Card_root',
        root: {
          kind: 'element',
          sourceId: 'src_card',
          virtId: 'card_0',
          tag: 'div',
          className: 'Card_root',
          children: [
            {
              kind: 'element',
              sourceId: 'src_actions',
              virtId: 'actions_0',
              tag: 'div',
              className: 'Card_actions',
              children: [
                {
                  kind: 'element',
                  sourceId: 'src_btn1',
                  virtId: 'btn1_0',
                  tag: 'button',
                  className: 'Card_btn1',
                  children: [],
                },
                {
                  kind: 'element',
                  sourceId: 'src_btn2',
                  virtId: 'btn2_0',
                  tag: 'button',
                  className: 'Card_btn2',
                  children: [],
                },
              ],
            },
          ],
        },
      },
      {
        name: 'Site',
        isPublic: true,
        variants: [],
        rootClass: 'Site_root',
        root: {
          kind: 'element',
          sourceId: 'src_site',
          virtId: 'site_0',
          tag: 'div',
          className: 'Site_root',
          children: [],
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
  rootEl.offsetWidth = 1200;
  rootEl.offsetHeight = 800;
  rootEl.rect = { left: 0, top: 0, width: 1200, height: 800, right: 1200, bottom: 800 };
  const frame0 = rootEl.querySelector('[data-pc-node-id="frame:0"]')!;
  frame0.rect = { left: 80, top: 80, width: 420, height: 240, right: 500, bottom: 320 };
  const actionsEl = rootEl.querySelector('[data-pc-virt-id="actions_0"]')!;
  actionsEl.rect = { left: 100, top: 240, width: 320, height: 40, right: 420, bottom: 280 };
  const btn1El = rootEl.querySelector('[data-pc-virt-id="btn1_0"]')!;
  btn1El.rect = { left: 100, top: 244, width: 110, height: 32, right: 210, bottom: 276 };
  const btn2El = rootEl.querySelector('[data-pc-virt-id="btn2_0"]')!;
  btn2El.rect = { left: 224, top: 244, width: 120, height: 32, right: 344, bottom: 276 };
  const frame1 = rootEl.querySelector('[data-pc-node-id="frame:1"]')!;
  frame1.rect = { left: 560, top: 80, width: 480, height: 320, right: 1040, bottom: 400 };

  // 1. Marquee from empty canvas across both artboards -> selects both top-level artboards without nested noise
  const bothFrames = await host.interaction.hitTestBox({
    requestId: 1,
    surfaceId: 'main',
    start: { x: 20, y: 20 },
    current: { x: 640, y: 360 },
  });
  assert.deepEqual(
    bothFrames.targets.map((t) => t.ref.virtId),
    ['card_0', 'site_0'],
  );

  // 2. Deep-select across Card -> drills past card_0 + actions_0 to leaf buttons
  const deepHits = await host.interaction.hitTestBox({
    requestId: 2,
    surfaceId: 'main',
    start: { x: 20, y: 20 },
    current: { x: 520, y: 340 },
    deep: true,
  });
  assert.deepEqual(
    deepHits.targets.map((t) => t.ref.virtId),
    ['btn1_0', 'btn2_0'],
  );

  // 3. Marquee starting inside `actions_0` across both buttons -> excludes card_0 + actions_0, selects both buttons
  const innerButtons = await host.interaction.hitTestBox({
    requestId: 3,
    surfaceId: 'main',
    start: { x: 104, y: 250 },
    current: { x: 340, y: 274 },
  });
  assert.deepEqual(
    innerButtons.targets.map((t) => t.ref.virtId),
    ['btn1_0', 'btn2_0'],
  );

  host.dispose();
});

test('HtmlInteractionHost.hitTestBox inverse-transforms all 4 corners for a 45-degree rotated mount (no line collapse)', async () => {
  const { createHtmlInteractionHost } = await import('../src/interaction.ts');
  const doc = new FakeDoc();
  const rootEl = doc.createElement('div');
  rootEl.offsetWidth = 800;
  rootEl.offsetHeight = 600;
  rootEl.rect = { left: 0, top: 0, width: 800, height: 600, right: 800, bottom: 600 };

  const mountEl = doc.createElement('div');
  mountEl.offsetWidth = 300;
  mountEl.offsetHeight = 300;
  mountEl.setAttribute('data-pc-source-id', 'mount_rot');
  // 45-degree rotation: cos(45)=sin(45)=0.7071067811865476
  const s = Math.SQRT1_2;
  mountEl.style.transform = `matrix(${s}, ${s}, ${-s}, ${s}, 0, 0)`;
  rootEl.appendChild(mountEl);

  let captured: { start: { x: number; y: number }; current: { x: number; y: number } } | null = null;

  const fakeChildMount = {
    virtId: 'mount_rot',
    nodeId: 'mount_rot',
    container: mountEl,
    host: {
      interaction: {
        async hitTestBox(req: { requestId: number; start: { x: number; y: number }; current: { x: number; y: number } }) {
          captured = { start: req.start, current: req.current };
          return {
            requestId: req.requestId,
            revision: 1,
            targets: [
              {
                ref: {
                  targetId: 'dotwork/brushwork',
                  surfaceId: 'mount_rot',
                  mountPath: [],
                  runtimeId: 'bird-1',
                  virtId: 'bird-1',
                },
                label: 'Bird',
                role: 'object',
                selectable: true,
                drillable: false,
                overlays: [],
              },
            ],
          };
        },
      },
    },
  };

  const fakeSurface = {
    getRootElement: () => rootEl as unknown as HTMLElement,
    getMountManager: () => ({
      getByVirtId: (id: string) => (id === 'mount_rot' ? fakeChildMount : undefined),
    }),
    getChildMounts: () => new Map([['mount_rot', fakeChildMount]]),
  };

  const interaction = createHtmlInteractionHost({
    surfaces: new Map([['main', fakeSurface as never]]),
    registry: new RenderEngineRegistry(),
    getRevision: () => 1,
    getActiveMountScope: () => 'mount_rot',
  });

  // Square marquee whose two opposite corners (100,100) and (200,200) lie on the exact 45° diagonal.
  // Inverse-transforming only 2 corners collapses height to 0; inverse-transforming all 4 corners yields a ~141x141 AABB!
  assert.ok(interaction.hitTestBox, 'interaction.hitTestBox should exist');
  const res = await interaction.hitTestBox({
    requestId: 7,
    surfaceId: 'main',
    start: { x: 100, y: 100 },
    current: { x: 200, y: 200 },
  });

  assert.ok(captured !== null, 'child mount hitTestBox should be called');
  const box = captured as { start: { x: number; y: number }; current: { x: number; y: number } };
  const childW = Math.abs(box.current.x - box.start.x);
  const childH = Math.abs(box.current.y - box.start.y);
  assert.ok(childW > 130, `expected non-collapsed rotated marquee width (~141), got ${childW}`);
  assert.ok(childH > 130, `expected non-collapsed rotated marquee height (~141), got ${childH}`);
  assert.equal(res.targets.length, 1);
  assert.deepEqual(res.targets[0]?.ref.mountPath, ['mount_rot']);
});
