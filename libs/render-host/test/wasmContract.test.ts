// Release-blocking golden lock of the vendored dotwork-wasm bindings (Phase 2, step 1).
// Drives all 8 starter modules the production way (upgradeLegacyModuleJson, buildDefaultRenderDocument,
// WasmRenderStudio, exportStudioBundle normalization, pkg-studio + pkg-reader WasmRenderPlayer) and
// WasmStudioProject on the Rust example project, then compares to test/fixtures/wasm-contract.golden.json.
// The lock is written ONLY on request, once, against the original vendored binaries, and committed first:
//   (cd libs/render-host && DOTWORK_UPDATE_WASM_GOLDENS=1 pnpm exec tsx --test test/wasmContract.test.ts)
// Without the variable this test only reads and asserts; a missing lock fails.
import { it } from 'node:test';
import assert from 'node:assert/strict';
import { createHash } from 'node:crypto';
import { existsSync, mkdirSync, readFileSync, writeFileSync } from 'node:fs';
import { STARTER_RENDER_PROJECTS, buildDefaultRenderDocument, exportStudioBundle } from '../src/index.ts';
import type { CompiledShaderBundle, ModuleManifest, StudioDocument } from '../src/runtime/types.ts';
import * as studioPkg from '../wasm/pkg-studio/runtime_wasm.js';
import * as readerPkg from '../wasm/pkg-reader/runtime_wasm.js';

const SCHEMA = 'dotwork.render-host.wasm-contract/v1';
const GOLDEN = new URL('./fixtures/wasm-contract.golden.json', import.meta.url);
const UPDATE = process.env.DOTWORK_UPDATE_WASM_GOLDENS === '1';
const SRC = new URL('../src/modules.ts', import.meta.url); // spec.manifestPath / compiledDir are relative to it
const PROJECT_FIXTURE = new URL('../../rust/dotwork-runtime/tests/golden/project/examples.json', import.meta.url);
const VIEWPORT = JSON.stringify({ width: 640, height: 400, backing_scale: 2 });
const clock = (t: number, mode: 'paused' | 'free_running' = 'free_running') =>
  JSON.stringify({ transition_secs: t, cue_clock: { mode, secs: t }, ambient_secs: t, since_last_input_secs: t, calm: false });
const CLOCKS = [clock(0, 'paused'), clock(0.5), clock(2.25)];

const isObj = (v: unknown): v is Record<string, unknown> => typeof v === 'object' && v !== null && !Array.isArray(v);
const stable = (v: unknown): string =>
  Array.isArray(v)
    ? `[${v.map(stable).join(',')}]`
    : isObj(v)
      ? `{${Object.keys(v).sort().map((k) => `${JSON.stringify(k)}:${stable(v[k])}`).join(',')}}`
      : (JSON.stringify(v) ?? 'null');
const sig = (v: unknown) => createHash('sha256').update(stable(v)).digest('hex').slice(0, 16);
const call = (fn: () => string): unknown => {
  let text: string;
  try {
    text = fn();
  } catch (err) {
    return { threw: err instanceof Error ? err.message : String(err) };
  }
  try {
    return JSON.parse(text);
  } catch {
    return { text };
  }
};
const ids = (v: unknown) => (Array.isArray(v) ? v.map((x) => (isObj(x) ? (x.id ?? x.role ?? x.name) : x)) : v);
const plan = (p: unknown) =>
  isObj(p) && Array.isArray(p.passes)
    ? { sig: sig(p), frame: p.frame_uniforms, active: p.active_scene, schedule: p.schedule,
        passes: p.passes.map((x) => (isObj(x) ? `${x.module_id}:${sig(x.values)}:${sig(x.packed)}` : x)) }
    : p;
const iface = (v: unknown) =>
  isObj(v) && Array.isArray(v.params)
    ? { sig: sig(v), params: v.params.length, cues: ids(v.cues), drivers: ids(v.drivers), slots: ids(v.slots), roles: ids(v.roles) }
    : v;
const outcome = (v: unknown) => (isObj(v) && !('threw' in v) ? { sig: sig(v), outcome: v.outcome ?? null } : v);

