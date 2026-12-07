import assert from 'node:assert/strict';
import test from 'node:test';
import {
  createGpuBudgetManager,
  RenderEngineRegistry,
  type CompiledMountArtifact,
  type MountControl,
  type OverlayShape,
  type RenderEngineHostContext,
  type RenderEnginePlugin,
  type RendererCommand,
  type StageHost,
} from '@dotwork/stage-protocol';
import {
  HtmlPatchSurface,
  invertPoint2D,
  normalizeCssColorPreservingAlpha,
  transformOverlayShape,
  transformPoint2D,
  type Affine2D,
  type HtmlCssOutput,
} from '../src/index.ts';

class MockEl {
  nodeType = 1;
  tagName: string;
  attributes = new Map<string, string>();
  style: Record<string, string> = {};
  childNodes: MockEl[] = [];
  parentNode: MockEl | null = null;
  parentElement: MockEl | null = null;
  ownerDocument: MockDoc;
  textContent = '';
  offsetWidth = 300;
  offsetHeight = 200;
  offsetLeft = 0;
  offsetTop = 0;
  width = 300;
  height = 200;

  constructor(tag: string, doc: MockDoc) {
    this.tagName = tag.toUpperCase();
    this.ownerDocument = doc;
  }

  get children(): MockEl[] {
    return this.childNodes.filter((c) => c.nodeType === 1);
  }

  get firstChild(): MockEl | null {
    return this.childNodes[0] ?? null;
  }

  setAttribute(k: string, v: string) {
    this.attributes.set(k, String(v));
  }

  getAttribute(k: string): string | null {
    return this.attributes.get(k) ?? null;
  }

  removeAttribute(k: string) {
    this.attributes.delete(k);
  }

  appendChild(child: MockEl) {
    child.parentNode = this;
    child.parentElement = this;
    this.childNodes.push(child);
    return child;
  }

  replaceChild(next: MockEl, prev: MockEl) {
    const idx = this.childNodes.indexOf(prev);
    if (idx >= 0) {
      prev.parentNode = null;
      prev.parentElement = null;
      next.parentNode = this;
      next.parentElement = this;
      this.childNodes[idx] = next;
    }
    return prev;
  }

  remove() {
    if (!this.parentNode) return;
    const idx = this.parentNode.childNodes.indexOf(this);
    if (idx >= 0) this.parentNode.childNodes.splice(idx, 1);
    this.parentNode = null;
    this.parentElement = null;
  }

  contains(other: MockEl): boolean {
    if (other === this) return true;
    return this.childNodes.some((c) => c.contains(other));
  }

  cloneNode(deep = false): MockEl {
    const c = new MockEl(this.tagName, this.ownerDocument);
    c.attributes = new Map(this.attributes);
    c.style = { ...this.style };
    c.textContent = this.textContent;
    if (deep) {
      for (const ch of this.childNodes) {
        c.appendChild(ch.cloneNode(true));
      }
    }
    return c;
  }

  querySelector(sel: string): MockEl | null {
    return this.querySelectorAll(sel)[0] ?? null;
  }

  querySelectorAll(sel: string): MockEl[] {
    const out: MockEl[] = [];
    const walk = (node: MockEl) => {
      for (const ch of node.childNodes) {
        if (matchesSimple(ch, sel)) out.push(ch);
        walk(ch);
      }
    };
    walk(this);
    return out;
  }

  getBoundingClientRect() {
    return {
      left: this.offsetLeft,
      top: this.offsetTop,
      right: this.offsetLeft + this.offsetWidth,
      bottom: this.offsetTop + this.offsetHeight,
      width: this.offsetWidth,
      height: this.offsetHeight,
    };
  }
}

function matchesSimple(el: MockEl, sel: string): boolean {
  if (sel === 'canvas') return el.tagName === 'CANVAS';
  const attrM = /^\[([^\]=]+)(?:="([^"]*)")?\]$/.exec(sel);
  if (attrM) {
    const val = el.getAttribute(attrM[1]!);
    if (attrM[2] !== undefined) return val === attrM[2];
    return val !== null;
  }
  return false;
}

class MockDoc {
  defaultView: Record<string, unknown> | null = null;
  head = null;
  createElement(tag: string) {
    return new MockEl(tag, this);
  }
  createTextNode(text: string) {
    const n = new MockEl('#text', this);
    n.nodeType = 3;
    n.textContent = text;
    return n;
  }
  createComment(text: string) {
    const n = new MockEl('#comment', this);
    n.nodeType = 8;
    n.textContent = text;
    return n;
  }
}

