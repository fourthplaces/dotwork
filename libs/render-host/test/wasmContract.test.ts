// Contract lock for the single lean consumer WASM (`libs/render-host/wasm/pkg-player`):
// Verifies `WasmDotworkPlayer` loads compiled bundles, builds a zero-JSON binary `FrameArena`,
// evaluates deterministic frames, and exports zero legacy `WasmRenderStudio`/`WasmRenderPlayer` bloat.

import { describe, it } from 'node:test';
import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import {
  ARTWORK_STATUS,
  initPlayerWasmSync,
  PlayerWasmArtwork,
} from '../src/playerWasm.ts';
import {
  createBrushworkWasmEngine,
  initBrushworkWasmSync,
  viewBrushworkInstances,
  viewBrushworkParams,
  WasmBrushworkEngine,
} from '../src/brushworkWasm.ts';
import { buildDefaultRenderDocument } from '../src/modules.ts';
import * as playerPkg from '../wasm/pkg-player/player_wasm.js';

describe('pkg-player WASM contract', () => {
  it('exports WasmDotworkPlayer only (zero legacy studio/reader classes) and evaluates FrameArena', () => {
    const wasmBytes = readFileSync(new URL('../wasm/pkg-player/player_wasm_bg.wasm', import.meta.url));
    initPlayerWasmSync(wasmBytes);

    const exportedKeys = Object.keys(playerPkg);
    assert.ok(exportedKeys.includes('WasmDotworkPlayer'), 'must export WasmDotworkPlayer');
    assert.ok(!exportedKeys.includes('WasmRenderStudio'), 'must not export WasmRenderStudio');
    assert.ok(!exportedKeys.includes('WasmStudioProject'), 'must not export WasmStudioProject');
    assert.ok(!exportedKeys.includes('WasmRenderPlayer'), 'must not export WasmRenderPlayer');

    // Load a real compiled starter module (currents-wgsl) into a v3 DotworkBundle
    const manifest = JSON.parse(
      readFileSync(new URL('../assets/modules/currents-wgsl/module.json', import.meta.url), 'utf8'),
    );
    const glsl = readFileSync(new URL('../assets/compiled/currents-wgsl/shader.glsl', import.meta.url), 'utf8');
    const wgsl = readFileSync(new URL('../assets/compiled/currents-wgsl/shader.wgsl', import.meta.url), 'utf8');

    const bundle = {
      format: 'dotwork.bundle',
      version: 1,
      runtimeClass: 'sandboxed-gpu',
      skinHash: 'sha256:currents-wgsl-contract',
      skin: {
        id: manifest.id,
        title: manifest.name,
        document: buildDefaultRenderDocument(manifest),
        modules: { [manifest.id]: manifest },
      },
      baked: {
        shaders: {
          [manifest.id]: {
            targets: { glsl_es300: glsl, wgsl },
          },
        },
        assets: {},
      },
    };
    const bundleJson = JSON.stringify(bundle);

    const preflight = PlayerWasmArtwork.preflight(bundleJson, ['wgsl']);
    assert.equal(preflight.playable, true);

    const player = new PlayerWasmArtwork(bundleJson, { capabilities: ['wgsl'], sweetGuard: true });
    try {
      player.setSurface(640, 480, 2);
      const arenaLen = player.openFramePlan(-1, 256);
      assert.ok(arenaLen >= 48, `arenaLen=${arenaLen}`);

      const plan = player.framePlan();
      assert.equal(plan.passes.length, 1);
      assert.equal(plan.passes[0]?.node, 'main');

      const dirty = player.evalFrame();
      assert.ok(dirty >= 1);

      const arena = player.arenaView();
      const status = player.statusView();
      assert.equal(arena.byteLength, arenaLen);
      assert.equal(status.length, ARTWORK_STATUS.stride);

      // Deterministic param update + advance
      player.setParamNumber('lines', 140);
      player.advance(1 / 60);
      player.evalFrame();
    } finally {
      player.free();
    }
  });
});

describe('pkg-brushwork WASM contract', () => {
  it('exports WasmBrushworkEngine with 48-byte stride, 24-float params, procedural shapes, and zero-copy views', () => {
    const wasmBytes = readFileSync(new URL('../wasm/pkg-brushwork/brushwork_wasm_bg.wasm', import.meta.url));
    initBrushworkWasmSync(wasmBytes);

    assert.equal(WasmBrushworkEngine.instanceStrideBytes(), 48);
    assert.equal(WasmBrushworkEngine.paramsF32Count(), 24);

    const book = {
      name: 'Contract Study',
      palette: { ground: '#0e121c' },
      entities: {
        orb: {
          dots: 64,
          forms: {
            main: {
              painting: { shape: 'orb', colours: ['#f6d365', '#fda085'] },
              flows: [{ kind: 'orbit', duration: 4.0 }],
            },
          },
        },
      },
      scenes: [
        {
          name: 'Dawn',
          holds: {
            orb: { at: [0, 0], size: 0.4, depth: 0.0 },
          },
        },
      ],
    };

    const engine = createBrushworkWasmEngine(book, null, 2048);
    try {
      const count = engine.step(0.5, 1 / 60, 640, 480, 'Dawn', undefined, false);
      assert.equal(count, 64);

      const instView = viewBrushworkInstances(engine, count);
      assert.equal(instView.byteLength, 64 * 48);

      const paramsView = viewBrushworkParams(engine);
      assert.equal(paramsView.byteLength, 24 * 4);

      const ranges = JSON.parse(engine.entityRangesJson()) as Array<{ id: string; count: number }>;
      assert.equal(ranges.length, 1);
      assert.equal(ranges[0]?.id, 'orb');
      assert.equal(ranges[0]?.count, 64);

      assert.equal(engine.pickEntity(320, 240, 8), 'orb');
    } finally {
      engine.free();
    }
  });
});
