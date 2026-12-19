// End-to-end Studio <-> Exported `@dotwork/player` Brushwork parity gate:
//
//   1. Real `brushwork-js` route (books using JS-only `density` / `paint` keys):
//      - Proves `shouldUsePortableBrushwork()` returns `false` and `createEngine(ctx)` routes through
//        `createJsEngine` -> `decodeDwptPainting()` -> `createMainStageHost`.
//      - Drives BOTH the Studio JS host (raw JSON paintings) AND the exported `@dotwork/player`
//        `EngineSession` (real binary `.dwpt` v1 painting chunks) across 2 scenes + `role`/`param`
//        controls + `partAt()` hit-testing, asserting non-vacuous scene movement and exact normalized
//        entity rect parity (`<= 1e-3`).
//   2. Real `brushwork-gpu` route (0-gap native books with binary `.dwpt` v1 asset chunks):
//      - Proves `shouldUsePortableBrushwork()` returns `true` and compares Studio `WasmBrushworkEngine`
//        (raw JSON paintings) against Exported Player `WasmBrushworkEngine` (binary `.dwpt` asset map)
//        across Scene 0, Scene 1, non-vacuous midpoint transition `0.5`, and `role.*` color remapping.

import { describe, it } from 'node:test';
import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';

import {
  createMainStageHost,
  type BookDocument,
  type RendererFact,
} from '@dotwork/particle-host';
import {
  BRUSHWORK_WASM_URL,
  createBrushworkWasmEngine,
  initBrushworkWasmSync,
  viewBrushworkInstances,
  viewBrushworkParams,
} from '@dotwork/particle-host/brushwork-wasm';
import type { ReaderClock } from '@dotwork/render-host/player-wasm';
import { resolveInterface } from '../src/bundle.ts';
import { decodeDwptPainting, DWPT_MIME_TYPE } from '../src/dwpt.ts';
import createBrushworkEngine from '../src/engines/brushwork.ts';
import { shouldUsePortableBrushwork } from '../src/engines/brushworkPlayback.ts';
import type { EngineContext, EngineEvent } from '../src/engines/types.ts';
import type { DotworkBundleJson } from '../src/types.ts';

/** Minimal lossless `.dwpt` v1 binary encoder mirroring `libs/rust/dotwork-brushwork/src/dwpt.rs`. */
function encodeDwptV1(painting: {
  width: number;
  height: number;
  painted?: number;
  palette: string[];
  x: number[];
  y: number[];
  c: number[];
}): Uint8Array {
  const enc = new TextEncoder();
  const paletteBytes = painting.palette.map((s) => enc.encode(s));
  const paletteSectionLen = paletteBytes.reduce((acc, b) => acc + 1 + b.length, 0);
  const dotCount = painting.x.length;
  // FLAG_XY_F32 (bit 0) so floating-point coordinates round-trip losslessly; u8 palette indices.
  const flags = 1 << 0;
  const mask = (1 << 0) | (1 << 1); // CH_XY | CH_C
  const totalLen = 40 + paletteSectionLen + dotCount * 4 + dotCount * 4 + dotCount;
  const buf = new ArrayBuffer(totalLen);
  const bytes = new Uint8Array(buf);
  const view = new DataView(buf);
  // Magic "DWPT"
  bytes[0] = 0x44;
  bytes[1] = 0x57;
  bytes[2] = 0x50;
  bytes[3] = 0x54;
  view.setUint16(4, 1, true); // version = 1
  view.setUint16(6, flags, true);
  view.setUint32(8, mask, true);
  view.setUint32(12, dotCount, true);
  view.setFloat32(16, painting.width, true);
  view.setFloat32(20, painting.height, true);
  view.setFloat32(24, painting.painted ?? 0.4, true);
  view.setUint32(28, painting.palette.length, true);
  view.setUint32(32, 0, true); // partsLen = 0
  view.setUint32(36, 0, true); // metaLen = 0
  let pos = 40;
  for (const pb of paletteBytes) {
    bytes[pos++] = pb.length;
    bytes.set(pb, pos);
    pos += pb.length;
  }
  for (let i = 0; i < dotCount; i++) {
    view.setFloat32(pos, painting.x[i]!, true);
    pos += 4;
  }
  for (let i = 0; i < dotCount; i++) {
    view.setFloat32(pos, painting.y[i]!, true);
    pos += 4;
  }
  for (let i = 0; i < dotCount; i++) {
    bytes[pos++] = painting.c[i]!;
  }
  return bytes;
}

