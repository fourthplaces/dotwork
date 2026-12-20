import assert from 'node:assert/strict';
import test from 'node:test';
import type { CanvasMinimapFrame, StageFrameHeader } from '../src/models.ts';
import { createCanvasMinimapWidget } from '../src/widgets/canvasMinimap.ts';
import { createStageViewportWidget } from '../src/widgets/stageViewport.ts';

class FakeStyle implements Record<string, string> {
  [key: string]: string;
}

class FakeElement {
  readonly tagName: string;
  readonly style = new FakeStyle();
  readonly attrs = new Map<string, string>();
  readonly listeners = new Map<string, Array<(ev: unknown) => void>>();
  readonly children: FakeElement[] = [];
  parentNode: FakeElement | null = null;
  textContent = '';
  className = '';
  value = '';

  constructor(tag: string) {
    this.tagName = tag.toUpperCase();
  }

  get firstElementChild(): FakeElement | null {
    return this.children[0] ?? null;
  }

  get firstChild(): FakeElement | null {
    return this.children[0] ?? null;
  }

  get nextSibling(): FakeElement | null {
    if (!this.parentNode) return null;
    const idx = this.parentNode.children.indexOf(this);
    return idx >= 0 ? (this.parentNode.children[idx + 1] ?? null) : null;
  }

  get childNodes(): FakeElement[] {
    return this.children;
  }

  cloneNode(deep = false): FakeElement {
    const copy = new FakeElement(this.tagName.toLowerCase());
    copy.className = this.className;
    copy.textContent = this.textContent;
    for (const [k, v] of this.attrs) copy.attrs.set(k, v);
    if (deep) {
      for (const c of this.children) copy.appendChild(c.cloneNode(true));
    }
    return copy;
  }

  readonly content = {
    firstChild: null as FakeElement | null,
  };

  set innerHTML(html: string) {
    const stack: FakeElement[] = [];
    let rootNode: FakeElement | null = null;
    for (const m of html.matchAll(/<\/?([a-zA-Z0-9-]+)([^>]*)>/g)) {
      const full = m[0];
      const tag = m[1]!;
      const rest = m[2] ?? '';
      if (full.startsWith('</')) {
        stack.pop();
        continue;
      }
      const node = new FakeElement(tag);
      for (const am of rest.matchAll(/([a-zA-Z0-9_-]+)="([^"]*)"/g)) {
        node.setAttribute(am[1]!, am[2]!);
      }
      if (stack.length > 0) stack[stack.length - 1]!.appendChild(node);
      else if (!rootNode) rootNode = node;
      if (!full.endsWith('/>')) stack.push(node);
    }
    this.content.firstChild = rootNode;
  }

  setAttribute(k: string, v: string) {
    this.attrs.set(k, v);
    if (k === 'class') this.className = v;
  }

  getAttribute(k: string): string | null {
    return this.attrs.get(k) ?? null;
  }

  appendChild(child: FakeElement | FakeFragment): FakeElement | FakeFragment {
    if (child instanceof FakeFragment) {
      for (const c of child.children) {
        c.parentNode = this;
        this.children.push(c);
      }
      child.children.length = 0;
      return child;
    }
    if (child.parentNode) child.remove();
    child.parentNode = this;
    this.children.push(child);
    return child;
  }

  append(...nodes: Array<FakeElement | FakeFragment>) {
    for (const n of nodes) this.appendChild(n);
  }

  replaceChildren(...nodes: Array<FakeElement | FakeFragment>) {
    for (const c of this.children) c.parentNode = null;
    this.children.length = 0;
    for (const n of nodes) this.appendChild(n);
  }

  remove() {
    if (!this.parentNode) return;
    const idx = this.parentNode.children.indexOf(this);
    if (idx >= 0) this.parentNode.children.splice(idx, 1);
    this.parentNode = null;
  }

  addEventListener(type: string, fn: (ev: unknown) => void) {
    const list = this.listeners.get(type) ?? [];
    list.push(fn);
    this.listeners.set(type, list);
  }

  removeEventListener(type: string, fn: (ev: unknown) => void) {
    const list = this.listeners.get(type);
    if (!list) return;
    const idx = list.indexOf(fn);
    if (idx >= 0) list.splice(idx, 1);
  }

  getBoundingClientRect() {
    return { left: 0, top: 0, width: 1280, height: 800, right: 1280, bottom: 800 };
  }
}

class FakeFragment {
  readonly children: FakeElement[] = [];
  appendChild(child: FakeElement) {
    this.children.push(child);
    return child;
  }
}

