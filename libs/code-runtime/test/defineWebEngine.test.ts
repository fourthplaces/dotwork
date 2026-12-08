import assert from 'node:assert/strict';
import fs from 'node:fs';
import path from 'node:path';
import test from 'node:test';
import { fileURLToPath } from 'node:url';

import {
  captureEngineSnapshot,
  compileSchemaToControls,
  createSchemaPcStyleSchema,
  defineWebEngine,
  generateEngineDts,
  guardEnginePlugin,
  installGlobalEngineKit,
  restoreEngineSnapshot,
  synthesizeAiManifest,
  type CodeRuntimeError,
  type EngineTargetSchema,
} from '../src/index.ts';
import { createSignalBus, RenderEngineRegistry } from '@dotwork/stage-protocol';

const ROOT = path.resolve(path.dirname(fileURLToPath(import.meta.url)), '../../..');

interface MockDomNode {
  tagName: string;
  style: Record<string, string>;
  children: unknown[];
  width: number;
  height: number;
  _textContent: string;
  textContent: string;
  ownerDocument: { createElement: (t: string) => MockDomNode };
  setAttribute: (k: string, v: string) => void;
  getAttribute: (k: string) => string | null;
  appendChild: (child: unknown) => unknown;
  remove: () => void;
  getBoundingClientRect: () => { width: number; height: number };
  tabIndex: number;
  addEventListener: (type: string, cb: () => void) => void;
  removeEventListener: (type: string, cb: () => void) => void;
  dispatch: (type: string) => void;
  click: () => void;
  getContext: (kind: string) => unknown;
  toDataURL: () => string;
}

function createMockCanvasEnv() {
  const calls: Array<{ op: string; args: unknown[] }> = [];
  const makeNode = (tagName: string): MockDomNode => {
    const attrs = new Map<string, string>();
    const listeners = new Map<string, Array<() => void>>();
    const node: MockDomNode = {
      tagName,
      style: {} as Record<string, string>,
      children: [] as unknown[],
      width: 640,
      height: 400,
      _textContent: '',
      get textContent() {
        return this._textContent;
      },
      set textContent(v: string) {
        this._textContent = v;
        if (v === '') this.children.length = 0;
      },
      ownerDocument: null as unknown as { createElement: (t: string) => MockDomNode },
      setAttribute(k: string, v: string) {
        attrs.set(k, v);
      },
      getAttribute(k: string) {
        return attrs.get(k) ?? null;
      },
      appendChild(child: unknown) {
        this.children.push(child);
        return child;
      },
      remove() {},
      getBoundingClientRect() {
        return { width: 640, height: 400 };
      },
      tabIndex: -1,
      addEventListener(type: string, cb: () => void) {
        const list = listeners.get(type) ?? [];
        list.push(cb);
        listeners.set(type, list);
      },
      removeEventListener(type: string, cb: () => void) {
        const list = listeners.get(type);
        if (!list) return;
        const idx = list.indexOf(cb);
        if (idx >= 0) list.splice(idx, 1);
      },
      dispatch(type: string) {
        for (const cb of [...(listeners.get(type) ?? [])]) cb();
      },
      click() {
        for (const cb of listeners.get('click') ?? []) cb();
      },
      getContext(kind: string) {
        if (kind !== '2d') return null;
        const ctx2d = {
          fillStyle: '' as unknown,
          globalAlpha: 1,
          fillRect(x: number, y: number, w: number, h: number) {
            calls.push({ op: 'fillRect', args: [x, y, w, h, ctx2d.fillStyle] });
          },
          createRadialGradient(x0: number, y0: number, r0: number, x1: number, y1: number, r1: number) {
            const stops: Array<[number, string]> = [];
            return {
              x0,
              y0,
              r0,
              x1,
              y1,
              r1,
              stops,
              addColorStop(offset: number, color: string) {
                stops.push([offset, color]);
              },
            };
          },
          beginPath() {
            calls.push({ op: 'beginPath', args: [] });
          },
          arc(x: number, y: number, r: number, s: number, e: number) {
            calls.push({ op: 'arc', args: [x, y, r, s, e] });
          },
          fill() {
            calls.push({ op: 'fill', args: [ctx2d.globalAlpha] });
          },
          clearRect(x: number, y: number, w: number, h: number) {
            calls.push({ op: 'clearRect', args: [x, y, w, h] });
          },
        };
        return ctx2d;
      },
      toDataURL() {
        return 'data:image/png;base64,iVBORw0KGgo=';
      },
    };
    return node;
  };
  const doc = {
    createElement(tag: string) {
      const el = makeNode(tag);
      el.ownerDocument = doc;
      return el;
    },
  };
  const container = doc.createElement('div');
  return { doc, container, calls };
}

