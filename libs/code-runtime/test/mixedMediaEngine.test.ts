import test from 'node:test';
import assert from 'node:assert/strict';

import {
  RenderEngineRegistry,
  type RenderEngineHostContext,
} from '@dotwork/stage-protocol';
import {
  defineShaderEngine,
  defineWebEngine,
  ensureWrapperLayers,
  mountCustomEngineSurface,
  parseCssColorRgba,
  parseGlslErrorLocation,
  ShaderCompileError,
  SharedWebGl2Pool,
  type SnapshotCapableHost,
} from '../src/index.ts';

function fakeHostCtx(): RenderEngineHostContext {
  return { registry: new RenderEngineRegistry() };
}

interface FakeGlCounts {
  contextsCreated: number;
  programsLinked: number;
  drawCalls: number;
  deletedPrograms: number;
}

function createFakeWebGl2Context(
  counts: FakeGlCounts,
  opts?: { failFragmentLog?: string },
): WebGL2RenderingContext {
  let nextId = 1;
  const shaderTypes = new Map<unknown, number>();
  const shaderSources = new Map<unknown, string>();
  return {
    VERTEX_SHADER: 0x8b31,
    FRAGMENT_SHADER: 0x8b30,
    COMPILE_STATUS: 0x8b81,
    LINK_STATUS: 0x8b82,
    SCISSOR_TEST: 0x0c11,
    COLOR_BUFFER_BIT: 0x4000,
    DEPTH_BUFFER_BIT: 0x0100,
    createShader(type: number) {
      const s = { id: nextId++ };
      shaderTypes.set(s, type);
      return s;
    },
    shaderSource(shader: unknown, src: string) {
      shaderSources.set(shader, src);
    },
    compileShader() {},
    getShaderParameter(shader: unknown) {
      if (opts?.failFragmentLog && shaderTypes.get(shader) === 0x8b30) return false;
      return true;
    },
    getShaderInfoLog() {
      return opts?.failFragmentLog ?? '';
    },
    deleteShader() {},
    createProgram() {
      return { id: nextId++ };
    },
    attachShader() {},
    linkProgram() {
      counts.programsLinked += 1;
    },
    getProgramParameter() {
      return true;
    },
    getProgramInfoLog() {
      return '';
    },
    deleteProgram() {
      counts.deletedPrograms += 1;
    },
    enable() {},
    viewport() {},
    scissor() {},
    clearColor() {},
    clear() {},
    useProgram() {},
    drawArrays() {
      counts.drawCalls += 1;
    },
    getExtension(name: string) {
      if (name === 'WEBGL_lose_context') {
        return { loseContext() {} };
      }
      return null;
    },
  } as unknown as WebGL2RenderingContext;
}

interface FakeCanvas {
  requestedContexts: string[];
  blits: number;
  width: number;
  height: number;
  clientWidth: number;
  clientHeight: number;
  style: Record<string, string>;
  getBoundingClientRect: () => DOMRect;
  addEventListener: (type: string, fn: EventListenerOrEventListenerObject) => void;
  removeEventListener: (type: string, fn: EventListenerOrEventListenerObject) => void;
  remove: () => void;
  getContext: (kind: string) => unknown;
}

function createFakeCanvas(
  counts: FakeGlCounts,
  opts?: { failFragmentLog?: string },
): FakeCanvas {
  let lockedKind: string | null = null;
  const requestedContexts: string[] = [];
  let blits = 0;
  const listeners = new Map<string, Set<(ev: Event) => void>>();
  const canvas: FakeCanvas = {
    width: 120,
    height: 40,
    clientWidth: 120,
    clientHeight: 40,
    style: {} as unknown as CSSStyleDeclaration & Record<string, string>,
    requestedContexts,
    get blits() {
      return blits;
    },
    set blits(v: number) {
      blits = v;
    },
    getBoundingClientRect: () => ({ left: 0, top: 0, width: 120, height: 40 } as DOMRect),
    addEventListener(type: string, fn: EventListenerOrEventListenerObject) {
      if (!listeners.has(type)) listeners.set(type, new Set());
      listeners.get(type)!.add(fn as (ev: Event) => void);
    },
    removeEventListener(type: string, fn: EventListenerOrEventListenerObject) {
      listeners.get(type)?.delete(fn as (ev: Event) => void);
    },
    remove() {},
    getContext(kind: string) {
      requestedContexts.push(kind);
      // Mirror real HTML5 canvas locking: once '2d' is acquired, 'webgl2'/'webgpu' return null!
      if (lockedKind && lockedKind !== kind) return null;
      lockedKind = kind;
      if (kind === '2d') {
        return {
          clearRect() {},
          drawImage() {
            blits += 1;
          },
          fillRect() {},
        };
      }
      if (kind === 'webgl2') {
        counts.contextsCreated += 1;
        return createFakeWebGl2Context(counts, opts);
      }
      return null;
    },
  };
  return canvas;
}

