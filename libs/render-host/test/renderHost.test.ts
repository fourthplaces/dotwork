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
import { PortableGpuWebGL2Runner, PortableGpuWebGPURunner, resolvePassInstanceLayout } from '../src/gpu/index.ts';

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

  it('T43: PortableGpuWebGL2Runner binds multi-texture sampler uniforms via uniform1i, clears both ping-pong FBOs, and frees partial objects on error', () => {
    const boundUniforms: Array<[unknown, number]> = [];
    const clearedFbos: unknown[] = [];
    const deletedTextures: unknown[] = [];
    const deletedFbos: unknown[] = [];
    let activeFbo: unknown = null;
    let nextId = 1;
    let failFboComplete = false;

    const mockGl = {
      VERTEX_SHADER: 0x8b31,
      FRAGMENT_SHADER: 0x8b30,
      COMPILE_STATUS: 0x8b81,
      LINK_STATUS: 0x8b82,
      ACTIVE_UNIFORMS: 0x8b86,
      SAMPLER_2D: 0x8b5e,
      INT_SAMPLER_2D: 0x8dca,
      UNSIGNED_INT_SAMPLER_2D: 0x8dd2,
      INVALID_INDEX: 0xffffffff,
      TEXTURE_2D: 0x0de1,
      TEXTURE0: 0x84c0,
      TEXTURE_MIN_FILTER: 0x2801,
      TEXTURE_MAG_FILTER: 0x2800,
      TEXTURE_WRAP_S: 0x2802,
      TEXTURE_WRAP_T: 0x2803,
      LINEAR: 0x2601,
      NEAREST: 0x2600,
      CLAMP_TO_EDGE: 0x812f,
      REPEAT: 0x2901,
      RGBA: 0x1908,
      RGBA8: 0x8058,
      SRGB8_ALPHA8: 0x8c43,
      RGBA16F: 0x881a,
      UNSIGNED_BYTE: 0x1401,
      HALF_FLOAT: 0x140b,
      UNIFORM_BUFFER: 0x8a11,
      DYNAMIC_DRAW: 0x88e8,
      FRAMEBUFFER: 0x8d40,
      COLOR_ATTACHMENT0: 0x8ce0,
      FRAMEBUFFER_COMPLETE: 0x8cd5,
      COLOR_BUFFER_BIT: 0x4000,
      TRIANGLES: 0x0004,
      BLEND: 0x0be2,
      getExtension: () => ({}),
      createBuffer: () => ({ id: `buf-${nextId++}` }),
      deleteBuffer: () => {},
      createTexture: () => ({ id: `tex-${nextId++}` }),
      deleteTexture: (t: unknown) => deletedTextures.push(t),
      createFramebuffer: () => ({ id: `fbo-${nextId++}` }),
      deleteFramebuffer: (f: unknown) => deletedFbos.push(f),
      createShader: () => ({ id: `sh-${nextId++}` }),
      shaderSource: () => {},
      compileShader: () => {},
      getShaderParameter: () => true,
      deleteShader: () => {},
      createProgram: () => ({ id: `prog-${nextId++}` }),
      attachShader: () => {},
      linkProgram: () => {},
      getProgramParameter: (_p: unknown, pname: number) => (pname === 0x8b86 ? 2 : true),
      getActiveUniform: (_p: unknown, idx: number) =>
        idx === 0
          ? { name: '_group_0_binding_4_fs', type: 0x8b5e }
          : { name: '_group_0_binding_2_fs', type: 0x8b5e },
      getUniformLocation: (_p: unknown, name: string) => ({ name }),
      getUniformBlockIndex: () => 0xffffffff,
      uniformBlockBinding: () => {},
      deleteProgram: () => {},
      createVertexArray: () => ({ id: `vao-${nextId++}` }),
      bindVertexArray: () => {},
      deleteVertexArray: () => {},
      bindTexture: () => {},
      texParameteri: () => {},
      texImage2D: () => {},
      bindFramebuffer: (_t: number, fbo: unknown) => {
        activeFbo = fbo;
      },
      framebufferTexture2D: () => {},
      checkFramebufferStatus: () => (failFboComplete ? 0x8cd6 : 0x8cd5),
      bindBuffer: () => {},
      bufferData: () => {},
      bindBufferBase: () => {},
      viewport: () => {},
      clearColor: () => {},
      clear: () => {
        if (activeFbo) clearedFbos.push(activeFbo);
      },
      disable: () => {},
      enable: () => {},
      useProgram: () => {},
      activeTexture: () => {},
      uniform1i: (loc: unknown, unit: number) => boundUniforms.push([loc, unit]),
      drawArrays: () => {},
    } as unknown as WebGL2RenderingContext;

    const runner = new PortableGpuWebGL2Runner(mockGl, [
      {
        id: 'fb',
        glslEs300Vs: '#version 300 es\nvoid main(){}',
        glslEs300Fs: '#version 300 es\nvoid main(){}',
        glslVertexUboBlocks: [],
        glslFragmentUboBlocks: [],
        feedback: true,
        loadOp: 'load',
      },
    ]);
    runner.setStaticTexture({
      id: 'grain',
      width: 1,
      height: 1,
      pixels: new Uint8Array([255, 255, 255, 255]),
    });

    runner.draw(16, 16, { frameUniformBytes: new Uint8Array(16) });
    assert.deepEqual(
      boundUniforms,
      [
        [{ name: '_group_0_binding_2_fs' }, 0],
        [{ name: '_group_0_binding_4_fs' }, 1],
      ],
      'sampler uniforms must be sorted by binding and bound to units 0 and 1 via uniform1i',
    );

    clearedFbos.length = 0;
    runner.clearOffscreen();
    assert.equal(clearedFbos.length, 2, 'clearOffscreen must clear both ping-pong FBOs');

    // Resize under FBO-incomplete error must free partial texture & framebuffer
    deletedTextures.length = 0;
    deletedFbos.length = 0;
    failFboComplete = true;
    assert.throws(() => runner.draw(32, 32, { frameUniformBytes: new Uint8Array(16) }));
    assert.ok(deletedTextures.length >= 3, 'previous + partial textures must be deleted');
    assert.ok(deletedFbos.length >= 3, 'previous + partial FBOs must be deleted');

    runner.dispose();
  });

  it('resolvePassInstanceLayout unpacks nested dotwork-compiler instanceLayout and flat attributes', () => {
    const nested = resolvePassInstanceLayout({
      instanceLayout: {
        strideBytes: 48,
        metalBufferIndex: 1,
        attributes: [
          { name: 'pos', location: 0, format: 'f32x4', offsetBytes: 0 },
          { name: 'color', location: 1, format: 'unorm8x4', offsetBytes: 16 },
        ],
      },
    });
    assert.ok(nested);
    assert.equal(nested.strideBytes, 48);
    assert.equal(nested.attributes.length, 2);

    const flat = resolvePassInstanceLayout({
      instanceStrideBytes: 32,
      instanceAttributes: [{ name: 'a', location: 0, format: 'f32x2', offsetBytes: 0 }],
    });
    assert.ok(flat);
    assert.equal(flat.strideBytes, 32);
    assert.equal(resolvePassInstanceLayout({}), null);
  });

  it('PortableGpuWebGPURunner uses explicit GPUBindGroupLayout, caches GPUBindGroups on steady-state frames, and invalidates on resize', async () => {
    let bindGroupCount = 0;
    let nextTexId = 1;
    const explicitLayouts: Array<{ entries: Array<{ binding: number }> }> = [];
    const pipelineLayouts: Array<{ bindGroupLayouts: unknown[] }> = [];
    const mockDevice = {
      limits: { minUniformBufferOffsetAlignment: 256 },
      queue: { writeBuffer() {}, writeTexture() {}, copyExternalImageToTexture() {}, submit() {} },
      lost: new Promise(() => {}),
      createShaderModule: () => ({}),
      createBindGroupLayout: (desc: { entries: Array<{ binding: number }> }) => {
        explicitLayouts.push(desc);
        return { explicitBindings: desc.entries.map((e) => e.binding) };
      },
      createPipelineLayout: (desc: { bindGroupLayouts: unknown[] }) => {
        pipelineLayouts.push(desc);
        return { pipelineLayoutFor: desc.bindGroupLayouts };
      },
      createRenderPipelineAsync: async (desc: { layout: unknown }) => {
        assert.notEqual(desc.layout, 'auto', 'must use explicit GPUPipelineLayout so unused uniform bindings (e.g. brushwork_bloom_v params) never fail WebGPU validation');
        return { getBindGroupLayout: () => { throw new Error('auto getBindGroupLayout must not be called when explicit layout exists'); } };
      },
      createBuffer: () => ({ destroy() {} }),
      createSampler: () => ({}),
      createTexture: (desc: { size: [number, number, number] }) => {
        const id = nextTexId++;
        const view = { viewId: id };
        return { width: desc.size[0], height: desc.size[1], createView: () => view, destroy() {} };
      },
      createBindGroup: (desc: { layout: { explicitBindings?: number[] }; entries: Array<{ binding: number }> }) => {
        // Spec-accurate validation: every entry binding must exist in the explicit GPUBindGroupLayout!
        const allowed = new Set(desc.layout.explicitBindings ?? []);
        assert.equal(desc.entries.length, allowed.size, 'bind group entry count must match layout');
        for (const e of desc.entries) {
          assert.ok(allowed.has(e.binding), `binding ${e.binding} missing from explicit GPUBindGroupLayout`);
        }
        bindGroupCount += 1;
        return { bg: bindGroupCount };
      },
      createCommandEncoder: () => ({
        beginRenderPass: () => ({
          setPipeline() {},
          setBindGroup() {},
          setVertexBuffer() {},
          draw() {},
          end() {},
        }),
        finish: () => ({}),
      }),
    };
    const shared = {
      device: mockDevice,
      format: 'bgra8unorm',
      sampler: { sampler: 1 },
      clearView: { clear: 1 },
    } as unknown as Parameters<typeof PortableGpuWebGPURunner.createWithShared>[0];
    const ctx = {
      configure() {},
      getCurrentTexture: () => ({ createView: () => ({ surface: true }) }),
    };

    const runner = await PortableGpuWebGPURunner.createWithShared(shared, ctx, [
      {
        id: 'strokes',
        wgsl: '// strokes',
        glslEs300Vs: '',
        glslEs300Fs: '',
        glslVertexUboBlocks: [],
        glslFragmentUboBlocks: [],
      },
      {
        id: 'present',
        wgsl: '// present',
        inputs: ['strokes'],
        isFinalPresent: true,
        glslEs300Vs: '',
        glslEs300Fs: '',
        glslVertexUboBlocks: [],
        glslFragmentUboBlocks: [],
      },
    ]);

    assert.equal(explicitLayouts.length, 2, 'must build one explicit GPUBindGroupLayout per pass');
    assert.deepEqual(explicitLayouts[0]!.entries.map((e) => e.binding), [0, 1]);
    assert.deepEqual(explicitLayouts[1]!.entries.map((e) => e.binding), [0, 1, 2, 3]);
    assert.equal(pipelineLayouts.length, 2);

    const frame = new Uint8Array(64);
    runner.draw(320, 240, { frameUniformBytes: frame });
    assert.equal(bindGroupCount, 2, 'initial draw creates 1 bind group per pass');

    runner.draw(320, 240, { frameUniformBytes: frame });
    runner.draw(320, 240, { frameUniformBytes: frame });
    assert.equal(bindGroupCount, 2, 'steady-state draws must reuse cached GPUBindGroups with zero allocations');

    runner.draw(640, 480, { frameUniformBytes: frame });
    assert.equal(bindGroupCount, 3, 'resize recreates strokes texture and invalidates only the dependent present bind group');

    runner.draw(640, 480, { frameUniformBytes: frame });
    assert.equal(bindGroupCount, 3, 'post-resize steady-state frames reuse cached GPUBindGroups');

    runner.dispose();
  });

  it('createSkinEnginePlugin previewProvider starts paused, disposes host immediately after capture, and serves LRU hits with zero new hosts', async () => {
    const prevDocument = (globalThis as Record<string, unknown>).document;
    (globalThis as Record<string, unknown>).document = {
      createElement: () => ({ width: 0, height: 0 }),
    };
    try {
      const created: Array<{ playing?: boolean; disposed: boolean }> = [];
      const plugin = createSkinEnginePlugin({
        createPreviewHost(opts) {
          const rec = { playing: opts.playing, disposed: false };
          created.push(rec);
          return {
            capabilities: plugin.capabilities,
            send() {},
            subscribe: () => () => {},
            authoring: { attachCanvasElement() {} },
            async captureFrame() {
              return { dataUrl: 'data:image/png;base64,AAA', width: 120, height: 80, format: 'png' as const };
            },
            dispose() {
              rec.disposed = true;
            },
          };
        },
      });
      const provider = plugin.createPreviewProvider!({
        registry: { get: () => plugin, list: () => [plugin], register: () => {} } as never,
      });
      const req = {
        componentId: 'c1',
        name: 'Currents',
        file: 'skin.pc',
        targetId: 'dotwork/skin',
        environmentKey: 'dark',
        width: 120,
        height: 80,
        dpr: 1,
        mode: 'thumbnail' as const,
        compiledRevision: 1,
      };
      const frames: string[] = [];
      const handle1 = provider.acquire(req, (f) => frames.push(f.dataUrl));
      await new Promise((r) => setTimeout(r, 10));
      assert.equal(created.length, 1);
      assert.equal(created[0]!.playing, false, 'preview capture must not start a 60fps loop');
      assert.equal(created[0]!.disposed, true, 'preview host must dispose immediately after single capture');
      assert.equal(frames.length, 1);

      // Re-acquiring same key hits LRU cache without creating a second host
      const handle2 = provider.acquire(req, (f) => frames.push(f.dataUrl));
      assert.equal(created.length, 1, 'LRU cache hit must allocate 0 new GPU hosts');
      assert.equal(frames.length, 2);

      handle1.release();
      handle2.release();
      provider.dispose();
    } finally {
      if (prevDocument === undefined) {
        delete (globalThis as Record<string, unknown>).document;
      } else {
        (globalThis as Record<string, unknown>).document = prevDocument;
      }
    }
  });
});