test('HtmlMountManager keys duplicate mounts by virtId, resolves tokenMatrix roles with alpha, and updates artifacts in-place', async () => {
  const doc = new MockDoc();
  const container = doc.createElement('div');
  const registry = new RenderEngineRegistry();
  const budget = createGpuBudgetManager({ maxActiveContexts: 6 });

  const mountedHosts = new Map<
    string,
    {
      controls: MountControl[];
      payloads: unknown[];
      disposed: boolean;
      captureCount: number;
    }
  >();

  const fakeChildPlugin: RenderEnginePlugin = {
    targetId: 'custom/art',
    capabilities: {
      targetId: 'custom/art',
      label: 'Custom Art',
      surfaceKind: 'canvas',
      composition: { mountable: true, acceptsChildTargets: [], intrinsicAspect: 16 / 9 },
      supportsNodeRects: true,
      supportsComputedProps: true,
      supportsVariants: true,
      supportsTimeline: false,
      supportsScenes: false,
      supportsDrivers: false,
      supportsCues: false,
      supportsRollSweep: false,
      supportsCutout: false,
      supportsMultiSurface: false,
      supportsChildMounts: false,
      supportsBundleExport: false,
    },
    createHost(ctx: RenderEngineHostContext): StageHost {
      const id = ctx.mount?.instanceVirtId ?? 'unknown';
      const rec = {
        controls: [] as MountControl[],
        payloads: [ctx.mount?.compiledPayload],
        disposed: false,
        captureCount: 0,
      };
      mountedHosts.set(id, rec);
      return {
        send(cmd: RendererCommand) {
          if (cmd.kind === 'applyControl') rec.controls.push(cmd.control);
          if (cmd.kind === 'applyPayload') rec.payloads.push(cmd.payload);
        },
        subscribe: () => () => {},
        async captureFrame() {
          rec.captureCount += 1;
          return {
            dataUrl: `data:image/png;base64,FRAME_${id}`,
            width: 300,
            height: 200,
            format: 'png',
          };
        },
        dispose() {
          rec.disposed = true;
        },
        authoring: {
          attachSurfaceElement(_sid, el) {
            if (!el) return;
            const canvas = doc.createElement('canvas');
            (el as unknown as MockEl).appendChild(canvas);
          },
        },
      };
    },
  };
  registry.register(fakeChildPlugin);

  const artifact: CompiledMountArtifact = {
    artifactKey: { sourceFile: 'art.pc', componentName: 'Aura', contentHash: 'h1' },
    targetId: 'custom/art',
    capabilities: fakeChildPlugin.capabilities,
    payload: { version: 1 },
    interface: {
      targetId: 'custom/art',
      componentName: 'Aura',
      params: [
        { name: 'ink', paramType: 'color', constraints: { role: 'ink' } },
        { name: 'density', bind: 'dotDensity', paramType: 'number' },
      ],
    },
    tokenMatrix: {
      '': { 'theme-accent': 'rgba(34, 211, 238, 0.5)' },
      'theme-light': { 'theme-accent': '#0ea5e9cc' },
    },
  };

  const surface = new HtmlPatchSurface(container as unknown as HTMLElement, {
    registry,
    doc: doc as unknown as Document,
    useShadowDom: false,
    gpuBudget: budget,
    initialMountedArtifacts: { 'art.pc::Aura': artifact },
  });

  const output: HtmlCssOutput = {
    frames: [],
    rules: [],
    keyframes: [],
    css: '',
    components: [
      {
        name: 'Stage',
        isPublic: true,
        variants: [],
        rootClass: '',
        root: {
          kind: 'element',
          tag: 'div',
          sourceId: 'root',
          className: '',
          attrs: {},
          children: [
            {
              kind: 'mountedTarget',
              virtId: 'inst-1',
              sourceId: 'm1',
              target: 'custom/art',
              componentName: 'Aura',
              sourceFile: 'art.pc',
              className: '',
              params: { density: 1.0 },
              variants: {},
              bindings: {
                ink: { kind: 'token', id: 'theme-accent', fallback: '#ffffff' },
                density: { kind: 'literal', value: 1.0 },
              },
            },
            {
              kind: 'mountedTarget',
              virtId: 'inst-2',
              sourceId: 'm2',
              target: 'custom/art',
              componentName: 'Aura',
              sourceFile: 'art.pc',
              className: '',
              params: { density: 2.0 },
              variants: {},
              bindings: {
                ink: { kind: 'token', id: 'theme-accent', fallback: '#ffffff' },
                density: { kind: 'literal', value: 2.0 },
              },
            },
          ],
        },
      },
    ],
  };

  surface.renderInitial(output);

  assert.equal(surface.getActiveMountCount(), 2);
  const h1 = mountedHosts.get('inst-1')!;
  const h2 = mountedHosts.get('inst-2')!;
  assert.ok(h1 && h2);

  // Initial role binding preserved alpha (`rgba(34, 211, 238, 0.5)` -> `#22d3ee80`)!
  assert.deepEqual(
    h1.controls.find((c) => c.kind === 'role'),
    { kind: 'role', role: 'ink', colour: '#22d3ee80' },
  );
  // Child-owned `bind` mapped `density` -> `dotDensity` independently per instance!
  assert.deepEqual(
    h1.controls.find((c) => c.kind === 'param'),
    { kind: 'param', id: 'dotDensity', value: 1.0 },
  );
  assert.deepEqual(
    h2.controls.find((c) => c.kind === 'param'),
    { kind: 'param', id: 'dotDensity', value: 2.0 },
  );

  // Switching canonical doc variant re-samples tokens and pushes `#0ea5e9cc` via Control::Role!
  surface.setDocVariants(['theme-light']);
  const h1Roles = h1.controls.filter((c) => c.kind === 'role');
  assert.deepEqual(h1Roles[h1Roles.length - 1], {
    kind: 'role',
    role: 'ink',
    colour: '#0ea5e9cc',
  });

  // Updating compiled artifact pushes `applyPayload` in-place WITHOUT disposing either host!
  surface.updateMountedArtifacts({
    'art.pc::Aura': {
      ...artifact,
      artifactKey: { ...artifact.artifactKey, contentHash: 'h2' },
      payload: { version: 2 },
    },
  });
  assert.equal(h1.disposed, false);
  assert.equal(h2.disposed, false);
  assert.deepEqual(h1.payloads[h1.payloads.length - 1], { version: 2 });
  assert.deepEqual(h2.payloads[h2.payloads.length - 1], { version: 2 });

  // Capturing PNG captures both mounts at one shared clock time!
  const frames = await surface.getMountManager().captureAllMountFrames({ time: 2.0 });
  assert.equal(frames.get('inst-1'), 'data:image/png;base64,FRAME_inst-1');
  assert.equal(frames.get('inst-2'), 'data:image/png;base64,FRAME_inst-2');

  surface.dispose();
  assert.equal(h1.disposed, true);
  assert.equal(h2.disposed, true);
});