test('schemaKit compiles watercolor-sim schema.json into Inspector sections, engine.d.ts, and aiManifest', () => {
  const schemaPath = path.join(ROOT, 'examples/paperclip/engines/watercolor-sim/schema.json');
  const schema = JSON.parse(fs.readFileSync(schemaPath, 'utf8')) as EngineTargetSchema;

  const sections = compileSchemaToControls(schema, 'Wash', {
    color: '#52ffd8',
    x: 0.42,
    y: 0.48,
    radius: 0.26,
    opacity: 0.45,
  });
  assert.equal(sections.length, 2);
  assert.equal(sections[0].title, 'Pigment');
  assert.equal(sections[0].controls.length, 2);
  assert.equal(sections[0].controls[0].kind, 'color');
  assert.equal(sections[0].controls[1].kind, 'slider');
  assert.equal(sections[1].title, 'Placement');
  assert.equal(sections[1].controls.length, 3);

  const styleSchema = createSchemaPcStyleSchema(schema);
  assert.equal(styleSchema.ownsControl('schemaArg.wetness'), true);
  const ops = styleSchema.buildMutations('schemaArg.wetness', 0.85, { elementId: 'paper-1' });
  assert.equal(ops.length, 1);

  const dts = generateEngineDts(schema);
  assert.match(dts, /export interface PaperNodeArgs/);
  assert.match(dts, /export interface WashNode/);
  assert.match(dts, /export type EngineSceneNode = PaperNode \| WashNode \| WindNode;/);

  const manifest = synthesizeAiManifest(schema);
  assert.equal(manifest.targetId, 'custom/watercolor');
  assert.match(manifest.examplePc ?? '', /target custom\/watercolor/);
  assert.match(manifest.examplePc ?? '', /render Paper root/);
});

