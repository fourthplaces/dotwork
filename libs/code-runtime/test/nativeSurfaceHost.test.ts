import assert from 'node:assert/strict';
import test from 'node:test';

import { RenderEngineRegistry, type Box } from '@dotwork/stage-protocol';
import {
  createNativeSelectionManipulator,
  createStreamSurfacePluginFromDescriptor,
  defineNativeSurfacePlugin,
  defineStreamSurfacePlugin,
  projectNativeRectsToContainer,
} from '../src/nativeSurfaceHost.ts';

class MockEl {
  tagName: string;
  style: Record<string, string> = {};
  attrs = new Map<string, string>();
  children: MockEl[] = [];
  listeners = new Map<string, Array<() => void>>();
  textContent = '';
  src = '';
  alt = '';
  type = '';
  value = '';
  selected = false;
  draggable = true;
  ownerDocument: { createElement: (t: string) => MockEl };
  rect = { left: 0, top: 0, width: 800, height: 900 };

  constructor(tag: string, ownerDoc?: { createElement: (t: string) => MockEl }) {
    this.tagName = tag.toUpperCase();
    this.ownerDocument = ownerDoc ?? {
      createElement: (t: string) => new MockEl(t, this.ownerDocument),
    };
  }

  setAttribute(k: string, v: string) {
    this.attrs.set(k, v);
  }
  getAttribute(k: string) {
    return this.attrs.get(k) ?? null;
  }
  appendChild(ch: MockEl) {
    this.children.push(ch);
    return ch;
  }
  addEventListener(type: string, cb: () => void) {
    const arr = this.listeners.get(type) ?? [];
    arr.push(cb);
    this.listeners.set(type, arr);
  }
  dispatch(type: string) {
    for (const cb of this.listeners.get(type) ?? []) cb();
  }
  getBoundingClientRect() {
    return this.rect;
  }
  findByAttr(attr: string, val?: string): MockEl | null {
    if (this.attrs.has(attr) && (val === undefined || this.attrs.get(attr) === val)) return this;
    for (const ch of this.children) {
      const hit = ch.findByAttr(attr, val);
      if (hit) return hit;
    }
    return null;
  }
}

test('projectNativeRectsToContainer scales SwiftUI logical points into live img viewport coords', () => {
  const projected = projectNativeRectsToContainer(
    {
      root: { x: 0, y: 0, width: 393, height: 852 },
      title: { x: 20, y: 40, width: 180, height: 32 },
    },
    393,
    852,
    { left: 200, top: 60, width: 393, height: 852 },
    { left: 100, top: 10 },
  );
  assert.deepEqual(projected.root, { x: 100, y: 50, width: 393, height: 852 });
  assert.deepEqual(projected.title, { x: 120, y: 90, width: 180, height: 32 });
});

test('defineNativeSurfacePlugin registers into RenderEngineRegistry, renders PNG + rects, handles hitTest, toggles device/scheme, and recovers from errors', async () => {
  const fetchedUrls: string[] = [];
  let shouldFail = false;

  const fakeFetch = (async (input: RequestInfo | URL) => {
    const url = String(input);
    fetchedUrls.push(url);
    if (shouldFail) {
      return {
        ok: false,
        status: 422,
        json: async () => ({
          ok: false,
          error: "cannot find 'BrokenToken' in scope",
          diagnostics: [
            {
              severity: 'error',
              file: 'Preview.swift',
              line: 34,
              column: 12,
              message: "cannot find 'BrokenToken' in scope",
            },
          ],
        }),
      } as unknown as Response;
    }
    const parsed = new URL(url, 'http://localhost');
    const w = Number(parsed.searchParams.get('width') ?? 393);
    const h = Number(parsed.searchParams.get('height') ?? 852);
    const scheme = (parsed.searchParams.get('colorScheme') ?? 'dark') as 'dark' | 'light';
    return {
      ok: true,
      status: 200,
      json: async () => ({
        ok: true,
        components: ['PulseApp', 'PulseCard'],
        preview: {
          pngBase64: 'iVBORw0KGgoAAAANSUhEUgAAAAEAAAAB',
          width: w,
          height: h,
          pixelWidth: w * 2,
          pixelHeight: h * 2,
          scale: 2,
          colorScheme: scheme,
          component: 'PulseApp',
          rects: {
            'node-root': { x: 0, y: 0, width: w, height: h },
            'node-btn': { x: 24, y: 120, width: 140, height: 44 },
          },
          compileMs: 510,
          renderMs: 240,
          cached: false,
        },
      }),
    } as unknown as Response;
  }) as typeof fetch;

  const plugin = defineNativeSurfacePlugin({
    targetId: 'swiftui',
    resolvePreview: () => ({
      fetchImpl: fakeFetch,
      buildPreviewUrl: ({ component, width, height, scale, colorScheme }) => {
        const qs = new URLSearchParams({
          width: String(width),
          height: String(height),
          scale: String(scale),
          colorScheme,
        });
        if (component) qs.set('component', component);
        return `/api/dotwork/sessions/sess-1/native-preview/app.pc?${qs.toString()}`;
      },
    }),
  });

  const registry = new RenderEngineRegistry();
  registry.register(plugin);
  assert.equal(registry.get('swiftui')?.capabilities.surfaceKind, 'dom');

  const host = registry.createHost('swiftui')!;
  const rectsSeen: Array<Record<string, Box>> = [];
  host.subscribe((fact) => {
    if (fact.kind === 'rectsUpdated') rectsSeen.push(fact.rects);
  });

  const container = new MockEl('div');
  container.rect = { left: 0, top: 0, width: 800, height: 900 };
  host.authoring?.attachSurfaceElement?.('main', container as unknown as HTMLElement);

  // Wait for initial async fetch
  await new Promise((r) => setTimeout(r, 10));
  assert.equal(fetchedUrls.length, 1);
  assert.match(fetchedUrls[0]!, /width=393&height=852&scale=2&colorScheme=dark/);

  const img = container.findByAttr('data-dotwork-native-frame', 'swiftui')!;
  assert.ok(img.src.startsWith('data:image/png;base64,'));
  img.rect = { left: 100, top: 20, width: 393, height: 852 };
  img.dispatch('load');

  assert.ok(rectsSeen.length >= 1);
  const latestRects = rectsSeen[rectsSeen.length - 1]!;
  assert.deepEqual(latestRects['node-btn'], { x: 124, y: 140, width: 140, height: 44 });

  // Hit-testing inside button hits deepest node (`node-btn` over `node-root`)
  const hit = await host.interaction!.hitTest({
    requestId: 1,
    surfaceId: 'main',
    point: { x: 150, y: 155 },
    intent: 'select',
  });
  assert.equal(hit.target?.ref.sourceId, 'node-btn');
  assert.equal(hit.path.length, 2);

  // Switch to iPad preset + Light mode via toolbar controls
  const ipadBtn = container.findByAttr('data-device-id', 'ipad')!;
  ipadBtn.dispatch('click');
  await new Promise((r) => setTimeout(r, 10));
  assert.match(fetchedUrls[fetchedUrls.length - 1]!, /width=820&height=1180/);

  const schemeBtn = container.findByAttr('data-native-scheme-toggle', 'true')!;
  schemeBtn.dispatch('click');
  await new Promise((r) => setTimeout(r, 10));
  assert.match(fetchedUrls[fetchedUrls.length - 1]!, /colorScheme=light/);

  // captureFrame returns rendered Retina PNG
  const snap = await host.captureFrame?.();
  assert.ok(snap?.dataUrl.startsWith('data:image/png;base64,'));
  assert.equal(snap?.width, 1640);

  // Broken Swift compile error surfaces cleanly & auto-recovers on next applyPayload
  shouldFail = true;
  host.send({ kind: 'applyPayload', payload: { defaultComponent: 'PulseApp' } });
  await new Promise((r) => setTimeout(r, 10));
  const errBox = container.findByAttr('data-dotwork-native-error', 'true')!;
  assert.equal(errBox.style.display, 'block');
  assert.match(errBox.textContent, /Preview\.swift:34:12/);
  assert.match(errBox.textContent, /BrokenToken/);

  shouldFail = false;
  host.send({ kind: 'applyPayload', payload: { defaultComponent: 'PulseApp' } });
  await new Promise((r) => setTimeout(r, 10));
  assert.equal(errBox.style.display, 'none');

  host.dispose();
});