class FakeElement {
  nodeType = 1;
  tagName: string;
  id = '';
  style: Record<string, string> = {};
  attrs = new Map<string, string>();
  childNodes: FakeElement[] = [];
  parentNode: FakeElement | null = null;
  ownerDocument: FakeDocument;
  clientWidth = 180;
  clientHeight = 48;
  offsetWidth = 180;
  offsetHeight = 48;
  private listeners = new Map<string, Set<(ev: unknown) => void>>();

  constructor(tagName: string, doc: FakeDocument) {
    this.tagName = tagName.toUpperCase();
    this.ownerDocument = doc;
  }

  get children() {
    return this.childNodes;
  }

  get firstChild() {
    return this.childNodes[0] ?? null;
  }

  get nextSibling(): FakeElement | null {
    if (!this.parentNode) return null;
    const idx = this.parentNode.childNodes.indexOf(this);
    return idx >= 0 ? (this.parentNode.childNodes[idx + 1] ?? null) : null;
  }

  get textContent() {
    return this.attrs.get('__text') ?? '';
  }

  set textContent(v: string) {
    this.attrs.set('__text', v);
    if (v === '') this.childNodes = [];
  }

  getAttribute(name: string) {
    return this.attrs.get(name) ?? null;
  }

  setAttribute(name: string, value: string) {
    this.attrs.set(name, value);
  }

  hasAttribute(name: string) {
    return this.attrs.has(name);
  }

  appendChild(child: FakeElement) {
    if (child.parentNode) child.remove();
    child.parentNode = this;
    this.childNodes.push(child);
    return child;
  }

  insertBefore(child: FakeElement, ref: FakeElement | null) {
    if (child.parentNode) child.remove();
    child.parentNode = this;
    if (!ref) {
      this.childNodes.push(child);
      return child;
    }
    const idx = this.childNodes.indexOf(ref);
    if (idx < 0) this.childNodes.push(child);
    else this.childNodes.splice(idx, 0, child);
    return child;
  }

  remove() {
    if (!this.parentNode) return;
    const idx = this.parentNode.childNodes.indexOf(this);
    if (idx >= 0) this.parentNode.childNodes.splice(idx, 1);
    this.parentNode = null;
  }

  getBoundingClientRect() {
    return { left: 10, top: 20, width: this.clientWidth, height: this.clientHeight };
  }

  querySelector() {
    return null;
  }

  querySelectorAll() {
    return [];
  }

  addEventListener(type: string, fn: (ev: unknown) => void, opts?: { signal?: AbortSignal }) {
    if (!this.listeners.has(type)) this.listeners.set(type, new Set());
    this.listeners.get(type)!.add(fn);
    opts?.signal?.addEventListener('abort', () => {
      this.listeners.get(type)?.delete(fn);
    });
  }

  removeEventListener(type: string, fn: (ev: unknown) => void) {
    this.listeners.get(type)?.delete(fn);
  }

  dispatch(type: string, ev: Record<string, unknown>) {
    for (const fn of this.listeners.get(type) ?? []) {
      fn(ev);
    }
  }

  listenerCount(type: string): number {
    return this.listeners.get(type)?.size ?? 0;
  }
}

class FakeDocument {
  activeElement: FakeElement | null = null;
  private counts: FakeGlCounts;
  constructor(counts: FakeGlCounts) {
    this.counts = counts;
  }
  createElement(tag: string): FakeElement {
    if (tag.toLowerCase() === 'canvas') {
      const el = new FakeElement('canvas', this) as unknown as FakeElement & FakeCanvas;
      const fake = createFakeCanvas(this.counts);
      Object.assign(el, {
        width: fake.width,
        height: fake.height,
        requestedContexts: fake.requestedContexts,
        getContext: fake.getContext.bind(fake),
      });
      return el;
    }
    return new FakeElement(tag, this);
  }
}