it('locks vendored pkg-studio/pkg-reader outputs for all 8 starter modules and WasmStudioProject', () => {
  studioPkg.initSync({ module: readFileSync(new URL('../wasm/pkg-studio/runtime_wasm_bg.wasm', import.meta.url)) });
  readerPkg.initSync({ module: readFileSync(new URL('../wasm/pkg-reader/runtime_wasm_bg.wasm', import.meta.url)) });
  assert.equal(STARTER_RENDER_PROJECTS.length, 8);
  const actual: Record<string, unknown> = {};

  for (const spec of STARTER_RENDER_PROJECTS) {
    const rawText = readFileSync(new URL(spec.manifestPath, SRC), 'utf8');
    const raw = JSON.parse(rawText) as Record<string, unknown>;
    const manifest = JSON.parse(studioPkg.upgradeLegacyModuleJson(rawText)) as ModuleManifest;
    const targets: CompiledShaderBundle['targets'] = {};
    if (spec.compiledDir) {
      for (const [key, file] of [['glsl_es300', 'shader.glsl'], ['wgsl', 'shader.wgsl'], ['metal_msl', 'shader.metal']] as const) {
        const url = new URL(`${spec.compiledDir}/${file}`, SRC);
        if (existsSync(url)) targets[key] = readFileSync(url, 'utf8');
      }
    }
    const doc = buildDefaultRenderDocument(manifest, Object.keys(isObj(raw.presets) ? raw.presets : {})[0] ?? null);
    const studioDoc: StudioDocument = { revision: 0, published: doc, locked_params: [] };
    const studio = new studioPkg.WasmRenderStudio(JSON.stringify(studioDoc), JSON.stringify([manifest]));
    if (Object.keys(targets).length > 0) {
      studio.registerCompiledShaderJson(manifest.id, JSON.stringify({ targets, entry_points: ['vs_main', 'fs_main'] }));
    }
    for (const inp of Array.isArray(raw.inputs) ? (raw.inputs as Array<Record<string, unknown>>) : []) {
      if (typeof inp.id === 'string' && (inp.type === 'text' || inp.id === 'headline') && typeof inp.default === 'string') {
        studio.executeJson('designer', '"human"', JSON.stringify({ cmd: 'set_input', slot: inp.id, value: { kind: 'text', text: inp.default } }));
      }
    }
    const live = CLOCKS.map((c) => plan(call(() => studio.evaluateLiveJson(VIEWPORT, c))));
    const catalog = call(() => studio.commandCatalogJson());
    const studioDocument = sig(call(() => studio.getDocumentJson()));
    const exported = exportStudioBundle(studio, {}); // production JSON.parse/stringify normalization
    studio.free();
    if (!exported.ok) assert.fail(`${spec.moduleId}: export failed: ${exported.message}`);
    const bundle = JSON.parse(exported.bundleJson) as Record<string, unknown>;
    const runPlayer = (p: studioPkg.WasmRenderPlayer | readerPkg.WasmRenderPlayer) => {
      const out = {
        iface: iface(call(() => p.getInterfaceJson())),
        ticks: CLOCKS.map((c) => plan(call(() => p.tickJson(VIEWPORT, c)))),
        driver: outcome(call(() => p.setDriverJson('scroll', JSON.stringify({ kind: 'scalar', value: 0.75 }), CLOCKS[0]))),
        afterDriver: plan(call(() => p.tickJson(VIEWPORT, CLOCKS[1]))),
      };
      p.free();
      return out;
    };
    const studioPlayer = runPlayer(new studioPkg.WasmRenderPlayer(exported.bundleJson));
    const readerPlayer = runPlayer(new readerPkg.WasmRenderPlayer(exported.bundleJson));
    actual.catalogNames ??= isObj(catalog) && Array.isArray(catalog.commands) ? catalog.commands.map((x) => (isObj(x) ? x.name : x)) : catalog;
    actual[spec.moduleId] = {
      manifest: sig(manifest),
      shaderTargets: Object.keys(targets).sort(),
      document: { sig: sig(doc), scenes: ids(doc.scenes), drivers: ids(doc.interface.drivers) },
      studioDocument,
      live,
      catalog: sig(catalog),
      bundle: {
        sig: sig(bundle), keys: Object.keys(bundle).sort(), schema: bundle.schema,
        modules: isObj(bundle.modules) ? Object.keys(bundle.modules).sort() : null,
        shaders: isObj(bundle.shaders) ? Object.fromEntries(Object.entries(bundle.shaders).map(([k, s]) => [k, sig(s)])) : null,
      },
      studioPlayer,
      readerPlayer: stable(readerPlayer) === stable(studioPlayer) ? 'same-as-studioPlayer' : readerPlayer,
    };
  }

  const project = new studioPkg.WasmStudioProject(studioPkg.upgradeProjectJson(readFileSync(PROJECT_FIXTURE, 'utf8')));
  const snapshot = () => {
    const s = call(() => project.snapshotJson());
    if (!isObj(s) || !isObj(s.project) || !Array.isArray(s.project.canvases)) return s;
    return { sig: sig(s), revision: s.revision, selected: s.selected_canvas, can_undo: s.can_undo, can_redo: s.can_redo,
      canvases: s.project.canvases.map((c) => (isObj(c) ? `${c.id}:${c.title}` : c)) };
  };
  const exec = (cmd: unknown) => ({ response: outcome(call(() => project.executeJson(JSON.stringify(cmd)))), snapshot: snapshot() });
  const initial = snapshot();
  const timeline = [0, 1, 2.5, 6, 100].map((t) => {
    const f = call(() => project.evaluateTimelineJson(t));
    return isObj(f) && !('threw' in f) ? { t, sig: sig(f), total: f.total_secs, active: f.active } : { t, f };
  });
  const rename = exec({ cmd: 'rename_canvas', canvas_id: 'pop', title: 'Draft' });
  const undo = exec({ cmd: 'undo' });
  const redo = exec({ cmd: 'redo' });
  const rejected = exec({ cmd: 'rename_canvas', canvas_id: 'missing-canvas', title: 'Nope' });
  project.free();
  const drafted = (r: { snapshot: unknown }) => JSON.stringify(r.snapshot).includes('"pop:Draft"');
  assert.ok(drafted(rename) && !drafted(undo) && drafted(redo), 'rename_canvas / undo / redo must round-trip');
  actual.project = { initial, timeline, rename, undo, redo, rejected };

  const normalized = JSON.parse(JSON.stringify(actual)) as unknown;
  if (UPDATE) {
    mkdirSync(new URL('./fixtures/', import.meta.url), { recursive: true });
    writeFileSync(GOLDEN, `${JSON.stringify({ schema: SCHEMA, contract: normalized }, null, 2)}\n`);
  }
  assert.ok(existsSync(GOLDEN), 'missing test/fixtures/wasm-contract.golden.json: generate it once against the vendored binaries with DOTWORK_UPDATE_WASM_GOLDENS=1');
  const golden = JSON.parse(readFileSync(GOLDEN, 'utf8')) as { schema?: string; contract?: unknown };
  assert.equal(golden.schema, SCHEMA);
  assert.deepStrictEqual(normalized, golden.contract);
});