test('golden path: defineWebEngine renders real .pc scene, preserves state across HMR snapshot/restore, isolates rAF faults, and recovers', async () => {
  installGlobalEngineKit();
  const schemaPath = path.join(ROOT, 'examples/paperclip/engines/watercolor-sim/schema.json');
  const schema = JSON.parse(fs.readFileSync(schemaPath, 'utf8')) as EngineTargetSchema;

  const plugin = guardEnginePlugin(
    defineWebEngine({
      schema,
      animate: false,
      init() {
        return {
          tint: '#f5f0e6',
          wetness: 0.72,
          blobs: [] as Array<{ id: string; x: number; y: number; color: string; radius: number }>,
          ticks: 0,
        };
      },
      onSceneUpdate(scene, state) {
        const paper = scene.firstTag('Paper');
        if (paper && typeof paper.args.tint === 'string') state.tint = paper.args.tint;
        if (typeof scene.drivers.wetness === 'number') state.wetness = scene.drivers.wetness;
        const washes = scene.byTag('Wash');
        if (washes.length > 0) {
          state.blobs = washes.map((w, i) => ({
            id: w.name ?? `wash-${i}`,
            x: Number(w.args.x ?? 0.5),
            y: Number(w.args.y ?? 0.5),
            color: String(w.args.color ?? '#2a9d8f'),
            radius: Number(w.args.radius ?? 0.2),
          }));
        }
      },
      render({ ctx2d, width, height, state }) {
        if (!ctx2d) return;
        state.ticks += 1;
        ctx2d.fillStyle = state.tint;
        ctx2d.fillRect(0, 0, width, height);
        for (const b of state.blobs) {
          ctx2d.beginPath();
          ctx2d.arc(b.x * width, b.y * height, b.radius * Math.min(width, height), 0, Math.PI * 2);
          ctx2d.fill();
        }
      },
      onPointer(ev, _scene, state) {
        if (ev.toolId === 'drop-pigment' && ev.phase === 'down') {
          state.blobs.push({ id: 'dropped', x: ev.x, y: ev.y, color: '#6c5ce7', radius: 0.15 });
        }
      },
      snapshot(state) {
        return { ticks: state.ticks, blobs: state.blobs.map((b) => ({ ...b })), wetness: state.wetness };
      },
      restore(saved, state) {
        const s = saved as { ticks: number; blobs: typeof state.blobs; wetness: number };
        state.ticks = s.ticks;
        state.blobs = s.blobs.map((b) => ({ ...b }));
        state.wetness = s.wetness;
      },
    }),
    { sourceFile: 'engines/watercolor-sim/engine.ts' },
  );

  const registry = new RenderEngineRegistry();
  registry.register(plugin);
  const signals = createSignalBus({ wetness: 0.72 });
  const env = createMockCanvasEnv();

  // 1. Mount & render real scene.pc payload
  const host1 = plugin.createHost({ registry, signals });
  host1.authoring?.attachSurfaceElement?.('main', env.container as unknown as HTMLElement);
  host1.send({
    kind: 'applyPayload',
    payload: {
      tokens: { surface: '#101422', accent: '#52ffd8' },
      nodes: [
        {
          id: 'sheet-1',
          tag: 'Paper',
          args: { tint: '#101422', wetness: 0.72 },
          children: [
            { id: 'w1', tag: 'Wash', name: 'primary', args: { color: '#52ffd8', x: 0.42, y: 0.48, radius: 0.26 } },
            { id: 'w2', tag: 'Wash', name: 'echo', args: { color: '#f3f2ed', x: 0.64, y: 0.55, radius: 0.2 } },
          ],
        },
      ],
    },
  });
  assert.ok(env.calls.some((c) => c.op === 'fillRect' && c.args[4] === '#101422'));
  assert.ok(env.calls.some((c) => c.op === 'arc'));

  // 2. Pointer edit + HMR snapshot/restore across host reload
  host1.authoring?.onToolPointer?.({ toolId: 'drop-pigment', phase: 'down', x: 0.25, y: 0.75 });
  const savedSnap = captureEngineSnapshot(host1) as { ticks: number; blobs: unknown[] };
  assert.equal(savedSnap.blobs.length, 3);
  assert.ok(savedSnap.ticks >= 2);
  host1.dispose();

  const host2 = plugin.createHost({ registry, signals });
  host2.authoring?.attachSurfaceElement?.('main', env.container as unknown as HTMLElement);
  assert.equal(restoreEngineSnapshot(host2, savedSnap), true);
  const afterRestore = captureEngineSnapshot(host2) as { ticks: number; blobs: unknown[] };
  assert.equal(afterRestore.blobs.length, 3);
  assert.ok(afterRestore.ticks > savedSnap.ticks);
  host2.dispose();

  // 3. Fault injection (inside rAF callback!) -> inline file:line error card + working Fix with AI + recovery
  const queuedRaf: FrameRequestCallback[] = [];
  const origRaf = globalThis.requestAnimationFrame;
  const origCancel = globalThis.cancelAnimationFrame;
  (globalThis as Record<string, unknown>).requestAnimationFrame = (cb: FrameRequestCallback) => {
    queuedRaf.push(cb);
    return queuedRaf.length;
  };
  (globalThis as Record<string, unknown>).cancelAnimationFrame = () => {};

  try {
    const errors: CodeRuntimeError[] = [];
    let aiFixRequest: CodeRuntimeError | null = null;
    let shouldThrowInRaf = false;
    const faultyPlugin = guardEnginePlugin(
      defineWebEngine({
        targetId: 'custom/faulty-sim',
        animate: true,
        render() {
          if (shouldThrowInRaf) {
            throw new Error('NaN pigment density on wet pass');
          }
        },
      }),
      {
        sourceFile: 'engines/faulty-sim/engine.ts',
        onError: (e) => errors.push(e),
        onRequestAiFix: (e) => {
          aiFixRequest = e;
        },
      },
    );

    const faultEnv = createMockCanvasEnv();
    const brokenHost = faultyPlugin.createHost({ registry, signals });
    brokenHost.authoring?.attachSurfaceElement?.('main', faultEnv.container as unknown as HTMLElement);
    assert.equal(queuedRaf.length, 1);
    shouldThrowInRaf = true;
    queuedRaf[0](16.6); // Fire rAF tick -> throws inside engine!

    assert.equal(errors.length, 1);
    assert.equal(errors[0].phase, 'tick');
    assert.match(errors[0].message, /NaN pigment density/);
    assert.ok(errors[0].line && errors[0].line > 0, 'expected parsed stack line number');

    const card = faultEnv.container.children[0] as unknown as {
      getAttribute: (k: string) => string | null;
      children: Array<{ getAttribute: (k: string) => string | null; click: () => void }>;
    };
    assert.equal(card.getAttribute('data-dotwork-code-error'), 'true');
    assert.ok(card.children[0].getAttribute('data-dotwork-error-location'));
    card.children[2].click();
    assert.ok(aiFixRequest !== null);
    assert.equal((aiFixRequest as CodeRuntimeError).moduleName, 'custom/faulty-sim');
    brokenHost.dispose();

    // Recovery: remount healthy plugin into the same container -> error card cleared, canvas renders!
    const recoveredHost = plugin.createHost({ registry, signals });
    recoveredHost.authoring?.attachSurfaceElement?.('main', faultEnv.container as unknown as HTMLElement);
    const firstChild = faultEnv.container.children[0] as unknown as { tagName: string };
    assert.equal(firstChild.tagName, 'canvas');
    recoveredHost.dispose();
  } finally {
    (globalThis as Record<string, unknown>).requestAnimationFrame = origRaf;
    (globalThis as Record<string, unknown>).cancelAnimationFrame = origCancel;
  }
});