test('defineStreamSurfacePlugin supports custom target presets, binary WS stream, live rects, and bidirectional input', async () => {
  const sentMessages: Array<Record<string, unknown>> = [];
  let wsInstance: {
    url: string;
    readyState: number;
    binaryType: string;
    onopen: (() => void) | null;
    onmessage: ((ev: { data: unknown }) => void) | null;
    onerror: (() => void) | null;
    onclose: (() => void) | null;
    send: (data: string) => void;
    close: () => void;
  } | null = null;

  const prevWs = (globalThis as Record<string, unknown>).WebSocket;
  const prevCreateBmp = (globalThis as Record<string, unknown>).createImageBitmap;
  const drawnFrames: Array<{ w: number; h: number }> = [];

  class FakeWebSocket {
    static OPEN = 1;
    url: string;
    readyState = 1;
    binaryType = 'arraybuffer';
    onopen: (() => void) | null = null;
    onmessage: ((ev: { data: unknown }) => void) | null = null;
    onerror: (() => void) | null = null;
    onclose: (() => void) | null = null;
    constructor(url: string) {
      this.url = url;
      wsInstance = this;
      queueMicrotask(() => this.onopen?.());
    }
    send(data: string) {
      sentMessages.push(JSON.parse(data) as Record<string, unknown>);
    }
    close() {
      this.readyState = 3;
    }
  }

  (globalThis as Record<string, unknown>).WebSocket = FakeWebSocket;
  (globalThis as Record<string, unknown>).createImageBitmap = async () => ({
    close() {},
  });

  try {
    const androidPresets = [
      { id: 'pixel', label: 'Pixel 9 Pro', width: 412, height: 915, scale: 2, cornerRadius: 36 },
      { id: 'tablet', label: 'Galaxy Tab', width: 800, height: 1280, scale: 2, cornerRadius: 20 },
    ] as const;

    const plugin = defineStreamSurfacePlugin({
      targetId: 'compose',
      label: 'Jetpack Compose',
      categoryLabel: 'Android',
      presets: androidPresets,
      resolvePreview: () => ({
        buildPreviewUrl: () => '/api/dotwork/sessions/s1/native-preview/app.pc',
        buildStreamUrl: ({ width, height }) =>
          `ws://127.0.0.1:8659/api/dotwork/sessions/s1/surface-stream/app.pc?width=${width}&height=${height}`,
      }),
    });

    assert.equal(plugin.capabilities.label, 'Jetpack Compose');
    assert.equal(plugin.capabilities.categoryLabel, 'Android');

    const host = plugin.createHost({ registry: new RenderEngineRegistry() });
    const container = new MockEl('div');
    container.rect = { left: 0, top: 0, width: 900, height: 1000 };
    // Patch createElement so canvas supports getContext('2d'), focus(), and event payloads
    const origCreate = container.ownerDocument.createElement;
    container.ownerDocument.createElement = (tag: string) => {
      const el = origCreate(tag) as MockEl & {
        width?: number;
        height?: number;
        getContext?: () => { drawImage: (_bmp: unknown, _x: number, _y: number, w: number, h: number) => void };
        focus?: () => void;
        toDataURL?: () => string;
      };
      if (tag.toLowerCase() === 'canvas') {
        el.rect = { left: 50, top: 20, width: 412, height: 915 };
        el.getContext = () => ({
          drawImage: (_bmp: unknown, _x: number, _y: number, w: number, h: number) => {
            drawnFrames.push({ w, h });
          },
        });
        el.focus = () => {};
        el.toDataURL = () => 'data:image/png;base64,FAKE_CANVAS_PNG';
      }
      return el;
    };

    host.authoring?.attachSurfaceElement?.('main', container as unknown as HTMLElement);
    await new Promise((r) => setTimeout(r, 10));

    const getWs = (): FakeWebSocket => {
      assert.ok(wsInstance, 'WebSocket stream should connect');
      return wsInstance;
    };
    const ws = getWs();
    assert.match(ws.url, /width=412&height=915/);
    assert.ok(container.findByAttr('data-device-id', 'pixel'), 'custom Android preset rendered');
    assert.ok(container.findByAttr('data-device-id', 'tablet'), 'custom Tablet preset rendered');

    // Simulate hello + live rects + lossless 0x02 PNG frame from runner
    ws.onmessage?.({
      data: JSON.stringify({
        type: 'hello',
        target: 'compose',
        components: ['PulseComposeApp', 'WorkoutCard'],
        component: 'PulseComposeApp',
        width: 412,
        height: 915,
      }),
    });
    ws.onmessage?.({
      data: JSON.stringify({
        type: 'rects',
        width: 412,
        height: 915,
        rects: {
          'compose-cta@0': { x: 20, y: 100, width: 200, height: 50, sourceId: 'compose-cta' },
          'compose-cta@1': { x: 20, y: 220, width: 200, height: 50, sourceId: 'compose-cta' },
        },
      }),
    });
    const pngPacket = new ArrayBuffer(16);
    const dv = new DataView(pngPacket);
    dv.setUint8(0, 0x02);
    dv.setUint16(4, 824, true);
    dv.setUint16(6, 1830, true);
    ws.onmessage?.({ data: pngPacket });
    await new Promise((r) => setTimeout(r, 10));

    assert.equal(drawnFrames.length, 1);
    assert.deepEqual(drawnFrames[0], { w: 824, h: 1830 });

    // Live per-instance hitTest distinguishes repeated instances while mapping to canonical sourceId
    const hit0 = await host.interaction!.hitTest({
      requestId: 1,
      surfaceId: 'main',
      point: { x: 80, y: 130 },
      intent: 'select',
    });
    assert.equal(hit0.target?.ref.runtimeId, 'compose-cta@0');
    assert.equal(hit0.target?.ref.sourceId, 'compose-cta');

    const hit1 = await host.interaction!.hitTest({
      requestId: 2,
      surfaceId: 'main',
      point: { x: 80, y: 250 },
      intent: 'select',
    });
    assert.equal(hit1.target?.ref.runtimeId, 'compose-cta@1');
    assert.equal(hit1.target?.ref.sourceId, 'compose-cta');

    // Toolbar preset switch sends WS resize (zero reconnect!)
    container.findByAttr('data-device-id', 'tablet')!.dispatch('click');
    assert.ok(
      sentMessages.some((m) => m.type === 'resize' && m.width === 800 && m.height === 1280),
      'preset switch forwards WS resize',
    );

    // Toolbar theme toggle sends WS colorScheme
    container.findByAttr('data-native-scheme-toggle', 'true')!.dispatch('click');
    assert.ok(
      sentMessages.some((m) => m.type === 'colorScheme' && m.value === 'light'),
      'theme toggle forwards WS colorScheme',
    );

    // Canvas captureFrame returns live canvas PNG
    const snap = await host.captureFrame?.();
    assert.equal(snap?.dataUrl, 'data:image/png;base64,FAKE_CANVAS_PNG');

    // Client state preservation + zero-flicker hot-reload:
    // Save runner clientState, trigger applyPayload (first is init, second is hot-reload),
    // verify canvas stays visible (`display: block`) and `restoreState` is sent automatically!
    ws.onmessage?.({
      data: JSON.stringify({ type: 'clientState', state: { tab: 'Workouts' } }),
    });
    host.send({ kind: 'applyPayload', payload: {} }); // initial payload sync
    const canvasEl = container.findByAttr('data-dotwork-native-stream', 'compose')!;
    host.send({ kind: 'applyPayload', payload: {} }); // real .pc edit -> zero-flicker hot-reload!
    await new Promise((r) => setTimeout(r, 10));
    assert.equal(canvasEl.style.display, 'block', 'canvas must stay visible during hot-reload');
    assert.ok(
      sentMessages.some(
        (m) =>
          m.type === 'restoreState' &&
          (m.state as Record<string, string> | undefined)?.tab === 'Workouts',
      ),
      'hot-reloaded runner receives saved clientState automatically',
    );

    // Descriptor helper creates target-agnostic plugin with zero hardcoded target IDs
    const descPlugin = createStreamSurfacePluginFromDescriptor(
      {
        targetId: 'flutter',
        label: 'Flutter Engine',
        categoryLabel: 'Cross-Platform',
        presets: [{ id: 'phone', label: 'Phone', width: 390, height: 844, scale: 2, cornerRadius: 32 }],
      },
      '/api/dotwork/sessions/s2',
      'app.pc',
    );
    assert.equal(descPlugin.targetId, 'flutter');
    assert.equal(descPlugin.capabilities.label, 'Flutter Engine');

    host.dispose();
  } finally {
    (globalThis as Record<string, unknown>).WebSocket = prevWs;
    (globalThis as Record<string, unknown>).createImageBitmap = prevCreateBmp;
  }
});