function installFakeDom() {
  const prevDoc = (globalThis as Record<string, unknown>).document;
  const prevRaf = (globalThis as Record<string, unknown>).requestAnimationFrame;
  const prevCaf = (globalThis as Record<string, unknown>).cancelAnimationFrame;

  let createdElements = 0;
  const fakeDoc = {
    activeElement: null as FakeElement | null,
    createElement(tag: string) {
      createdElements += 1;
      return new FakeElement(tag);
    },
    createElementNS(_ns: string, tag: string) {
      createdElements += 1;
      return new FakeElement(tag);
    },
    createDocumentFragment() {
      return new FakeFragment();
    },
  };

  (globalThis as Record<string, unknown>).document = fakeDoc;
  (globalThis as Record<string, unknown>).requestAnimationFrame = () => 1;
  (globalThis as Record<string, unknown>).cancelAnimationFrame = () => {};

  return {
    getCreatedCount: () => createdElements,
    resetCreatedCount: () => {
      createdElements = 0;
    },
    restore() {
      if (prevDoc === undefined) delete (globalThis as Record<string, unknown>).document;
      else (globalThis as Record<string, unknown>).document = prevDoc;
      if (prevRaf === undefined) delete (globalThis as Record<string, unknown>).requestAnimationFrame;
      else (globalThis as Record<string, unknown>).requestAnimationFrame = prevRaf;
      if (prevCaf === undefined) delete (globalThis as Record<string, unknown>).cancelAnimationFrame;
      else (globalThis as Record<string, unknown>).cancelAnimationFrame = prevCaf;
    },
  };
}

function buildGridFrames(count: number): {
  headers: StageFrameHeader[];
  minimapFrames: CanvasMinimapFrame[];
} {
  const cols = 25;
  const headers: StageFrameHeader[] = [];
  const minimapFrames: CanvasMinimapFrame[] = [];
  for (let i = 0; i < count; i += 1) {
    const col = i % cols;
    const row = Math.floor(i / cols);
    const box = { x: col * 420, y: row * 320, width: 360, height: 260 };
    headers.push({
      id: `frame:${i}`,
      label: `Artboard_${i}`,
      box,
      selected: i === 0,
    });
    minimapFrames.push({
      id: `frame:${i}`,
      label: `Artboard_${i}`,
      box,
      selected: i === 0,
    });
  }
  return { headers, minimapFrames };
}

test('createCanvasMinimapWidget handles 500 canvases across 200 pan/zoom frames with zero SVG frame rebuilds', () => {
  const dom = installFakeDom();
  try {
    const { minimapFrames } = buildGridFrames(500);
    const widget = createCanvasMinimapWidget({
      frames: minimapFrames,
      transform: { x: 0, y: 0, z: 0.5 },
      stageSize: { width: 1280, height: 800 },
      leftInset: 280,
      rightInset: 300,
      variant: 'panel',
      width: 300,
      height: 116,
      onNavigate: () => {},
    });

    const svg = (widget.root as unknown as FakeElement).children[0]!;
    const framesGroup = svg.children[0]!;
    const vpRect = svg.children[1]!;
    assert.equal(framesGroup.children.length, 500);
    const firstFrameRect = framesGroup.children[0];

    dom.resetCreatedCount();
    const t0 = performance.now();
    for (let i = 0; i < 200; i += 1) {
      widget.update({
        frames: minimapFrames,
        transform: { x: -i * 25, y: -i * 15, z: 0.25 + (i % 20) * 0.05 },
        stageSize: { width: 1280, height: 800 },
        leftInset: 280,
        rightInset: 300,
        variant: 'panel',
        width: 300,
        height: 116,
        onNavigate: () => {},
      });
    }
    const elapsedMs = performance.now() - t0;

    assert.equal(dom.getCreatedCount(), 0, 'pan/zoom must allocate 0 new SVG nodes');
    assert.equal(framesGroup.children[0], firstFrameRect, 'frame rects must persist across pan/zoom');
    assert.ok(Number.isFinite(Number(vpRect.getAttribute('x'))));
    assert.ok(elapsedMs < 50, `200 minimap pan/zoom frames with 500 canvases took ${elapsedMs.toFixed(2)}ms`);

    widget.destroy();
  } finally {
    dom.restore();
  }
});

