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
  nativeBrushworkGaps,
  viewBrushworkInstances,
  viewBrushworkParams,
} from '../src/brushworkWasm.ts';
import { sanitizeEntitiesForCompile, sanitizeHoldsForCompile } from '../src/transitions.ts';

const wasmBytes = readFileSync(
  new URL('../wasm/pkg-brushwork/brushwork_wasm_bg.wasm', import.meta.url),
);
initBrushworkWasmSync(wasmBytes);

const W = 640;
const H = 480;

interface CloudStats {
  count: number;
  cx: number;
  cy: number;
  dx: number;
  dy: number;
  meanAlpha: number;
  bytes?: Uint8Array;
}

function rustStats(book: Record<string, unknown>, sceneName: string): CloudStats {
  const engine = createBrushworkWasmEngine(book, null, 4096);
  try {
    const count = engine.step(0.0, 1 / 60, W, H, sceneName, undefined, false);
    const bytes = new Uint8Array(viewBrushworkInstances(engine, count));
    const dv = new DataView(bytes.buffer, bytes.byteOffset, bytes.byteLength);
    let sx = 0;
    let sy = 0;
    let sa = 0;
    let minX = Infinity;
    let maxX = -Infinity;
    let minY = Infinity;
    let maxY = -Infinity;
    for (let i = 0; i < count; i++) {
      const base = i * 48;
      // Bytes 0..8: p0, 8..16: p1 (head x, y in pixels), 24..28: rgba unorm8x4.
      const x = dv.getFloat32(base + 8, true) / W;
      const y = dv.getFloat32(base + 12, true) / H;
      const alpha = bytes[base + 27]! / 255;
      assert.ok(Number.isFinite(x) && Number.isFinite(y), `non-finite Rust instance ${i}`);
      sx += x;
      sy += y;
      sa += alpha;
      if (x < minX) minX = x;
      if (x > maxX) maxX = x;
      if (y < minY) minY = y;
      if (y > maxY) maxY = y;
    }
    return {
      count,
      cx: count > 0 ? sx / count : 0,
      cy: count > 0 ? sy / count : 0,
      dx: count > 0 ? maxX - minX : 0,
      dy: count > 0 ? maxY - minY : 0,
      meanAlpha: count > 0 ? sa / count : 0,
      bytes,
    };
  } finally {
    engine.free();
  }
}

function jsStats(book: Record<string, unknown>): CloudStats {
  const compileBook: Record<string, unknown> = { ...book };
  const paintings = (compileBook.paintings ?? {}) as Record<string, unknown>;
  delete compileBook.name;
  delete compileBook.paintings;
  delete compileBook.look;
  if (Array.isArray(compileBook.scenes)) {
    compileBook.scenes = compileBook.scenes.map((sc: Record<string, unknown>) => ({
      ...sc,
      holds: sanitizeHoldsForCompile(sc.holds as Record<string, never> | undefined),
    }));
  }
  const compiled = bookOf(
    { book: compileBook, paintingNamed: (n: string) => paintings[n] },
    { rate: 60, budget: 2048 },
  );
  const pic = compiled.picture(0);
  const raw = pic.at(0);
  const aspect = W / H;
  let sx = 0;
  let sy = 0;
  let sa = 0;
  let minX = Infinity;
  let maxX = -Infinity;
  let minY = Infinity;
  let maxY = -Infinity;
  let n = 0;
  const rawSeen = (raw as { seen?: ArrayLike<number> }).seen;
  for (let i = 0; i < raw.n; i++) {
    // JS world coords are in scene-wide units (PAGE.wide = 2.4): x spans [-1.2..1.2],
    // y spans [-1.2/aspect .. 1.2/aspect] in square pixels.
    const x = 0.5 + raw.x![i]! / 2.4;
    const y = 0.5 + raw.y![i]! / (2.4 / aspect);
    const a = rawSeen ? rawSeen[i]! : 1;
    assert.ok(Number.isFinite(x) && Number.isFinite(y), `non-finite JS dot ${i}`);
    sx += x;
    sy += y;
    sa += a;
    if (x < minX) minX = x;
    if (x > maxX) maxX = x;
    if (y < minY) minY = y;
    if (y > maxY) maxY = y;
    n += 1;
  }
  return {
    count: n,
    cx: n > 0 ? sx / n : 0,
    cy: n > 0 ? sy / n : 0,
    dx: n > 0 ? maxX - minX : 0,
    dy: n > 0 ? maxY - minY : 0,
    meanAlpha: n > 0 ? sa / n : 0,
  };
}