test('Wave 1: createNativeSelectionManipulator enables box resize in logical points without locking unchanged axes', () => {
  const manipulator = createNativeSelectionManipulator(() => ({ x: 0.5, y: 0.5 }));
  const pcTree = {
    entry: 'app.pc',
    target: 'swiftui',
    nodes: [
      {
        virtId: 'card_1',
        sourceId: 'card_1',
        kind: 'element' as const,
        label: 'VStack',
        children: [
          {
            virtId: 'txt_1',
            sourceId: 'txt_1',
            kind: 'text' as const,
            label: '"Hello"',
          },
        ],
      },
    ],
  };

  const baseCtx = {
    entityId: 'card_1',
    entityLabel: 'PulseCard',
    box: { x: 10, y: 20, width: 150, height: 60 },
    stageSize: { width: 800, height: 900 },
    zoom: 1,
    inspectorSections: [],
    pcTree,
  };

  const desc = manipulator.describeSelection(baseCtx);
  assert.equal(desc.canResizeBox, true);
  assert.equal(desc.canMove, false);

  // Mid-drag move phase does not commit premature AST mutations
  assert.equal(
    manipulator.planTransform(
      { kind: 'resizeBox', nextBox: { x: 10, y: 20, width: 180, height: 60 }, phase: 'move' },
      baseCtx,
    ),
    null,
  );

  // Horizontal-only drag emits width in logical points (180 / 0.5 = 360px) and leaves auto height untouched!
  const widthOnlyPlan = manipulator.planTransform(
    { kind: 'resizeBox', nextBox: { x: 10, y: 20, width: 180, height: 60 }, phase: 'end' },
    baseCtx,
  );
  assert.deepEqual(widthOnlyPlan, {
    kind: 'pcMutate',
    label: 'Resize PulseCard',
    ops: [
      {
        op: 'setElementStyleDecl',
        elementId: 'card_1',
        property: 'width',
        value: { kind: 'measurement', value: { value: 360, unit: 'px' } },
      },
    ],
  });

  // Corner drag updates both axes cleanly
  const bothPlan = manipulator.planTransform(
    { kind: 'resizeBox', nextBox: { x: 10, y: 20, width: 160, height: 80 }, phase: 'end' },
    baseCtx,
  );
  assert.equal(bothPlan?.kind, 'pcMutate');
  assert.equal(bothPlan?.kind === 'pcMutate' ? bothPlan.ops.length : 0, 2);

  // Text node does not advertise box resize handles
  const textDesc = manipulator.describeSelection({ ...baseCtx, entityId: 'txt_1' });
  assert.equal(textDesc.canResizeBox, false);
});

test('Wave 2: multi-device All mode renders all presets in parallel and syncs across edits and click-to-focus', async () => {
  const fetchedUrls: string[] = [];
  const fakeFetch = (async (input: RequestInfo | URL) => {
    const url = String(input);
    fetchedUrls.push(url);
    const parsed = new URL(url, 'http://127.0.0.1:8659');
    const width = Number(parsed.searchParams.get('width') ?? 393);
    const height = Number(parsed.searchParams.get('height') ?? 852);
    return {
      ok: true,
      status: 200,
      async json() {
        return {
          ok: true,
          components: ['PulseDashboardScreen'],
          preview: {
            pngBase64: 'iVBORw0KGgo=',
            width,
            height,
            scale: 2,
            colorScheme: (parsed.searchParams.get('colorScheme') as 'dark' | 'light') ?? 'dark',
            component: 'PulseDashboardScreen',
            rects: {},
            cached: true,
          },
        };
      },
    } as unknown as Response;
  }) as typeof fetch;

  const plugin = defineStreamSurfacePlugin({
    targetId: 'swiftui',
    label: 'SwiftUI Native',
    resolvePreview: () => ({
      buildPreviewUrl: ({ width, height, scale, colorScheme }) =>
        `/api/dotwork/sessions/s1/native-preview/app.pc?width=${width}&height=${height}&scale=${scale}&colorScheme=${colorScheme}`,
      fetchImpl: fakeFetch,
    }),
  });

  // Plugin automatically exposes native selectionManipulator
  assert.ok(plugin.selectionManipulator, 'stream surface plugin exposes selectionManipulator');

  const host = plugin.createHost({ registry: new RenderEngineRegistry() });
  const container = new MockEl('div');
  host.authoring?.attachSurfaceElement?.('root', container as unknown as HTMLElement);
  await new Promise((r) => setTimeout(r, 15));
  assert.equal(fetchedUrls.length, 1);

  // Click "All" button -> renders all 3 device presets (iPhone, iPad, macOS) in parallel!
  const allBtn = container.findByAttr('data-device-id', '__all__');
  assert.ok(allBtn, 'multi-device All button rendered in toolbar');
  allBtn!.dispatch('click');
  await new Promise((r) => setTimeout(r, 25));

  const gallery = container.findByAttr('data-dotwork-native-multidevice', 'true');
  assert.ok(gallery && gallery.style.display === 'grid', 'multi-device gallery visible');
  assert.equal(fetchedUrls.length, 4, '3 presets fetched in parallel after initial single fetch');
  assert.ok(fetchedUrls.some((u) => u.includes('width=393')));
  assert.ok(fetchedUrls.some((u) => u.includes('width=820')));
  assert.ok(fetchedUrls.some((u) => u.includes('width=960')));

  // .pc edit (applyPayload) refreshes all 3 presets simultaneously!
  host.send({ kind: 'applyPayload', payload: {} });
  await new Promise((r) => setTimeout(r, 25));
  assert.equal(fetchedUrls.length, 7, 'applyPayload refreshed all 3 presets in lockstep');

  // Click iPad card -> focuses single iPad viewport!
  const ipadCard = container.findByAttr('data-multi-device-card', 'ipad');
  assert.ok(ipadCard, 'iPad card present in multi-device gallery');
  ipadCard!.dispatch('click');
  await new Promise((r) => setTimeout(r, 20));
  assert.equal(gallery!.style.display, 'none', 'gallery hides on click-to-focus');
  assert.ok(fetchedUrls[fetchedUrls.length - 1]!.includes('width=820'));

  host.dispose();
});

test('buildToolGestureOps emits Paperclip-valid Span, tuple args, and typed measurement style values', () => {
  const plugin = createStreamSurfacePluginFromDescriptor(
    {
      targetId: 'swiftui',
      label: 'SwiftUI Native',
      primitives: {
        stack: 'VStack',
        row: 'HStack',
        text: 'Text',
        icon: 'Image',
        iconArgName: 'systemName',
      },
    },
    '/api/dotwork/sessions/s1',
    'app.pc',
  );
  const ctx = { targetId: 'swiftui', parentId: 'el:Main:root' };
  const baseGesture = {
    points: [[0.5, 0.5] as const],
    start: [0.5, 0.5] as const,
    end: [0.5, 0.5] as const,
  };

  const textPlan = plugin.buildToolGestureOps?.({ toolId: 'text', ...baseGesture }, ctx);
  assert.ok(textPlan && textPlan.ops.length >= 2);
  const textInsert = textPlan!.ops[0] as {
    op: string;
    element: { tag: string; children: Array<{ kind: string; value: { kind: string; value: string } }> };
  };
  assert.equal(textInsert.op, 'insertChildElement');
  assert.equal(textInsert.element.tag, 'Text');
  assert.equal(textInsert.element.children[0]!.value.value, 'New label');
  const fontSizeOp = textPlan!.ops.find((o) => (o as { property?: string }).property === 'fontSize') as {
    value: { kind: string; value: { value: number; unit: string } };
  };
  assert.deepEqual(fontSizeOp.value, { kind: 'measurement', value: { value: 16, unit: 'px' } });

  const iconPlan = plugin.buildToolGestureOps?.({ toolId: 'image', ...baseGesture }, ctx);
  const iconInsert = iconPlan!.ops[0] as {
    element: { tag: string; args: Array<[string, { kind: string; value: string }]> };
  };
  assert.equal(iconInsert.element.tag, 'Image');
  assert.deepEqual(iconInsert.element.args, [['systemName', { kind: 'str', value: 'sparkles' }]]);

  const cardPlan = plugin.buildToolGestureOps?.({ toolId: 'frame', ...baseGesture }, ctx);
  const widthOp = cardPlan!.ops.find((o) => (o as { property?: string }).property === 'width') as {
    value: { kind: string; value: { value: number; unit: string } };
  };
  assert.deepEqual(widthOp.value, { kind: 'measurement', value: { value: 100, unit: '%' } });

  // Non-UI stream surfaces (omitting `primitives`, e.g. 3D/game/video engines) must NOT inherit Card/Row/Text/Icon tools.
  const nonUiPlugin = createStreamSurfacePluginFromDescriptor(
    { targetId: 'godot-3d', label: 'Godot 3D Viewport' },
    '/api/dotwork/sessions/s2',
    'scene.pc',
  );
  assert.equal(nonUiPlugin.canvasTools, undefined);
  assert.equal(nonUiPlugin.buildToolGestureOps, undefined);
  assert.equal(nonUiPlugin.buildStarterPage, undefined);

  // Partial primitives (stack + row + overlay + text) expose universal Select / Container / Text
  // AND a Design-tab Layout switcher (`Vertical` / `Horizontal` / `Overlay`) that emits `setElementTag`.
  const composePlugin = createStreamSurfacePluginFromDescriptor(
    {
      targetId: 'compose',
      label: 'Compose',
      primitives: { stack: 'Column', row: 'Row', overlay: 'Box', text: 'Text' },
    },
    '/api/dotwork/sessions/s3',
    'app.pc',
  );
  assert.deepEqual(
    composePlugin.canvasTools?.map((t) => ({ id: t.id, label: t.label, icon: t.icon })),
    [
      { id: 'select', label: 'Select', icon: 'select' },
      { id: 'frame', label: 'Container', icon: 'box' },
      { id: 'text', label: 'Text', icon: 'text' },
    ],
  );
  assert.ok(composePlugin.pcStyleSchema, 'stream UI plugin exposes container layout pcStyleSchema');
  const layoutSections = composePlugin.pcStyleSchema!.buildSections({
    node: {
      sourceId: 'el:Main:col1',
      tag: 'Column',
      args: {},
      styles: {},
    } as never,
    iface: null,
    tokenSwatches: [],
  });
  assert.deepEqual(
    layoutSections.map((s) => s.title),
    ['Layout', 'Appearance'],
  );
  assert.equal(layoutSections[0]!.tab, 'design');
  const dirCtrl = layoutSections[0]!.controls[0]!;
  assert.equal(dirCtrl.kind, 'pills');
  assert.equal(dirCtrl.value, 'Column');
  const swapOps = composePlugin.pcStyleSchema!.buildMutations(dirCtrl.id, 'Row', {
    elementId: 'el:Main:col1',
  });
  assert.deepEqual(swapOps, [{ op: 'setElementTag', elementId: 'el:Main:col1', tag: 'Row' }]);
  // Non-container Text element shows Typography (font/weight/size/color/align) and NOT container Layout switcher.
  const textSections = composePlugin.pcStyleSchema!.buildSections({
    node: { sourceId: 'el:Main:txt1', tag: 'Text', args: {}, styles: {} } as never,
    iface: null,
    tokenSwatches: [],
  });
  assert.deepEqual(
    textSections.map((s) => s.title),
    ['Typography'],
  );
  const fontCtrl = textSections[0]!.controls.find((c) => c.id === 'pc.native.fontFamily');
  assert.ok(fontCtrl && fontCtrl.kind === 'select', 'Typography exposes native font family picker');
  const fontOps = composePlugin.pcStyleSchema!.buildMutations('pc.native.fontFamily', 'SF Mono', {
    elementId: 'el:Main:txt1',
  });
  assert.deepEqual(fontOps, [
    {
      op: 'setElementStyleDecl',
      elementId: 'el:Main:txt1',
      property: 'fontFamily',
      value: { kind: 'str', value: 'SF Mono' },
    },
  ]);
});