test('defineWebEngine(surface: webgl2, sharedPool: false) never locks canvas with getContext("2d")', () => {
  const counts: FakeGlCounts = { contextsCreated: 0, programsLinked: 0, drawCalls: 0, deletedPrograms: 0 };
  const canvas = createFakeCanvas(counts);
  let sawGl = false;
  let sawCtx2d: unknown = 'unset';

  const plugin = defineWebEngine({
    targetId: 'custom/dedicated-gl',
    surface: 'webgl2',
    sharedPool: false,
    animate: false,
    render({ gl, ctx2d, compileProgram }) {
      sawGl = Boolean(gl);
      sawCtx2d = ctx2d;
      if (gl) {
        const prog = compileProgram('void main(){}', 'void main(){}');
        gl.useProgram(prog);
        gl.drawArrays(4, 0, 3);
      }
    },
  });

  const host = plugin.createHost(fakeHostCtx());
  host.authoring?.attachCanvasElement?.('main', canvas as unknown as HTMLCanvasElement);

  assert.equal(sawGl, true);
  assert.equal(sawCtx2d, null);
  assert.deepEqual(canvas.requestedContexts, ['webgl2']);
  assert.equal(counts.contextsCreated, 1);
  assert.equal(counts.programsLinked, 1);
  assert.equal(counts.drawCalls, 1);
  host.dispose();
  assert.equal(counts.deletedPrograms, 1);
});

test('25 live WebGL2 wrapper instances share 1 single WebGL2 context and 1 cached shader program', () => {
  const counts: FakeGlCounts = { contextsCreated: 0, programsLinked: 0, drawCalls: 0, deletedPrograms: 0 };
  const pool = new SharedWebGl2Pool({
    createCanvas: () => createFakeCanvas(counts) as unknown as HTMLCanvasElement,
  });

  const plugin = defineWebEngine({
    targetId: 'custom/liquid-glass',
    surface: 'webgl2',
    sharedPool: true,
    webglPool: pool,
    animate: false,
    render({ gl, compileProgram }) {
      if (!gl) return;
      const prog = compileProgram(
        '#version 300 es\nvoid main(){ gl_Position = vec4(0.0); }',
        '#version 300 es\nprecision mediump float; out vec4 o; void main(){ o = vec4(1.0); }',
        'liquid-v1',
      );
      gl.useProgram(prog);
      gl.drawArrays(4, 0, 3);
    },
  });

  assert.equal(plugin.capabilities.supportsMultiSurface, true);

  const hosts: SnapshotCapableHost[] = [];
  for (let i = 0; i < 25; i += 1) {
    const host = plugin.createHost(fakeHostCtx()) as SnapshotCapableHost;
    const targetCanvas = createFakeCanvas(counts);
    host.authoring?.attachCanvasElement?.(`btn-${i}`, targetCanvas as unknown as HTMLCanvasElement);
    assert.equal(targetCanvas.blits, 1);
    assert.deepEqual(targetCanvas.requestedContexts, ['2d']);
    hosts.push(host);
  }

  const stats = pool.getStats();
  assert.equal(stats.activeContextCount, 1);
  assert.equal(stats.cachedPrograms, 1);
  assert.equal(stats.blitCount, 25);
  assert.equal(counts.contextsCreated, 1);
  assert.equal(counts.programsLinked, 1);
  assert.equal(counts.drawCalls, 25);

  for (const h of hosts) h.dispose();
  pool.dispose();
  assert.equal(pool.getStats().activeContextCount, 0);
});

test('ShaderCompileError parses exact GLSL line number and source snippet', () => {
  const src = [
    '#version 300 es',
    'precision mediump float;',
    'out vec4 fragColor;',
    'void main() {',
    '  fragColor = vec4(undeclaredVar, 1.0);',
    '}',
  ].join('\n');
  const loc = parseGlslErrorLocation("ERROR: 0:5: 'undeclaredVar' : undeclared identifier", src);
  assert.equal(loc.line, 5);
  assert.equal(loc.sourceLine, '  fragColor = vec4(undeclaredVar, 1.0);');

  const counts: FakeGlCounts = { contextsCreated: 0, programsLinked: 0, drawCalls: 0, deletedPrograms: 0 };
  const pool = new SharedWebGl2Pool({
    createCanvas: () =>
      createFakeCanvas(counts, {
        failFragmentLog: "ERROR: 0:5: 'undeclaredVar' : undeclared identifier",
      }) as unknown as HTMLCanvasElement,
  });

  assert.throws(
    () => pool.getOrCreateProgram('void main(){}', src),
    (err: unknown) => {
      assert.ok(err instanceof ShaderCompileError);
      assert.equal(err.stage, 'fragment');
      assert.equal(err.line, 5);
      assert.match(err.message, /shader\.fragment\.glsl:5:1/);
      assert.match(err.message, /undeclaredVar/);
      return true;
    },
  );
  pool.dispose();
});

