import test from 'node:test';
import assert from 'node:assert/strict';
import { RenderEngineRegistry, type StageHost } from '@dotwork/stage-protocol';
import {
  HtmlPatchSurface,
  createHtmlStageHost,
  formatCssRuleText,
  htmlEnginePlugin,
  rewriteArtboardMediaRule,
  type HtmlCssOutput,
  type HtmlPatch,
} from '../src/index.ts';
import { isSafeHeadStylesheetUrl } from '../src/patcher.ts';

// Minimal zero-dependency DOM mock for Node unit tests of HtmlPatchSurface
class MockNode {
  nodeType: number;
  parentNode: MockElement | null = null;
  childNodes: MockNode[] = [];
  private _text = '';

  constructor(nodeType: number, text = '') {
    this.nodeType = nodeType;
    this._text = text;
  }

  get textContent(): string {
    if (this.nodeType === 3) return this._text;
    if (this.childNodes.length === 0) return this._text;
    return this.childNodes.map((c) => c.textContent).join('');
  }

  set textContent(v: string) {
    this._text = v;
    this.childNodes = [];
  }

  get firstChild(): MockNode | null {
    return this.childNodes[0] ?? null;
  }

  appendChild(child: MockNode): MockNode {
    if (child.parentNode) child.parentNode.removeChild(child);
    child.parentNode = this as unknown as MockElement;
    this.childNodes.push(child);
    return child;
  }

  insertBefore(child: MockNode, ref: MockNode | null): MockNode {
    if (child.parentNode) child.parentNode.removeChild(child);
    child.parentNode = this as unknown as MockElement;
    if (!ref) {
      this.childNodes.push(child);
      return child;
    }
    const idx = this.childNodes.indexOf(ref);
    if (idx < 0) this.childNodes.push(child);
    else this.childNodes.splice(idx, 0, child);
    return child;
  }

  removeChild(child: MockNode): MockNode {
    const idx = this.childNodes.indexOf(child);
    if (idx >= 0) this.childNodes.splice(idx, 1);
    child.parentNode = null;
    return child;
  }

  replaceChild(next: MockNode, prev: MockNode): MockNode {
    const idx = this.childNodes.indexOf(prev);
    if (idx >= 0) {
      prev.parentNode = null;
      next.parentNode = this as unknown as MockElement;
      this.childNodes[idx] = next;
    }
    return prev;
  }

  remove(): void {
    this.parentNode?.removeChild(this);
  }
}

class MockElement extends MockNode {
  tagName: string;
  attrs = new Map<string, string>();
  style: Record<string, string> = {};
  className = '';
  ownerDocument: MockDocument;
  sheet = {
    cssRules: [] as string[],
    insertRule(rule: string, index: number) {
      this.cssRules.splice(index, 0, rule);
      return index;
    },
    deleteRule(index: number) {
      this.cssRules.splice(index, 1);
    },
  };

  constructor(tag: string, doc: MockDocument) {
    super(1);
    this.tagName = tag.toUpperCase();
    this.ownerDocument = doc;
  }

  setAttribute(k: string, v: string): void {
    this.attrs.set(k, v);
  }

  getAttribute(k: string): string | null {
    return this.attrs.get(k) ?? null;
  }

  removeAttribute(k: string): void {
    this.attrs.delete(k);
  }

  contains(other: MockNode): boolean {
    if (other === this) return true;
    return this.childNodes.some((c) => c === other || (c instanceof MockElement && c.contains(other)));
  }

  getBoundingClientRect() {
    return { left: 10, top: 20, width: 200, height: 100 };
  }

  querySelectorAll(sel: string): MockElement[] {
    const out: MockElement[] = [];
    const walk = (el: MockElement) => {
      if (sel === '[data-pc-node-id]' && el.attrs.has('data-pc-node-id')) out.push(el);
      for (const ch of el.childNodes) {
        if (ch instanceof MockElement) walk(ch);
      }
    };
    walk(this);
    return out;
  }
}

class MockDocument {
  defaultView = null;
  createElement(tag: string): MockElement {
    return new MockElement(tag, this);
  }
  createTextNode(text: string): MockNode {
    return new MockNode(3, text);
  }
}

test('HtmlPatchSurface patches DOM/CSSOM in place and preserves live mounted child engines', () => {
  const doc = new MockDocument();
  const container = doc.createElement('div');

  let childCreates = 0;
  let childDisposes = 0;
  const paramUpdates: Array<[string, unknown]> = [];
  const variantUpdates: Array<Record<string, boolean>> = [];

  const registry = new RenderEngineRegistry();
  registry.register(htmlEnginePlugin);
  registry.register({
    targetId: 'dotwork/skin',
    capabilities: {
      targetId: 'dotwork/skin',
      label: 'Mock Skin',
      supportsNodeRects: true,
      supportsComputedProps: true,
      supportsVariants: true,
      supportsTimeline: true,
      supportsScenes: false,
      supportsDrivers: true,
      supportsCues: true,
      supportsRollSweep: true,
      supportsCutout: false,
      supportsMultiSurface: true,
      supportsChildMounts: false,
      supportsBundleExport: true,
    },
    createHost(): StageHost {
      childCreates += 1;
      return {
        send(cmd) {
          if (cmd.kind === 'setVariants') variantUpdates.push(cmd.variants);
        },
        subscribe: () => () => {},
        dispose() {
          childDisposes += 1;
        },
        authoring: {
          setParam(id, val) {
            paramUpdates.push([id, val]);
          },
          attachSurfaceElement() {},
        },
      };
    },
  });

  const surface = new HtmlPatchSurface(container as unknown as HTMLElement, {
    registry,
    doc: doc as unknown as Document,
    useShadowDom: false,
  });

  const initial: HtmlCssOutput = {
    components: [
      {
        name: 'HeroCard',
        isPublic: true,
        variants: [{ name: 'primary' }],
        frame: { x: 0, y: 0, width: 400, height: 220 },
        rootClass: '_pc_HeroCard',
        root: {
          kind: 'element',
          sourceId: 'root',
          tag: 'article',
          className: '_pc_HeroCard',
          children: [
            {
              kind: 'mountedTarget',
              sourceId: 'preview',
              target: 'dotwork/skin',
              componentName: 'Currents',
              sourceFile: 'currents.pc',
              className: '_pc_mount',
              params: { lines: 148 },
              variants: { cyanWake: false },
            },
            {
              kind: 'element',
              sourceId: 'heading',
              tag: 'h2',
              className: '_pc_h2',
              children: [{ kind: 'text', sourceId: 'txt', value: 'Before' }],
            },
          ],
        },
      },
    ],
    frames: [],
    rules: [
      { selector: ':root', declarations: [['--ink', '#ffffff']] },
      { selector: '._pc_HeroCard', declarations: [['padding', '16px']] },
    ],
    keyframes: [],
    css: '',
  };

  surface.renderInitial(initial);
  assert.equal(childCreates, 1);
  assert.equal(childDisposes, 0);
  assert.equal(surface.getActiveMountCount(), 1);

  // Apply minimal VDOM + CSSOM + UpdateMount patches
  const patches: HtmlPatch[] = [
    { op: 'setRootTokens', tokens: { '--ink': '#52ffd8' } },
    { op: 'replaceCssRule', index: 0, cssText: '._pc_HeroCard { padding: 24px; }' },
    { op: 'setText', frame: 0, path: [1, 0], value: 'After' },
    { op: 'updateMount', frame: 0, path: [0], params: { lines: 220 }, variants: { cyanWake: true } },
  ];
  surface.applyPatches(patches);

  // Child WebGL engine was NEVER torn down or recreated!
  assert.equal(childCreates, 1);
  assert.equal(childDisposes, 0);
  assert.deepEqual(paramUpdates, [['lines', 220]]);
  assert.deepEqual(variantUpdates, [{ cyanWake: true }]);
  assert.equal(surface.getRootTokensSnapshot()['--ink'], '#52ffd8');
  assert.equal(surface.getCssRulesSnapshot()[0], '._pc_HeroCard { padding: 24px; }');

  // Variant forcing adds .v-primary without losing base class
  surface.setForcedVariants({ primary: true });
  const { nodeRects } = surface.measureNodeRects();
  assert.ok(nodeRects['frame:0']);
  assert.ok(nodeRects['frame:0/0']);
  assert.ok(nodeRects['frame:0/1']);

  // Mid-list insertChild re-indexes siblings cleanly so nodeIds stay exact
  surface.applyPatches([
    {
      op: 'insertChild',
      frame: 0,
      parentPath: [],
      index: 1,
      node: { kind: 'element', sourceId: 'badge', tag: 'span', className: '_pc_badge' },
    },
  ]);
  const afterInsert = surface.measureNodeRects().nodeRects;
  assert.equal(afterInsert['frame:0/1']?.sourceId, 'badge');
  assert.equal(afterInsert['frame:0/2']?.sourceId, 'heading');

  // Responsive @media queries rewrite cleanly to @container inside artboard frames
  assert.equal(
    rewriteArtboardMediaRule('@media (max-width: 640px) { ._pc_card { padding: 8px; } }'),
    '@container (max-width: 640px) { ._pc_card { padding: 8px; } }',
  );

  surface.dispose();
  assert.equal(childDisposes, 1);
});