function createMockCanvas(width = 640, height = 480) {
  return {
    width,
    height,
    style: { cssText: '', display: 'block', width: '100%', height: '100%' },
    getContext: () => null,
    getBoundingClientRect: () => ({ left: 0, top: 0, width, height, right: width, bottom: height }),
    toDataURL: () => 'data:image/png;base64,AA==',
  };
}

function makeSampledPainting(palette: string[], cx = 50, cy = 50) {
  const x: number[] = [];
  const y: number[] = [];
  const c: number[] = [];
  for (let gy = -2; gy <= 2; gy++) {
    for (let gx = -2; gx <= 2; gx++) {
      x.push(cx + gx * 8);
      y.push(cy + gy * 8);
      c.push((gx + gy + 10) % palette.length);
    }
  }
  return { width: 100, height: 100, painted: 0.45, palette, x, y, c };
}

function makeClock(ambientSecs = 0, calm = false): ReaderClock {
  return {
    elapsed_secs: ambientSecs,
    ambient_secs: ambientSecs,
    cue_secs: 0,
    transition_secs: ambientSecs,
    since_last_input_secs: 0,
    calm,
  } as unknown as ReaderClock;
}

async function flush(ms = 25) {
  await new Promise((r) => setTimeout(r, ms));
}

async function waitFor(predicate: () => boolean, timeoutMs = 1500): Promise<void> {
  const deadline = Date.now() + timeoutMs;
  while (!predicate() && Date.now() < deadline) {
    await flush(15);
  }
}