test('Wrapper mode preserves real semantic HTML children in 3-layer DOM sandwich & wires frame.ui', () => {
  const counts: FakeGlCounts = { contextsCreated: 0, programsLinked: 0, drawCalls: 0, deletedPrograms: 0 };
  const doc = new FakeDocument(counts);
  const hostEl = doc.createElement('div');
  const buttonEl = doc.createElement('button');
  buttonEl.setAttribute('data-pc-name', 'trigger');
  hostEl.appendChild(buttonEl);

  const layers = ensureWrapperLayers(hostEl as unknown as HTMLElement, 12);
  assert.equal(layers.underlayEl.style.pointerEvents, 'none');
  assert.equal(layers.overlayEl.style.pointerEvents, 'none');
  assert.equal(layers.underlayEl.style.top, '-12px');
  assert.equal(layers.contentEl.childNodes.length, 1);
  assert.equal(layers.contentEl.childNodes[0], buttonEl as unknown as ChildNode);

  const emitted: Array<{ event: string; detail: unknown }> = [];
  const snapshots: Array<{ mode: string; inside: boolean; childCount: number; aborted: boolean }> = [];
  let disposeCount = 0;

  const plugin = defineWebEngine({
    schema: {
      id: 'custom/wrapper-demo',
      runtime: 'web-dom',
      surface: 'dom',
      bleed: 12,
      embedModes: ['wrapper'],
      acceptsChildrenFrom: ['html'],
    },
    animate: false,
    render({ mode, ui, signal, onDispose, underlayEl, contentEl, overlayEl }) {
      assert.ok(underlayEl);
      assert.ok(contentEl);
      assert.ok(overlayEl);
      onDispose(() => {
        disposeCount += 1;
      });
      snapshots.push({
        mode,
        inside: ui.pointer.inside,
        childCount: ui.children.length,
        aborted: signal.aborted,
      });
      if (mode === 'preview' && ui.pointer.inside) {
        ui.emit('ripple', { x: ui.pointer.x });
      }
    },
  });

  assert.equal(plugin.capabilities.supportsChildMounts, true);

  const host = plugin.createHost(fakeHostCtx()) as SnapshotCapableHost;
  host.setSurfaceEventHandler?.((event, detail) => emitted.push({ event, detail }));
  host.authoring?.attachSurfaceElement?.('main', hostEl as unknown as HTMLElement);

  // Real button is still preserved inside Layer 1 (content)!
  assert.equal(layers.contentEl.childNodes[0], buttonEl as unknown as ChildNode);
  // In Design mode, pointer events are ignored so selection/editing never fights shaders.
  hostEl.dispatch('pointermove', { clientX: 60, clientY: 35 });
  assert.equal(snapshots[snapshots.length - 1]?.mode, 'design');
  assert.equal(snapshots[snapshots.length - 1]?.inside, false);
  assert.equal(emitted.length, 0);

  // Switch to Preview mode -> passive pointer tracking + scoped emit() work cleanly.
  host.send({ kind: 'setMode', mode: 'preview' });
  hostEl.dispatch('pointermove', { clientX: 70, clientY: 40 });
  assert.equal(snapshots[snapshots.length - 1]?.inside, true);
  assert.equal(snapshots[snapshots.length - 1]?.childCount, 1);
  assert.equal(emitted.length, 1);
  assert.equal(emitted[0]?.event, 'ripple');
  assert.equal((emitted[0]?.detail as { x: number }).x, 60);

  // applyControl pushes live params cleanly in a single render pass (no double-render).
  host.send({ kind: 'applyControl', control: { kind: 'param', id: 'viscosity', value: 0.7 } });
  assert.equal(emitted.length, 2);

  // Dispose aborts signal, removes passive listeners, runs all onDispose callbacks, and keeps real button!
  host.dispose();
  assert.ok(disposeCount >= 1);
  assert.equal(hostEl.listenerCount('pointermove'), 0);
  assert.equal(layers.contentEl.childNodes[0], buttonEl as unknown as ChildNode);
});