test('createStageViewportWidget culls, pools, and clamps 500 canvas headers across 120 pan/zoom frames', () => {
  const dom = installFakeDom();
  try {
    const { headers } = buildGridFrames(500);
    const baseTools = {
      transform: { x: 0, y: 0, z: 1 },
      stageSize: { width: 1280, height: 800 },
      selected: null,
      highlighted: null,
      frameHeaders: headers,
      pins: [],
      onCanvasClick: () => {},
      onPinClick: () => {},
      onDraftSubmit: () => {},
      onDraftCancel: () => {},
    };

    const widget = createStageViewportWidget({
      transform: { x: 0, y: 0, z: 1 },
      tools: baseTools,
    });

    const toolsLayer = (widget.root as unknown as FakeElement).children[2]!;
    const frameHeadersHost = toolsLayer.children[2]!;
    const initialPooled = frameHeadersHost.children.length;
    assert.ok(
      initialPooled > 0 && initialPooled < 40,
      `expected viewport culling at 1x zoom (got ${initialPooled} header nodes for 500 canvases)`,
    );
    const frame0Btn = frameHeadersHost.children[0]!;

    // Small pan keeping frame:0 visible must reuse the exact same <button> with 0 DOM churn
    dom.resetCreatedCount();
    for (let i = 1; i <= 15; i += 1) {
      const tr = { x: -i * 4, y: -i * 2, z: 1 };
      widget.update({
        transform: tr,
        tools: { ...baseTools, transform: tr },
      });
    }
    assert.equal(dom.getCreatedCount(), 0, 'small pan inside viewport must allocate 0 DOM elements');
    assert.equal(frameHeadersHost.children[0], frame0Btn, 'visible frame header button must stay pooled');

    // Zoomed-out at 0.33x: header maxWidth must clamp to artboard screen width (360 * 0.33 = 118px)
    const tr33 = { x: 0, y: 0, z: 0.33 };
    widget.update({
      transform: tr33,
      tools: { ...baseTools, transform: tr33 },
    });
    assert.equal(frame0Btn.style.maxWidth, '118px');

    // Extreme zoom-out (0.05x -> 18px wide): selected frame:0 stays visible, unselected tiny headers hide
    const tr05 = { x: 0, y: 0, z: 0.05 };
    widget.update({
      transform: tr05,
      tools: { ...baseTools, transform: tr05 },
    });
    assert.notEqual(frame0Btn.style.display, 'none');
    const visibleAt05 = frameHeadersHost.children.filter((c) => c.style.display !== 'none');
    assert.equal(visibleAt05.length, 1, 'only selected header stays visible when artboards are <28px wide');

    // 120-frame sweep across 500 canvases
    const t0 = performance.now();
    for (let i = 0; i < 120; i += 1) {
      const z = 0.25 + (i % 12) * 0.08;
      const tr = { x: -(i % 20) * 180, y: -Math.floor(i / 20) * 160, z };
      widget.update({
        transform: tr,
        tools: { ...baseTools, transform: tr },
      });
    }
    const elapsedMs = performance.now() - t0;
    assert.ok(elapsedMs < 120, `120 stage pan/zoom frames with 500 canvases took ${elapsedMs.toFixed(2)}ms`);

    widget.destroy();
  } finally {
    dom.restore();
  }
});

test('createStageViewportWidget spatially culls 2,000 canvas headers within 120Hz camera-pan budget', () => {
  const dom = installFakeDom();
  try {
    const { headers } = buildGridFrames(2000);
    const baseTools = {
      transform: { x: 0, y: 0, z: 1 },
      stageSize: { width: 1280, height: 800 },
      selected: null,
      highlighted: null,
      frameHeaders: headers,
      pins: [],
      onCanvasClick: () => {},
      onPinClick: () => {},
      onDraftSubmit: () => {},
      onDraftCancel: () => {},
    };

    const widget = createStageViewportWidget({
      transform: { x: 0, y: 0, z: 1 },
      tools: baseTools,
    });

    const toolsLayer = (widget.root as unknown as FakeElement).children[2]!;
    const frameHeadersHost = toolsLayer.children[2]!;
    assert.ok(
      frameHeadersHost.children.length > 0 && frameHeadersHost.children.length < 40,
      `expected < 40 pooled headers initially for 2,000 canvases, got ${frameHeadersHost.children.length}`,
    );

    // Warm up and measure 120 pan frames at 1x zoom across 2,000 canvases
    const times: number[] = [];
    for (let i = 0; i < 140; i += 1) {
      const tr = { x: -(i % 35) * 260, y: -Math.floor(i / 35) * 320, z: 1 };
      const t0 = performance.now();
      widget.update({
        transform: tr,
        tools: { ...baseTools, transform: tr },
      });
      const dt = performance.now() - t0;
      if (i >= 20) times.push(dt);
    }
    times.sort((a, b) => a - b);
    const p95 = times[Math.floor(times.length * 0.95)]!;
    assert.ok(p95 < 1.0, `2,000-canvas camera pan p95 must stay < 1.0ms (120Hz headroom), got ${p95.toFixed(3)}ms`);

    // Extreme zoom-out fast path (0.04x -> 14.4px wide): only selected frame:0 remains visible
    const tr04 = { x: 0, y: 0, z: 0.04 };
    const tZoom0 = performance.now();
    for (let i = 0; i < 50; i += 1) {
      widget.update({
        transform: { ...tr04, x: -i * 2 },
        tools: { ...baseTools, transform: { ...tr04, x: -i * 2 } },
      });
    }
    const zoomElapsed = performance.now() - tZoom0;
    const visibleAt04 = frameHeadersHost.children.filter((c) => c.style.display !== 'none');
    assert.equal(visibleAt04.length, 1, 'extreme zoom-out over 2,000 boards must show only selected header');
    assert.ok(zoomElapsed < 25, `50 extreme-zoom-out frames over 2,000 boards took ${zoomElapsed.toFixed(2)}ms`);

    widget.destroy();
    assert.equal(frameHeadersHost.children.length, 0, 'destroy must remove all pooled header nodes');
  } finally {
    dom.restore();
  }
});
