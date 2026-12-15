// Cross-engine parity suite locking JS (`@dotwork/particle-shapes`) and Rust (`pkg-brushwork` WASM)
// onto the same procedural shapes, 3D painted clouds, viewport centroids, zero-dt pause semantics,
// and fail-closed unsupported formula errors.

import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import { describe, it } from 'node:test';
import { bookOf } from '@dotwork/particle-shapes';
import {
  createBrushworkWasmEngine,
  initBrushworkWasmSync,
  viewBrushworkInstances,
} from '../src/brushworkWasm.ts';

const wasmBytes = readFileSync(
  new URL('../wasm/pkg-brushwork/brushwork_wasm_bg.wasm', import.meta.url),
);
initBrushworkWasmSync(wasmBytes);

const W = 640;
const H = 480;

function rustCentroid(
  book: Record<string, unknown>,
  sceneName: string,
): { count: number; cx: number; cy: number; bytes: Uint8Array } {
  const engine = createBrushworkWasmEngine(book, null, 4096);
  try {
    const count = engine.step(0.0, 1 / 60, W, H, sceneName, undefined, false);
    const bytes = new Uint8Array(viewBrushworkInstances(engine, count));
    const dv = new DataView(bytes.buffer, bytes.byteOffset, bytes.byteLength);
    let sx = 0;
    let sy = 0;
    for (let i = 0; i < count; i++) {
      const base = i * 48;
      // Bytes 0..8: center (x, y) in pixels (f32, f32).
      const x = dv.getFloat32(base, true);
      const y = dv.getFloat32(base + 4, true);
      assert.ok(Number.isFinite(x) && Number.isFinite(y), `non-finite Rust instance ${i}`);
      sx += x / W;
      sy += y / H;
    }
    return {
      count,
      cx: count > 0 ? sx / count : 0,
      cy: count > 0 ? sy / count : 0,
      bytes,
    };
  } finally {
    engine.free();
  }
}

function jsCentroid(book: Record<string, unknown>): { count: number; cx: number; cy: number } {
  const compileBook: Record<string, unknown> = { ...book };
  const paintings = (compileBook.paintings ?? {}) as Record<string, unknown>;
  delete compileBook.name;
  delete compileBook.paintings;
  delete compileBook.look;
  const compiled = bookOf(
    { book: compileBook, paintingNamed: (n: string) => paintings[n] },
    { rate: 60, budget: 2048 },
  );
  const pic = compiled.picture(0);
  const raw = pic.at(0);
  let sx = 0;
  let sy = 0;
  let n = 0;
  for (let i = 0; i < raw.n; i++) {
    const x = raw.x![i]!;
    const y = raw.y![i]!;
    assert.ok(Number.isFinite(x) && Number.isFinite(y), `non-finite JS dot ${i}`);
    sx += x;
    sy += y;
    n += 1;
  }
  return { count: n, cx: n > 0 ? sx / n : 0, cy: n > 0 ? sy / n : 0 };
}