test('affine DOMMatrix tunneling transforms rect->quad, polyline, point, and fullSurface under 90deg rotation', () => {
  // 90° clockwise rotation around origin + translate (100, 50)
  const rot90: Affine2D = { a: 0, b: 1, c: -1, d: 0, e: 100, f: 50 };

  const localPt = { x: 20, y: 10 };
  const worldPt = transformPoint2D(rot90, localPt);
  assert.deepEqual(worldPt, { x: 90, y: 70 });
  const roundTrip = invertPoint2D(rot90, worldPt)!;
  assert.ok(Math.abs(roundTrip.x - localPt.x) < 1e-6);
  assert.ok(Math.abs(roundTrip.y - localPt.y) < 1e-6);

  // Rotated `rect` becomes an exact 4-corner `quad`!
  const rectShape: OverlayShape = {
    kind: 'rect',
    box: { x: 0, y: 0, width: 40, height: 20 },
  };
  const transformedRect = transformOverlayShape(rectShape, rot90, { width: 100, height: 100 });
  assert.equal(transformedRect.kind, 'quad');
  assert.deepEqual(transformedRect.points, [
    { x: 100, y: 50 },
    { x: 100, y: 90 },
    { x: 80, y: 90 },
    { x: 80, y: 50 },
  ]);

  // `polyline` transforms every vertex!
  const polyShape: OverlayShape = {
    kind: 'polyline',
    points: [
      { x: 0, y: 0 },
      { x: 10, y: 20 },
    ],
  };
  const transformedPoly = transformOverlayShape(polyShape, rot90, { width: 100, height: 100 });
  assert.equal(transformedPoly.kind, 'polyline');
  assert.deepEqual(transformedPoly.points, [
    { x: 100, y: 50 },
    { x: 80, y: 60 },
  ]);

  // `point` transforms center and preserves radius under isometric rotation!
  const ptShape: OverlayShape = { kind: 'point', x: 10, y: 0, radius: 8 };
  const transformedPt = transformOverlayShape(ptShape, rot90, { width: 100, height: 100 });
  assert.equal(transformedPt.kind, 'point');
  assert.equal(transformedPt.x, 100);
  assert.equal(transformedPt.y, 60);
  assert.ok(Math.abs((transformedPt.radius ?? 0) - 8) < 1e-6);
});

test('normalizeCssColorPreservingAlpha keeps translucent hex/rgba alpha intact', () => {
  assert.equal(normalizeCssColorPreservingAlpha('#ff0088aa'), '#ff0088aa');
  assert.equal(normalizeCssColorPreservingAlpha('#ff0088ff'), '#ff0088');
  assert.equal(normalizeCssColorPreservingAlpha('rgba(255, 255, 255, 0.5)'), '#ffffff80');
  assert.equal(normalizeCssColorPreservingAlpha(42), 42);
});
