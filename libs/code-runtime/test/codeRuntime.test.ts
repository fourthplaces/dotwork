import assert from 'node:assert/strict';
import test from 'node:test';
import {
  createBehaviorRunner,
  guardEnginePlugin,
  mountGuardedBackingComponent,
  type BackingComponentContext,
  type CodeRuntimeError,
} from '../src/index.ts';
import { createSignalBus, RenderEngineRegistry } from '@dotwork/stage-protocol';

interface MockEl {
  tagName: string;
  style: Record<string, string>;
  children: MockEl[];
  setAttribute: (k: string, v: string) => void;
  getAttribute: (k: string) => string | null;
  appendChild: (child: MockEl) => MockEl;
  addEventListener: (type: string, fn: () => void) => void;
  click: () => void;
  textContent: string;
  ownerDocument: Document;
}

function createMockElement(tag: string): MockEl {
  const attrs = new Map<string, string>();
  const children: MockEl[] = [];
  const listeners = new Map<string, Array<() => void>>();
  let _text = '';
  const el: MockEl = {
    tagName: tag.toUpperCase(),
    style: {} as Record<string, string>,
    children,
    setAttribute(k: string, v: string) {
      attrs.set(k, v);
    },
    getAttribute(k: string) {
      return attrs.get(k) ?? null;
    },
    appendChild(child: MockEl) {
      children.push(child);
      return child;
    },
    addEventListener(type: string, fn: () => void) {
      const list = listeners.get(type) ?? [];
      list.push(fn);
      listeners.set(type, list);
    },
    click() {
      for (const fn of listeners.get('click') ?? []) fn();
    },
    get textContent() {
      return _text;
    },
    set textContent(v: string) {
      _text = v;
      if (v === '') children.length = 0;
    },
    ownerDocument: null as unknown as Document,
  };
  return el;
}

function createMockDom() {
  const doc = {
    createElement(tag: string) {
      const el = createMockElement(tag);
      el.ownerDocument = doc as unknown as Document;
      return el;
    },
  };
  return doc as unknown as Document;
}

test('mountGuardedBackingComponent supports update, renderMode, mountSlot, and isolates throws', () => {
  const doc = createMockDom();
  const root = doc.createElement('div');
  const slotMounts: string[] = [];
  const updates: Array<{ zoom: unknown; mode: string }> = [];

  const ctx: BackingComponentContext = {
    el: root,
    renderMode: 'canvas',
    mountSlot(name, outletEl) {
      slotMounts.push(`${name}:${outletEl.tagName}`);
      return () => slotMounts.push(`unmount:${name}`);
    },
    emit() {},
    setVariant() {},
    getSiblingRects: () => [],
  };

  let unmountPin: (() => void) | null = null;
  const handle = mountGuardedBackingComponent({
    moduleName: 'interactive-map.ts',
    module: {
      mount(c, props) {
        const outlet = c.el.ownerDocument.createElement('div');
        c.el.appendChild(outlet);
        unmountPin = c.mountSlot('pin', outlet);
        updates.push({ zoom: props.zoom, mode: c.renderMode });
        return {
          update(nextProps, _nextVariants, mode) {
            updates.push({ zoom: nextProps.zoom, mode });
          },
          unmount() {
            unmountPin?.();
          },
        };
      },
    },
    ctx,
    initialProps: { zoom: 12 },
    initialVariants: {},
  });

  assert.equal(handle.getError(), null);
  assert.deepEqual(slotMounts, ['pin:DIV']);
  handle.update({ zoom: 16 }, {}, 'preview');
  assert.deepEqual(updates, [
    { zoom: 12, mode: 'canvas' },
    { zoom: 16, mode: 'preview' },
  ]);
  handle.unmount();
  assert.deepEqual(slotMounts, ['pin:DIV', 'unmount:pin']);

  // Throwing script renders an inline error card with Fix with AI callback instead of crashing
  const errContainer = doc.createElement('div');
  const seenErrors: CodeRuntimeError[] = [];
  let aiFixRequested = false;
  const broken = mountGuardedBackingComponent({
    moduleName: 'broken-widget.ts',
    module: {
      mount() {
        throw new Error('Cannot read properties of undefined');
      },
    },
    ctx: { ...ctx, el: errContainer },
    initialProps: {},
    initialVariants: {},
    onError: (e) => seenErrors.push(e),
    onRequestAiFix: () => {
      aiFixRequested = true;
    },
  });

  assert.equal(seenErrors.length, 1);
  assert.equal(seenErrors[0].phase, 'mount');
  assert.equal(broken.getError()?.message, 'Cannot read properties of undefined');
  const card = errContainer.children[0] as unknown as ReturnType<typeof createMockElement>;
  assert.equal(card.getAttribute('data-dotwork-code-error'), 'true');
  const fixBtn = card.children[2] as unknown as ReturnType<typeof createMockElement>;
  fixBtn.click();
  assert.equal(aiFixRequested, true);
});