test('Multi-screen @frame artboard mode: parallel render, frame headers, drag-to-move, double-click drill-in, and + Frame', async () => {
  const fetchedUrls: string[] = [];
  const fakeFetch = (async (input: RequestInfo | URL) => {
    const url = String(input);
    fetchedUrls.push(url);
    const parsed = new URL(url, 'http://127.0.0.1:8659');
    const component = parsed.searchParams.get('component') ?? 'PulseDashboardScreen';
    const width = Number(parsed.searchParams.get('width') ?? 393);
    const height = Number(parsed.searchParams.get('height') ?? 852);
    return {
      ok: true,
      status: 200,
      async json() {
        return {
          ok: true,
          components: ['PulseDashboardScreen', 'PulseWorkoutsScreen', 'PulseSettingsScreen'],
          preview: {
            pngBase64: 'iVBORw0KGgo=',
            width,
            height,
            scale: 2,
            colorScheme: (parsed.searchParams.get('colorScheme') as 'dark' | 'light') ?? 'dark',
            component,
            rects: {},
            cached: true,
          },
        };
      },
    } as unknown as Response;
  }) as typeof fetch;

  const initialPayload = {
    instrumentedSwift: 'struct PulseDashboardScreen {}',
    previewableComponents: ['PulseDashboardScreen', 'PulseWorkoutsScreen', 'PulseSettingsScreen'],
    defaultComponent: 'PulseDashboardScreen',
    frames: [
      {
        id: 'comp:PulseDashboardScreen',
        rootId: 'el:PulseDashboardScreen:root',
        component: 'PulseDashboardScreen',
        label: 'PulseDashboardScreen',
        x: 0,
        y: 0,
        width: 393,
        height: 852,
      },
      {
        id: 'comp:PulseWorkoutsScreen',
        rootId: 'el:PulseWorkoutsScreen:root',
        component: 'PulseWorkoutsScreen',
        label: 'PulseWorkoutsScreen',
        x: 440,
        y: 0,
        width: 393,
        height: 852,
      },
      {
        id: 'comp:PulseSettingsScreen',
        rootId: 'el:PulseSettingsScreen:root',
        component: 'PulseSettingsScreen',
        label: 'PulseSettingsScreen',
        x: 880,
        y: 0,
        width: 393,
        height: 852,
      },
    ],
  };

  const plugin = defineStreamSurfacePlugin({
    targetId: 'swiftui',
    label: 'SwiftUI Native',
    primitives: { stack: 'VStack', row: 'HStack', overlay: 'ZStack', text: 'Text' },
    resolvePreview: () => ({
      buildPreviewUrl: ({ component, width, height, scale, colorScheme }) =>
        `/api/dotwork/sessions/s1/native-preview/app.pc?component=${component ?? ''}&width=${width}&height=${height}&scale=${scale}&colorScheme=${colorScheme}`,
      fetchImpl: fakeFetch,
    }),
  });

  const host = plugin.createHost({
    registry: new RenderEngineRegistry(),
    initialPayload,
  });
  const facts: Array<{ kind: string; [k: string]: unknown }> = [];
  host.subscribe((fact) => facts.push(fact as { kind: string; [k: string]: unknown }));

  const container = new MockEl('div');
  container.rect = { left: 0, top: 0, width: 1400, height: 900 };
  host.authoring?.attachSurfaceElement?.('root', container as unknown as HTMLElement);
  await new Promise((r) => setTimeout(r, 25));

  // Auto-activated Frames mode and fetched all 3 screens in parallel!
  const framesStage = container.findByAttr('data-dotwork-native-frames', 'true');
  assert.ok(framesStage && framesStage.style.display === 'block', 'Frames stage auto-activated');
  assert.equal(fetchedUrls.length, 3, 'all 3 @frame screens rendered in parallel');
  assert.ok(fetchedUrls.some((u) => u.includes('component=PulseDashboardScreen')));
  assert.ok(fetchedUrls.some((u) => u.includes('component=PulseWorkoutsScreen')));
  assert.ok(fetchedUrls.some((u) => u.includes('component=PulseSettingsScreen')));

  // Emitted stage-space rects for all 3 frames & builds ToolsLayer frameHeaders cleanly
  const latestRectsFact = [...facts].reverse().find((f) => f.kind === 'rectsUpdated') as
    | { kind: 'rectsUpdated'; rects: Record<string, Box> }
    | undefined;
  assert.ok(latestRectsFact, 'rectsUpdated emitted for multi-screen frames');
  const dashBox = latestRectsFact!.rects['el:PulseDashboardScreen:root']!;
  const workBox = latestRectsFact!.rects['el:PulseWorkoutsScreen:root']!;
  const setBox = latestRectsFact!.rects['el:PulseSettingsScreen:root']!;
  assert.ok(dashBox && workBox && setBox, 'all 3 frame rootIds present in rectsUpdated');
  assert.ok(dashBox.x < workBox.x && workBox.x < setBox.x, 'frames preserve spatial left-to-right order');

  const headers = plugin.selectionManipulator!.buildFrameHeaders!({
    rects: latestRectsFact!.rects,
    selectedEntityId: 'el:PulseWorkoutsScreen:root',
  });
  assert.equal(headers.length, 3);
  assert.equal(headers[1]!.label, 'PulseWorkoutsScreen');
  assert.equal(headers[1]!.selected, true);

  // Dragging frame header converts stage-space delta back to exact logical @frame coords!
  const movePlan = plugin.selectionManipulator!.planFrameHeaderMove!({
    frameId: 'el:PulseWorkoutsScreen:root',
    nextBox: { ...workBox, x: workBox.x + workBox.width * 0.25, y: workBox.y + 40 },
    label: 'PulseWorkoutsScreen',
  });
  assert.equal(movePlan?.kind, 'pcMutate');
  const setBoundsOp =
    movePlan?.kind === 'pcMutate'
      ? (movePlan.ops[0] as { op: string; targetId: string; x: number; y: number; width: number; height: number })
      : null;
  assert.equal(setBoundsOp?.op, 'setFrameBounds');
  assert.equal(setBoundsOp?.targetId, 'comp:PulseWorkoutsScreen');
  assert.ok(setBoundsOp!.x > 440, 'logical x shifted right cleanly');
  assert.ok(setBoundsOp!.y > 0, 'logical y shifted down cleanly');
  assert.equal(setBoundsOp?.width, 393);
  assert.equal(setBoundsOp?.height, 852);

  // Updating only frame (x, y) via applyPayload reuses cached PNGs with 0 redundant fetches!
  const movedPayload = {
    ...initialPayload,
    frames: initialPayload.frames.map((f) =>
      f.id === 'comp:PulseWorkoutsScreen' ? { ...f, x: setBoundsOp!.x, y: setBoundsOp!.y } : f,
    ),
  };
  host.send({ kind: 'applyPayload', payload: movedPayload });
  await new Promise((r) => setTimeout(r, 20));
  assert.equal(fetchedUrls.length, 3, 'moving @frame (x,y) hits 0ms PNG cache with zero refetches');

  // Clicking + Frame emits atomic createComponent + setFrameBounds positioned to the right of existing frames
  const addFrameBtn = container.findByAttr('data-native-add-frame', 'true');
  assert.ok(addFrameBtn, '+ Frame button present in toolbar');
  addFrameBtn!.dispatch('click');
  const addFact = [...facts].reverse().find((f) => f.kind === 'pcMutationRequested') as
    | { kind: 'pcMutationRequested'; ops: Array<Record<string, unknown>>; label?: string }
    | undefined;
  assert.ok(addFact, '+ Frame emitted pcMutationRequested');
  assert.equal(addFact!.ops[0]?.op, 'createComponent');
  assert.equal(addFact!.ops[0]?.rootTag, 'VStack');
  assert.equal(addFact!.ops[1]?.op, 'setFrameBounds');
  assert.ok(Number(addFact!.ops[1]?.x) >= 1300, 'new frame placed cleanly to the right of existing screens');

  // Double-clicking an artboard (hitTest intent: 'drill-in') zooms straight into single-device mode for that screen!
  const drillRes = await host.interaction!.hitTest({
    requestId: 7,
    surfaceId: 'main',
    point: { x: setBox.x + setBox.width / 2, y: setBox.y + setBox.height / 2 },
    intent: 'drill-in',
    currentSelection: null,
  });
  assert.equal(drillRes.target?.ref.sourceId, 'el:PulseSettingsScreen:root');
  await new Promise((r) => setTimeout(r, 20));
  assert.equal(framesStage!.style.display, 'none', 'double-click exited Frames into single live view');
  assert.ok(
    fetchedUrls[fetchedUrls.length - 1]!.includes('component=PulseSettingsScreen'),
    'single live view focused on the double-clicked screen',
  );

  host.dispose();
});