test('defineWebEngine synthesizes StageInteractionHost, selectionManipulator, and Design/Preview mode', async () => {
  const seenModes: string[] = [];
  const modeChanges: string[] = [];
  const plugin = defineWebEngine({
    targetId: 'custom/editable-scene',
    animate: false,
    onModeChange(mode) {
      modeChanges.push(mode);
    },
    render({ mode }) {
      seenModes.push(mode);
    },
    getNodeBounds(scene) {
      const out: Record<string, { x: number; y: number; width: number; height: number }> = {};
      for (const n of scene.byTag('Box')) {
        out[n.sourceId] = {
          x: Number(n.args.x ?? 0),
          y: Number(n.args.y ?? 0),
          width: Number(n.args.width ?? 40),
          height: Number(n.args.height ?? 40),
        };
      }
      return out;
    },
    describeNodeTransform(node) {
      return { canMove: node.tag === 'Box', canResizeBox: true, canScale: false };
    },
    planNodeTransform(gesture, node) {
      if (gesture.kind === 'move' && gesture.phase === 'end') {
        return {
          kind: 'pcMutate',
          label: `Move ${node.name ?? node.tag}`,
          ops: [
            {
              op: 'setElementArg',
              elementId: node.sourceId,
              arg: 'x',
              value: { kind: 'number', value: Math.round(Number(node.args.x ?? 0) + gesture.dxScreen) },
            },
          ],
        };
      }
      return null;
    },
  });

  assert.equal(plugin.capabilities.rectSpace, 'world-px');
  assert.equal(plugin.capabilities.interaction?.hitTest, true);
  assert.ok(plugin.selectionManipulator);

  const registry = new RenderEngineRegistry();
  const host = plugin.createHost({ registry });
  const env = createMockCanvasEnv();
  const rectsEvents: Array<Record<string, { x: number; y: number; width: number; height: number }>> = [];
  host.subscribe((fact) => {
    if (fact.kind === 'rectsUpdated') rectsEvents.push(fact.rects);
  });
  host.authoring?.attachSurfaceElement?.('main', env.container as unknown as HTMLElement);
  host.send({
    kind: 'applyPayload',
    payload: {
      nodes: [
        {
          id: 'src-big',
          sourceId: 'src-big',
          tag: 'Box',
          name: 'bg',
          args: { x: 0, y: 0, width: 200, height: 200 },
        },
        {
          id: 'src-small',
          sourceId: 'src-small',
          tag: 'Box',
          name: 'hero',
          args: { x: 40, y: 50, width: 30, height: 30 },
        },
      ],
    },
  });

  // Design mode is default; switching to preview invokes onModeChange and renders with mode='preview'
  assert.equal(seenModes[seenModes.length - 1], 'design');
  host.send({ kind: 'setMode', mode: 'preview' });
  assert.deepEqual(modeChanges, ['preview']);
  assert.equal(seenModes[seenModes.length - 1], 'preview');

  // Synthesized StageInteractionHost prefers smallest foreground node under cursor
  assert.ok(host.interaction?.hitTest);
  const hit = await host.interaction!.hitTest({
    requestId: 1,
    surfaceId: 'main',
    point: { x: 50, y: 60 },
    intent: 'select',
  });
  assert.equal(hit.target?.ref.sourceId, 'src-small');
  assert.equal(hit.target?.label, 'Box hero');
  assert.equal(hit.path.length, 2);
  assert.ok(rectsEvents.some((r) => Boolean(r['src-small'])));

  // Synthesized selectionManipulator plans canonical PcMutationOp on drag end
  const caps = plugin.selectionManipulator!.describeSelection({
    entityId: 'src-small',
    entityLabel: 'Box hero',
    box: { x: 40, y: 50, width: 30, height: 30 },
    stageSize: { width: 640, height: 400 },
    zoom: 1,
    inspectorSections: [],
  });
  assert.equal(caps.canMove, true);
  assert.equal(caps.canResizeBox, true);

  const plan = plugin.selectionManipulator!.planTransform(
    {
      kind: 'move',
      dxScreen: 25,
      dyScreen: 0,
      phase: 'end',
      startBox: { x: 40, y: 50, width: 30, height: 30 },
      coalesceKey: 'move:1',
    },
    {
      entityId: 'src-small',
      entityLabel: 'Box hero',
      box: { x: 40, y: 50, width: 30, height: 30 },
      stageSize: { width: 640, height: 400 },
      zoom: 1,
      inspectorSections: [],
    },
  );
  assert.deepEqual(plan, {
    kind: 'pcMutate',
    label: 'Move hero',
    ops: [
      {
        op: 'setElementArg',
        elementId: 'src-small',
        arg: 'x',
        value: { kind: 'number', value: 65 },
      },
    ],
  });

  host.dispose();
});