test('createHtmlStageHost emits unified composable flag and exclusive group variants', () => {
  const registry = new RenderEngineRegistry();
  const payload: HtmlCssOutput = {
    components: [
      {
        name: 'InteractiveCard',
        isPublic: true,
        variants: [
          {
            id: 'v1',
            kind: {
              kind: 'exclusive',
              group: 'mood',
              states: ['calm', 'storm'],
              initial: 'calm',
              triggers: [],
            },
          },
          {
            id: 'v2',
            kind: {
              kind: 'boolean',
              name: 'hovered',
              triggers: [[{ kind: 'reference', value: { segments: ['hover'] } }]],
            },
          },
          {
            id: 'v3',
            kind: {
              kind: 'boolean',
              name: 'dark',
              triggers: [[{ kind: 'str', value: '@media (prefers-color-scheme: dark)' }]],
            },
          },
        ],
        rootClass: '_pc_Card',
        root: {
          kind: 'element',
          sourceId: 'root',
          tag: 'article',
          className: '_pc_Card',
        },
      },
    ],
    frames: [],
    rules: [],
    keyframes: [],
    css: '',
  };

  const host = createHtmlStageHost({ registry, initialPayload: payload }, { useShadowDom: false });
  const snapshots: Array<{ variants?: Array<{ id: string; kind?: string; group?: string | null; active?: boolean; triggers?: string[] }> }> = [];
  host.subscribe((fact) => {
    if (fact.kind === 'playtestSynced') {
      snapshots.push(fact.playtest);
    }
  });

  assert.equal(snapshots.length, 1);
  const initialVariants = snapshots[0]?.variants ?? [];
  assert.equal(initialVariants.length, 4);
  assert.equal(initialVariants.find((v) => v.id === 'calm')?.active, true);
  assert.equal(initialVariants.find((v) => v.id === 'calm')?.group, 'mood');
  assert.equal(initialVariants.find((v) => v.id === 'hovered')?.kind, 'flag');
  assert.deepEqual(initialVariants.find((v) => v.id === 'hovered')?.triggers, ['hover']);

  // Combine storm (group) + hovered (flag) + dark (flag) simultaneously
  host.send({ kind: 'setVariants', variants: { calm: false, storm: true, hovered: true, dark: true } });
  const latest = snapshots[snapshots.length - 1]?.variants ?? [];
  assert.equal(latest.find((v) => v.id === 'calm')?.active, false);
  assert.equal(latest.find((v) => v.id === 'storm')?.active, true);
  assert.equal(latest.find((v) => v.id === 'hovered')?.active, true);
  assert.equal(latest.find((v) => v.id === 'dark')?.active, true);

  host.dispose();
});

test('createHtmlStageHost cold-hydrates from applyPatches.fallbackPayload and patches incrementally thereafter', () => {
  const doc = new MockDocument();
  const container = doc.createElement('div') as unknown as HTMLElement;
  const registry = new RenderEngineRegistry();
  const host = createHtmlStageHost({ registry }, { useShadowDom: false });
  host.authoring?.attachSurfaceElement?.('main', container);

  const v1: HtmlCssOutput = {
    components: [
      {
        name: 'LiveBanner',
        isPublic: true,
        variants: [],
        rootClass: '_pc_Banner',
        root: {
          kind: 'element',
          sourceId: 'root',
          tag: 'div',
          className: '_pc_Banner',
          children: [
            { kind: 'text', sourceId: 'title', value: 'Chunk 1' },
          ],
        },
      },
    ],
    frames: [],
    rules: [
      { selector: '._pc_Banner', declarations: [['padding', '12px']] },
    ],
    keyframes: [],
    css: '',
  };

  const v2: HtmlCssOutput = {
    ...v1,
    components: [
      {
        ...v1.components[0]!,
        root: {
          kind: 'element',
          sourceId: 'root',
          tag: 'div',
          className: '_pc_Banner',
          children: [
            { kind: 'text', sourceId: 'title', value: 'Chunk 2 Live' },
          ],
        },
      },
    ],
  };

  let lastRectsCount = 0;
  host.subscribe((fact) => {
    if (fact.kind === 'nodeRectsUpdated') {
      lastRectsCount = Object.keys(fact.rects).length;
    }
  });

  // First event arrives as applyPatches BEFORE any applyPayload — fallbackPayload cold-hydrates cleanly!
  host.send({
    kind: 'applyPatches',
    patches: [{ op: 'setText', frame: 0, path: [0], value: 'Chunk 1' }],
    fallbackPayload: v1,
  });
  assert.ok(lastRectsCount >= 1, 'cold-hydration via fallbackPayload must mount DOM nodes');

  // Subsequent incremental patch mutates live DOM in place AND updates latestPayload for re-attach
  host.send({
    kind: 'applyPatches',
    patches: [{ op: 'setText', frame: 0, path: [0], value: 'Chunk 2 Live' }],
    fallbackPayload: v2,
  });

  const collectText = (n: MockNode): string =>
    n.nodeType === 3 ? n.textContent : n.childNodes.map(collectText).join('');

  assert.ok(
    collectText(container as unknown as MockNode).includes('Chunk 2 Live'),
    'primary surface must contain incrementally patched text',
  );

  const reattachContainer = doc.createElement('div') as unknown as HTMLElement;
  host.authoring?.attachSurfaceElement?.('secondary', reattachContainer);
  assert.ok(
    collectText(reattachContainer as unknown as MockNode).includes('Chunk 2 Live'),
    're-attaching a surface must receive the latest patched payload, not stale v1',
  );

  host.dispose();
});

test('HtmlPatchSurface renders components and bare root frames side-by-side without overlap', () => {
  const doc = new MockDocument();
  const container = doc.createElement('div') as unknown as HTMLElement;
  const registry = new RenderEngineRegistry();
  const surface = new HtmlPatchSurface(container, { registry, useShadowDom: false });

  const payload: HtmlCssOutput = {
    components: [
      {
        name: 'PrimaryBtn',
        isPublic: true,
        variants: [],
        rootClass: '_pc_Btn',
        frame: { x: 40, y: 50, width: 300, height: 120 },
        root: {
          kind: 'element',
          sourceId: 'btn',
          tag: 'button',
          className: '_pc_Btn',
          children: [{ kind: 'text', sourceId: 't1', value: 'Button' }],
        },
      },
    ],
    frames: [
      [
        null,
        {
          kind: 'element',
          sourceId: 'root-box',
          tag: 'div',
          className: '_pc_Box',
          children: [{ kind: 'text', sourceId: 't2', value: 'Unframed Root' }],
        },
      ],
    ],
    rules: [],
    keyframes: [],
    css: '',
  };

  surface.renderInitial(payload);
  const { nodeRects } = surface.measureNodeRects();
  assert.ok(nodeRects['frame:0'], 'component artboard must render at frame:0');
  assert.ok(nodeRects['frame:1'], 'bare root node must render at frame:1');

  const rootHost = (container as unknown as MockElement).childNodes.find(
    (n): n is MockElement =>
      n instanceof MockElement && n.getAttribute('data-pc-stage-root') === 'true',
  )!;
  const frame0 = rootHost.childNodes[0] as MockElement;
  const frame1 = rootHost.childNodes[1] as MockElement;
  assert.equal(frame0.style.left, '40px');
  assert.equal(frame0.style.top, '50px');
  assert.equal(frame0.style.width, '300px');
  // Unframed root node is placed cleanly to the right of maxRight (40 + 300 + 48 = 388px), never colliding at (0, 0)
  assert.equal(frame1.style.left, '388px');
  assert.equal(frame1.style.top, '50px');

  // Once the user moves frame:1, updateFrameBounds pins it to its explicit @frame coordinates
  surface.applyPatches([
    { op: 'updateFrameBounds', index: 1, bounds: { x: 500, y: 200, width: 280, height: 160 } },
  ]);
  assert.equal(frame1.style.left, '500px');
  assert.equal(frame1.style.top, '200px');
  assert.equal(frame1.style.width, '280px');

  surface.dispose();
});