test('createBehaviorRunner runs portable behavior.js zero-DOM and blocks browser globals', () => {
  const behaviorJs = `
    var __dotworkBehavior = {
      onTick: function(world, input, dt) {
        var hasDom = typeof window !== "undefined" || typeof document !== "undefined" || typeof fetch !== "undefined";
        world.setParam("hasDom", hasDom);
        var x = input.pointerX != null ? input.pointerX : 0.5;
        world.setParam("orbPull", Math.round((x + dt) * 100) / 100);
        if (input.pointerDown) {
          world.snapThread("tether-1", x, input.pointerY || 0);
          world.fireCue("orbSnap", { force: 1 });
        }
      },
      onEvent: function(world, event) {
        if (event === "reset") {
          world.setVariant("calm", true);
          world.goToScene("intro");
        }
      }
    };
  `;

  const runner = createBehaviorRunner(behaviorJs);
  assert.equal(runner.lastError(), null);

  const cmds = runner.tick(0.05, { time: 1.0, pointerX: 0.7, pointerY: 0.4, pointerDown: true });
  assert.deepEqual(cmds, [
    { kind: 'setParam', name: 'hasDom', value: false },
    { kind: 'setParam', name: 'orbPull', value: 0.75 },
    { kind: 'snapThread', id: 'tether-1', x: 0.7, y: 0.4 },
    { kind: 'fireCue', name: 'orbSnap', payload: { force: 1 } },
  ]);

  const evCmds = runner.dispatchEvent('reset');
  assert.deepEqual(evCmds, [
    { kind: 'setVariant', name: 'calm', active: true },
    { kind: 'goToScene', scene: 'intro' },
  ]);

  runner.dispose();
});

test('guardEnginePlugin isolates broken vibe-coded engines and forwards SignalBus + dropActions', () => {
  const doc = createMockDom();
  const container = doc.createElement('div');
  const errors: CodeRuntimeError[] = [];

  const brokenPlugin = guardEnginePlugin(
    {
      targetId: 'custom/broken-sim',
      capabilities: {
        targetId: 'custom/broken-sim',
        label: 'Broken Sim',
        clockModel: 'simulation',
        supportsNodeRects: true,
        supportsComputedProps: false,
        supportsVariants: false,
        supportsTimeline: false,
        supportsScenes: false,
        supportsDrivers: true,
        supportsCues: false,
        supportsRollSweep: false,
        supportsCutout: false,
        supportsMultiSurface: false,
        supportsChildMounts: false,
        supportsBundleExport: false,
      },
      dropActions: () => [
        { id: 'stamp', label: 'Stamp onto Canvas', defaultAction: true },
      ],
      createHost() {
        return {
          send() {
            throw new Error('Shader uniform exploded');
          },
          subscribe: () => () => {},
          dispose() {},
          authoring: {
            attachSurfaceElement() {},
          },
        };
      },
    },
    { onError: (e) => errors.push(e) },
  );

  const reg = new RenderEngineRegistry();
  reg.register(brokenPlugin);
  assert.equal(brokenPlugin.dropActions?.('image').length, 1);

  const bus = createSignalBus({ wetness: 0.5 });
  const seenSignals: unknown[] = [];
  bus.subscribe('wetness', (v) => seenSignals.push(v));
  bus.set('wetness', 0.9);
  assert.deepEqual(seenSignals, [0.9]);

  const host = reg.createHost('custom/broken-sim', { signals: bus });
  assert.ok(host);
  host.authoring?.attachSurfaceElement?.('main', container);
  host.send({ kind: 'resetSim' });

  assert.equal(errors.length, 1);
  assert.equal(errors[0].message, 'Shader uniform exploded');
  const card = container.children[0] as unknown as MockEl;
  assert.equal(card.getAttribute('data-dotwork-code-error'), 'true');
});

test('createBehaviorRunner supports hitTest, setActorTransform, listActors, and keyboard input', () => {
  const behaviorJs = `
    var __dotworkBehavior = {
      onTick: function(world, input, dt) {
        var hit = world.hitTest(input.pointerX || 0, input.pointerY || 0);
        if (hit && input.pointerDown) {
          world.setActorTransform(hit, { x: input.pointerX, y: input.pointerY, scale: 1.15 });
        }
        if (input.keys && input.keys.indexOf("ArrowRight") >= 0) {
          var cur = world.getActorTransform("orb_a") || { x: 0.25, y: 0.5 };
          world.setActorTransform("orb_a", { x: Math.round((cur.x + 0.1 * dt) * 1000) / 1000, y: cur.y });
        }
      }
    };
  `;

  const runner = createBehaviorRunner(behaviorJs);
  runner.setActorSnapshot([
    { id: 'orb_a', x: 0.18, y: 0.43, width: 0.14, height: 0.14 },
    { id: 'orb_b', x: 0.68, y: 0.43, width: 0.14, height: 0.14 },
  ]);

  const dragCmds = runner.tick(0.016, {
    time: 0.1,
    pointerX: 0.25,
    pointerY: 0.5,
    pointerDown: true,
    keys: [],
  });
  assert.deepEqual(dragCmds, [
    { kind: 'setActorTransform', id: 'orb_a', transform: { x: 0.25, y: 0.5, scale: 1.15 } },
  ]);

  const keyCmds = runner.tick(0.5, {
    time: 0.6,
    pointerX: 0.0,
    pointerY: 0.0,
    pointerDown: false,
    keys: ['ArrowRight'],
  });
  assert.deepEqual(keyCmds, [
    { kind: 'setActorTransform', id: 'orb_a', transform: { x: 0.3, y: 0.5, scale: 1.15 } },
  ]);
  runner.dispose();
});