test('defineWebEngine controller is strictly dormant in Design mode, steps with latched input in Preview, resets cleanly, and detaches listeners on exit', () => {
  const winListeners = new Map<string, Set<(e: unknown) => void>>();
  const prevWindow = (globalThis as Record<string, unknown>).window;
  const prevRaf = globalThis.requestAnimationFrame;
  const prevCancel = globalThis.cancelAnimationFrame;
  const queuedRaf: FrameRequestCallback[] = [];

  (globalThis as Record<string, unknown>).window = {
    devicePixelRatio: 1,
    addEventListener(type: string, fn: (e: unknown) => void) {
      let set = winListeners.get(type);
      if (!set) {
        set = new Set();
        winListeners.set(type, set);
      }
      set.add(fn);
    },
    removeEventListener(type: string, fn: (e: unknown) => void) {
      winListeners.get(type)?.delete(fn);
    },
  };
  (globalThis as Record<string, unknown>).requestAnimationFrame = (cb: FrameRequestCallback) => {
    queuedRaf.push(cb);
    return queuedRaf.length;
  };
  (globalThis as Record<string, unknown>).cancelAnimationFrame = () => {};

  try {
    let createdCount = 0;
    let disposedCount = 0;
    let sceneUpdateCount = 0;
    let jumpEvents = 0;
    const seenRuntimes: Array<{ steps: number } | null> = [];

    const plugin = defineWebEngine<{ theme: string }, { steps: number; x: number }>({
      targetId: 'custom/controller-separation',
      animate: true,
      init() {
        return { theme: 'calm' };
      },
      controller: {
        create() {
          createdCount += 1;
          return { steps: 0, x: 100 };
        },
        onSceneUpdate() {
          sceneUpdateCount += 1;
        },
        step(rt, _scene, _state, _dt, input) {
          rt.steps += 1;
          if (input.keys.has('ArrowRight')) rt.x += 10;
          if (input.justPressed.has('Space')) jumpEvents += 1;
        },
        dispose() {
          disposedCount += 1;
        },
      },
      render({ runtime }) {
        seenRuntimes.push(runtime ? { steps: runtime.steps } : null);
      },
    });

    const registry = new RenderEngineRegistry();
    const env = createMockCanvasEnv();
    const host = plugin.createHost({ registry });
    host.authoring?.attachSurfaceElement?.('main', env.container as unknown as HTMLElement);

    // 1. Design mode: controller NEVER created, ZERO keyboard listeners, ZERO idle rAF loops!
    assert.equal(createdCount, 0);
    assert.equal(disposedCount, 0);
    assert.equal(winListeners.get('keydown')?.size ?? 0, 0);
    assert.equal(queuedRaf.length, 0);
    assert.equal(seenRuntimes[seenRuntimes.length - 1], null);

    // 2. Enter Preview: controller created, keyboard attached, rAF scheduled
    host.send({ kind: 'setMode', mode: 'preview' });
    assert.equal(createdCount, 1);
    assert.equal(winListeners.get('keydown')?.size, 1);
    assert.ok(queuedRaf.length >= 1);
    assert.equal(seenRuntimes[seenRuntimes.length - 1]?.steps, 1);

    // 3. Simulate a quick Space tap (keydown + keyup BEFORE next rAF) -> latched in justPressed!
    let prevented = false;
    const keydownHandler = [...(winListeners.get('keydown') ?? [])][0]!;
    const keyupHandler = [...(winListeners.get('keyup') ?? [])][0]!;
    keydownHandler({
      code: 'Space',
      repeat: false,
      target: null,
      preventDefault() {
        prevented = true;
      },
    });
    keyupHandler({ code: 'Space' });
    assert.equal(prevented, true);

    // Fire next rAF tick -> step consumes latched justPressed Space and drains it
    queuedRaf.shift()!(33.3);
    assert.equal(jumpEvents, 1);
    assert.equal(seenRuntimes[seenRuntimes.length - 1]?.steps, 2);

    // Fire another tick without keydown -> justPressed must be drained (no double jump!)
    queuedRaf.shift()!(50.0);
    assert.equal(jumpEvents, 1);

    // 4. L1 scene update while Preview is running notifies controller.onSceneUpdate
    host.send({
      kind: 'applyPayload',
      payload: {
        components: [
          {
            name: 'Stage',
            scripts: [{ src: './controller.ts', target: 'web', args: {} }],
            root: { id: 'root-1', tag: 'World', args: {}, children: [] },
          },
        ],
      },
    });
    assert.equal(sceneUpdateCount, 1);

    // 5. Reset recreates runtime cleanly
    host.send({ kind: 'resetSim' });
    assert.equal(disposedCount, 1);
    assert.equal(createdCount, 2);
    assert.equal(seenRuntimes[seenRuntimes.length - 1]?.steps, 1);

    // 6. Return to Design: controller disposed, listeners removed, runtime is null
    host.send({ kind: 'setMode', mode: 'design' });
    assert.equal(disposedCount, 2);
    assert.equal(winListeners.get('keydown')?.size ?? 0, 0);
    assert.equal(seenRuntimes[seenRuntimes.length - 1], null);

    host.dispose();
  } finally {
    (globalThis as Record<string, unknown>).window = prevWindow;
    globalThis.requestAnimationFrame = prevRaf;
    globalThis.cancelAnimationFrame = prevCancel;
  }
});