describe('Brushwork JS vs Rust WASM parity', () => {
  it('agrees on screen-space placement, centroid & bounding extent for 3D painted dot clouds', () => {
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
      o.push(0.8);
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

    const rust = rustStats(book, 'Dawn');
    const js = jsStats(book);

    assert.equal(rust.count, dots);
    assert.ok(js.count > 0);
    assert.ok(
      Math.abs(rust.cx - js.cx) < 0.03,
      `X centroid mismatch: rust=${rust.cx.toFixed(3)} vs js=${js.cx.toFixed(3)}`,
    );
    assert.ok(
      Math.abs(rust.cy - js.cy) < 0.05,
      `Y centroid mismatch: rust=${rust.cy.toFixed(3)} vs js=${js.cy.toFixed(3)}`,
    );
    // Actual JS vs Rust extent comparison (not just Rust non-degeneracy!).
    assert.ok(
      Math.abs(rust.dx - js.dx) < 0.05 && Math.abs(rust.dy - js.dy) < 0.07,
      `3D cloud extent mismatch: rust=(${rust.dx.toFixed(3)}, ${rust.dy.toFixed(3)}) vs js=(${js.dx.toFixed(3)}, ${js.dy.toFixed(3)})`,
    );
  });

  it('loads and steps all 10 shared mathematical 3D procedural shapes with JS vs Rust centroid & extent agreement', () => {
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

      const rust = rustStats(book, 'Stage');
      const js = jsStats(book);

      assert.equal(rust.count, 512, `${shape}: Rust dot count`);
      assert.ok(js.count > 0, `${shape}: JS dot count`);
      assert.ok(
        Math.abs(rust.cx - js.cx) < 0.12 && Math.abs(rust.cy - js.cy) < 0.12,
        `${shape}: centroid mismatch rust=(${rust.cx.toFixed(3)}, ${rust.cy.toFixed(3)}) vs js=(${js.cx.toFixed(3)}, ${js.cy.toFixed(3)})`,
      );
      // Compare JS vs Rust bounding box extents directly (both must agree within bounded scale ratio).
      const xRatio = rust.dx / Math.max(js.dx, 0.01);
      const yRatio = rust.dy / Math.max(js.dy, 0.01);
      assert.ok(
        xRatio > 0.45 && xRatio < 2.2 && yRatio > 0.35 && yRatio < 2.5,
        `${shape}: JS vs Rust extent ratio out of bounds rust=(${rust.dx.toFixed(3)}, ${rust.dy.toFixed(3)}) vs js=(${js.dx.toFixed(3)}, ${js.dy.toFixed(3)})`,
      );
    }
  });

  it('honors concrete native surface params_f32, hidden parent subtrees, hold alpha parity, dt=0 freeze, and full nativeBrushworkGaps', () => {
    // 1. Concrete native surface knobs overlay onto ONE default table (setting `paper`/`relief` preserves `glow`!).
    const surfaceBook = {
      name: 'Surface & Dark Ground',
      look: { ground: [1, 1, 1], relief: 0.4, bristle: 0.0, paper: 0.25 },
      entities: {
        knot: {
          dots: 64,
          forms: { main: { painting: { shape: 'torus knot', dots: 64 } } },
        },
      },
      scenes: [{ name: 'Still', holds: { knot: { at: [0, 0], size: 0.5, dots: 32 } } }],
    };
    assert.deepEqual(nativeBrushworkGaps(surfaceBook), []);
    const engine = createBrushworkWasmEngine(surfaceBook, null, 1024);
    try {
      const n1 = engine.step(1.0, 1 / 60, W, H, 'Still', undefined, false);
      assert.equal(n1, 32, 'per-hold dots override must take effect in Rust WASM');
      const params = new Float32Array(new Uint8Array(viewBrushworkParams(engine)).buffer);
      assert.ok(Math.abs(params[0]! - 1 / 255) < 1e-4, `ground [1,1,1] must not become white: ${params[0]}`);
      assert.ok(Math.abs(params[7]! - 0.18) < 1e-4, `untouched glow preserves default 0.18: ${params[7]}`);
      assert.ok(Math.abs(params[8]! - 0.4) < 1e-4, `relief: ${params[8]}`);
      assert.ok(Math.abs(params[9]! - 0.0) < 1e-4, `explicit bristle=0 must be 0: ${params[9]}`);
      assert.ok(Math.abs(params[10]! - 0.25) < 1e-4, `paper: ${params[10]}`);

      const snap1 = new Uint8Array(viewBrushworkInstances(engine, n1));
      engine.setPointer(0.5, 0.5, true, true);
      const n2 = engine.step(1.0, 0.0, W, H, 'Still', undefined, false);
      const snap2 = new Uint8Array(viewBrushworkInstances(engine, n2));
      assert.equal(n2, n1);
      assert.deepEqual(snap2, snap1, 'dt === 0 must produce bit-identical instances even with pointer input');
    } finally {
      engine.free();
    }

    // 2. Hidden parent subtree & partial `alpha: 0.5` hold parity across BOTH JS and Rust WASM!
    const alphaBook = (alpha: number, visible = true) => ({
      name: 'Alpha & Subtree Parity',
      entities: {
        parent: { dots: 32, forms: { main: { painting: { shape: 'ball', dots: 32 } } } },
        child: { dots: 32, forms: { main: { painting: { shape: 'ring', dots: 32 } } } },
      },
      scenes: [
        {
          name: 'S',
          holds: {
            parent: {
              at: [0, 0],
              size: 0.5,
              visible,
              alpha,
              children: {
                child: { at: [0.1, 0], size: 0.4, alpha: 1.0 },
              },
            },
          },
        },
      ],
    });
    const rFull = rustStats(alphaBook(1.0, true), 'S');
    const rHalf = rustStats(alphaBook(0.5, true), 'S');
    const jFull = jsStats(alphaBook(1.0, true));
    const jHalf = jsStats(alphaBook(0.5, true));
    assert.ok(
      Math.abs(rHalf.meanAlpha / rFull.meanAlpha - 0.5) < 0.05,
      `Rust parent alpha=0.5 must attenuate subtree by ~0.5: ${rHalf.meanAlpha} / ${rFull.meanAlpha}`,
    );
    assert.ok(
      Math.abs(jHalf.meanAlpha / jFull.meanAlpha - 0.5) < 0.05,
      `JS parent alpha=0.5 must attenuate subtree by ~0.5: ${jHalf.meanAlpha} / ${jFull.meanAlpha}`,
    );
    const rHidden = rustStats(alphaBook(1.0, false), 'S');
    const jHidden = jsStats(alphaBook(1.0, false));
    assert.equal(rHidden.count, 0, 'Rust hidden parent must hide child subtree');
    assert.equal(jHidden.count, 0, 'JS hidden parent must hide child subtree');

    // 3. Closed-world, reachability-aware `nativeBrushworkGaps` catches legacy presets, JS-only/typo
    //    look keys, shapes, inline `hold.is`, hold-level `runs`, formless entities, dangling paintings,
    //    and unknown `flows` ops — while ignoring unreachable/unheld entities.
    const gapped = nativeBrushworkGaps({
      look: { preset: 'watercolour', framed: 1, fat: 2.0, glwo: 0.5, mark: 'stroke' },
      entities: {
        c: {
          dots: 64,
          forms: {
            main: {
              painting: { shape: 'earth', dots: 64 },
              flows: [{ bogusOp: 1 }],
            },
          },
        },
        dangling: { forms: { main: { painting: 'missing_paint' } } },
        shorthand: { kind: 'orb' },
        unheld_earth: { forms: { main: { painting: { shape: 'earth', dots: 64 } } } },
      },
      scenes: [
        {
          name: 'S',
          holds: {
            c: { at: [0, 0], size: 0.5, runs: { by: [1, 0], speed: 0.1 } },
            dangling: { at: [0, 0], size: 0.5 },
            shorthand: { at: [0, 0], size: 0.5 },
            inline_actor: { is: { shape: 'ball', dots: 16 }, at: [0, 0], size: 0.3 },
          },
        },
      ],
    });
    assert.ok(gapped.some((g) => g.kind === 'unsupportedLookPreset' && g.preset === 'watercolour'));
    assert.ok(gapped.some((g) => g.kind === 'unsupportedLookFeature' && g.feature === 'framed'));
    assert.ok(gapped.some((g) => g.kind === 'unsupportedLookFeature' && g.feature === 'fat'));
    assert.ok(gapped.some((g) => g.kind === 'unsupportedLookFeature' && g.feature === 'glwo'));
    assert.ok(gapped.some((g) => g.kind === 'unsupportedLookFeature' && g.feature === 'mark'));
    assert.ok(gapped.some((g) => g.kind === 'unsupportedShape' && g.shape === 'earth' && g.jsSupported === true));
    assert.ok(gapped.some((g) => g.kind === 'unsupportedFlowOp'));
    assert.ok(gapped.some((g) => g.kind === 'missingPainting' && g.painting === 'missing_paint'));
    assert.ok(gapped.some((g) => g.kind === 'unsupportedEntity' && g.entity === 'shorthand'));
    assert.ok(gapped.some((g) => g.kind === 'unsupportedHoldFeature' && g.hold === 'inline_actor' && g.feature === 'is'));
    assert.ok(gapped.some((g) => g.kind === 'unsupportedHoldFeature' && g.hold === 'c' && g.feature === 'runs'));
    assert.ok(!gapped.some((g) => g.kind === 'unsupportedShape' && g.entity === 'unheld_earth'));

    for (const alias of ['halo', 'orb', 'disc', 'circle', 'spark', 'ribbon']) {
      const aliasBook = {
        name: `Alias ${alias}`,
        entities: {
          c: { dots: 64, forms: { main: { painting: { shape: alias, size: 0.7, dots: 64 } } } },
        },
        scenes: [{ name: 'S', holds: { c: { at: [0, 0], size: 0.5 } } }],
      };
      const eng = createBrushworkWasmEngine(aliasBook, null, 1024);
      const count = eng.step(0, 1 / 60, 400, 400, 'S', null, false);
      assert.ok(count > 0, `WASM alias "${alias}" must emit non-zero strokes`);
      eng.free();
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

    // 4. WASM `nativeBrushworkGaps` decodes real `.dwpt` bytes (same as export) and catches corrupt bytes.
    const dwptBook = {
      name: 'Corrupt DWPT',
      paintings: { p: { format: 'dwpt/v1', asset: 'assets/p.dwpt' } },
      entities: { e: { forms: { main: { painting: 'p' } } } },
      scenes: [{ name: 'S', holds: { e: { at: [0, 0], size: 0.5 } } }],
    };
    const corruptGaps = nativeBrushworkGaps(dwptBook, {
      'assets/p.dwpt': new Uint8Array([1, 2, 3, 4]),
    });
    assert.ok(
      corruptGaps.some((g) => g.kind === 'missingPainting' && g.painting?.includes('corrupt dwpt')),
      `WASM nativeBrushworkGaps must reject corrupt DWPT bytes: ${JSON.stringify(corruptGaps)}`,
    );

    // 5. Lowered Book style (`book.look` only, zero root keys) + normalized `spin.duration` +
    //    expanded `#ffffff` + entity-root `material`/`pinBottom` loads cleanly through Studio's
    //    real `sanitizeEntitiesForCompile` -> `bookOf()` pipeline (P0-1 regression guard).
    const cleanLoweredBook = {
      title: 'A5 BookOf Parity',
      look: { ground: [255, 255, 255], paper: 0.4, glow: 0.2 },
      entities: {
        orb: {
          material: 'solid',
          pinBottom: true,
          forms: {
            main: {
              painting: { shape: 'ball', colours: ['#ffffff'], dots: 64 },
              spin: { duration: 18, axis: [0.15, 1, 0.05] },
            },
          },
        },
        her: {
          kind: 'character',
          say: 'a quiet traveler',
          posture: 'seated',
          forms: {
            standing: { posture: 'upright', swing: { speed: 0.9, angle: 0.06 } },
            walking: { posture: 'striding', swing: { speed: 1.8, angle: 0.14 } },
          },
        },
      },
      scenes: [{ name: 'Main', holds: { orb: { at: [0, 0], size: 0.4 }, her: { at: [0.3, 0.5], size: 0.25 } } }],
    };
    const { look: _strippedLook, ...restForBookOf } = cleanLoweredBook;
    assert.doesNotThrow(() =>
      bookOf(
        {
          book: {
            ...restForBookOf,
            entities: sanitizeEntitiesForCompile(cleanLoweredBook.entities),
          },
          paintingNamed: () => undefined,
        },
        { rate: 60, budget: 2048 },
      ),
    );
  });
});
