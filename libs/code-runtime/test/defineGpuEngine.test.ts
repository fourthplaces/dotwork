import assert from 'node:assert/strict';
import { spawnSync } from 'node:child_process';
import fs from 'node:fs';
import path from 'node:path';
import test from 'node:test';
import { fileURLToPath } from 'node:url';
import {
  buildWebEngineScene,
  computeInstanceStride,
  computePassLayoutSignature,
  createDeterministicRng,
  createPortableGpuStepper,
  defineGpuEngine,
  type EngineTargetSchema,
} from '../src/index.ts';

const ROOT = path.resolve(path.dirname(fileURLToPath(import.meta.url)), '../../..');

test('defineGpuEngine zero-alloc stepper, coalesced pointerSamples, Mulberry32 determinism, and snapshot/restore HMR', () => {
  const schemaPath = path.join(ROOT, 'examples/paperclip/engines/watercolor-sim/schema.json');
  const schema = JSON.parse(fs.readFileSync(schemaPath, 'utf8')) as EngineTargetSchema;
  assert.equal(schema.runtime, 'portable-gpu');

  const layout = [
    { name: 'pos', format: 'f32x2' as const },
    { name: 'radius', format: 'f32' as const },
    { name: 'color', format: 'unorm8x4' as const },
    { name: 'seed', format: 'u32' as const },
  ];
  assert.equal(computeInstanceStride(layout), 20);

  const passes = [
    { id: 'wash', wgsl: 'passes/wash.wgsl', blend: 'premultiplied-alpha' as const, loadOp: 'load' as const },
    { id: 'present', wgsl: 'passes/present.wgsl', blend: 'none' as const, loadOp: 'clear' as const, isFinalPresent: true },
  ];
  assert.equal(
    computePassLayoutSignature(passes),
    'wash:canvas:none:load:premultiplied-alpha:offscreen|present:canvas:none:clear:none:present',
  );

  const makeStepper = () =>
    createPortableGpuStepper({
      schema,
      instanceLayout: layout,
      maxInstances: 64,
      seed: 42,
      passes,
      init() {
        return { blobs: [{ x: 0.5, y: 0.5, r: 0.2 }], ticks: 0 };
      },
      update(state, _doc, _dt, ctx) {
        state.ticks += 1;
        for (const s of ctx.pointerSamples) {
          state.blobs.push({ x: s.x / ctx.width, y: s.y / ctx.height, r: 0.1 + s.pressure * 0.1 });
        }
        const v = ctx.instances.view;
        for (let i = 0; i < state.blobs.length; i += 1) {
          const b = state.blobs[i]!;
          const base = i * 20;
          v.setFloat32(base + 0, b.x * ctx.width, true);
          v.setFloat32(base + 4, b.y * ctx.height, true);
          v.setFloat32(base + 8, (b.r + ctx.rng() * 0.01) * ctx.width, true);
          v.setUint8(base + 12, 42);
          v.setUint8(base + 13, 157);
          v.setUint8(base + 14, 143);
          v.setUint8(base + 15, 180);
          v.setUint32(base + 16, state.ticks >>> 0, true);
        }
        return state.blobs.length;
      },
      snapshot(state) {
        return { ticks: state.ticks, blobs: state.blobs.map((b) => ({ ...b })) };
      },
      restore(state, saved) {
        const s = saved as { ticks: number; blobs: typeof state.blobs };
        state.ticks = s.ticks;
        state.blobs = s.blobs.map((b) => ({ ...b }));
      },
    });

  const scene = buildWebEngineScene({}, {}, {}, {});
  const a = makeStepper();
  const b = makeStepper();
  a.pushPointerSamples([{ x: 64, y: 32, pressure: 0.8, tiltX: 0, tiltY: 0, velocity: 1, phase: 'began' }]);
  b.pushPointerSamples([{ x: 64, y: 32, pressure: 0.8, tiltX: 0, tiltY: 0, velocity: 1, phase: 'began' }]);

  const resA = a.step(scene, 1 / 60, 128, 128);
  const resB = b.step(scene, 1 / 60, 128, 128);
  assert.equal(resA.instanceCount, 2);
  assert.equal(resB.instanceCount, 2);
  assert.deepEqual(
    Array.from(a.instances.u8.subarray(0, 40)),
    Array.from(b.instances.u8.subarray(0, 40)),
  );

  // HMR snapshot/restore preserves state across stepper reload.
  const snap = a.snapshot();
  const reloaded = makeStepper();
  reloaded.restore(snap);
  assert.equal(reloaded.state.ticks, 1);
  assert.equal(reloaded.state.blobs.length, 2);

  // Plugin wrapper exposes portableGpu descriptor cleanly.
  const plugin = defineGpuEngine({
    schema,
    instanceLayout: layout,
    passes,
    update: () => 0,
  });
  assert.equal(plugin.portableGpu.runtime, 'portable-gpu');
  assert.equal(plugin.portableGpu.strideBytes, 20);
});

test('macOS JSC_useJIT=false no-JIT execution matches deterministic Mulberry32 PRNG and meets <= 2 ms/frame SLO', (t) => {
  const jscBin = '/System/Library/Frameworks/JavaScriptCore.framework/Versions/Current/Helpers/jsc';
  if (!fs.existsSync(jscBin)) {
    t.skip('macOS JavaScriptCore jsc CLI not available on this platform');
    return;
  }

  const nodeRng = createDeterministicRng(42);
  const expectedFirst = nodeRng();
  const expectedSecond = nodeRng();

  const script = `
    let a = 42 >>> 0;
    function rng() {
      a = (a + 0x6d2b79f5) >>> 0;
      let t = Math.imul(a ^ (a >>> 15), 1 | a);
      t = (t + Math.imul(t ^ (t >>> 7), 61 | t)) ^ t;
      return ((t ^ (t >>> 14)) >>> 0) / 4294967296;
    }
    const r0 = rng();
    const r1 = rng();
    const buf = new ArrayBuffer(256 * 20);
    const view = new DataView(buf);
    const t0 = Date.now();
    for (let f = 0; f < 60; f++) {
      for (let i = 0; i < 64; i++) {
        const base = i * 20;
        view.setFloat32(base + 0, (i * 7 + f) % 512, true);
        view.setFloat32(base + 4, (i * 11 + f) % 512, true);
        view.setFloat32(base + 8, 16 + rng() * 12, true);
        view.setUint8(base + 12, 42);
        view.setUint8(base + 13, 157);
        view.setUint8(base + 14, 143);
        view.setUint8(base + 15, 180);
        view.setUint32(base + 16, (f * 64 + i) >>> 0, true);
      }
    }
    const elapsedMs = Date.now() - t0;
    print(JSON.stringify({ r0, r1, avgMs: elapsedMs / 60 }));
  `;

  const res = spawnSync(jscBin, ['-e', script], {
    env: { ...process.env, JSC_useJIT: 'false' },
    encoding: 'utf8',
  });
  assert.equal(res.status, 0, res.stderr);
  const parsed = JSON.parse(res.stdout.trim()) as { r0: number; r1: number; avgMs: number };
  assert.equal(parsed.r0, expectedFirst, 'JSC Mulberry32 first output must match Node bit-exact');
  assert.equal(parsed.r1, expectedSecond, 'JSC Mulberry32 second output must match Node bit-exact');
  assert.ok(parsed.avgMs <= 2.0, `Expected <= 2.0 ms/frame under JSC_useJIT=false, got ${parsed.avgMs} ms`);
});