test('defineWebEngine supports scrubbable seek, captureFrames filmstrip, and setVariants', () => {
  const renderedTimes: number[] = [];
  const seekedTimes: number[] = [];
  const seenVariants: Array<Record<string, boolean | string>> = [];

  const plugin = defineWebEngine<{ lastTime: number }>({
    targetId: 'custom/scrubbable-demo',
    clockModel: 'scrubbable',
    animate: false,
    init() {
      return { lastTime: 0 };
    },
    onSeek(t, _scene, state) {
      seekedTimes.push(t);
      state.lastTime = t;
    },
    render({ time, scene, state }) {
      renderedTimes.push(time);
      state.lastTime = time;
      seenVariants.push({ ...scene.variants });
    },
  });

  assert.equal(plugin.capabilities.clockModel, 'scrubbable');
  assert.equal(plugin.capabilities.supportsTimeline, true);

  const registry = new RenderEngineRegistry();
  const env = createMockCanvasEnv();
  const host = plugin.createHost({ registry });
  const captured: Array<{ requestId: string; frames: string[] }> = [];
  host.subscribe((fact) => {
    if (fact.kind === 'framesCaptured') {
      captured.push({ requestId: fact.requestId, frames: fact.frames });
    }
  });
  host.authoring?.attachSurfaceElement?.('main', env.container as unknown as HTMLElement);

  host.send({ kind: 'seek', timeSeconds: 1.25 });
  assert.equal(seekedTimes[seekedTimes.length - 1], 1.25);
  assert.equal(renderedTimes[renderedTimes.length - 1], 1.25);

  host.send({ kind: 'captureFrames', requestId: 'req-strip-1', times: [0, 0.5, 1.0, 1.5] });
  assert.equal(captured.length, 1);
  assert.equal(captured[0]!.requestId, 'req-strip-1');
  assert.equal(captured[0]!.frames.length, 4);
  assert.ok(captured[0]!.frames.every((f) => f.startsWith('data:image/png;base64,')));

  host.send({ kind: 'setVariants', variants: { burst: true } });
  assert.equal(seenVariants[seenVariants.length - 1]?.burst, true);

  host.dispose();
});