test('createHtmlStageHost handles captureFrame and captureFrames commands', async () => {
  const doc = new MockDocument();
  const container = doc.createElement('div') as unknown as HTMLElement;
  const registry = new RenderEngineRegistry();
  const payload: HtmlCssOutput = {
    components: [
      {
        name: 'Card',
        isPublic: true,
        variants: [],
        rootClass: '_pc_Card',
        root: {
          kind: 'element',
          sourceId: 'root',
          tag: 'div',
          className: '_pc_Card',
          children: [{ kind: 'text', sourceId: 't', value: 'Hello' }],
        },
      },
    ],
    frames: [],
    rules: [{ selector: '._pc_Card', declarations: [['color', '#f3f2ed']] }],
    keyframes: [],
    css: '._pc_Card { color: #f3f2ed; }',
  };
  const host = createHtmlStageHost({ registry, initialPayload: payload }, { useShadowDom: false });
  host.authoring?.attachSurfaceElement?.('main', container);

  const single = await host.captureFrame?.({ width: 640, height: 400, format: 'png' });
  assert.ok(single && single.dataUrl.length > 32, 'captureFrame must return rendered payload');

  const capturedFrames = await new Promise<string[]>((resolve) => {
    host.subscribe((fact) => {
      if (fact.kind === 'framesCaptured' && fact.requestId === 'req-1') {
        resolve(fact.frames);
      }
    });
    host.send({ kind: 'captureFrames', requestId: 'req-1', times: [0] });
  });
  assert.equal(capturedFrames.length, 1);
  assert.ok(capturedFrames[0]!.startsWith('data:image/'));

  host.dispose();
});

test('createHtmlStageHost invokes onNeedsHydrate on cold patch-only update and coalesces rAF rect measurements', () => {
  const doc = new MockDocument();
  const container = doc.createElement('div') as unknown as HTMLElement;
  const registry = new RenderEngineRegistry();
  let hydrateCalls = 0;
  const coldHost = createHtmlStageHost(
    { registry },
    {
      useShadowDom: false,
      onNeedsHydrate: () => {
        hydrateCalls += 1;
      },
    },
  );
  coldHost.send({ kind: 'applyPatches', patches: [{ op: 'setText', frame: 0, path: [0], value: 'Hi' }] });
  assert.equal(hydrateCalls, 1, 'cold patch-only update must request hydration');
  coldHost.dispose();

  const rafQueue: Array<() => void> = [];
  const origRaf = globalThis.requestAnimationFrame;
  const origCancel = globalThis.cancelAnimationFrame;
  (globalThis as Record<string, unknown>).requestAnimationFrame = (cb: () => void) => {
    rafQueue.push(cb);
    return rafQueue.length;
  };
  (globalThis as Record<string, unknown>).cancelAnimationFrame = () => {};
  try {
    const payload: HtmlCssOutput = {
      components: [
        {
          name: 'Card',
          isPublic: true,
          variants: [],
          rootClass: '_pc_Card',
          frame: { x: 0, y: 0, width: 320, height: 180 },
          root: {
            kind: 'element',
            sourceId: 'root-1',
            tag: 'div',
            className: '_pc_Card',
            attrs: {},
            children: [{ kind: 'text', sourceId: 't-1', value: 'Hello' }],
          },
        },
      ],
      frames: [],
      rules: [],
      keyframes: [],
      css: '',
    };
    const host = createHtmlStageHost({ registry, initialPayload: payload }, { useShadowDom: false });
    host.authoring?.attachSurfaceElement?.('main', container);

    let rectEmitCount = 0;
    host.subscribe((fact) => {
      if (fact.kind === 'rectsUpdated') rectEmitCount += 1;
    });

    for (let i = 0; i < 5; i += 1) {
      host.send({
        kind: 'applyPatches',
        patches: [{ op: 'setText', frame: 0, path: [0], value: `Tick ${i}` }],
      });
    }
    assert.equal(rectEmitCount, 0, 'rectsUpdated should wait for animation frame');
    assert.equal(rafQueue.length, 1, '5 rapid patches must coalesce into 1 rAF');
    rafQueue[0]!();
    assert.equal(rectEmitCount, 1, 'flushed rAF emits rectsUpdated once');
    host.dispose();
  } finally {
    (globalThis as Record<string, unknown>).requestAnimationFrame = origRaf;
    (globalThis as Record<string, unknown>).cancelAnimationFrame = origCancel;
  }
});

test('HtmlStageHost setControl docVariant toggles data-pc-variant on host and stage root', () => {
  const doc = new MockDocument();
  const container = doc.createElement('div') as unknown as HTMLElement;
  const registry = new RenderEngineRegistry();
  const host = createHtmlStageHost({ registry, initialPayload: null }, { useShadowDom: false });
  host.authoring?.attachSurfaceElement?.('main', container);

  host.authoring?.setControl?.('docVariant:light', true);
  assert.equal(container.getAttribute('data-pc-variant'), 'light');

  host.authoring?.setControl?.('docVariant:compact', true);
  assert.equal(container.getAttribute('data-pc-variant'), 'light compact');

  host.authoring?.setControl?.('docVariant:light', false);
  assert.equal(container.getAttribute('data-pc-variant'), 'compact');

  host.authoring?.setControl?.('docVariants', '');
  assert.equal(container.getAttribute('data-pc-variant'), null);
  host.dispose();
});

test('HtmlStageHost setHighlight (dim/isolate) and targetId-scoped setVariants isolate to target frame', () => {
  const doc = new MockDocument();
  const container = doc.createElement('div') as unknown as HTMLElement;
  const registry = new RenderEngineRegistry();
  const payload: HtmlCssOutput = {
    components: [
      {
        name: 'HeroCard',
        isPublic: true,
        variants: [{ name: 'primary' }, { name: 'hovered' }],
        rootClass: '_pc_HeroCard',
        frame: { x: 40, y: 40, width: 520, height: 240 },
        root: {
          kind: 'element',
          sourceId: 'src-hero',
          tag: 'article',
          className: '_pc_HeroCard',
          attrs: {},
          children: [],
        },
      },
    ],
    frames: [
      [
        { x: 600, y: 40, width: 520, height: 240 },
        {
          kind: 'element',
          sourceId: 'src-inst',
          tag: 'article',
          className: '_pc_HeroCard',
          attrs: {},
          children: [],
        },
      ],
    ],
    rules: [],
    keyframes: [],
    css: '',
  };

  const host = createHtmlStageHost({ registry, initialPayload: payload }, { useShadowDom: false });
  host.authoring?.attachSurfaceElement?.('main', container);

  const rootHost = (container as unknown as MockElement).childNodes.find(
    (n): n is MockElement =>
      n instanceof MockElement && n.getAttribute('data-pc-stage-root') === 'true',
  )!;
  const frame0 = rootHost.childNodes[0] as MockElement;
  const frame1 = rootHost.childNodes[1] as MockElement;
  const root0 = frame0.childNodes[0] as MockElement;
  const root1 = frame1.childNodes[0] as MockElement;

  // Dim mode marks root with dim + marks only target frame:0 as workshop-target
  host.send({ kind: 'setHighlight', entityIds: ['frame:0'], mode: 'dim' });
  assert.equal(rootHost.getAttribute('data-pc-workshop-mode'), 'dim');
  assert.equal(frame0.getAttribute('data-pc-workshop-target'), 'true');
  assert.equal(frame1.getAttribute('data-pc-workshop-target'), null);

  // Isolate mode switches root to isolate + keeps only frame:0 as workshop-target
  host.send({ kind: 'setHighlight', entityIds: ['frame:0'], mode: 'isolate' });
  assert.equal(rootHost.getAttribute('data-pc-workshop-mode'), 'isolate');
  assert.equal(frame0.getAttribute('data-pc-workshop-target'), 'true');
  assert.equal(frame1.getAttribute('data-pc-workshop-target'), null);

  // Target-scoped setVariants toggles classes ONLY on frame:0's root, never sibling frame:1,
  // and deduplicates variant classes already present in base className.
  host.send({
    kind: 'setVariants',
    targetId: 'frame:0',
    variants: { primary: true, hovered: true },
  });
  const cls0 = (root0.getAttribute('class') ?? '').split(/\s+/).filter(Boolean);
  const cls1 = (root1.getAttribute('class') ?? '').split(/\s+/).filter(Boolean);
  assert.equal(cls0.includes('v-primary'), true);
  assert.equal(cls0.includes('v-hovered'), true);
  assert.equal(cls0.filter((c) => c === 'v-primary').length, 1);
  assert.equal(cls1.includes('v-primary'), false);
  assert.equal(cls1.includes('v-hovered'), false);

  // Clearing highlight + scoped variants restores both frames cleanly
  host.send({ kind: 'setVariants', targetId: 'frame:0', variants: {} });
  host.send({ kind: 'setHighlight', entityIds: null });
  assert.equal((root0.getAttribute('class') ?? '').split(/\s+/).includes('v-primary'), false);
  assert.equal(rootHost.getAttribute('data-pc-workshop-mode'), null);
  assert.equal(frame0.getAttribute('data-pc-workshop-target'), null);
  host.dispose();
});

