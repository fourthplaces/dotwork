import test from 'node:test';
import assert from 'node:assert/strict';
import { RenderEngineRegistry } from '@dotwork/stage-protocol';
import {
  HtmlPatchSurface,
  formatCssRuleText,
  type HtmlCssOutput,
  type HtmlCssRule,
  type HtmlNode,
  type HtmlPatch,
} from '../src/index.ts';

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
    if (this.nodeType === 8) return this._text;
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

  get className(): string {
    return this.attrs.get('class') ?? '';
  }

  set className(v: string) {
    this.attrs.set('class', v);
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

  querySelectorAll(sel: string): MockElement[] {
    const out: MockElement[] = [];
    const walk = (n: MockNode) => {
      if (n instanceof MockElement) {
        if (sel === '[data-pc-node-id]' && n.attrs.has('data-pc-node-id')) {
          out.push(n);
        }
        for (const ch of n.childNodes) walk(ch);
      }
    };
    walk(this);
    return out;
  }

  querySelector(sel: string): MockElement | null {
    return this.querySelectorAll(sel)[0] ?? null;
  }
}

class MockDocument {
  head = new MockElement('head', this);
  createElement(tag: string): MockElement {
    return new MockElement(tag, this);
  }
  createTextNode(text: string): MockNode {
    return new MockNode(3, text);
  }
  createComment(text: string): MockNode {
    return new MockNode(8, text);
  }
}

function serializeDom(node: MockNode): unknown {
  if (node.nodeType === 3) {
    return { kind: 'text', value: node.textContent };
  }
  if (node.nodeType === 8) {
    return { kind: 'comment', value: node.textContent };
  }
  const el = node as MockElement;
  const attrs = Object.fromEntries(Array.from(el.attrs.entries()).sort(([a], [b]) => a.localeCompare(b)));
  return {
    kind: 'el',
    tag: el.tagName,
    attrs,
    text: el.childNodes.length === 0 ? el.textContent : undefined,
    children: el.childNodes.map(serializeDom),
  };
}

function makeRng(seed: number) {
  let x = BigInt(seed || 1);
  return {
    next(max: number): number {
      x ^= (x << 13n) & 0xffffffffffffffffn;
      x ^= x >> 7n;
      x ^= (x << 17n) & 0xffffffffffffffffn;
      return max <= 0 ? 0 : Number(x % BigInt(max));
    },
  };
}

/** Reference VDOM differ mirroring `paperclip-html/src/diff.rs` for TS-side fuzz verification. */
function diffTree(
  frame: number,
  path: number[],
  prev: HtmlNode,
  next: HtmlNode,
  patches: HtmlPatch[],
): void {
  if (
    prev.kind === 'element' &&
    next.kind === 'element' &&
    prev.tag === next.tag &&
    prev.sourceId === next.sourceId &&
    prev.virtId === next.virtId &&
    (prev.name ?? null) === (next.name ?? null)
  ) {
    if (prev.className !== next.className) {
      patches.push({ op: 'setClass', frame, path: [...path], className: next.className });
    }
    const pa = prev.attrs ?? {};
    const na = next.attrs ?? {};
    for (const k of Object.keys(pa)) {
      if (!(k in na)) patches.push({ op: 'setAttr', frame, path: [...path], name: k, value: null });
    }
    for (const [k, v] of Object.entries(na)) {
      if (pa[k] !== v) patches.push({ op: 'setAttr', frame, path: [...path], name: k, value: v });
    }
    const pch = prev.children ?? [];
    const nch = next.children ?? [];
    const shared = Math.min(pch.length, nch.length);
    for (let i = 0; i < shared; i++) {
      diffTree(frame, [...path, i], pch[i]!, nch[i]!, patches);
    }
    if (nch.length > pch.length) {
      for (let i = pch.length; i < nch.length; i++) {
        patches.push({ op: 'insertChild', frame, parentPath: [...path], index: i, node: nch[i]! });
      }
    } else if (pch.length > nch.length) {
      for (let i = pch.length - 1; i >= nch.length; i--) {
        patches.push({ op: 'removeChild', frame, parentPath: [...path], index: i });
      }
    }
    return;
  }
  if (
    prev.kind === 'text' &&
    next.kind === 'text' &&
    prev.sourceId === next.sourceId &&
    prev.virtId === next.virtId &&
    Boolean(prev.className) === Boolean(next.className)
  ) {
    if (prev.value !== next.value) {
      patches.push({ op: 'setText', frame, path: [...path], value: next.value });
    }
    if ((prev.className ?? '') !== (next.className ?? '')) {
      patches.push({ op: 'setClass', frame, path: [...path], className: next.className ?? '' });
    }
    return;
  }
  patches.push({ op: 'replaceNode', frame, path: [...path], node: next });
}

function diffOutputs(prev: HtmlCssOutput, next: HtmlCssOutput): HtmlPatch[] {
  const patches: HtmlPatch[] = [];
  const prevFrames = prev.frames;
  const nextFrames = next.frames;
  const shared = Math.min(prevFrames.length, nextFrames.length);
  for (let i = 0; i < shared; i++) {
    if (JSON.stringify(prevFrames[i]![0]) !== JSON.stringify(nextFrames[i]![0])) {
      patches.push({ op: 'updateFrameBounds', index: i, bounds: nextFrames[i]![0] });
    }
    diffTree(i, [], prevFrames[i]![1], nextFrames[i]![1], patches);
  }
  if (nextFrames.length > prevFrames.length) {
    for (let i = prevFrames.length; i < nextFrames.length; i++) {
      patches.push({
        op: 'addFrame',
        index: i,
        bounds: nextFrames[i]![0],
        node: nextFrames[i]![1],
      });
    }
  } else if (prevFrames.length > nextFrames.length) {
    for (let i = prevFrames.length - 1; i >= nextFrames.length; i--) {
      patches.push({ op: 'removeFrame', index: i });
    }
  }
  return patches;
}