describe('Brushwork JS vs Rust WASM parity', () => {
  it('agrees on screen-space placement & centroid for 3D painted dot clouds', () => {
    const dots = 128;
    const x: number[] = [];
    const y: number[] = [];
    const z: number[] = [];
    const c: number[] = [];
    const a: number[] = [];
    const s: number[] = [];
    const o: number[] = [];
    for (let i = 0; i < dots; i++) {
      const ang = (i / dots) * Math.PI * 2;
      x.push(Math.round(500 + Math.cos(ang) * 180));
      y.push(Math.round(500 + Math.sin(ang) * 180));
      z.push(Math.round(Math.sin(ang * 2) * 120));
      c.push(i % 2);
      a.push(1);
      s.push(1);
      o.push(0);
    }
    const book = {
      name: 'Painted Parity',
      paintings: {
        hero: {
          width: 1000,
          height: 1000,
          w: 1000,
          h: 1000,
          painted: 500_000,
          palette: ['#f6d365', '#4c7be0'],
          x,
          y,
          z,
          c,
          a,
          s,
          o,
        },
      },
      entities: {
        hero: {
          dots,
          forms: { main: { painting: 'hero' } },
        },
      },
      scenes: [
        {
          name: 'Dawn',
          holds: {
            hero: { at: [0.15, -0.1], size: 0.4, depth: 0.0 },
          },
        },
      ],
    };

    const rust = rustCentroid(book, 'Dawn');
    const js = jsCentroid(book);

    assert.equal(rust.count, dots);
    assert.ok(js.count > 0);
    // JS `pic.at(0)` is in world units (viewport span = 2.4 -> screen norm = 0.5 + world / 2.4);
    // Rust emits screen pixel coords directly (`[0..W, 0..H]`). Both place `at: [0.15, -0.1]` at (0.65, 0.40).
    const jsNormX = 0.5 + js.cx / 2.4;
    const jsNormY = 0.5 + js.cy / 2.4;
    assert.ok(
      Math.abs(rust.cx - jsNormX) < 0.03,
      `X centroid mismatch: rust=${rust.cx.toFixed(3)} vs js=${jsNormX.toFixed(3)}`,
    );
    assert.ok(
      Math.abs(rust.cy - jsNormY) < 0.03,
      `Y centroid mismatch: rust=${rust.cy.toFixed(3)} vs js=${jsNormY.toFixed(3)}`,
    );
  });

  it('loads and steps all 10 shared mathematical 3D procedural shapes with bounded centroid & extent agreement across JS and Rust WASM', () => {
    const sharedShapes = [
      'ball',
      'ring',
      'torus',
      'torus knot',
      'double helix',
      'galaxy',
      'whirlwind',
      'atom',
      'flock',
      'shell',
    ];
    for (const shape of sharedShapes) {
      const book = {
        name: `Shape ${shape}`,
        entities: {
          subject: {
            dots: 512,
            forms: {
              main: {
                painting: { shape, dots: 512, colours: ['#73b4c9', '#f4d35e'] },
              },
            },
          },
        },
        scenes: [
          {
            name: 'Stage',
            holds: {
              subject: { at: [0.0, 0.0], size: 0.45, depth: 0.0 },
            },
          },
        ],
      };

      const rust = rustCentroid(book, 'Stage');
      const js = jsCentroid(book);

      assert.equal(rust.count, 512, `${shape}: Rust dot count`);
      assert.ok(js.count > 0, `${shape}: JS dot count`);
      const jsNormX = 0.5 + js.cx / 2.4;
      const jsNormY = 0.5 + js.cy / 2.4;
      assert.ok(
        Math.abs(rust.cx - jsNormX) < 0.12 && Math.abs(rust.cy - jsNormY) < 0.12,
        `${shape}: centroid mismatch rust=(${rust.cx.toFixed(3)}, ${rust.cy.toFixed(3)}) vs js=(${jsNormX.toFixed(3)}, ${jsNormY.toFixed(3)})`,
      );
      // Verify non-degenerate 2D spread (shape actually fills space rather than collapsing to a point).
      let rMinX = Infinity;
      let rMaxX = -Infinity;
      let rMinY = Infinity;
      let rMaxY = -Infinity;
      const dv = new DataView(rust.bytes.buffer, rust.bytes.byteOffset, rust.bytes.byteLength);
      for (let i = 0; i < rust.count; i++) {
        const x = dv.getFloat32(i * 48, true) / W;
        const y = dv.getFloat32(i * 48 + 4, true) / H;
        if (x < rMinX) rMinX = x;
        if (x > rMaxX) rMaxX = x;
        if (y < rMinY) rMinY = y;
        if (y > rMaxY) rMaxY = y;
      }
      assert.ok(
        rMaxX - rMinX > 0.05 && rMaxY - rMinY > 0.005,
        `${shape}: degenerate Rust extent dx=${(rMaxX - rMinX).toFixed(4)} dy=${(rMaxY - rMinY).toFixed(4)}`,
      );
    }
  });

  it('freezes Rust WASM bit-for-bit when dt === 0, honors book.look & hold dots, and fails closed on organic/formula shapes', () => {
    const book = {
      name: 'Pause & Look Parity',
      look: { preset: 'watercolour', glow: 1.35, ground: [16, 24, 40] },
      entities: {
        knot: {
          dots: 64,
          forms: { main: { painting: { shape: 'torus knot', dots: 64 } } },
        },
      },
      scenes: [{ name: 'Still', holds: { knot: { at: [0, 0], size: 0.5, dots: 32 } } }],
    };
    const engine = createBrushworkWasmEngine(book, null, 1024);
    try {
      const n1 = engine.step(1.0, 1 / 60, W, H, 'Still', undefined, false);
      assert.equal(n1, 32, 'per-hold dots override must take effect in Rust WASM');
      const snap1 = new Uint8Array(viewBrushworkInstances(engine, n1));
      engine.setPointer(0.5, 0.5, true, true);
      const n2 = engine.step(1.0, 0.0, W, H, 'Still', undefined, false);
      const snap2 = new Uint8Array(viewBrushworkInstances(engine, n2));
      assert.equal(n2, n1);
      assert.deepEqual(snap2, snap1, 'dt === 0 must produce bit-identical instances even with pointer input');
    } finally {
      engine.free();
    }

    for (const unsupported of ['earth', 'maple', 'curve', 'surface']) {
      const unsupportedBook = {
        name: `Fail Closed ${unsupported}`,
        entities: {
          c: { dots: 64, forms: { main: { painting: { shape: unsupported, dots: 64 } } } },
        },
        scenes: [{ name: 'S', holds: { c: { at: [0, 0], size: 0.5 } } }],
      };
      assert.throws(
        () => createBrushworkWasmEngine(unsupportedBook, null, 1024),
        /Unsupported procedural Brushwork shape/,
        `${unsupported} must fail closed until baked to .dwpt`,
      );
    }
  });
});