test('formatCssRuleText wraps bare media/container/supports conditions identically to Rust diff.rs', () => {
  const bareMedia = formatCssRuleText({
    selector: '._pc_Card_root',
    media: '(max-width: 640px)',
    declarations: [['grid-template-columns', '1fr']],
  });
  assert.equal(
    bareMedia,
    '@container (max-width: 640px) { ._pc_Card_root { grid-template-columns: 1fr; } }',
  );

  const rawMedia = formatCssRuleText(
    {
      selector: '._pc_Card_root',
      media: '(max-width: 640px)',
      declarations: [['grid-template-columns', '1fr']],
    },
    false,
  );
  assert.equal(
    rawMedia,
    '@media (max-width: 640px) { ._pc_Card_root { grid-template-columns: 1fr; } }',
  );

  const nestedAtRules = formatCssRuleText({
    selector: '._pc_Card_root',
    supports: '(display: grid)',
    container: '(min-width: 480px)',
    media: '@media (prefers-color-scheme: dark)',
    declarations: [['display', 'grid']],
  });
  assert.equal(
    nestedAtRules,
    '@media (prefers-color-scheme: dark) { @container (min-width: 480px) { @supports (display: grid) { ._pc_Card_root { display: grid; } } } }',
  );
});

test('HtmlPatchSurface CSSOM delete/replace falls back to full sync when browser cssRules length drifts', () => {
  const doc = new MockDocument();
  const container = doc.createElement('div') as unknown as HTMLElement;
  const registry = new RenderEngineRegistry();
  const surface = new HtmlPatchSurface(container, {
    registry,
    doc: doc as unknown as Document,
    useShadowDom: false,
  });

  const initial: HtmlCssOutput = {
    css: '',
    rules: [
      { selector: '._pc_base', declarations: [['color', 'lavender']] },
      { selector: '._pc_override', declarations: [['color', 'hotpink']] },
    ],
    keyframes: ['@keyframes pc_spin { from { opacity: 0; } to { opacity: 1; } }'],
    components: [],
    frames: [
      [
        null,
        {
          kind: 'element',
          tag: 'div',
          sourceId: 'n-base',
          className: '_pc_base',
          attrs: {},
          children: [],
        },
      ],
    ],
  };
  surface.renderInitial(initial);

  // Simulate a browser CSSOM sheet where 1 rule was dropped on parse (cssRules.length = 2 vs 3)
  const rulesStyleEl = (container as unknown as MockElement).childNodes.find(
    (n): n is MockElement =>
      n instanceof MockElement && n.getAttribute('data-pc-sheet') === 'rules',
  )!;
  let deleteRuleCalled = false;
  (rulesStyleEl as unknown as { sheet: unknown }).sheet = {
    cssRules: ['._pc_base { color: lavender; }', '@keyframes pc_spin { from { opacity: 0; } to { opacity: 1; } }'],
    deleteRule: () => {
      deleteRuleCalled = true;
    },
    insertRule: () => {},
  };

  // Delete rule index 1 (._pc_override). Because sheet.cssRules.length (2) !== expectedPrevLen (3),
  // patcher MUST NOT call sheet.deleteRule(1) (which would wrongly delete @keyframes); instead it
  // resyncs the full stylesheet text without ._pc_override and preserves @keyframes!
  surface.applyPatches([{ op: 'deleteCssRule', index: 1 }]);
  assert.equal(deleteRuleCalled, false);
  assert.equal(rulesStyleEl.textContent.includes('_pc_override'), false);
  assert.equal(rulesStyleEl.textContent.includes('_pc_base'), true);
  assert.equal(rulesStyleEl.textContent.includes('@keyframes pc_spin'), true);
  surface.dispose();
});

test('HtmlPatchSurface exposes controlMount to backing scripts and fills viewport in single-frame Preview mode', () => {
  const doc = new MockDocument();
  const container = doc.createElement('div') as unknown as HTMLElement;
  const registry = new RenderEngineRegistry();
  const receivedControls: unknown[] = [];

  const mockBrushworkCaps = {
    ...htmlEnginePlugin.capabilities,
    targetId: 'dotwork/brushwork',
    label: 'Mock Brushwork',
    surfaceKind: 'canvas' as const,
    supportsNodeRects: false,
    supportsMultiSurface: false,
  };

  registry.register({
    targetId: 'dotwork/brushwork',
    capabilities: mockBrushworkCaps,
    createHost: () =>
      ({
        send: (cmd: { kind: string; control?: unknown }) => {
          if (cmd.kind === 'applyControl') receivedControls.push(cmd.control);
        },
        subscribe: () => () => {},
        dispose: () => {},
      }) as unknown as StageHost,
  });

  let capturedControlMount:
    | ((target: string | HTMLElement, control: { kind: string; [k: string]: unknown }) => boolean)
    | undefined;

  const surface = new HtmlPatchSurface(container, {
    registry,
    doc: doc as unknown as Document,
    useShadowDom: false,
    initialMountedArtifacts: {
      'brushwork.pc::TheBoatAndTheGull': {
        artifactKey: { sourceFile: 'brushwork.pc', componentName: 'TheBoatAndTheGull', contentHash: 'h1' },
        targetId: 'dotwork/brushwork',
        capabilities: mockBrushworkCaps,
        interface: {
          targetId: 'dotwork/brushwork',
          componentName: 'TheBoatAndTheGull',
          params: [],
          variants: [],
          scenes: [],
          sizing: { mode: 'responsive' },
        },
        payload: { scenes: [] },
      },
    },
    resolveBackingModule: () => ({
      mount: (ctx) => {
        capturedControlMount = ctx.controlMount as typeof capturedControlMount;
      },
    }),
  });

  const output: HtmlCssOutput = {
    css: '',
    rules: [],
    keyframes: [],
    components: [
      {
        name: 'VoyageSite',
        isPublic: true,
        variants: [],
        scripts: [{ src: './code/voyage-scroll.ts', target: 'web', name: 'VoyageScroll' }],
        frame: { x: 40, y: 40, width: 1200, height: 760 },
        rootClass: '_pc_VoyageSite_root',
        root: {
          kind: 'element',
          tag: 'section',
          sourceId: 'root-1',
          className: '_pc_VoyageSite_root',
          attrs: {},
          children: [
            {
              kind: 'mountedTarget',
              virtId: 'mount-ship-1',
              sourceId: 'ship-1',
              target: 'dotwork/brushwork',
              componentName: 'TheBoatAndTheGull',
              sourceFile: 'brushwork.pc',
              className: '_pc_ship_stage',
              params: {},
              variants: {},
            },
          ],
        },
      },
    ],
    frames: [],
  };

  surface.renderInitial(output);

  // Backing script receives target-agnostic controlMount and drives mounted child host
  assert.equal(typeof capturedControlMount, 'function');
  const sent = capturedControlMount!('TheBoatAndTheGull', {
    kind: 'scene',
    id: 'boat, near',
    request: { durationSecs: 2.0 },
  });
  assert.equal(sent, true);
  assert.deepEqual(receivedControls.at(-1), {
    kind: 'scene',
    id: 'boat, near',
    request: { durationSecs: 2.0 },
  });

  const rootHost = (container as unknown as MockElement).childNodes.find(
    (n): n is MockElement =>
      n instanceof MockElement && n.getAttribute('data-pc-stage-root') === 'true',
  )!;
  const frame0 = rootHost.childNodes[0] as MockElement;
  assert.equal(frame0.style.left, '40px');
  assert.equal(frame0.style.width, '1200px');

  // Preview mode expands single frame to 100% × 100% viewport fill; Design mode restores @frame
  surface.setRenderMode('preview');
  assert.equal(rootHost.getAttribute('data-pc-render-mode'), 'preview');
  assert.equal(frame0.style.width, '100%');
  assert.equal(frame0.style.height, '100%');
  assert.equal(frame0.style.left, '');

  surface.setRenderMode('canvas');
  assert.equal(rootHost.getAttribute('data-pc-render-mode'), 'canvas');
  assert.equal(frame0.style.left, '40px');
  assert.equal(frame0.style.width, '1200px');
  surface.dispose();
});