test('defineWebEngine clock stays crisp across pause/resume, seek-while-playing, NaN resize, and captureFrames faults', async () => {
  const prevRaf = globalThis.requestAnimationFrame;
  const prevCancel = globalThis.cancelAnimationFrame;
  const queuedRaf: FrameRequestCallback[] = [];
  globalThis.requestAnimationFrame = ((cb: FrameRequestCallback) => {
    queuedRaf.push(cb);
    return queuedRaf.length;
  }) as typeof requestAnimationFrame;
  globalThis.cancelAnimationFrame = () => {};

  const prevPerf = globalThis.performance;
  let fakeNowMs = 1000;
  globalThis.performance = { now: () => fakeNowMs } as Performance;

  try {
    const renderedTimes: number[] = [];
    const plugin = defineWebEngine<{ ok: boolean }>({
      targetId: 'custom/clock-hardening',
      animate: true,
      init: () => ({ ok: true }),
      onSeek(t) {
        if (t === 99) throw new Error('boom on seek');
      },
      render({ time }) {
        renderedTimes.push(time);
      },
      getNodeBounds() {
        return { n1: { x: 0, y: 0, width: 50, height: 50 } };
      },
    });

    const registry = new RenderEngineRegistry();
    const env = createMockCanvasEnv();
    const host = plugin.createHost({ registry });
    const captured: Array<{ requestId: string; frames: string[] }> = [];
    host.subscribe((fact) => {
      if (fact.kind === 'framesCaptured') {
        captured.push({ requestId: fact.requestId, frames: fact.frames });
      }
    });
    host.authoring?.attachSurfaceElement?.('main', env.container as unknown as HTMLElement);

    // Advance while playing: 1000ms -> 2000ms => t = 1.0s
    fakeNowMs = 2000;
    queuedRaf.shift()!(fakeNowMs);
    assert.ok(Math.abs(renderedTimes.at(-1)! - 1.0) < 1e-6);

    // Pause for 10 seconds, then resume -> must NOT jump to 11.0s!
    host.send({ kind: 'setPlaying', playing: false });
    fakeNowMs = 12000;
    host.send({ kind: 'setPlaying', playing: true });
    fakeNowMs = 12500;
    queuedRaf.shift()!(fakeNowMs);
    assert.ok(
      Math.abs(renderedTimes.at(-1)! - 1.5) < 1e-6,
      `expected ~1.5s after 10s pause + 0.5s play, got ${renderedTimes.at(-1)}`,
    );

    // Seek while playing -> next rAF continues from sought time instead of snapping back
    host.send({ kind: 'seek', timeSeconds: 5.0 });
    assert.ok(Math.abs(renderedTimes.at(-1)! - 5.0) < 1e-6);
    fakeNowMs = 12750;
    queuedRaf.shift()!(fakeNowMs);
    assert.ok(
      Math.abs(renderedTimes.at(-1)! - 5.25) < 1e-6,
      `expected ~5.25s after seek while playing, got ${renderedTimes.at(-1)}`,
    );

    // NaN / negative resize must never zero out canvas dimensions
    host.send({ kind: 'resize', width: Number.NaN, height: -50, dpr: -2 });
    const canvasEl = env.container.children[0] as { width: number; height: number };
    assert.ok(canvasEl.width > 0 && canvasEl.height > 0);

    // Throwing interaction / selectionManipulator inside guardEnginePlugin stays isolated
    let caughtErrors = 0;
    const broken = guardEnginePlugin(
      {
        targetId: 'custom/broken-manip',
        capabilities: plugin.capabilities,
        selectionManipulator: {
          describeSelection() {
            throw new Error('manip boom');
          },
          planTransform() {
            throw new Error('plan boom');
          },
        },
        createHost() {
          return {
            send() {},
            subscribe: () => () => {},
            dispose() {},
            interaction: {
              async hitTest() {
                throw new Error('hit boom');
              },
            },
          };
        },
      },
      { onError: () => { caughtErrors += 1; } },
    );
    const desc = broken.selectionManipulator!.describeSelection({} as never);
    assert.deepEqual(desc, { canMove: false, canResizeBox: false, canScale: false });
    assert.equal(broken.selectionManipulator!.planTransform({} as never, {} as never), null);
    const brokenHost = broken.createHost({ registry });
    const hitRes = await brokenHost.interaction!.hitTest({
      requestId: 42,
      surfaceId: 'main',
      point: { x: 10, y: 10 },
      intent: 'hover',
    });
    assert.equal(hitRes.requestId, 42);
    assert.equal(hitRes.target, null);
    assert.deepEqual(hitRes.path, []);
    assert.ok(caughtErrors >= 3);

    host.dispose();
    brokenHost.dispose();
  } finally {
    globalThis.requestAnimationFrame = prevRaf;
    globalThis.cancelAnimationFrame = prevCancel;
    globalThis.performance = prevPerf;
  }
});