test('SharedWebGl2Pool resets GL state between draws and trims backing buffer after transient spikes', () => {
  let stateResets = 0;
  const offscreen = {
    width: 64,
    height: 64,
    addEventListener() {},
    removeEventListener() {},
    getContext(kind: string) {
      if (kind !== 'webgl2') return null;
      return {
        SCISSOR_TEST: 0x0c11,
        COLOR_BUFFER_BIT: 0x4000,
        DEPTH_BUFFER_BIT: 0x0100,
        DEPTH_TEST: 0x0b71,
        CULL_FACE: 0x0b44,
        STENCIL_TEST: 0x0b90,
        BLEND: 0x0be2,
        FRAMEBUFFER: 0x8d40,
        ARRAY_BUFFER: 0x8892,
        ELEMENT_ARRAY_BUFFER: 0x8893,
        TEXTURE0: 0x84c0,
        bindFramebuffer() {
          stateResets += 1;
        },
        bindVertexArray() {},
        bindBuffer() {},
        disable() {},
        colorMask() {},
        depthMask() {},
        activeTexture() {},
        enable() {},
        viewport() {},
        scissor() {},
        clearColor() {},
        clear() {},
        getExtension() {
          return { loseContext() {} };
        },
      };
    },
  };
  const pool = new SharedWebGl2Pool({
    createCanvas: () => offscreen as unknown as HTMLCanvasElement,
  });
  const target = {
    width: 100,
    height: 40,
    getContext() {
      return { clearRect() {}, drawImage() {} };
    },
  } as unknown as HTMLCanvasElement;

  // 1 huge transient hero draw grows the backing canvas
  pool.renderToCanvas(target, 1600, 900, () => {});
  assert.equal(pool.getStats().backingWidth, 1600);
  assert.equal(pool.getStats().backingHeight, 900);

  // Subsequent 120 small button draws trigger rolling high-water trim
  for (let i = 0; i < 120; i += 1) {
    pool.renderToCanvas(target, 120, 40, () => {});
  }
  assert.ok(stateResets >= 121, 'GL state fence must run before every pooled draw');
  assert.equal(pool.getStats().backingWidth, 120);
  assert.equal(pool.getStats().backingHeight, 64);
  pool.dispose();
});

test('defineShaderEngine auto-binds schema args, colors, child rects, and dual-layer overlayFragment', () => {
  const counts: FakeGlCounts = { contextsCreated: 0, programsLinked: 0, drawCalls: 0, deletedPrograms: 0 };
  const uniformsSet = new Map<string, unknown>();
  const glMock = {
    ...createFakeWebGl2Context(counts),
    getUniformLocation(_prog: unknown, name: string) {
      return { name };
    },
    uniform1f(loc: { name: string }, v: number) {
      uniformsSet.set(loc.name, v);
    },
    uniform1i(loc: { name: string }, v: number) {
      uniformsSet.set(loc.name, v);
    },
    uniform2f(loc: { name: string }, a: number, b: number) {
      uniformsSet.set(loc.name, [a, b]);
    },
    uniform3f(loc: { name: string }, a: number, b: number, c: number) {
      uniformsSet.set(loc.name, [a, b, c]);
    },
    uniform4f(loc: { name: string }, a: number, b: number, c: number, d: number) {
      uniformsSet.set(loc.name, [a, b, c, d]);
    },
  };
  const pool = new SharedWebGl2Pool({
    createCanvas: () =>
      ({
        width: 64,
        height: 64,
        addEventListener() {},
        removeEventListener() {},
        getContext(kind: string) {
          if (kind === 'webgl2') {
            counts.contextsCreated += 1;
            return glMock;
          }
          return null;
        },
      }) as unknown as HTMLCanvasElement,
  });

  const doc = new FakeDocument(counts);
  const hostEl = doc.createElement('div');
  const btn = doc.createElement('button');
  btn.setAttribute('data-pc-name', 'trigger');
  hostEl.appendChild(btn);

  const plugin = defineShaderEngine({
    schema: {
      id: 'custom/dual-shader',
      runtime: 'web-dom',
      surface: 'webgl2',
      bleed: 8,
      embedModes: ['wrapper'],
      acceptsChildrenFrom: ['html'],
      elements: [
        {
          tag: 'Surface',
          args: [
            { name: 'viscosity', type: 'number', default: 0.65 },
            { name: 'accent', type: 'color', default: '#ff0080' },
          ],
        },
      ],
    },
    fragment: '#version 300 es\nprecision highp float; out vec4 o; void main(){ o = vec4(1.0); }',
    overlayFragment: '#version 300 es\nprecision highp float; out vec4 o; void main(){ o = vec4(0.5); }',
    webglPool: pool,
    animate: false,
  });

  const host = plugin.createHost(fakeHostCtx()) as SnapshotCapableHost;
  const order: string[] = [];
  const origRenderToCanvas = pool.renderToCanvas.bind(pool);
  pool.renderToCanvas = (target, w, h, draw) => {
    order.push(`begin:${w}x${h}`);
    const ok = origRenderToCanvas(target, w, h, draw);
    order.push(`end:${w}x${h}`);
    return ok;
  };
  host.authoring?.attachSurfaceElement?.('main', hostEl as unknown as HTMLElement);

  // Both underlay AND overlay canvases are drawn in 1 single WebGL2 context, strictly sequentially
  // (never re-entrantly inside the outer pool draw so overlay clears never corrupt underlay)!
  assert.equal(counts.contextsCreated, 1);
  assert.equal(counts.programsLinked, 2);
  assert.equal(counts.drawCalls, 2);
  assert.equal(order.length, 4);
  assert.match(order[0]!, /^begin:/);
  assert.match(order[1]!, /^end:/);
  assert.match(order[2]!, /^begin:/);
  assert.match(order[3]!, /^end:/);
  assert.equal(uniformsSet.get('uViscosity'), 0.65);
  assert.deepEqual(uniformsSet.get('uAccent'), [1, 0, 128 / 255]);
  assert.equal(uniformsSet.get('uChildCount'), 1);
  assert.deepEqual(parseCssColorRgba('rgba(255, 0, 128, 0.5)'), [1, 0, 128 / 255, 0.5]);

  host.dispose();
  pool.dispose();
});