test('T42: HtmlPatchSurface blocks dangerous tags/attrs/URLs and cleans up baseStyleEl on dispose', () => {
  const doc = new MockDocument();
  const container = doc.createElement('div') as unknown as HTMLElement;
  const registry = new RenderEngineRegistry();
  const surface = new HtmlPatchSurface(container, { registry, useShadowDom: false });
  surface.renderInitial({
    components: [
      {
        name: 'Hardened',
        isPublic: true,
        variants: [],
        rootClass: '_pc_Hardened',
        root: {
          kind: 'element',
          sourceId: 'root',
          tag: 'div',
          className: '_pc_Hardened',
          attrs: { onclick: 'alert(1)', 'data-ok': 'yes' },
          children: [
            {
              kind: 'element',
              sourceId: 'bad-script',
              tag: 'script',
              className: '_pc_script',
              children: [{ kind: 'text', sourceId: 't1', value: 'alert(1)' }],
            },
            {
              kind: 'element',
              sourceId: 'bad-link',
              tag: 'a',
              className: '_pc_a',
              attrs: { href: 'javascript:alert(1)', title: 'Safe' },
              children: [],
            },
            {
              kind: 'element',
              sourceId: 'bad-style',
              tag: 'style',
              className: '_pc_style',
              children: [{ kind: 'text', sourceId: 't2', value: 'body{background:url(https://evil.example)}' }],
            },
            {
              kind: 'element',
              sourceId: 'bad-img',
              tag: 'img',
              className: '_pc_img',
              attrs: { srcset: 'https://ok.example/a.png 1x, javascript:alert(1) 2x' },
              children: [],
            },
          ],
        },
      },
    ],
    frames: [],
    rules: [],
    keyframes: [],
    css: '',
  });

  const rootHost = (container as unknown as MockElement).childNodes.find(
    (n): n is MockElement =>
      n instanceof MockElement && n.getAttribute('data-pc-stage-root') === 'true',
  )!;
  const frameEl = rootHost.childNodes[0] as MockElement;
  const rootEl = frameEl.childNodes[0] as MockElement;
  assert.equal(rootEl.getAttribute('onclick'), null, 'onclick must be stripped');
  assert.equal(rootEl.getAttribute('data-ok'), 'yes', 'safe data-* attr preserved');

  const blockedEl = rootEl.childNodes[0] as MockElement;
  assert.equal(blockedEl.tagName, 'DIV', '<script> must be replaced with inert <div>');
  assert.equal(blockedEl.getAttribute('data-pc-blocked-tag'), 'script');

  const linkEl = rootEl.childNodes[1] as MockElement;
  assert.equal(linkEl.getAttribute('href'), null, 'javascript: href must be blocked');
  assert.equal(linkEl.getAttribute('title'), 'Safe');

  const blockedStyleEl = rootEl.childNodes[2] as MockElement;
  assert.equal(blockedStyleEl.tagName, 'DIV', '<style> must be replaced with inert <div>');
  assert.equal(blockedStyleEl.getAttribute('data-pc-blocked-tag'), 'style');

  const imgEl = rootEl.childNodes[3] as MockElement;
  assert.equal(imgEl.getAttribute('srcset'), null, 'javascript: inside srcset must be blocked');

  // setAttr patch must enforce the same guard (including data:image/svg on href)
  surface.applyPatches([
    { op: 'setAttr', frame: 0, path: [1], name: 'onclick', value: 'alert(2)' },
    { op: 'setAttr', frame: 0, path: [1], name: 'href', value: 'javascript:alert(3)' },
    { op: 'setAttr', frame: 0, path: [1], name: 'href', value: 'data:image/svg+xml,<svg/>' },
    { op: 'setAttr', frame: 0, path: [1], name: 'href', value: 'https://example.com' },
  ]);
  assert.equal(linkEl.getAttribute('onclick'), null);
  assert.equal(linkEl.getAttribute('href'), 'https://example.com');

  // Head stylesheet allowlist blocks arbitrary remote origins and allows loopback/same-origin/font CDNs
  assert.equal(isSafeHeadStylesheetUrl('https://evil.example/track.css', 'http://127.0.0.1:8651'), false);
  assert.equal(isSafeHeadStylesheetUrl('//evil.example/track.css', 'http://127.0.0.1:8651'), false);
  assert.equal(isSafeHeadStylesheetUrl('https://fonts.googleapis.com/css2?family=Inter', 'http://127.0.0.1:8651'), true);
  assert.equal(isSafeHeadStylesheetUrl('http://127.0.0.1:8651/fonts.css', 'http://127.0.0.1:8651'), true);
  assert.equal(isSafeHeadStylesheetUrl('/local-fonts.css', 'http://127.0.0.1:8651'), true);
  assert.equal(isSafeHeadStylesheetUrl('data:text/css,body{}', 'http://127.0.0.1:8651'), true);

  surface.dispose();
  assert.equal(
    (container as unknown as MockElement).childNodes.length,
    0,
    'dispose() must remove baseStyleEl, styleEl, and stageEl',
  );
});

test('HtmlStageHost publishes blend time timelines, scrubs matching WAAPI CSSAnimations, and toggles Design <-> Preview', () => {
  const doc = new MockDocument();
  const container = doc.createElement('div') as unknown as HTMLElement;
  const registry = new RenderEngineRegistry();

  type FakeCssAnim = {
    animationName: string;
    currentTime: number;
    paused: boolean;
    playCalls: number;
    pauseCalls: number;
    pause: () => void;
    play: () => void;
  };
  const makeFakeAnim = (animationName: string): FakeCssAnim => {
    const a: FakeCssAnim = {
      animationName,
      currentTime: 0,
      paused: false,
      playCalls: 0,
      pauseCalls: 0,
      pause() {
        a.paused = true;
        a.pauseCalls += 1;
      },
      play() {
        a.paused = false;
        a.playCalls += 1;
      },
    };
    return a;
  };

  const trackedRoot = makeFakeAnim('pc_blend_LaunchCard_0');
  const trackedOrb = makeFakeAnim('pc_blend_LaunchCard_orb_2_0');
  const unrelatedAnim = makeFakeAnim('unrelated_spinner');

  // Attach synthetic WAAPI `getAnimations()` onto the light-DOM stage root once mounted.
  (container as unknown as { getAnimations?: () => FakeCssAnim[] }).getAnimations = () => [
    trackedRoot,
    trackedOrb,
    unrelatedAnim,
  ];

  const payloadWithTimeline: HtmlCssOutput = {
    components: [
      {
        name: 'LaunchCard',
        isPublic: true,
        variants: [],
        rootClass: '_pc_LaunchCard',
        root: {
          kind: 'element',
          sourceId: 'root',
          tag: 'article',
          className: '_pc_LaunchCard',
          children: [],
        },
      },
    ],
    frames: [],
    rules: [],
    keyframes: [],
    timelines: [
      {
        id: 'blend-LaunchCard-0',
        componentName: 'LaunchCard',
        rootClass: '_pc_LaunchCard',
        driver: 'time',
        durationSeconds: 2.4,
        loopMode: 'loop',
        easing: 'ease-in-out',
        keyframeNames: ['pc_blend_LaunchCard_0', 'pc_blend_LaunchCard_orb_2_0'],
        stops: [
          { id: 'stop-0-0-base', label: 'base', percent: 0, timeSeconds: 0, state: '*' },
          { id: 'stop-0-1-peak', label: 'peak', percent: 62, timeSeconds: 1.488, state: 'peak' },
          { id: 'stop-0-2-base', label: 'base', percent: 100, timeSeconds: 2.4, state: '*' },
        ],
        keyframes: [
          { id: 'kf-1', nodeId: 'root', timeSeconds: 0, properties: ['transform'] },
          { id: 'kf-2', nodeId: 'root', timeSeconds: 1.488, properties: ['transform'] },
        ],
      },
    ],
    css: '',
  };

  const host = createHtmlStageHost(
    { registry, initialPayload: payloadWithTimeline },
    { useShadowDom: false, renderMode: 'canvas' },
  );

  const facts: Array<{ kind: string; playtest?: { timeline?: unknown } }> = [];
  host.subscribe((f) => facts.push(f as { kind: string; playtest?: { timeline?: unknown } }));
  host.authoring?.attachSurfaceElement?.('main', container);

  // 1. Zero Phantom Selection: with nothing selected, timeline is strictly null (never grabs artboard #1)
  const emptyPlaytest = [...facts].reverse().find((f) => f.kind === 'playtestSynced')?.playtest;
  assert.equal(emptyPlaytest?.timeline ?? null, null, 'empty selection must not fabricate a phantom timeline');
  assert.equal(host.describeNodeCapabilities?.(null)?.timeline ?? null, null);

  // Selecting `'root'` activates LaunchCard's compiled timeline (deduping closing 100% `*` marker chip)
  host.send({ kind: 'inspectNodes', nodeIds: ['root'], selectionRev: 1 });
  const latestPlaytest = [...facts].reverse().find((f) => f.kind === 'playtestSynced')?.playtest;
  const tl = latestPlaytest?.timeline as {
    durationSeconds: number;
    loopMode: string;
    markers: Array<{ label: string; timeSeconds: number }>;
    keyframes: Array<{ id: string }>;
  };
  assert.ok(tl, 'expected timeline snapshot on playtestSynced after selecting root');
  assert.equal(tl.durationSeconds, 2.4);
  assert.equal(tl.loopMode, 'loop');
  assert.deepEqual(
    tl.markers.map((m) => m.label),
    ['base', 'peak'],
  );
  assert.equal(tl.keyframes.length, 2);

  // 2. Per-node capabilities expose scrubbable timeline & resolved activeSourceIds
  const nodeCaps = host.describeNodeCapabilities?.('root');
  assert.equal(nodeCaps?.timeline?.scrubbable, true);
  assert.equal(nodeCaps?.timeline?.scopeLabel, 'LaunchCard');
  assert.deepEqual(nodeCaps?.timeline?.activeSourceIds, ['root']);

  // 3. `seek` pauses and scrubs matching CSSAnimations to exact milliseconds, ignoring unrelated ones
  host.send({ kind: 'seek', timeSeconds: 1.488 });
  assert.equal(trackedRoot.paused, true);
  assert.equal(trackedOrb.paused, true);
  assert.equal(trackedRoot.currentTime, 1488);
  assert.equal(trackedOrb.currentTime, 1488);
  assert.equal(unrelatedAnim.pauseCalls, 0, 'unrelated CSSAnimation must not be hijacked');

  // 4. Entering Preview mode resumes native CSS playback (`play()`); returning to Design re-pauses at playhead
  host.send({ kind: 'setMode', mode: 'preview' });
  assert.equal(trackedRoot.paused, false);
  assert.equal(trackedOrb.paused, false);
  assert.ok(trackedRoot.playCalls >= 1);

  host.send({ kind: 'setMode', mode: 'design' });
  assert.equal(trackedRoot.paused, true);
  assert.equal(trackedRoot.currentTime, 1488);

  // 5. Selection-aware timeline switching across multi-component canvases
  const multiPayload: HtmlCssOutput = {
    ...payloadWithTimeline,
    components: [
      ...payloadWithTimeline.components,
      {
        name: 'StaggerDeck',
        isPublic: true,
        variants: [],
        rootClass: '_pc_StaggerDeck',
        root: {
          kind: 'element',
          sourceId: 'deck-root',
          tag: 'section',
          className: '_pc_StaggerDeck',
          children: [
            {
              kind: 'element',
              sourceId: 'deck-row1',
              tag: 'div',
              className: '_pc_row1',
              children: [],
            },
          ],
        },
      },
    ],
    timelines: [
      ...(payloadWithTimeline.timelines ?? []),
      {
        id: 'blend-StaggerDeck-0',
        name: 'wave',
        componentName: 'StaggerDeck',
        rootClass: '_pc_StaggerDeck',
        driver: 'time',
        durationSeconds: 1.6,
        loopMode: 'pingpong',
        easing: 'ease-in-out',
        keyframeNames: ['pc_blend_StaggerDeck_row1_1_0'],
        stops: [
          { id: 'stop-0-0-base', label: 'base', percent: 0, timeSeconds: 0, state: '*' },
          { id: 'stop-0-1-risen', label: 'risen', percent: 100, timeSeconds: 1.6, state: 'risen' },
        ],
        keyframes: [{ id: 'kf-deck-1', nodeId: 'deck-row1', timeSeconds: 1.6, properties: ['transform'] }],
      },
      {
        id: 'blend-StaggerDeck-1',
        name: 'glow',
        componentName: 'StaggerDeck',
        rootClass: '_pc_StaggerDeck',
        driver: 'time',
        durationSeconds: 3.0,
        loopMode: 'loop',
        easing: 'ease-in-out',
        keyframeNames: ['pc_blend_StaggerDeck_glow_0'],
        stops: [
          { id: 'stop-1-0-base', label: 'base', percent: 0, timeSeconds: 0, state: '*' },
          { id: 'stop-1-1-bright', label: 'bright', percent: 100, timeSeconds: 3.0, state: 'bright' },
        ],
        keyframes: [{ id: 'kf-deck-2', nodeId: 'deck-root', timeSeconds: 3.0, properties: ['opacity'] }],
      },
    ],
  };
  host.send({ kind: 'applyPayload', payload: multiPayload });
  const deckCaps = host.describeNodeCapabilities?.('deck-row1');
  assert.equal(deckCaps?.timeline?.scopeLabel, 'StaggerDeck · wave');
  assert.equal(deckCaps?.timeline?.choices?.length, 2, 'multi-blend component must expose timeline choices');
  host.send({ kind: 'inspectNodes', nodeIds: ['deck-root'], selectionRev: 2 });
  host.send({ kind: 'selectTimeline', timelineId: 'blend-StaggerDeck-0' });
  const afterSelectPlaytest = [...facts].reverse().find((f) => f.kind === 'playtestSynced')?.playtest;
  const deckTl = afterSelectPlaytest?.timeline as { durationSeconds: number; loopMode: string };
  assert.equal(deckTl.durationSeconds, 1.6);
  assert.equal(deckTl.loopMode, 'pingpong');

  // Switch explicitly to the second named blend (`glow`)
  host.send({ kind: 'selectTimeline', timelineId: 'blend-StaggerDeck-1' });
  const afterGlowPlaytest = [...facts].reverse().find((f) => f.kind === 'playtestSynced')?.playtest;
  const glowTl = afterGlowPlaytest?.timeline as { durationSeconds: number; loopMode: string };
  assert.equal(glowTl.durationSeconds, 3.0);
  assert.equal(glowTl.loopMode, 'loop');

  // Clearing selection drops timeline back to null (Zero Phantom Selection)
  host.send({ kind: 'inspectNodes', nodeIds: [], selectionRev: 3 });
  const afterClearPlaytest = [...facts].reverse().find((f) => f.kind === 'playtestSynced')?.playtest;
  assert.equal(afterClearPlaytest?.timeline ?? null, null);

  host.dispose();
});