test('Wave 2: Frames mode projects & clips child rects, disambiguates duplicate instances, purges on drill-in, and draws new @frame on backdrop', async () => {
  const fakeFetch = (async (input: RequestInfo | URL) => {
    const parsed = new URL(String(input), 'http://127.0.0.1:8659');
    const component = parsed.searchParams.get('component') ?? 'PulseWorkoutsScreen';
    const width = Number(parsed.searchParams.get('width') ?? 393);
    const height = Number(parsed.searchParams.get('height') ?? 852);
    const rects =
      component === 'PulseWorkoutsScreen'
        ? {
            'el:PulseWorkoutsScreen:root': {
              x: 0,
              y: 0,
              width: 393,
              height: 852,
              sourceId: 'el:PulseWorkoutsScreen:root',
            },
            'el:row@0': { x: 20, y: 120, width: 353, height: 72, sourceId: 'el:row' },
            'el:row@1': { x: 20, y: 210, width: 353, height: 72, sourceId: 'el:row' },
            'el:scrolled_off': { x: 20, y: 1100, width: 353, height: 72, sourceId: 'el:scrolled_off' },
          }
        : {
            'el:card': { x: 20, y: 140, width: 353, height: 100, sourceId: 'el:card' },
          };
    return {
      ok: true,
      status: 200,
      async json() {
        return {
          ok: true,
          components: ['PulseDashboardScreen', 'PulseWorkoutsScreen'],
          preview: {
            pngBase64: 'iVBORw0KGgo=',
            width,
            height,
            scale: 2,
            colorScheme: 'dark',
            component,
            rects,
            cached: true,
          },
        };
      },
    } as unknown as Response;
  }) as typeof fetch;

  const initialPayload = {
    instrumentedSwift: 'struct PulseWorkoutsScreen {}',
    previewableComponents: ['PulseDashboardScreen', 'PulseWorkoutsScreen'],
    defaultComponent: 'PulseDashboardScreen',
    frames: [
      {
        id: 'comp:PulseDashboardScreen',
        rootId: 'el:PulseDashboardScreen:root',
        component: 'PulseDashboardScreen',
        x: 0,
        y: 0,
        width: 393,
        height: 852,
      },
      {
        id: 'comp:PulseWorkoutsScreen',
        rootId: 'el:PulseWorkoutsScreen:root',
        component: 'PulseWorkoutsScreen',
        x: 440,
        y: 0,
        width: 393,
        height: 852,
      },
    ],
  };

  const plugin = defineStreamSurfacePlugin({
    targetId: 'swiftui',
    label: 'SwiftUI Native',
    primitives: { stack: 'VStack', row: 'HStack', overlay: 'ZStack', text: 'Text' },
    resolvePreview: () => ({
      buildPreviewUrl: ({ component, width, height, scale, colorScheme }) =>
        `/api/dotwork/sessions/s1/native-preview/app.pc?component=${component ?? ''}&width=${width}&height=${height}&scale=${scale}&colorScheme=${colorScheme}`,
      fetchImpl: fakeFetch,
    }),
  });
  assert.equal(plugin.capabilities.rectSpace, 'world-px');

  const host = plugin.createHost({ registry: new RenderEngineRegistry(), initialPayload });
  const facts: Array<{ kind: string; [k: string]: unknown }> = [];
  host.subscribe((fact) => facts.push(fact as { kind: string; [k: string]: unknown }));

  const container = new MockEl('div');
  container.rect = { left: 0, top: 0, width: 1400, height: 900 };
  host.authoring?.attachSurfaceElement?.('root', container as unknown as HTMLElement);
  await new Promise((r) => setTimeout(r, 30));

  const latestNodeRects = [...facts].reverse().find((f) => f.kind === 'nodeRectsUpdated') as
    | { kind: 'nodeRectsUpdated'; rects: Record<string, { nodeId: string; sourceId: string; bounds: Box }> }
    | undefined;
  assert.ok(latestNodeRects, 'nodeRectsUpdated emitted with projected child rects');
  const row0 = latestNodeRects!.rects['PulseWorkoutsScreen::el:row@0'];
  const row1 = latestNodeRects!.rects['PulseWorkoutsScreen::el:row@1'];
  assert.ok(row0 && row1, 'both duplicate row instances projected distinctly');
  assert.equal(
    latestNodeRects!.rects['PulseWorkoutsScreen::el:scrolled_off'],
    undefined,
    'scrolled-off child outside bezel clipped out cleanly',
  );

  // 1-click inside 2nd row hits exact instance @1 (`role: 'object'`) above outer screen `frame`!
  const hitRow1 = await host.interaction!.hitTest({
    requestId: 10,
    surfaceId: 'main',
    point: { x: row1!.bounds.x + 20, y: row1!.bounds.y + 10 },
    intent: 'select',
    currentSelection: null,
  });
  assert.equal(hitRow1.target?.ref.runtimeId, 'PulseWorkoutsScreen::el:row@1');
  assert.equal(hitRow1.target?.ref.sourceId, 'el:row');

  // Backdrop drag with Container (F) tool outside existing artboards creates a new `@frame` screen!
  const drawScreenPlan = plugin.buildToolGestureOps?.(
    {
      toolId: 'frame',
      points: [
        [0.01, 0.2],
        [0.14, 0.7],
      ],
      start: [0.01, 0.2],
      end: [0.14, 0.7],
      surfaceSize: { width: 1400, height: 900 },
    },
    { targetId: 'swiftui', parentId: 'el:PulseDashboardScreen:root' },
  );
  assert.equal(drawScreenPlan?.ops[0]?.op, 'createComponent');
  assert.equal(drawScreenPlan?.ops[1]?.op, 'setFrameBounds');

  // Double-click inside Workouts row drills into PulseWorkoutsScreen live view & purges Frames rects via resetEpoch!
  const factsBeforeDrill = facts.length;
  await host.interaction!.hitTest({
    requestId: 11,
    surfaceId: 'main',
    point: { x: row1!.bounds.x + 20, y: row1!.bounds.y + 10 },
    intent: 'drill-in',
    currentSelection: null,
  });
  const purgedNodeRects = facts
    .slice(factsBeforeDrill)
    .find((f) => f.kind === 'nodeRectsUpdated') as
    | { kind: 'nodeRectsUpdated'; rects: Record<string, unknown> }
    | undefined;
  assert.deepEqual(purgedNodeRects?.rects, {}, 'resetEpoch purged Frames nodeRects on drill-in');

  host.dispose();
});