test('defineWebEngine isolates Preview keyboard input across multiple simultaneously mounted controller hosts', () => {
  const winListeners = new Map<string, Set<(e: unknown) => void>>();
  const prevWindow = (globalThis as Record<string, unknown>).window;
  const prevRaf = globalThis.requestAnimationFrame;
  const prevCancel = globalThis.cancelAnimationFrame;
  const queuedRaf: FrameRequestCallback[] = [];

  (globalThis as Record<string, unknown>).window = {
    devicePixelRatio: 1,
    addEventListener(type: string, cb: (e: unknown) => void) {
      if (!winListeners.has(type)) winListeners.set(type, new Set());
      winListeners.get(type)!.add(cb);
    },
    removeEventListener(type: string, cb: (e: unknown) => void) {
      winListeners.get(type)?.delete(cb);
    },
  };
  globalThis.requestAnimationFrame = ((cb: FrameRequestCallback) => {
    queuedRaf.push(cb);
    return queuedRaf.length;
  }) as typeof requestAnimationFrame;
  globalThis.cancelAnimationFrame = (() => {}) as typeof cancelAnimationFrame;

  const fireKeyDown = (code: string) => {
    for (const cb of [...(winListeners.get('keydown') ?? [])]) {
      cb({ code, repeat: false, target: null, preventDefault() {} });
    }
  };
  const fireKeyUp = (code: string) => {
    for (const cb of [...(winListeners.get('keyup') ?? [])]) {
      cb({ code });
    }
  };
  const drainFrame = (t: number) => {
    const batch = queuedRaf.splice(0, queuedRaf.length);
    for (const cb of batch) cb(t);
  };

  try {
    const registry = new RenderEngineRegistry();
    const envA = createMockCanvasEnv();
    const envB = createMockCanvasEnv();
    const snapsA: Array<{ jumps: number; heldRight: number }> = [];
    const snapsB: Array<{ jumps: number; heldRight: number }> = [];

    const pluginA = defineWebEngine<Record<string, unknown>, { jumps: number; heldRight: number }>({
      targetId: 'custom/multi-a',
      animate: true,
      controller: {
        create: () => ({ jumps: 0, heldRight: 0 }),
        step(rt, _scene, _state, _dt, input) {
          if (input.justPressed.has('Space')) rt.jumps += 1;
          if (input.keys.has('ArrowRight')) rt.heldRight += 1;
        },
      },
      render({ runtime }) {
        if (runtime) snapsA.push({ ...runtime });
      },
    });
    const pluginB = defineWebEngine<Record<string, unknown>, { jumps: number; heldRight: number }>({
      targetId: 'custom/multi-b',
      animate: true,
      controller: {
        create: () => ({ jumps: 0, heldRight: 0 }),
        step(rt, _scene, _state, _dt, input) {
          if (input.justPressed.has('Space')) rt.jumps += 1;
          if (input.keys.has('ArrowRight')) rt.heldRight += 1;
        },
      },
      render({ runtime }) {
        if (runtime) snapsB.push({ ...runtime });
      },
    });

    const hostA = pluginA.createHost({ registry });
    const hostB = pluginB.createHost({ registry });
    hostA.authoring?.attachSurfaceElement?.('main', envA.container as unknown as HTMLElement);
    hostB.authoring?.attachSurfaceElement?.('main', envB.container as unknown as HTMLElement);

    const canvasA = envA.container.children[0] as MockDomNode;
    const canvasB = envB.container.children[0] as MockDomNode;
    assert.equal(canvasA.tabIndex, 0);
    assert.equal(canvasB.tabIndex, 0);

    // Both enter Preview -> hostA (first active) gets initial focus
    hostA.send({ kind: 'setMode', mode: 'preview' });
    hostB.send({ kind: 'setMode', mode: 'preview' });

    // Press Space + hold ArrowRight -> ONLY hostA should receive them!
    fireKeyDown('Space');
    fireKeyDown('ArrowRight');
    drainFrame(16.6);
    assert.equal(snapsA[snapsA.length - 1]?.jumps, 1);
    assert.equal(snapsA[snapsA.length - 1]?.heldRight, 1);
    assert.equal(snapsB[snapsB.length - 1]?.jumps, 0);
    assert.equal(snapsB[snapsB.length - 1]?.heldRight, 0);

    // Click canvasB -> clears held keys on hostA and transfers focus exclusively to hostB!
    canvasB.dispatch('pointerdown');
    fireKeyDown('Space');
    drainFrame(33.3);
    assert.equal(snapsA[snapsA.length - 1]?.jumps, 1, 'hostA must not receive Space after hostB focused');
    assert.equal(snapsA[snapsA.length - 1]?.heldRight, 1, 'hostA held ArrowRight must clear on focus transfer');
    assert.equal(snapsB[snapsB.length - 1]?.jumps, 1, 'hostB must receive Space after pointerdown');

    fireKeyUp('Space');
    fireKeyUp('ArrowRight');

    // Disposing focused hostB hands focus cleanly back to remaining hostA
    hostB.dispose();
    fireKeyDown('Space');
    drainFrame(50.0);
    assert.equal(snapsA[snapsA.length - 1]?.jumps, 2, 'hostA regains focus after hostB disposes');

    hostA.dispose();
    assert.equal(winListeners.get('keydown')?.size ?? 0, 0, 'zero leaked window keydown listeners');
  } finally {
    (globalThis as Record<string, unknown>).window = prevWindow;
    globalThis.requestAnimationFrame = prevRaf;
    globalThis.cancelAnimationFrame = prevCancel;
  }
});