test('HtmlPatchSurface replays bidirectional History PatchTape forward and backward with exact DOM and CSSOM parity', () => {
  const doc = new MockDocument();
  const container = new MockElement('div', doc);
  const surface = new HtmlPatchSurface(container as unknown as HTMLElement, {
    registry: new RenderEngineRegistry(),
    doc: doc as unknown as Document,
    useShadowDom: false,
  });

  const beat0: HtmlCssOutput = {
    components: [
      {
        name: 'Hero',
        isPublic: true,
        variants: [],
        frame: { x: 0, y: 0, width: 800, height: 480 },
        rootClass: 'hero_0',
        root: {
          kind: 'element',
          sourceId: 'root',
          tag: 'div',
          className: 'hero_0',
          attrs: { 'data-beat': '0' },
          children: [{ kind: 'text', sourceId: 'txt', value: 'Beat 0' }],
        },
      },
    ],
    frames: [],
    rules: [
      { selector: ':root', declarations: [['--dw-accent', '#f59e0b']] },
      { selector: '.hero_0', declarations: [['color', 'var(--dw-accent)'], ['padding', '12px']] },
    ],
    keyframes: [],
    css: '',
  };

  // Exact camelCase wire patches emitted by `dotwork-server::history_engine::build_patch_tape`
  const fwd01: HtmlPatch[] = [
    { op: 'setRootTokens', tokens: { '--dw-accent': '#38bdf8' } },
    { op: 'replaceCssRule', index: 0, cssText: '.hero_0 { color: var(--dw-accent); padding: 20px; }' },
    { op: 'insertCssRule', index: 1, cssText: '.badge_1 { border-radius: 999px; }' },
    { op: 'updateFrameBounds', index: 0, bounds: { x: 0, y: 0, width: 960, height: 600 } },
    { op: 'setAttr', frame: 0, path: [], name: 'data-beat', value: '1' },
    { op: 'setText', frame: 0, path: [0], value: 'Beat 1' },
    {
      op: 'insertChild',
      frame: 0,
      parentPath: [],
      index: 1,
      node: {
        kind: 'element',
        sourceId: 'badge',
        tag: 'span',
        className: 'badge_1',
        children: [{ kind: 'text', sourceId: 'btxt', value: 'NEW' }],
      },
    },
  ];
  const rev01: HtmlPatch[] = [
    { op: 'setRootTokens', tokens: { '--dw-accent': '#f59e0b' } },
    { op: 'deleteCssRule', index: 1 },
    { op: 'replaceCssRule', index: 0, cssText: '.hero_0 { color: var(--dw-accent); padding: 12px; }' },
    { op: 'updateFrameBounds', index: 0, bounds: { x: 0, y: 0, width: 800, height: 480 } },
    { op: 'setAttr', frame: 0, path: [], name: 'data-beat', value: '0' },
    { op: 'setText', frame: 0, path: [0], value: 'Beat 0' },
    { op: 'removeChild', frame: 0, parentPath: [], index: 1 },
  ];

  surface.renderInitial(beat0);
  assert.equal(surface.getRootTokensSnapshot()['--dw-accent'], '#f59e0b');
  assert.equal(surface.getCssRulesSnapshot().length, 1);
  assert.equal(surface.measureNodeRects().nodeRects['frame:0']?.sourceId, 'root');
  assert.equal(surface.measureNodeRects().nodeRects['frame:0/1'], undefined);

  // Repeated forward & reverse scrubbing across the real TS HtmlPatchSurface (zero drift!)
  for (let cycle = 0; cycle < 10; cycle++) {
    surface.applyPatches(fwd01);
    assert.equal(surface.getRootTokensSnapshot()['--dw-accent'], '#38bdf8');
    assert.equal(surface.getCssRulesSnapshot().length, 2);
    assert.equal(surface.getCssRulesSnapshot()[0], '.hero_0 { color: var(--dw-accent); padding: 20px; }');
    assert.equal(surface.getCssRulesSnapshot()[1], '.badge_1 { border-radius: 999px; }');
    assert.equal(surface.measureNodeRects().nodeRects['frame:0/1']?.sourceId, 'badge');

    surface.applyPatches(rev01);
    assert.equal(surface.getRootTokensSnapshot()['--dw-accent'], '#f59e0b');
    assert.equal(surface.getCssRulesSnapshot().length, 1);
    assert.equal(surface.getCssRulesSnapshot()[0], '.hero_0 { color: var(--dw-accent); padding: 12px; }');
    assert.equal(surface.measureNodeRects().nodeRects['frame:0/1'], undefined);
  }

  surface.dispose();
});