test('Native direct manipulation: Frames-mode child resize, sibling drag-to-reorder, draw-inside-artboard, and inline text double-click', async () => {
  const initialPayload = {
    frames: [
      { id: 'comp:Home', component: 'Home', label: 'Home', rootId: 'el:Home:root', x: 0, y: 0, width: 393, height: 852 },
      { id: 'comp:Detail', component: 'Detail', label: 'Detail', rootId: 'el:Detail:root', x: 440, y: 0, width: 393, height: 852 },
    ],
    textNodeIds: ['el:title_txt'],
    previewableComponents: ['Home', 'Detail'],
    defaultComponent: 'Home',
  };

  const fakeFetch = (async (url: string) => ({
    ok: true,
    status: 200,
    async json() {
      const comp = new URL(url, 'http://localhost').searchParams.get('component') ?? 'Home';
      return {
        ok: true,
        preview: {
          pngBase64: 'iVBORw0KGgo=',
          width: 393,
          height: 852,
          scale: 2,
          colorScheme: 'dark',
          component: comp,
          rects:
            comp === 'Detail'
              ? {
                  'el:title_txt': { x: 20, y: 40, width: 200, height: 32, sourceId: 'el:title_txt' },
                  'el:card_a': { x: 20, y: 100, width: 353, height: 80, sourceId: 'el:card_a' },
                  'el:card_b': { x: 20, y: 200, width: 353, height: 80, sourceId: 'el:card_b' },
                }
              : {
                  'el:hero': { x: 20, y: 40, width: 353, height: 120, sourceId: 'el:hero' },
                },
          cached: true,
        },
      };
    },
  })) as typeof fetch;

  const plugin = defineStreamSurfacePlugin({
    targetId: 'swiftui',
    label: 'SwiftUI Native',
    primitives: { stack: 'VStack', row: 'HStack', text: 'Text', icon: 'Image', iconArgName: 'systemName' },
    resolvePreview: () => ({
      buildPreviewUrl: ({ component, width, height }) =>
        `/api/dotwork/sessions/s1/native-preview/app.pc?component=${component}&width=${width}&height=${height}`,
      fetchImpl: fakeFetch,
    }),
  });

  const host = plugin.createHost({ registry: new RenderEngineRegistry(), initialPayload });
  const facts: Array<{ kind: string; [k: string]: unknown }> = [];
  host.subscribe((fact) => facts.push(fact as { kind: string; [k: string]: unknown }));

  const container = new MockEl('div');
  container.rect = { left: 0, top: 0, width: 1400, height: 900 };
  host.authoring?.attachSurfaceElement?.('root', container as unknown as HTMLElement);
  await new Promise((r) => setTimeout(r, 30));

  const latestNodeRects = [...facts].reverse().find((f) => f.kind === 'nodeRectsUpdated') as unknown as {
    rects: Record<string, { nodeId: string; sourceId: string; role?: string; bounds: Box }>;
  };
  const titleNode = latestNodeRects.rects['Detail::el:title_txt']!;
  const cardANode = latestNodeRects.rects['Detail::el:card_a']!;
  const cardBNode = latestNodeRects.rects['Detail::el:card_b']!;
  const detailFrame = latestNodeRects.rects['el:Detail:root']!;
  assert.equal(titleNode.role, 'text', 'literal text node tagged role="text"');

  // 1. Double-clicking a literal Text node keeps Frames mode active (does NOT purge Frames nodeRects)
  const factsBeforeTextDbl = facts.length;
  const textDblHit = await host.interaction!.hitTest({
    requestId: 21,
    surfaceId: 'main',
    point: { x: titleNode.bounds.x + 10, y: titleNode.bounds.y + 8 },
    intent: 'drill-in',
    currentSelection: null,
  });
  assert.equal(textDblHit.target?.ref.runtimeId, 'Detail::el:title_txt');
  const purgedOnText = facts.slice(factsBeforeTextDbl).find((f) => f.kind === 'nodeRectsUpdated');
  assert.equal(purgedOnText, undefined, 'double-clicking literal Text keeps Frames mode for inline editing');

  // 2. Child resize in Frames mode uses Frames artboard scale + strips `Detail::` / `@1` + emits canonical Measurement
  const pcTree = {
    entry: 'app.pc',
    target: 'swiftui',
    nodes: [
      {
        virtId: 'el:Detail:root',
        sourceId: 'el:Detail:root',
        kind: 'element' as const,
        label: 'Detail',
        tagType: 'VStack',
        children: [
          { virtId: 'el:card_a', sourceId: 'el:card_a', kind: 'element' as const, label: 'CardA', tagType: 'VStack' },
          { virtId: 'el:card_b', sourceId: 'el:card_b', kind: 'element' as const, label: 'CardB', tagType: 'VStack' },
        ],
      },
    ],
  };
  const rectsMap: Record<string, Box> = {
    'Detail::el:card_a': cardANode.bounds,
    'Detail::el:card_b': cardBNode.bounds,
  };
  const baseManipCtx = {
    stageSize: { width: 1400, height: 900 },
    zoom: 1,
    inspectorSections: [] as const,
    rects: rectsMap,
    pcTree,
  };
  const caps = plugin.selectionManipulator!.describeSelection({
    ...baseManipCtx,
    entityId: 'Detail::el:card_a@1',
    entityLabel: 'CardA',
    box: cardANode.bounds,
  });
  assert.equal(caps.canResizeBox, true);
  assert.equal(caps.canMove, true, 'sibling inside VStack is reorderable');

  const frameScale = detailFrame.bounds.width / 393;
  const resizePlan = plugin.selectionManipulator!.planTransform(
    {
      kind: 'resizeBox',
      phase: 'end',
      nextBox: {
        ...cardANode.bounds,
        width: cardANode.bounds.width * 0.5,
        height: Math.round(120 * frameScale),
      },
    },
    {
      ...baseManipCtx,
      entityId: 'Detail::el:card_a@1',
      entityLabel: 'CardA',
      box: cardANode.bounds,
    },
  );
  assert.equal(resizePlan?.kind, 'pcMutate');
  const heightOp = resizePlan?.kind === 'pcMutate'
    ? resizePlan.ops.find((o) => o.op === 'setElementStyleDecl' && o.property === 'height')
    : undefined;
  assert.deepEqual(
    heightOp && heightOp.op === 'setElementStyleDecl' ? heightOp.value : null,
    { kind: 'measurement', value: { value: 120, unit: 'px' } },
    'child resize converts stage px back through Frames scale to canonical Measurement',
  );

  // 3. Dragging CardA downward past CardB midpoint emits `moveNode` (`after` el:card_b)
  const dyAcrossB = cardBNode.bounds.y + cardBNode.bounds.height - cardANode.bounds.y;
  const reorderPlan = plugin.selectionManipulator!.planTransform(
    {
      kind: 'move',
      phase: 'end',
      dxScreen: 0,
      dyScreen: dyAcrossB,
      startBox: cardANode.bounds,
      coalesceKey: 'reorder-1',
    },
    {
      ...baseManipCtx,
      entityId: 'Detail::el:card_a',
      entityLabel: 'CardA',
      box: cardANode.bounds,
    },
  );
  assert.equal(reorderPlan?.kind, 'pcMutate');
  assert.deepEqual(reorderPlan?.kind === 'pcMutate' ? reorderPlan.ops : [], [
    { op: 'moveNode', nodeId: 'el:card_a', targetId: 'el:card_b', position: 'after' },
  ]);

  // 4. Drawing Container (F) INSIDE Detail artboard inserts into `el:Detail:root` (even if Home was selected!)
  const insideStartX = (detailFrame.bounds.x + 20) / 1400;
  const insideStartY = (detailFrame.bounds.y + 40) / 900;
  const insideEndX = (detailFrame.bounds.x + 90) / 1400;
  const insideEndY = (detailFrame.bounds.y + 110) / 900;
  const drawInsidePlan = plugin.buildToolGestureOps?.(
    {
      toolId: 'frame',
      points: [
        [insideStartX, insideStartY],
        [insideEndX, insideEndY],
      ],
      start: [insideStartX, insideStartY],
      end: [insideEndX, insideEndY],
      surfaceSize: { width: 1400, height: 900 },
    },
    { targetId: 'swiftui', parentId: 'el:Home:root' },
  );
  assert.equal(drawInsidePlan?.ops[0]?.op, 'insertChildElement');
  assert.equal(
    drawInsidePlan?.ops[0]?.op === 'insertChildElement' ? drawInsidePlan.ops[0].parentId : null,
    'el:Detail:root',
    'drawing inside Detail artboard routes parentId to el:Detail:root',
  );
  const drawnHeightOp = drawInsidePlan?.ops.find(
    (o) => o.op === 'setElementStyleDecl' && o.property === 'height',
  );
  assert.ok(drawnHeightOp, 'drawn container inside artboard captures explicit logical height');

  host.dispose();
});