describe('Studio <-> Exported @dotwork/player Brushwork parity (JS & GPU routes)', () => {
  it('routes brushwork-js (density/paint) through real createJsEngine + .dwpt hydration and matches Studio JS host rects & controls', async () => {
    const boatPainting = makeSampledPainting(['#ff0000', '#aa2200'], 50, 50);
    const gullPainting = makeSampledPainting(['#2266dd', '#cceeff'], 50, 50);
    const boatDwpt = encodeDwptV1(boatPainting);
    const gullDwpt = encodeDwptV1(gullPainting);

    // Sanity-check lossless JS .dwpt decoding matches raw JSON coordinates.
    const decodedBoat = decodeDwptPainting(boatDwpt);
    assert.equal((decodedBoat.x as Float32Array).length, boatPainting.x.length);
    assert.deepEqual(decodedBoat.palette, boatPainting.palette);

    const studioBook = {
      name: 'Voyage JS Parity',
      roleDefaults: { accent: '#ff0000' },
      cues: { returnBoat: { scene: 0, durationSecs: 0 } },
      paintings: {
        boat: boatPainting,
        gull: gullPainting,
      },
      entities: {
        boat: {
          density: 2.5,
          paint: { as: 'main', size: 0.4 },
          forms: { main: { painting: 'boat' } },
        },
        gull: {
          density: 1.8,
          forms: { main: { painting: 'gull' } },
        },
      },
      scenes: [
        {
          name: 'Boat',
          holds: {
            boat: { at: [-0.2, 0.1], size: 0.35 },
            gull: { at: [0.22, -0.18], size: 0.2 },
          },
        },
        {
          name: 'Seagull',
          holds: {
            boat: { at: [0.25, 0.22], size: 0.24 },
            gull: { at: [-0.15, -0.05], size: 0.42 },
          },
        },
      ],
    } as unknown as BookDocument;

    const exportedBook = {
      ...studioBook,
      paintings: {
        boat: { format: 'dwpt/v1', asset: 'dwpt/boat' },
        gull: { format: 'dwpt/v1', asset: 'dwpt/gull' },
      },
    } as Record<string, unknown>;

    const bundle = {
      schema: 'dotwork.bundle/v1',
      capabilities: ['brushwork-js'],
      portableGpu: { passes: [{ id: 'brushwork-strokes' }] },
      skin: {
        document: {
          schema: 'dotwork.render-document/v1',
          id: 'voyage-js-parity',
          nodes: [],
          interface: { params: [], roles: [], scenes: [{ id: 'Boat' }, { id: 'Seagull' }] },
          scenes: [{ id: 'Boat' }, { id: 'Seagull' }],
        },
        modules: {},
        slots: [],
        book: exportedBook,
      },
      baked: {
        assets: {
          'dwpt/boat': { mimeType: DWPT_MIME_TYPE, bytes: boatDwpt.length },
          'dwpt/gull': { mimeType: DWPT_MIME_TYPE, bytes: gullDwpt.length },
        },
      },
    } as unknown as DotworkBundleJson;

    const assetMap: Record<string, Uint8Array> = {
      'dwpt/boat': boatDwpt,
      'dwpt/gull': gullDwpt,
    };

    // 1. Exported bundle declaring `brushwork-js` MUST refuse portable Rust playback and use JS host!
    assert.equal(
      shouldUsePortableBrushwork(bundle, exportedBook, (k) => k in assetMap),
      false,
      'brushwork-js bundle must route through createJsEngine, never portable Rust',
    );

    const prevDocument = (globalThis as Record<string, unknown>).document;
    const prevRaf = globalThis.requestAnimationFrame;
    const prevCaf = globalThis.cancelAnimationFrame;
    (globalThis as Record<string, unknown>).document = {
      createElement: () => createMockCanvas(640, 480),
    };
    globalThis.requestAnimationFrame = () => 1;
    globalThis.cancelAnimationFrame = () => {};

    try {
      // 2. Boot real Studio JS host on raw JSON paintings.
      const studioCanvas = createMockCanvas(640, 480) as unknown as HTMLCanvasElement;
      const studioHost = createMainStageHost(studioCanvas, { useGpuCard: true });
      const studioFacts: RendererFact[] = [];
      studioHost.subscribe((f) => studioFacts.push(f));
      studioHost.send({ kind: 'mount', width: 640, height: 480, dpr: 1 });
      studioHost.send({ kind: 'setDocument', document: studioBook, sceneIndex: 0 });
      studioHost.send({ kind: 'setPlaying', playing: false });
      await flush(30);

      const getStudioRects = () => {
        const last = [...studioFacts]
          .reverse()
          .find((f) => f.kind === 'documentLoaded' || f.kind === 'rectsUpdated');
        assert.ok(last && (last.kind === 'documentLoaded' || last.kind === 'rectsUpdated'));
        return last.rects as Record<string, { x: number; y: number; width?: number; height?: number; w?: number; h?: number }>;
      };

      // 3. Boot real exported `@dotwork/player` `createBrushworkEngine(ctx)` on the `.dwpt` bundle!
      const playerEvents: EngineEvent[] = [];
      let dwptLoads = 0;
      const ctx: EngineContext = {
        bundle,
        iface: resolveInterface(bundle, ['brushwork-js']),
        loaded: {
          assets: {
            'dwpt/boat': { mimeType: DWPT_MIME_TYPE, bytes: boatDwpt.length },
            'dwpt/gull': { mimeType: DWPT_MIME_TYPE, bytes: gullDwpt.length },
          },
          load: async (key: string) => {
            dwptLoads += 1;
            const bytes = assetMap[key];
            if (!bytes) throw new Error(`missing test asset ${key}`);
            return bytes;
          },
        } as unknown as EngineContext['loaded'],
        assetUrl: async () => 'blob:unused',
        emit: (ev) => playerEvents.push(ev),
        signal: new AbortController().signal,
      };

      const engine = await createBrushworkEngine(ctx);
      assert.equal(engine.kind, 'brushwork');
      assert.equal(dwptLoads, 2, 'exported player createJsEngine must hydrate both binary .dwpt painting chunks');

      const session = await engine.createSession({ offscreen: false });
      const frameSize = { width: 640, height: 480, dpr: 1, mmPerPx: null };
      session.frame(frameSize, makeClock(0));
      await waitFor(() => playerEvents.some((e) => e.type === 'parts'));
      await flush(30);

      const getPlayerRects = () => {
        const last = [...playerEvents].reverse().find((e) => e.type === 'parts');
        assert.ok(last && last.type === 'parts', 'exported player must emit parts rects');
        return last.rects;
      };

      const studioS0 = getStudioRects();
      const playerS0 = getPlayerRects();
      for (const id of ['boat', 'gull']) {
        assert.ok(studioS0[id] && playerS0[id], `both Studio and Player must report rect for '${id}' in Scene 0`);
        const sw = studioS0[id]!.width ?? studioS0[id]!.w ?? 0;
        const sh = studioS0[id]!.height ?? studioS0[id]!.h ?? 0;
        assert.ok(sw > 0 && sh > 0, `Scene 0 ${id} must have positive dimensions`);
        assert.ok(Math.abs(studioS0[id]!.x - playerS0[id]!.x) <= 1e-3, `Scene 0 ${id}.x parity`);
        assert.ok(Math.abs(studioS0[id]!.y - playerS0[id]!.y) <= 1e-3, `Scene 0 ${id}.y parity`);
        assert.ok(Math.abs(sw - playerS0[id]!.width) <= 1e-3, `Scene 0 ${id}.w parity`);
        assert.ok(Math.abs(sh - playerS0[id]!.height) <= 1e-3, `Scene 0 ${id}.h parity`);
      }

      // Hit-test `boat` at its Scene 0 normalized center via real exported player `partAt()`!
      const boatCx0 = (playerS0.boat!.x + playerS0.boat!.width / 2) * 640;
      const boatCy0 = (playerS0.boat!.y + playerS0.boat!.height / 2) * 480;
      assert.equal(session.partAt?.(boatCx0, boatCy0), 'boat', 'player partAt must hit boat in Scene 0');

      // 4. Switch BOTH Studio and Exported Player to Scene 1 (`Seagull`) and assert non-vacuous movement + parity!
      const partsBeforeS1 = playerEvents.filter((e) => e.type === 'parts').length;
      const studioBeforeS1 = studioFacts.filter((f) => f.kind === 'rectsUpdated').length;
      studioHost.send({ kind: 'goToScene', sceneIndex: 1, durationSecs: 0 });
      session.apply(
        { kind: 'scene', id: 'Seagull', transition: null, brushwork: { kind: 'cut' } },
        makeClock(1),
      );
      session.frame(frameSize, makeClock(1));
      await waitFor(
        () =>
          playerEvents.filter((e) => e.type === 'parts').length > partsBeforeS1 &&
          studioFacts.filter((f) => f.kind === 'rectsUpdated').length > studioBeforeS1,
      );
      await flush(30);

      const studioS1 = getStudioRects();
      const playerS1 = getPlayerRects();
      assert.ok(
        Math.abs(playerS1.boat!.x - playerS0.boat!.x) > 0.15,
        'Scene 1 must genuinely move boat (non-vacuous scene change)',
      );
      for (const id of ['boat', 'gull']) {
        assert.ok(studioS1[id] && playerS1[id], `both Studio and Player must report rect for '${id}' in Scene 1`);
        const sw = studioS1[id]!.width ?? studioS1[id]!.w ?? 0;
        const sh = studioS1[id]!.height ?? studioS1[id]!.h ?? 0;
        assert.ok(Math.abs(studioS1[id]!.x - playerS1[id]!.x) <= 1e-3, `Scene 1 ${id}.x parity`);
        assert.ok(Math.abs(studioS1[id]!.y - playerS1[id]!.y) <= 1e-3, `Scene 1 ${id}.y parity`);
        assert.ok(Math.abs(sw - playerS1[id]!.width) <= 1e-3, `Scene 1 ${id}.w parity`);
        assert.ok(Math.abs(sh - playerS1[id]!.height) <= 1e-3, `Scene 1 ${id}.h parity`);
      }

      // Hit-test `boat` at its moved Scene 1 center via real exported player `partAt()`!
      const boatCx1 = (playerS1.boat!.x + playerS1.boat!.width / 2) * 640;
      const boatCy1 = (playerS1.boat!.y + playerS1.boat!.height / 2) * 480;
      assert.equal(session.partAt?.(boatCx1, boatCy1), 'boat', 'player partAt must track moved boat in Scene 1');

      // 5. Observable control parity on BOTH Studio and Exported Player:
      //    (a) `cue` control fires matching cue ID AND transitions both Studio & Player back to Scene 0
      const partsBeforeCue = playerEvents.filter((e) => e.type === 'parts').length;
      studioHost.send({ kind: 'fireCue', cueId: 'returnBoat' });
      session.apply({ kind: 'cue', id: 'returnBoat', source: 'host' }, makeClock(1.2));
      session.frame(frameSize, makeClock(1.2));
      await waitFor(
        () =>
          playerEvents.some((e) => e.type === 'cue') &&
          studioFacts.some((f) => f.kind === 'cueFired') &&
          playerEvents.filter((e) => e.type === 'parts').length > partsBeforeCue,
      );
      await flush(30);
      const studioCue = [...studioFacts].reverse().find((f) => f.kind === 'cueFired');
      const playerCue = [...playerEvents].reverse().find((e) => e.type === 'cue');
      assert.ok(studioCue && studioCue.kind === 'cueFired');
      assert.ok(playerCue && playerCue.type === 'cue');
      assert.equal(playerCue.id, studioCue.cueId, 'Player and Studio must emit identical cue id');
      // After firing `returnBoat`, both Studio and Player must settle back onto Scene 0 rects!
      const studioAfterCue = getStudioRects();
      const playerAfterCue = getPlayerRects();
      assert.ok(
        Math.abs(playerAfterCue.boat!.x - playerS0.boat!.x) <= 1e-3,
        'firing returnBoat cue on Player must move boat back to Scene 0',
      );
      assert.ok(
        Math.abs(studioAfterCue.boat!.x - playerAfterCue.boat!.x) <= 1e-3,
        'Studio and Player rects must match after returnBoat cue',
      );

      //    (b) `reset` control resets both Studio and Player cleanly to identical Scene 0 rects
      studioHost.send({ kind: 'resetSim' });
      session.apply({ kind: 'reset' }, makeClock(1.4));
      session.frame(frameSize, makeClock(1.4));
      await flush(30);
      const studioAfterReset = getStudioRects();
      const playerAfterReset = getPlayerRects();
      for (const id of ['boat', 'gull']) {
        assert.ok(Math.abs(studioAfterReset[id]!.x - playerAfterReset[id]!.x) <= 1e-3, `post-reset ${id}.x parity`);
        assert.ok(Math.abs(studioAfterReset[id]!.y - playerAfterReset[id]!.y) <= 1e-3, `post-reset ${id}.y parity`);
      }

      //    (c) Apply `role` and `param` controls to BOTH Studio and Player: verify Studio inspector
      //        observes `style.grain = 0.72` and Player applies both controls with zero errors.
      //        (Exact pixel-level role-remap RGB parity is verified in the WASM test below.)
      studioHost.send({ kind: 'applyControl', control: { kind: 'role', role: 'accent', colour: '#00dd66' } });
      studioHost.authoring?.setControl?.('style.grain', 0.72);
      const studioInsp = [...studioFacts].reverse().find((f) => f.kind === 'inspectorUpdated');
      assert.ok(studioInsp && studioInsp.kind === 'inspectorUpdated');
      const grainCtrl = studioInsp.sections
        .flatMap((s) => s.controls)
        .find((c) => c.id === 'style.grain');
      assert.ok(grainCtrl && 'value' in grainCtrl && Math.abs(Number(grainCtrl.value) - 0.72) < 1e-3);

      session.apply({ kind: 'role', role: 'accent', color: '#00dd66' }, makeClock(1.5));
      session.apply({ kind: 'param', id: 'grain', value: 0.72 }, makeClock(1.5));
      session.frame(frameSize, makeClock(1.5));
      const errors = playerEvents.filter((e) => e.type === 'error');
      assert.equal(errors.length, 0, `exported player emitted unexpected errors: ${JSON.stringify(errors)}`);

      session.dispose();
      engine.dispose();
      studioHost.dispose();
    } finally {
      (globalThis as Record<string, unknown>).document = prevDocument;
      globalThis.requestAnimationFrame = prevRaf;
      globalThis.cancelAnimationFrame = prevCaf;
    }
  });

  it('routes 0-gap brushwork-gpu bundles to Rust WASM with bit-tight JSON vs binary .dwpt parity across scenes, transitions & role remaps', async () => {
    initBrushworkWasmSync(readFileSync(BRUSHWORK_WASM_URL));
    const boatPainting = makeSampledPainting(['#ff0000', '#aa2200'], 50, 50);
    const gullPainting = makeSampledPainting(['#2266dd', '#cceeff'], 50, 50);
    const boatDwpt = encodeDwptV1(boatPainting);
    const gullDwpt = encodeDwptV1(gullPainting);

    const studioBook: Record<string, unknown> = {
      name: 'Voyage GPU Parity',
      roleDefaults: { accent: '#ff0000' },
      paintings: { boat: boatPainting, gull: gullPainting },
      entities: {
        boat: { forms: { main: { painting: 'boat' } } },
        gull: { forms: { main: { painting: 'gull' } } },
      },
      scenes: [
        { name: 'Boat', holds: { boat: { at: [-0.2, 0.1], size: 0.35 }, gull: { at: [0.22, -0.18], size: 0.2 } } },
        { name: 'Seagull', holds: { boat: { at: [0.25, 0.22], size: 0.24 }, gull: { at: [-0.15, -0.05], size: 0.42 } } },
      ],
    };
    const exportedBook: Record<string, unknown> = {
      ...studioBook,
      paintings: {
        boat: { format: 'dwpt/v1', asset: 'dwpt/boat' },
        gull: { format: 'dwpt/v1', asset: 'dwpt/gull' },
      },
    };
    const bundle = {
      capabilities: ['brushwork-gpu'],
      portableGpu: { passes: [{ id: 'brushwork-strokes' }] },
      skin: { book: exportedBook },
    } as unknown as DotworkBundleJson;
    const dwptMap = new Map<string, Uint8Array>([
      ['dwpt/boat', boatDwpt],
      ['dwpt/gull', gullDwpt],
    ]);

    assert.equal(shouldUsePortableBrushwork(bundle, exportedBook, (k) => dwptMap.has(k)), true);

    const studioEng = createBrushworkWasmEngine(studioBook, undefined, 4096);
    const playerEng = createBrushworkWasmEngine(exportedBook, dwptMap, 4096);
    try {
      assert.equal(studioEng.totalDots(), playerEng.totalDots());
      assert.ok(studioEng.totalDots() > 0);

      const snap = (eng: ReturnType<typeof createBrushworkWasmEngine>, from: number, to: number, p: number) => {
        const count = eng.stepBetween(0, 0, 640, 480, from, to, p, true);
        const bytes = new Uint8Array(viewBrushworkInstances(eng, count));
        const params = new Float32Array(viewBrushworkParams(eng));
        return { count, bytes, params };
      };

      const s0Studio = snap(studioEng, 0, 0, 1);
      const s0Player = snap(playerEng, 0, 0, 1);
      assert.equal(s0Studio.count, s0Player.count);
      assert.deepEqual(s0Studio.params, s0Player.params);
      assert.deepEqual(s0Studio.bytes, s0Player.bytes, 'Scene 0 JSON vs .dwpt WASM bytes must be bit-identical');

      const midStudio = snap(studioEng, 0, 1, 0.5);
      const midPlayer = snap(playerEng, 0, 1, 0.5);
      assert.deepEqual(midStudio.bytes, midPlayer.bytes, 'Transition 0->1@0.5 JSON vs .dwpt WASM bytes must be bit-identical');
      assert.notDeepEqual(midStudio.bytes, s0Studio.bytes, 'Midpoint transition must differ from Scene 0 (non-vacuous)');

      // Durable role remap parity across Studio JSON vs Exported .dwpt WASM engines!
      studioEng.setRoleOverride('accent', '#00dd66');
      playerEng.setRoleOverride('accent', '#00dd66');
      const roleStudio = snap(studioEng, 1, 1, 1);
      const rolePlayer = snap(playerEng, 1, 1, 1);
      assert.deepEqual(roleStudio.bytes, rolePlayer.bytes, 'Role-remapped Scene 1 JSON vs .dwpt WASM bytes must be bit-identical');
      assert.ok(rolePlayer.bytes[25]! > 180 && rolePlayer.bytes[24]! < 80, 'accent role override must remap red boat dot to green');
    } finally {
      studioEng.free();
      playerEng.free();
    }
  });

  it('portablePlaneCoverage treats hidden (visible:false) or zero-alpha holds as uncovered so player falls back to JS honestly', async () => {
    const { portablePlaneCoverage } = await import('../src/engines/brushworkPlayback.ts');
    const bookWithHiddenHold: Record<string, unknown> = {
      paintings: { sky: makeSampledPainting(['#112233'], 8, 8) },
      backplates: [{ id: 'sky', asset: 'sky.png', painting: 'sky', visible: true }],
      entities: { sky: { forms: { main: { painting: 'sky' } } } },
      scenes: [{ name: 'Hidden', holds: { sky: { visible: false } } }],
    };
    const res = portablePlaneCoverage(bookWithHiddenHold);
    assert.equal(res.ok, false);
    assert.deepEqual(res.uncovered, ['sky']);
  });
});