test('HtmlPatchSurface.measureNodeRects skips getComputedStyle for unrotated elements and resolves insets lazily', () => {
  let computedStyleCalls = 0;
  const doc = new MockDocument();
  (doc as unknown as { defaultView: unknown }).defaultView = {
    getComputedStyle(el: MockElement) {
      computedStyleCalls += 1;
      const isRotated = el.attrs.get('data-pc-node-id') === 'frame:0/1';
      return {
        transform: isRotated ? 'matrix(0.70710678, 0.70710678, -0.70710678, 0.70710678, 0, 0)' : 'none',
        paddingTop: '8px',
        paddingRight: '12px',
        paddingBottom: '8px',
        paddingLeft: '12px',
        marginTop: '4px',
        marginRight: '0px',
        marginBottom: '6px',
        marginLeft: '0px',
      };
    },
  };
  const host = doc.createElement('div');
  const surface = new HtmlPatchSurface(host as unknown as HTMLElement, {
    registry: new RenderEngineRegistry(),
    doc: doc as unknown as Document,
    useShadowDom: false,
  });

  surface.renderInitial({
    components: [
      {
        name: 'Card',
        isPublic: true,
        variants: [],
        frame: { x: 0, y: 0, width: 400, height: 300 },
        rootClass: 'card_0',
        root: {
          kind: 'element',
          sourceId: 'root',
          tag: 'div',
          className: 'card_0',
          children: [
            { kind: 'element', sourceId: 'plain', tag: 'div', className: '', children: [] },
            { kind: 'element', sourceId: 'rotated', tag: 'div', className: '', children: [] },
          ],
        },
      },
    ],
    frames: [],
    rules: [],
    keyframes: [],
    css: '',
  });

  const nodes = host.querySelectorAll('[data-pc-node-id]');
  for (const el of nodes) {
    const id = el.getAttribute('data-pc-node-id');
    // MockElement.getBoundingClientRect() returns width: 200, height: 100.
    // Unrotated elements match AABB; rotated element has smaller offsetWidth/offsetHeight so AABB diverges.
    if (id === 'frame:0/1') {
      Object.defineProperty(el, 'offsetWidth', { value: 100, configurable: true });
      Object.defineProperty(el, 'offsetHeight', { value: 100, configurable: true });
    } else {
      Object.defineProperty(el, 'offsetWidth', { value: 200, configurable: true });
      Object.defineProperty(el, 'offsetHeight', { value: 100, configurable: true });
    }
  }

  computedStyleCalls = 0;
  const measured = surface.measureNodeRects();
  // Only the 1 rotated element (not the unrotated root or sibling) should query getComputedStyle.
  assert.equal(computedStyleCalls, 1);
  assert.equal(measured.nodeRects['frame:0/0']?.padding, undefined);
  assert.equal(measured.nodeRects['frame:0/0']?.margin, undefined);
  // Rotated element's bounds are un-rotated to its offsetWidth x offsetHeight (100x100)
  assert.equal(Math.round(measured.nodeRects['frame:0/1']?.bounds.width ?? 0), 100);
  assert.equal(Math.round(measured.nodeRects['frame:0/1']?.bounds.height ?? 0), 100);

  // Option-hover lazy box insets read padding & margin on demand for a single node.
  const rootEl = surface.getRootElement() as unknown as MockElement & {
    querySelector?: (sel: string) => MockElement | null;
  };
  rootEl.querySelector = (sel: string) => {
    const match = /\[data-pc-(?:virt|node)-id="([^"]+)"\]/.exec(sel);
    if (!match) return null;
    return nodes.find((n) => n.getAttribute('data-pc-node-id') === match[1]) ?? null;
  };
  const insets = surface.measureNodeBoxInsets('frame:0/0');
  assert.deepEqual(insets.padding, { top: 8, right: 12, bottom: 8, left: 12 });
  assert.deepEqual(insets.margin, { top: 4, right: 0, bottom: 6, left: 0 });
  assert.equal(computedStyleCalls, 2);

  surface.dispose();
});

test('HtmlPatchSurface preserves off-screen content-visibility:auto frame bounds without querying skipped descendants and invalidates on updateFrameBounds/addFrame', () => {
  const doc = new MockDocument();
  const host = doc.createElement('div');
  let visibilityChanges = 0;

  const surface = new HtmlPatchSurface(host as unknown as HTMLElement, {
    registry: new RenderEngineRegistry(),
    doc: doc as unknown as Document,
    useShadowDom: false,
    onFrameVisibilityChanged: () => {
      visibilityChanges += 1;
    },
  });

  // Track `contentvisibilityautostatechange` listeners registered on frame wrappers.
  const listenersByEl = new WeakMap<MockElement, Array<(ev: { skipped: boolean }) => void>>();
  const origCreateElement = doc.createElement.bind(doc);
  doc.createElement = (tag: string) => {
    const el = origCreateElement(tag);
    (el as unknown as { addEventListener?: (type: string, fn: (ev: { skipped: boolean }) => void) => void }).addEventListener = (
      type,
      fn,
    ) => {
      if (type === 'contentvisibilityautostatechange') {
        const list = listenersByEl.get(el) ?? [];
        list.push(fn);
        listenersByEl.set(el, list);
      }
    };
    return el;
  };

  surface.renderInitial({
    components: [
      {
        name: 'ScreenA',
        isPublic: true,
        variants: [],
        frame: { x: 0, y: 0, width: 320, height: 640 },
        rootClass: 'a_0',
        root: { kind: 'element', sourceId: 'a-root', tag: 'div', className: 'a_0', children: [] },
      },
      {
        name: 'ScreenB',
        isPublic: true,
        variants: [],
        frame: { x: 5000, y: 0, width: 360, height: 720 },
        rootClass: 'b_0',
        root: {
          kind: 'element',
          sourceId: 'b-root',
          tag: 'div',
          className: 'b_0',
          children: [
            { kind: 'element', sourceId: 'b-child', tag: 'span', className: '', children: [] },
          ],
        },
      },
    ],
    frames: [],
    rules: [],
    keyframes: [],
    css: '',
  });

  const rootEl = surface.getRootElement() as unknown as MockElement;
  const frameWrappers = rootEl.childNodes.filter(
    (n): n is MockElement =>
      n instanceof MockElement && n.getAttribute('data-pc-frame-index') !== null,
  );
  assert.equal(frameWrappers.length, 2);
  assert.equal(frameWrappers[1]!.style.contentVisibility, 'auto');

  // Mark frame 1 skipped (off-screen) via native `contentvisibilityautostatechange`.
  for (const fn of listenersByEl.get(frameWrappers[1]!) ?? []) {
    fn({ skipped: true });
  }
  let skippedChildRectReads = 0;
  const skippedChild = frameWrappers[1]!.querySelectorAll('[data-pc-node-id]')[0]!;
  skippedChild.getBoundingClientRect = () => {
    skippedChildRectReads += 1;
    return { left: 0, top: 0, width: 0, height: 0, right: 0, bottom: 0 };
  };

  // Measure rects: off-screen frame 1 must NOT read descendant DOM rects, yet must preserve exact `@frame` bounds!
  const m1 = surface.measureNodeRects();
  assert.equal(skippedChildRectReads, 0);
  assert.deepEqual(m1.boxes['frame:1'], { x: 5000, y: 0, width: 360, height: 720 });
  assert.equal(surface.getVisibleNodeElements().length, 1);

  // Updating off-screen frame bounds invalidates its cached rect immediately.
  surface.applyPatches([
    { op: 'updateFrameBounds', index: 1, bounds: { x: 6400, y: 120, width: 420, height: 800 } },
  ]);
  const m2 = surface.measureNodeRects();
  assert.equal(skippedChildRectReads, 0);
  assert.deepEqual(m2.boxes['frame:1'], { x: 6400, y: 120, width: 420, height: 800 });

  // Un-skipping frame 1 when scrolled into view notifies `onFrameVisibilityChanged`.
  for (const fn of listenersByEl.get(frameWrappers[1]!) ?? []) {
    fn({ skipped: false });
  }
  assert.equal(visibilityChanges, 1);
  assert.equal(surface.getVisibleNodeElements().length, 3);

  // Switching to Preview mode clears `content-visibility: auto` and resets skipped state cleanly.
  for (const fn of listenersByEl.get(frameWrappers[1]!) ?? []) {
    fn({ skipped: true });
  }
  surface.setRenderMode('preview');
  assert.equal(frameWrappers[1]!.style.contentVisibility, '');
  assert.equal(surface.getVisibleNodeElements().length, 3);

  surface.dispose();
});