test('NativeSurfaceHost maps hierarchical dwInstancePath rects to atomic instance 1-click and Cmd deep-select', async () => {
  const fakeFetch: typeof fetch = (async () =>
    ({
      ok: true,
      status: 200,
      json: async () => ({
        ok: true,
        components: ['PulseIosHomeScreen'],
        preview: {
          pngBase64: 'iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAYAAAAfFcSJAAAADUlEQVR42mNk+M9QDwADhgGAWjR9awAAAABJRU5ErkJggg==',
          width: 393,
          height: 852,
          scale: 2,
          rects: {
            '61c99246-0': { x: 20, y: 460, width: 353, height: 66, sourceId: '61c99246-0' },
            '61c99246-0/2fa824ee-1': { x: 76, y: 496, width: 170, height: 15, sourceId: '2fa824ee-1' },
            '61c99246-1': { x: 20, y: 540, width: 353, height: 66, sourceId: '61c99246-1' },
            '61c99246-1/2fa824ee-1': { x: 76, y: 576, width: 170, height: 15, sourceId: '2fa824ee-1' },
          },
        },
      }),
    }) as Response) as typeof fetch;

  const plugin = defineStreamSurfacePlugin({
    targetId: 'swiftui',
    label: 'SwiftUI Native',
    resolvePreview: () => ({
      buildPreviewUrl: () => '/api/dotwork/sessions/s1/native-preview/app.pc',
      fetchImpl: fakeFetch,
    }),
  });
  const host = plugin.createHost({ registry: new RenderEngineRegistry(), initialPayload: {} });
  const facts: Array<{ kind: string; [k: string]: unknown }> = [];
  host.subscribe((fact) => facts.push(fact as { kind: string; [k: string]: unknown }));
  const container = new MockEl('div');
  container.rect = { left: 0, top: 0, width: 800, height: 900 };
  host.authoring?.attachSurfaceElement?.('root', container as unknown as HTMLElement);
  await new Promise((r) => setTimeout(r, 30));

  const latestNodeRects = [...facts].reverse().find((f) => f.kind === 'nodeRectsUpdated') as
    | { kind: 'nodeRectsUpdated'; rects: Record<string, { bounds: Box; instancePath?: string[] }> }
    | undefined;
  const subNode = latestNodeRects?.rects['61c99246-1/2fa824ee-1'];
  assert.ok(subNode, 'shadow subtitle rect projected with hierarchical key');
  assert.deepEqual(subNode!.instancePath, ['61c99246-1']);
  const subCenter = {
    x: subNode!.bounds.x + subNode!.bounds.width / 2,
    y: subNode!.bounds.y + subNode!.bounds.height / 2,
  };

  // 1-clicking Row 2's nested `{subtitle}` selects Row 2's atomic instance `61c99246-1` (NOT Row 1, NOT leaf!)
  const hitRow2 = await host.interaction!.hitTest({
    requestId: 1,
    surfaceId: 'main',
    point: subCenter,
    intent: 'select',
    currentSelection: null,
  });
  assert.equal(hitRow2.target?.ref.runtimeId, '61c99246-1');
  assert.equal(hitRow2.target?.ref.virtId, '61c99246-1');
  assert.equal(hitRow2.target?.ref.instancePath, undefined);

  // Cmd-clicking (`deep-select`) reaches the exact shadow leaf with deterministic `instancePath`
  const deepRow2Sub = await host.interaction!.hitTest({
    requestId: 2,
    surfaceId: 'main',
    point: subCenter,
    intent: 'deep-select',
    currentSelection: null,
  });
  assert.equal(deepRow2Sub.target?.ref.runtimeId, '61c99246-1/2fa824ee-1');
  assert.equal(deepRow2Sub.target?.ref.virtId, '61c99246-1/2fa824ee-1');
  assert.deepEqual(deepRow2Sub.target?.ref.instancePath, ['61c99246-1']);

  host.dispose();
});

test('T40: VideoDecoder circuit breaker falls back to preferPng and setVariants syncs schemeBtn label', async () => {
  const prevWs = (globalThis as Record<string, unknown>).WebSocket;
  const prevVideoDecoder = (globalThis as Record<string, unknown>).VideoDecoder;
  const prevEncodedChunk = (globalThis as Record<string, unknown>).EncodedVideoChunk;
  const prevCreateBitmap = (globalThis as Record<string, unknown>).createImageBitmap;

  let wsInstance: {
    sent: string[];
    onmessage: ((ev: { data: unknown }) => void) | null;
    onopen: (() => void) | null;
  } | null = null;
  let configureCount = 0;
  let pngPaintCount = 0;

  class FakeWebSocket {
    static OPEN = 1;
    readyState = 1;
    binaryType = 'arraybuffer';
    sent: string[] = [];
    onopen: (() => void) | null = null;
    onmessage: ((ev: { data: unknown }) => void) | null = null;
    onerror: (() => void) | null = null;
    onclose: (() => void) | null = null;
    constructor(_url: string) {
      wsInstance = this;
      queueMicrotask(() => this.onopen?.());
    }
    send(data: string) {
      this.sent.push(data);
    }
    close() {
      this.readyState = 3;
    }
  }

  class FailingVideoDecoder {
    state: 'unconfigured' | 'configured' | 'closed' = 'unconfigured';
    private readonly onError: () => void;
    constructor(init: { output: (f: unknown) => void; error: () => void }) {
      this.onError = init.error;
    }
    configure() {
      configureCount += 1;
      this.state = 'configured';
    }
    decode() {
      this.onError();
    }
    close() {
      this.state = 'closed';
    }
  }

  class FakeEncodedVideoChunk {
    constructor(_init: unknown) {}
  }

  (globalThis as Record<string, unknown>).WebSocket = FakeWebSocket;
  (globalThis as Record<string, unknown>).VideoDecoder = FailingVideoDecoder;
  (globalThis as Record<string, unknown>).EncodedVideoChunk = FakeEncodedVideoChunk;
  (globalThis as Record<string, unknown>).createImageBitmap = async () => ({
    close() {
      pngPaintCount += 1;
    },
  });

  try {
    const plugin = defineStreamSurfacePlugin({
      targetId: 'swiftui',
      label: 'SwiftUI Native',
      resolvePreview: () => ({
        buildPreviewUrl: () => '/api/dotwork/sessions/s1/native-preview/app.pc',
        buildStreamUrl: () => 'http://127.0.0.1:8659/api/dotwork/sessions/s1/surface-stream/app.pc',
        fetchImpl: (async () =>
          ({
            ok: true,
            status: 200,
            json: async () => ({ ok: true }),
          }) as unknown as Response) as typeof fetch,
      }),
    });
    const host = plugin.createHost({
      registry: new RenderEngineRegistry(),
    });

    const container = new MockEl('div');
    // Provide a mock 2d context on canvas elements created inside mount().
    const origCreate = container.ownerDocument.createElement.bind(container.ownerDocument);
    container.ownerDocument.createElement = (tag: string) => {
      const el = origCreate(tag) as MockEl & {
        width?: number;
        height?: number;
        getContext?: (id: string) => { drawImage: () => void } | null;
      };
      if (tag === 'canvas') {
        el.width = 0;
        el.height = 0;
        el.getContext = () => ({ drawImage: () => {} });
      }
      return el;
    };

    host.authoring?.attachSurfaceElement?.('root', container as unknown as HTMLElement);
    await new Promise((r) => setTimeout(r, 10));

    const schemeBtn = container.findByAttr('data-native-scheme-toggle', 'true');
    assert.ok(schemeBtn, 'scheme toggle button present');
    assert.equal(schemeBtn!.textContent, 'Dark');

    // `setVariants` MUST sync `schemeBtn.textContent` cleanly
    host.send({ kind: 'setVariants', variants: { dark: false } });
    assert.equal(schemeBtn!.textContent, 'Light', 'setVariants(dark: false) updates schemeBtn text');
    host.send({ kind: 'setVariants', variants: { dark: true } });
    assert.equal(schemeBtn!.textContent, 'Dark', 'setVariants(dark: true) updates schemeBtn text');

    assert.ok(wsInstance, 'WebSocket connected');
    const activeWs = wsInstance as {
      sent: string[];
      onmessage: ((ev: { data: unknown }) => void) | null;
      onopen: (() => void) | null;
    };
    // Build a valid 0x01 VideoConfig packet (12-byte header + avcC bytes)
    const cfgBuf = new ArrayBuffer(16);
    const cfgView = new DataView(cfgBuf);
    cfgView.setUint8(0, 0x01);
    cfgView.setUint16(4, 392, true);
    cfgView.setUint16(6, 852, true);
    cfgView.setUint8(8, 0x42);
    cfgView.setUint8(9, 0x00);
    cfgView.setUint8(10, 0x2a);
    activeWs.onmessage?.({ data: cfgBuf });
    assert.equal(configureCount, 1);

    // Send 5 failing H.264 IDR chunks: circuit breaker must trip at 3, send `preferPng`,
    // and never emit more than 2 `requestKeyframe` messages.
    const makeIdr = (seq: number) => {
      const buf = new ArrayBuffer(16);
      const dv = new DataView(buf);
      dv.setUint8(0, 0x03);
      dv.setUint8(1, 0x01); // keyframe
      dv.setUint32(4, seq, true);
      dv.setUint32(8, seq * 16_666, true);
      return buf;
    };
    for (let i = 1; i <= 5; i++) {
      activeWs.onmessage?.({ data: makeIdr(i) });
    }

    const parsedSent = activeWs.sent.map((s) => JSON.parse(s) as { type: string });
    const keyframeReqs = parsedSent.filter((m) => m.type === 'requestKeyframe');
    const preferPngReqs = parsedSent.filter((m) => m.type === 'preferPng');
    assert.equal(keyframeReqs.length, 2, 'circuit breaker stops requestKeyframe loop after threshold');
    assert.equal(preferPngReqs.length, 1, 'circuit breaker sends preferPng fallback once');

    // Subsequent 0x01 VideoConfig is ignored while circuit is open
    activeWs.onmessage?.({ data: cfgBuf });
    assert.equal(configureCount, 1, 'open circuit drops subsequent VideoConfig frames');

    // Subsequent 0x02 LosslessPng frames STILL paint cleanly!
    const pngBuf = new ArrayBuffer(16);
    const pngDv = new DataView(pngBuf);
    pngDv.setUint8(0, 0x02);
    pngDv.setUint16(4, 392, true);
    pngDv.setUint16(6, 852, true);
    pngDv.setUint32(8, 1, true);
    activeWs.onmessage?.({ data: pngBuf });
    await new Promise((r) => setTimeout(r, 15));
    assert.equal(pngPaintCount, 1, 'lossless PNG frames continue painting after H.264 circuit trips');

    host.dispose();
  } finally {
    (globalThis as Record<string, unknown>).WebSocket = prevWs;
    (globalThis as Record<string, unknown>).VideoDecoder = prevVideoDecoder;
    (globalThis as Record<string, unknown>).EncodedVideoChunk = prevEncodedChunk;
    (globalThis as Record<string, unknown>).createImageBitmap = prevCreateBitmap;
  }
});