test('mountCustomEngineSurface mounts synchronously, shallow-diffs updates, and handles async lazy loaders', async () => {
  const counts: FakeGlCounts = { contextsCreated: 0, programsLinked: 0, drawCalls: 0, deletedPrograms: 0 };
  const doc = new FakeDocument(counts);
  const hostEl = doc.createElement('div');
  const seenParams: Array<Record<string, unknown>> = [];
  const emitted: Array<{ event: string; detail: unknown }> = [];

  const plugin = defineWebEngine({
    schema: {
      id: 'custom/mount-helper',
      runtime: 'web-dom',
      surface: 'dom',
      embedModes: ['wrapper'],
      acceptsChildrenFrom: ['html'],
    },
    animate: false,
    render({ scene, ui }) {
      seenParams.push({ ...scene.params });
      ui.emit('rendered', { n: seenParams.length });
    },
  });

  // 1. Synchronous plugin attaches immediately and shallow-diffs identical updates
  const syncSurface = mountCustomEngineSurface(hostEl as unknown as HTMLElement, { default: plugin }, {
    params: { speed: 1 },
    onSurfaceEvent: (event, detail) => emitted.push({ event, detail }),
  });
  assert.ok(syncSurface.host, 'synchronous engine must attach before returning');
  const countAfterMount = seenParams.length;
  assert.ok(countAfterMount >= 1);
  assert.equal(seenParams[seenParams.length - 1]?.speed, 1);

  // Identical object literal is a no-op
  syncSurface.update({ params: { speed: 1 } });
  assert.equal(seenParams.length, countAfterMount);

  // Changed param triggers an update
  syncSurface.update({ params: { speed: 2.5 } });
  assert.equal(seenParams.length, countAfterMount + 1);
  assert.equal(seenParams[seenParams.length - 1]?.speed, 2.5);
  assert.ok(emitted.length >= 2);
  syncSurface.dispose();
  assert.equal(syncSurface.host, null);

  // 2. Async lazy loader queues updates made while loading and applies the latest state
  const asyncHostEl = doc.createElement('div');
  const asyncSurface = mountCustomEngineSurface(
    asyncHostEl as unknown as HTMLElement,
    async () => ({ plugin }),
    { params: { speed: 1 } },
  );
  assert.equal(asyncSurface.host, null);
  asyncSurface.update({ params: { speed: 9 } });
  const resolvedHost = await asyncSurface.ready;
  assert.ok(resolvedHost);
  assert.equal(seenParams[seenParams.length - 1]?.speed, 9);
  asyncSurface.dispose();
});