test('HtmlPatchSurface packs wide unframed components by measured width (never overlapping at 360px)', async () => {
  const doc = new MockDocument();
  const container = doc.createElement('div');
  const roCallbacks: Array<() => void> = [];
  const prevRO = (globalThis as Record<string, unknown>).ResizeObserver;
  class FakeResizeObserver {
    constructor(cb: () => void) {
      roCallbacks.push(cb);
    }
    observe() {}
    disconnect() {}
  }
  (globalThis as Record<string, unknown>).ResizeObserver = FakeResizeObserver;

  try {
    const surface = new HtmlPatchSurface(container as unknown as HTMLElement, {
      doc: doc as unknown as Document,
      registry: new RenderEngineRegistry(),
      useShadowDom: false,
      renderMode: 'canvas',
    });

    // 1 framed board (x=0..840) + 2 unframed helpers where the first helper is 780px wide!
    surface.renderInitial({
      components: [
        {
          name: 'BoardA',
          isPublic: true,
          variants: [],
          rootClass: 'board_a',
          frame: { x: 0, y: 0, width: 840, height: 620 },
          root: { kind: 'element', sourceId: 'board-a', tag: 'div', className: 'board_a', children: [] },
        },
        {
          name: 'ZenWindow',
          isPublic: false,
          variants: [],
          rootClass: 'zen_win',
          root: { kind: 'element', sourceId: 'zen-win', tag: 'div', className: 'zen_win', children: [] },
        },
        {
          name: 'TopBar',
          isPublic: false,
          variants: [],
          rootClass: 'top_bar',
          root: { kind: 'element', sourceId: 'top-bar', tag: 'div', className: 'top_bar', children: [] },
        },
      ],
      frames: [],
      rules: [],
      keyframes: [],
      css: '',
    });

    const rootEl = surface.getRootElement() as unknown as MockElement;
    const wrappers = rootEl.childNodes.filter(
      (n): n is MockElement =>
        n instanceof MockElement && n.getAttribute('data-pc-frame-index') !== null,
    );
    assert.equal(wrappers.length, 3);
    // Simulate real browser layout width for ZenWindow (780px) & TopBar (320px), then fire ResizeObserver.
    wrappers[1]!.getBoundingClientRect = () => ({ left: 0, top: 0, width: 780, height: 620, right: 780, bottom: 620 });
    wrappers[2]!.getBoundingClientRect = () => ({ left: 0, top: 0, width: 320, height: 48, right: 320, bottom: 48 });
    assert.equal(roCallbacks.length, 1);
    roCallbacks[0]!();
    await Promise.resolve();

    const left1 = Number.parseFloat(wrappers[1]!.style.left);
    const left2 = Number.parseFloat(wrappers[2]!.style.left);
    assert.equal(left1, 888, 'first unframed helper starts 48px right of framed BoardA (840 + 48)');
    assert.equal(left2, 888 + 780 + 48, 'second unframed helper must clear 780px ZenWindow + 48px gap (zero overlap!)');

    surface.dispose();
  } finally {
    (globalThis as Record<string, unknown>).ResizeObserver = prevRO;
  }
});

test('HtmlStageHost handles setViewport pixel-zoom inside Shadow DOM and never emits rectsUpdated on visibility transitions', async () => {
  const doc = new MockDocument();
  const container = doc.createElement('div');
  const listenersByEl = new WeakMap<MockElement, Array<(ev: { skipped: boolean }) => void>>();
  const origCreateElement = doc.createElement.bind(doc);
  doc.createElement = (tag: string) => {
    const el = origCreateElement(tag);
    (el as unknown as { addEventListener?: (type: string, fn: (ev: { skipped: boolean }) => void) => void }).addEventListener = (
      type,
      fn,
    ) => {
      if (type === 'contentvisibilityautostatechange') {
        const list = listenersByEl.get(el) ?? [];
        list.push(fn);
        listenersByEl.set(el, list);
      }
    };
    return el;
  };

  const payload: HtmlCssOutput = {
    components: [
      {
        name: 'FrameA',
        isPublic: true,
        variants: [],
        frame: { x: 0, y: 0, width: 320, height: 640 },
        rootClass: 'a_0',
        root: { kind: 'element', sourceId: 'a-root', tag: 'div', className: 'a_0', children: [] },
      },
      {
        name: 'FrameB',
        isPublic: true,
        variants: [],
        frame: { x: 4000, y: 0, width: 360, height: 720 },
        rootClass: 'b_0',
        root: { kind: 'element', sourceId: 'b-root', tag: 'div', className: 'b_0', children: [] },
      },
    ],
    frames: [],
    rules: [],
    keyframes: [],
    css: '',
  };

  const host = createHtmlStageHost(
    { registry: new RenderEngineRegistry(), initialPayload: payload },
    { useShadowDom: false },
  );

  let rectEmits = 0;
  host.subscribe((fact) => {
    if (fact.kind === 'rectsUpdated') rectEmits += 1;
  });

  host.authoring?.attachSurfaceElement?.('main', container as unknown as HTMLElement);

  await new Promise((r) => setTimeout(r, 25));
  const baselineEmits = rectEmits;

  // Verify `setViewport` owns pixel-zoom attribute inside the target root (works across Shadow DOM too)
  const surfaceRoot =
    container.childNodes.find(
      (n): n is MockElement =>
        n instanceof MockElement && n.getAttribute('data-pc-render-mode') !== null,
    ) ?? null;
  assert.ok(surfaceRoot, 'surface root should be mounted');
  assert.equal(surfaceRoot.getAttribute('data-pc-pixel-zoom'), null);

  host.send({ kind: 'setViewport', zoom: 2 });
  assert.equal(surfaceRoot.getAttribute('data-pc-pixel-zoom'), 'true');

  host.send({ kind: 'setViewport', zoom: 1 });
  assert.equal(surfaceRoot.getAttribute('data-pc-pixel-zoom'), null);

  // Preview mode suppresses pixel-zoom even when zoom >= 1.5
  host.send({ kind: 'setViewport', zoom: 3 });
  assert.equal(surfaceRoot.getAttribute('data-pc-pixel-zoom'), 'true');
  host.send({ kind: 'setMode', mode: 'preview' });
  assert.equal(surfaceRoot.getAttribute('data-pc-pixel-zoom'), null);
  host.send({ kind: 'setMode', mode: 'design' });
  assert.equal(surfaceRoot.getAttribute('data-pc-pixel-zoom'), 'true');

  // Verify camera-driven content-visibility transitions do NOT trigger a rectsUpdated storm!
  const frameWrappers = surfaceRoot.childNodes.filter(
    (n): n is MockElement =>
      n instanceof MockElement && n.getAttribute('data-pc-frame-index') !== null,
  );
  assert.equal(frameWrappers.length, 2);
  assert.equal(frameWrappers[0]!.style.containerType, 'inline-size', 'framed wrapper keeps inline-size containment');
  for (const fn of listenersByEl.get(frameWrappers[1]!) ?? []) {
    fn({ skipped: true });
    fn({ skipped: false });
  }
  await new Promise((r) => setTimeout(r, 25));
  assert.equal(rectEmits, baselineEmits, 'visibility transition must not emit rectsUpdated mid-zoom');

  host.dispose();
});

test('HtmlPatchSurface omits container-type: inline-size on unframed artboards so fit-content widths never collapse', () => {
  const doc = new MockDocument();
  const container = doc.createElement('div');
  const surface = new HtmlPatchSurface(container as unknown as HTMLElement, {
    doc: doc as unknown as Document,
    registry: new RenderEngineRegistry(),
    useShadowDom: false,
    renderMode: 'canvas',
  });
  const payload: HtmlCssOutput = {
    components: [
      {
        name: 'Screen1',
        isPublic: true,
        variants: [],
        rootClass: 's1',
        root: { kind: 'element', sourceId: 's1', tag: 'div', className: 's1', children: [] },
      },
      {
        name: 'Screen2',
        isPublic: true,
        variants: [],
        rootClass: 's2',
        root: { kind: 'element', sourceId: 's2', tag: 'div', className: 's2', children: [] },
      },
    ],
    frames: [],
    rules: [],
    keyframes: [],
  };
  surface.renderInitial(payload);
  const surfaceRoot = container.childNodes.find(
    (n): n is MockElement => n instanceof MockElement && n.tagName === 'DIV',
  )!;
  const wrappers = surfaceRoot.childNodes.filter(
    (n): n is MockElement =>
      n instanceof MockElement && n.getAttribute('data-pc-frame-index') !== null,
  );
  assert.equal(wrappers.length, 2);
  assert.equal(wrappers[0]!.style.containerType, '', 'unframed wrapper must not apply inline-size containment');
  assert.equal(wrappers[1]!.style.containerType, '', 'unframed wrapper must not apply inline-size containment');
  assert.equal(wrappers[0]!.style.flexShrink, '0');
  surface.dispose();
});