test('NativeSurfaceHost emits live-simulator computedBatchUpdated fenced by selectionRev on inspectNodes and preview updates', async () => {
  const fakeFetch = (async () => ({
    ok: true,
    status: 200,
    async json() {
      return {
        ok: true,
        components: ['CardScreen'],
        preview: {
          pngBase64: 'iVBORw0KGgo=',
          width: 393,
          height: 852,
          scale: 2,
          colorScheme: 'dark' as const,
          component: 'CardScreen',
          rects: {
            'card_inst/badge_1': { x: 16, y: 44, width: 320, height: 64, sourceId: 'badge_src' },
          },
          cached: true,
        },
      };
    },
  })) as unknown as typeof fetch;

  const plugin = defineStreamSurfacePlugin({
    targetId: 'swiftui',
    label: 'SwiftUI Native',
    resolvePreview: () => ({
      buildPreviewUrl: () => '/api/native-preview',
      fetchImpl: fakeFetch,
    }),
  });
  const host = plugin.createHost({ registry: new RenderEngineRegistry() });
  const container = new MockEl('div');

  const computedFacts: Array<{ byNodeId: Record<string, any>; selectionRev?: number }> = [];
  host.subscribe((fact) => {
    if (fact.kind === 'computedBatchUpdated') {
      computedFacts.push({ byNodeId: fact.byNodeId, selectionRev: fact.selectionRev });
    }
  });

  host.authoring?.attachSurfaceElement?.('root', container as unknown as HTMLElement);
  await new Promise((r) => setTimeout(r, 25));

  host.send({ kind: 'inspectNodes', nodeIds: ['badge_src'], selectionRev: 9 });
  assert.equal(computedFacts.length, 1);
  const first = computedFacts[0]!;
  assert.equal(first.selectionRev, 9);
  const badge = first.byNodeId['badge_src'];
  assert.ok(badge, 'matched native rect via sourceId fallback');
  assert.equal(badge.fidelity, 'live-simulator');
  assert.equal(badge.selectionRev, 9);
  assert.equal(badge.properties.width, '320px');
  assert.equal(badge.properties.height, '64px');
  assert.equal(badge.properties['color-scheme'], 'dark');

  host.dispose();
});

test('Studio shell suppresses native toolbar chrome and keeps @frame boxes stable when container is CSS-zoomed', async () => {
  const fakeFetch = (async () => ({
    ok: true,
    json: async () => ({
      ok: true,
      preview: {
        pngBase64: 'iVBORw0KGgo=',
        width: 393,
        height: 852,
        scale: 3,
        colorScheme: 'dark' as const,
        component: 'HomeScreen',
        rects: {},
        cached: true,
      },
    }),
  })) as unknown as typeof fetch;

  const plugin = defineStreamSurfacePlugin({
    targetId: 'swiftui',
    label: 'SwiftUI Native',
    resolvePreview: () => ({
      buildPreviewUrl: () => '/api/native-preview',
      fetchImpl: fakeFetch,
    }),
  });
  const host = plugin.createHost({
    registry: new RenderEngineRegistry(),
    initialPayload: {
      frames: [
        { id: 'f0', rootId: 'r0', component: 'HomeScreen', label: 'HomeScreen', x: 0, y: 0, width: 393, height: 852 },
        { id: 'f1', rootId: 'r1', component: 'DetailScreen', label: 'DetailScreen', x: 433, y: 0, width: 393, height: 852 },
      ],
    },
  });
  const rectsFacts: Array<Record<string, Box>> = [];
  host.subscribe((fact) => {
    if (fact.kind === 'rectsUpdated') rectsFacts.push(fact.rects);
  });
  const shellHost = new MockEl('div');
  shellHost.setAttribute('class', 'dw-stage-shell');

  const container = new MockEl('div') as MockEl & {
    clientWidth: number;
    clientHeight: number;
    closest: (sel: string) => unknown;
  };
  // Simulate CSS `transform: scale(3.8)` on `.dw-render-layer`:
  // untransformed clientWidth/clientHeight is 1200x820, while getBoundingClientRect() is 3.8x larger!
  container.clientWidth = 1200;
  container.clientHeight = 820;
  container.rect = { left: 0, top: 0, width: 4560, height: 3116 };
  container.closest = (sel: string) => (sel === '.dw-stage-shell' ? shellHost : null);

  host.authoring?.attachSurfaceElement?.('root', container as unknown as HTMLElement);
  await new Promise((r) => setTimeout(r, 25));

  // No mismatched floating native toolbar injected inside Dotwork Studio!
  assert.equal(container.findByAttr('data-dotwork-native-toolbar', 'true'), null);

  // Frame boxes must be computed from untransformed 1200x820 (NOT inflated to 4560x3116)!
  const latestRects = rectsFacts[rectsFacts.length - 1];
  assert.ok(latestRects, 'rectsUpdated should be emitted for frames');
  const homeBox = latestRects['r0'];
  assert.ok(homeBox, 'HomeScreen frame box should exist');
  assert.ok(
    homeBox.width <= 400 && homeBox.x >= 0 && homeBox.x + homeBox.width <= 1200,
    `frame bounds must stay inside untransformed 1200x820 space, got ${JSON.stringify(homeBox)}`,
  );

  // `setViewport` updates safe insets (refitting Frames layout) and owns native pixel-zoom
  // directly without relying on MutationObserver or stage CSS selectors!
  const beforeInsetsX = homeBox.x;
  host.send({
    kind: 'setViewport',
    insets: { left: 268, right: 0, top: 64, bottom: 72 },
    zoom: 6,
  });
  await new Promise((r) => setTimeout(r, 25));

  const afterInsetsRects = rectsFacts[rectsFacts.length - 1];
  assert.ok(afterInsetsRects?.['r0'], 'rectsUpdated should re-emit when panel insets change');
  assert.notEqual(
    afterInsetsRects['r0']!.x,
    beforeInsetsX,
    'Frames layout should recenter when setViewport insets change',
  );

  // At zoom=6, frame image should have crisp `imageRendering = 'pixelated'`; at zoom=1 it clears.
  const findTag = (el: MockEl, tag: string): MockEl | null => {
    if (el.tagName === tag) return el;
    for (const ch of el.children) {
      const hit = findTag(ch, tag);
      if (hit) return hit;
    }
    return null;
  };
  const framesStage = container.findByAttr('data-dotwork-native-frames', 'true');
  assert.ok(framesStage, 'frames stage should exist');
  const img = findTag(framesStage, 'IMG');
  assert.ok(img, 'native frame image should exist');
  assert.equal(img.style.imageRendering, 'pixelated');
  host.send({ kind: 'setMode', mode: 'preview' });
  assert.equal(img.style.imageRendering, '');
  host.send({ kind: 'setMode', mode: 'design' });
  assert.equal(img.style.imageRendering, 'pixelated');
  host.send({ kind: 'setViewport', zoom: 1 });
  assert.equal(img.style.imageRendering, '');

  host.dispose();
});
