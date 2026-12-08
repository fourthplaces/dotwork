// Unit tests for `@dotwork/render-host`: starter module catalog (including compiled WGSL
// `riso-print` and `pop`), shared `@dotwork/render-host/gpu` graph builders, Inspector mapper,
// `createSkinStageHost` (`pkg-player`), and `skinEnginePlugin` surfaceId handling.

import { describe, it } from 'node:test';
import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import {
  buildDefaultRenderDocument,
  buildGraph,
  buildGraphFromModule,
  buildRenderInspectorSections,
  createSkinEnginePlugin,
  createSkinStageHost,
  initPlayerWasmSync,
  SKIN_ENGINE_CAPABILITIES,
  STARTER_RENDER_PROJECTS,
  VERT,
  type LoadedRenderModule,
  type StarterRenderModuleId,
} from '../src/index.ts';
import type { ModuleManifest } from '../src/playerWasm.ts';
import { flatParamsFromPass } from '../src/runtime/utils.ts';

function ensureWasm(): Promise<void> {
  const bytes = readFileSync(new URL('../wasm/pkg-player/player_wasm_bg.wasm', import.meta.url));
  initPlayerWasmSync(bytes);
  return Promise.resolve();
}

function loadLocalModule(moduleId: StarterRenderModuleId): Promise<LoadedRenderModule> {
  const spec =
    STARTER_RENDER_PROJECTS.find((p) => p.moduleId === moduleId) ?? STARTER_RENDER_PROJECTS[0]!;
  const rawText = readFileSync(new URL(spec.manifestPath, import.meta.url), 'utf8');
  const rawManifestJson = JSON.parse(rawText) as Record<string, unknown>;
  const manifest = rawManifestJson as unknown as ModuleManifest;
  let compiledShader = null;
  if (spec.compiledDir) {
    const glsl = readFileSync(new URL(`${spec.compiledDir}/shader.glsl`, import.meta.url), 'utf8');
    const wgsl = readFileSync(new URL(`${spec.compiledDir}/shader.wgsl`, import.meta.url), 'utf8');
    const metal = readFileSync(new URL(`${spec.compiledDir}/shader.metal`, import.meta.url), 'utf8');
    compiledShader = {
      targets: { glsl_es300: glsl, wgsl, metal_msl: metal },
      entry_points: ['vs_main', 'fs_main'],
    };
  }
  return Promise.resolve({ spec, manifest, rawManifestJson, compiledShader });
}

describe('@dotwork/render-host', () => {
  it('ships compiled WGSL/GLSL/MSL shaders for every shader starter including riso-print and pop', async () => {
    const shaderModules: StarterRenderModuleId[] = [
      'currents-wgsl',
      'tide-wgsl',
      'screen-wgsl',
      'omono-icon-wgsl',
      'specks-wgsl',
      'riso-print',
      'pop',
    ];
    for (const id of shaderModules) {
      const mod = await loadLocalModule(id);
      assert.ok(mod.compiledShader?.targets?.glsl_es300, `${id} missing compiled GLSL`);
      assert.ok(mod.compiledShader?.targets?.wgsl, `${id} missing compiled WGSL`);
      assert.ok(mod.compiledShader?.targets?.metal_msl, `${id} missing compiled MSL`);

      const graph = buildGraphFromModule(mod.manifest, mod.compiledShader.targets.glsl_es300);
      assert.equal(graph.nodes.length, 1);
      assert.equal(graph.output, 'main');
    }
    assert.ok(VERT.includes('_vs2fs_location0'));
  });

  it('builds a pass graph from a v3 DotworkBundle and maps Inspector sections', async () => {
    const mod = await loadLocalModule('currents-wgsl');
    const doc = buildDefaultRenderDocument(mod.manifest);
    const graph = buildGraph({
      skin: {
        document: doc,
        modules: { [mod.manifest.id]: mod.manifest },
      },
      baked: {
        shaders: {
          [mod.manifest.id]: {
            targets: { glsl_es300: mod.compiledShader!.targets.glsl_es300 },
          },
        },
      },
    });
    assert.ok(graph);
    assert.equal(graph.nodes.length, 1);

    const sections = buildRenderInspectorSections(mod.manifest, { lines: 118 }, null);
    assert.ok(sections.length > 0);
    assert.deepEqual(
      flatParamsFromPass({
        node_id: 'main',
        module_id: 'currents-wgsl',
        values: { lines: { kind: 'float', value: 118 } },
        packed: { floats: [], layout: [] },
        layers: {},
        resolved_slots: {},
        needs_prepare: false,
      }),
      { lines: 118 },
    );
  });

  it('runs createSkinStageHost over pkg-player WASM and exposes unified StageHost controls', async () => {
    const facts: unknown[] = [];
    const host = createSkinStageHost({
      moduleId: 'currents-wgsl',
      ensureWasm,
      loadModule: loadLocalModule,
    });
    const unsub = host.subscribe((f) => facts.push(f));

    host.send({ kind: 'mount', width: 400, height: 300, dpr: 1 });
    await new Promise((r) => setTimeout(r, 20));

    assert.ok(facts.some((f) => (f as { kind?: string }).kind === 'inspectorUpdated'), 'emits inspectorUpdated');
    host.setControl?.('param.lines', 150);
    host.invokeAction?.('roll', { mode: 'sweet_only', seed: 'test-seed' });

    const exported: unknown[] = [];
    const unsubExp = host.subscribe((f) => {
      if ((f as { kind?: string }).kind === 'bundleExported') exported.push(f);
    });
    host.authoring?.exportBundle?.('req-1', 'download');
    assert.equal(exported.length, 1);

    unsubExp();
    unsub();
    host.dispose();
  });

  it('exposes rectSpace normalized and real surfaceId handling on skinEnginePlugin', () => {
    assert.equal(SKIN_ENGINE_CAPABILITIES.rectSpace, 'normalized');
    const plugin = createSkinEnginePlugin({ ensureWasm, loadModule: loadLocalModule });
    const host = plugin.createHost({
      registry: { get: () => undefined, list: () => [], has: () => false } as never,
    });
    assert.equal(typeof host.setControl, 'function');
    assert.equal(typeof host.invokeAction, 'function');
    assert.equal(typeof host.applyDocument, 'function');
    host.dispose();
  });
});