function randomNode(rng: ReturnType<typeof makeRng>, depth: number, idPrefix: string): HtmlNode {
  const tags = ['div', 'button', 'span', 'section', 'p'];
  const labels = ['Inspect Tokens', 'Get Started', 'Blue', 'Updated', '', 'Long label 123'];
  if (depth >= 2 || rng.next(3) === 0) {
    const styled = rng.next(2) === 0;
    return {
      kind: 'text',
      sourceId: `${idPrefix}-t`,
      virtId: `${idPrefix}-vt`,
      value: labels[rng.next(labels.length)]!,
      className: styled ? `t-${rng.next(4)}` : undefined,
    };
  }
  const nKids = rng.next(5);
  const children: HtmlNode[] = [];
  for (let i = 0; i < nKids; i++) {
    children.push(randomNode(rng, depth + 1, `${idPrefix}-${i}`));
  }
  const attrs: Record<string, string> = {};
  if (rng.next(2) === 0) attrs['title'] = `tip-${rng.next(5)}`;
  if (rng.next(3) === 0) attrs['role'] = 'button';
  return {
    kind: 'element',
    sourceId: `${idPrefix}-e-${rng.next(2)}`,
    virtId: `${idPrefix}-ve-${rng.next(2)}`,
    tag: tags[rng.next(tags.length)]!,
    name: rng.next(2) === 0 ? `node_${rng.next(4)}` : undefined,
    className: `c-${rng.next(5)}`,
    attrs,
    children,
  };
}

function randomOutput(rng: ReturnType<typeof makeRng>): HtmlCssOutput {
  const nFrames = 1 + rng.next(3);
  const frames: HtmlCssOutput['frames'] = [];
  for (let f = 0; f < nFrames; f++) {
    const bounds =
      rng.next(2) === 0
        ? { x: 40 + f * 300, y: 40, width: 320 + rng.next(200), height: 200 + rng.next(200) }
        : null;
    frames.push([bounds, randomNode(rng, 0, `f${f}`)]);
  }
  return {
    components: [],
    frames,
    rules: [
      {
        selector: ':root',
        declarations: [['--dw-accent', rng.next(2) === 0 ? '#3b82f6' : '#818cf8']],
      },
      {
        selector: '.c-0',
        declarations: [['color', 'var(--dw-accent)']],
      },
    ],
    keyframes: [],
    css: '',
  };
}

test('HtmlPatchSurface fuzz: 200 chained VDOM patch steps match fresh renderInitial node-for-node', () => {
  const rng = makeRng(0x1337c0de);
  const doc = new MockDocument();
  const container = doc.createElement('div');
  const surface = new HtmlPatchSurface(container as unknown as HTMLElement, {
    registry: new RenderEngineRegistry(),
    doc: doc as unknown as Document,
    useShadowDom: false,
  });

  let prev = randomOutput(rng);
  surface.renderInitial(prev);

  for (let step = 0; step < 200; step++) {
    const next = randomOutput(rng);
    const patches = diffOutputs(prev, next);
    surface.applyPatches(patches);

    const freshDoc = new MockDocument();
    const freshContainer = freshDoc.createElement('div');
    const freshSurface = new HtmlPatchSurface(freshContainer as unknown as HTMLElement, {
      registry: new RenderEngineRegistry(),
      doc: freshDoc as unknown as Document,
      useShadowDom: false,
    });
    freshSurface.renderInitial(next);

    const patchedRoot = container.childNodes[container.childNodes.length - 1]!;
    const freshRoot = freshContainer.childNodes[freshContainer.childNodes.length - 1]!;
    assert.deepEqual(
      serializeDom(patchedRoot),
      serializeDom(freshRoot),
      `DOM diverged at fuzz step ${step} (patches=${JSON.stringify(patches)})`,
    );
    prev = next;
  }
});

test('formatCssRuleText preserves @layer, @starting-style, and @position-try in parity with Rust format_css_rule', () => {
  const startingRule = {
    selector: '.btn',
    declarations: [['opacity', '0']] as Array<[string, string]>,
    startingStyle: true,
  } as HtmlCssRule & { startingStyle?: boolean; layer?: string; positionTry?: string };

  assert.equal(
    formatCssRuleText(startingRule),
    '@starting-style { .btn { opacity: 0; } }',
  );

  const layeredRule = {
    selector: '.card',
    declarations: [['color', '#3b82f6']] as Array<[string, string]>,
    layer: 'components',
  } as HtmlCssRule & { layer?: string };

  assert.equal(
    formatCssRuleText(layeredRule),
    '@layer components { .card { color: #3b82f6; } }',
  );

  const posTryRule = {
    selector: '',
    declarations: [['inset-area', 'bottom']] as Array<[string, string]>,
    positionTry: '--flip-bottom',
  } as HtmlCssRule & { positionTry?: string };

  assert.equal(
    formatCssRuleText(posTryRule),
    '@position-try --flip-bottom { inset-area: bottom; }',
  );
});
