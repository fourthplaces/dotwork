// Contract lock for the dedicated Brushwork WASM (`libs/particle-host/wasm/pkg-brushwork`):
// Verifies `WasmBrushworkEngine` exposes 48-byte instances, 24-float params, zero-copy views,
// and exact picking cleanly inside `@dotwork/particle-host` (keeping `@dotwork/render-host` Brushwork-free).

import { describe, it } from 'node:test';
import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import {
  createBrushworkWasmEngine,
  initBrushworkWasmSync,
  viewBrushworkInstances,
  viewBrushworkParams,
  WasmBrushworkEngine,
} from '../src/brushworkWasm.ts';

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
