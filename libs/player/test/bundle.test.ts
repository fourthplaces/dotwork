// Tests: bundle.ts, container.ts, clock.ts, layout.ts — no DOM, no WASM, no engines.

import { describe, it } from 'node:test';
import assert from 'node:assert/strict';

import {
  bundleProblems, requiredCapabilities, engineKind, fromPublished, toPublished,
  normalizeColor, guardValue, resolveInterface, slotAssets, isDotworkBundle, isPublishedBundle,
  DOTWORK_FORMAT, type DotworkBundleJson,
} from '../src/bundle.ts';
import type { InterfaceParam } from '../src/types.ts';
import {
  loadingPlan, keysFor, openBytes, openSync, checkAsset, imageSize,
  type LoadingPlan,
} from '../src/container.ts';
import { Timeline, crossedCues, MAX_STEP_SECS } from '../src/clock.ts';
import { parseAspect, fitBox, backingSize, mmPerPx, containerStyle, posterStyle } from '../src/layout.ts';
import { sha256Hex } from '../src/hash.ts';
import { bytesToBase64 } from '../src/hash.ts';
import { isZip, isSafeEntryPath } from '../src/zip.ts';
import { isBehaviorScriptAllowed } from '../src/player.ts';

// -- helpers ----------------------------------------------------------------

function minimalBundle(overrides: Partial<DotworkBundleJson> = {}): DotworkBundleJson {
  return {
    format: DOTWORK_FORMAT,
    version: 1,
    runtimeClass: 'sandboxed-gpu',
    skinHash: 'abc123',
    skin: {
      document: {
        nodes: [{ id: 'n1', module: 'm1', params: { opacity: 1 } }],
        edges: [],
        output: { node: 'n1' },
        interface: { params: [], roles: [], cues: [], drivers: [], slots: [] },
        scenes: [],
      } as never,
      modules: {
        m1: {
          params: [{ id: 'opacity', type: 'number', default: 1, min: 0, max: 1 }],
          inputs: [],
          outputs: [],
        } as never,
      },
    },
    config: {},
    baked: { assets: {}, shaders: {} },
    ...overrides,
  };
}

function assetBytes(text: string): Uint8Array {
  return new TextEncoder().encode(text);
}

function inlineAsset(text: string, mime = 'application/json') {
  const bytes = assetBytes(text);
  return {
    mimeType: mime,
    hash: `sha256:${sha256Hex(bytes)}`,
    dataBase64: bytesToBase64(bytes),
    bytes: bytes.length,
  };
}

// ===========================================================================
// bundle.ts
// ===========================================================================

describe('bundle.ts', () => {
  it('isDotworkBundle recognises a valid bundle', () => {
    assert.ok(isDotworkBundle(minimalBundle()));
    assert.ok(!isDotworkBundle({ schema: 'render-bundle/v2' }));
    assert.ok(!isDotworkBundle(null));
  });

  it('isPublishedBundle recognises render-bundle/v2', () => {
    assert.ok(isPublishedBundle({ schema: 'render-bundle/v2', document: {}, modules: {}, shaders: {}, assets: {} }));
    assert.ok(!isPublishedBundle(minimalBundle()));
  });

  it('bundleProblems returns empty for a valid bundle', () => {
    assert.deepEqual(bundleProblems(minimalBundle()), []);
  });

  it('bundleProblems catches bad runtime class', () => {
    const b = minimalBundle({ runtimeClass: 'unknown-thing' });
    const p = bundleProblems(b);
    assert.ok(p.some((s) => s.includes('unknown-thing')));
  });

  it('bundleProblems catches future version', () => {
    const b = minimalBundle({ version: 999 });
    const p = bundleProblems(b);
    assert.ok(p.some((s) => s.includes('999')));
  });

  it('bundleProblems catches code type in non-web-frame', () => {
    const b = minimalBundle();
    b.baked = {
      assets: { 'code.js': { mimeType: 'text/javascript', hash: 'sha256:' + '0'.repeat(64), dataBase64: 'AA==', bytes: 1 } },
    };
    const p = bundleProblems(b);
    assert.ok(p.some((s) => s.includes('text/javascript')));
  });

  it('requiredCapabilities includes wgsl for sandboxed-gpu', () => {
    assert.ok(requiredCapabilities(minimalBundle()).includes('wgsl'));
  });

  it('requiredCapabilities includes web-frame for web-frame runtime', () => {
    const b = minimalBundle({ runtimeClass: 'web-frame' });
    assert.ok(requiredCapabilities(b).includes('web-frame'));
  });

  it('engineKind detects wgsl for sandboxed-gpu', () => {
    assert.equal(engineKind(minimalBundle()), 'wgsl');
  });

  it('engineKind detects brushwork', () => {
    assert.equal(engineKind(minimalBundle({ runtimeClass: 'brushwork' })), 'brushwork');
  });

  it('engineKind detects web-frame', () => {
    assert.equal(engineKind(minimalBundle({ runtimeClass: 'web-frame' })), 'web-frame');
  });

  it('normalizeColor converts shorthand hex', () => {
    assert.equal(normalizeColor('#abc'), '#aabbcc');
  });

  it('normalizeColor normalises 6-digit hex', () => {
    assert.equal(normalizeColor('#AABBCC'), '#aabbcc');
  });

  it('normalizeColor preserves non-opaque alpha on 8-digit hex and rgba()', () => {
    assert.equal(normalizeColor('#aabbccdd'), '#aabbccdd');
    assert.equal(normalizeColor('#aabbccff'), '#aabbcc');
    assert.equal(normalizeColor('rgba(255, 255, 255, 0.5)'), '#ffffff80');
    assert.equal(normalizeColor('rgba(255, 128, 0, 1)'), '#ff8000');
  });

  it('normalizeColor converts rgb()', () => {
    assert.equal(normalizeColor('rgb(255, 128, 0)'), '#ff8000');
  });

  it('normalizeColor throws on garbage', () => {
    assert.throws(() => normalizeColor('not-a-colour'));
  });

  it('toPublished round-trips a minimal bundle', () => {
    const { bundle, warnings } = toPublished(minimalBundle());
    assert.equal(bundle.schema, 'render-bundle/v2');
    assert.ok(Array.isArray(bundle.document.nodes));
  });

  it('fromPublished converts a render-bundle/v2', () => {
    const pub = {
      schema: 'render-bundle/v2' as const,
      document: {
        nodes: [{ id: 'n1', module: 'm1', params: {} }],
        edges: [],
        output: { node: 'n1' },
        interface: { params: [], roles: [], cues: [], drivers: [], slots: [] },
      },
      modules: {},
      shaders: {},
      assets: {},
    } as never;
    const b = fromPublished(pub);
    assert.equal(b.format, DOTWORK_FORMAT);
    assert.equal(b.runtimeClass, 'sandboxed-gpu');
  });

  it('slotAssets picks config fill over fallback', () => {
    const b = minimalBundle();
    const jsonData = '{}';
    const bytes = assetBytes(jsonData);
    const hash = `sha256:${sha256Hex(bytes)}`;
    b.baked = { assets: { 'img.png': { mimeType: 'image/png', hash, dataBase64: bytesToBase64(bytes), bytes: bytes.length } } };
    b.skin.slots = [{ id: 'source', kind: 'image', fallback: null }];
    b.config = { slots: { source: { kind: 'asset', hash } } };
    const sa = slotAssets(b);
    assert.equal(sa.source, 'img.png');
  });

  it('resolveInterface builds a valid interface', () => {
    const iface = resolveInterface(minimalBundle(), ['wgsl']);
    assert.equal(iface.engine, 'wgsl');
    assert.equal(iface.runtimeClass, 'sandboxed-gpu');
    assert.ok(iface.capabilities.deterministic);
  });
});

// ===========================================================================
// container.ts
// ===========================================================================

describe('container.ts', () => {
  it('loadingPlan splits assets into phases', () => {
    const b = minimalBundle();
    const jsonData = '{"x":1}';
    b.baked = {
      poster: 'poster.webp',
      assets: {
        'poster.webp': inlineAsset(jsonData),
        'scene1.png': { ...inlineAsset(jsonData), scene: 's1' },
        'scene2.png': { ...inlineAsset(jsonData), scene: 's2' },
        'eager.png': { ...inlineAsset(jsonData), preload: 'all' },
      },
    };
    b.skin.document.scenes = [{ id: 's1' }, { id: 's2' }] as never;
    const plan = loadingPlan(b);
    assert.ok(plan.initial.includes('poster.webp'), 'poster is initial');
    // scene1.png's scene is s1 which is firstScene, so it goes to initial (not byScene)
    assert.ok(plan.initial.includes('scene1.png'), 'first-scene asset is initial');
    assert.ok(plan.eager.includes('eager.png'), 'preload:all asset is eager');
    // scene2.png's scene is s2 which is NOT the first scene, so it goes to byScene
    assert.ok(plan.byScene.s2?.includes('scene2.png'), 'non-first-scene asset is byScene');
  });

  it('keysFor initial returns only initial', () => {
    const plan: LoadingPlan = {
      firstScene: 's1', scenes: ['s1', 's2'],
      initial: ['a'], eager: ['b'], byScene: { s1: ['c'], s2: ['d'] }, unscened: ['e'],
    };
    assert.deepEqual(keysFor(plan, 'initial'), ['a']);
  });

  it('keysFor all returns everything', () => {
    const plan: LoadingPlan = {
      firstScene: 's1', scenes: ['s1', 's2'],
      initial: ['a'], eager: ['b'], byScene: { s1: ['c'], s2: ['d'] }, unscened: ['e'],
    };
    const all = keysFor(plan, 'all');
    assert.ok(all.includes('a') && all.includes('b') && all.includes('c') && all.includes('d') && all.includes('e'));
  });

  it('keysFor lazy includes current and next scene', () => {
    const plan: LoadingPlan = {
      firstScene: 's1', scenes: ['s1', 's2', 's3'],
      initial: ['a'], eager: ['b'], byScene: { s1: ['c'], s2: ['d'], s3: ['f'] }, unscened: [],
    };
    const keys = keysFor(plan, 'lazy', 's1');
    assert.ok(keys.includes('c') && keys.includes('d'));
    assert.ok(!keys.includes('f'));
  });

  it('openBytes reads a JSON bundle', () => {
    const b = minimalBundle();
    const json = JSON.stringify(b);
    const loaded = openBytes(new TextEncoder().encode(json));
    assert.equal(loaded.bundle.runtimeClass, 'sandboxed-gpu');
  });

  it('openBytes refuses oversized manifests', () => {
    const big = 'x'.repeat(100);
    assert.throws(
      () => openBytes(new TextEncoder().encode(big), { maxManifestBytes: 10 }),
      /manifest/i,
    );
  });

  it('openSync returns null for a URL string', () => {
    assert.equal(openSync('https://example.com/foo.dotwork'), null);
  });

  it('openSync reads a parsed bundle object', () => {
    const b = minimalBundle();
    const loaded = openSync(b);
    assert.ok(loaded);
    assert.equal(loaded!.bundle.skinHash, 'abc123');
  });

  it('checkAsset accepts valid inline data', () => {
    const json = '{"hello":"world"}';
    const bytes = assetBytes(json);
    const asset = inlineAsset(json);
    assert.doesNotThrow(() => checkAsset('test.json', asset, bytes, 'sandboxed-gpu'));
  });

  it('checkAsset rejects hash mismatch', () => {
    const json = '{"hello":"world"}';
    const bytes = assetBytes(json);
    const asset = { ...inlineAsset(json), hash: 'sha256:' + '0'.repeat(64) };
    assert.throws(() => checkAsset('test.json', asset, bytes, 'sandboxed-gpu'), /hashes to/);
  });

  it('checkAsset rejects size mismatch', () => {
    const json = '{"hello":"world"}';
    const bytes = assetBytes(json);
    const asset = { ...inlineAsset(json), bytes: 1 };
    assert.throws(() => checkAsset('test.json', asset, bytes, 'sandboxed-gpu'), /bytes/);
  });

  it('checkAsset rejects WASM outside web-frame', () => {
    // WASM magic: \x00asm
    const bytes = new Uint8Array([0x00, 0x61, 0x73, 0x6d, 0x01, 0x00, 0x00, 0x00]);
    const asset = { mimeType: 'application/wasm', hash: `sha256:${sha256Hex(bytes)}`, bytes: 8 };
    assert.throws(() => checkAsset('mod.wasm', asset, bytes, 'sandboxed-gpu'), /WebAssembly/);
  });

  it('checkAsset allows WASM in web-frame', () => {
    const bytes = new Uint8Array([0x00, 0x61, 0x73, 0x6d, 0x01, 0x00, 0x00, 0x00]);
    const asset = { mimeType: 'application/wasm', hash: `sha256:${sha256Hex(bytes)}`, bytes: 8 };
    assert.doesNotThrow(() => checkAsset('mod.wasm', asset, bytes, 'web-frame'));
  });

  it('imageSize reads PNG dimensions', () => {
    // Minimal valid PNG header with IHDR
    const png = new Uint8Array([
      0x89, 0x50, 0x4e, 0x47, 0x0d, 0x0a, 0x1a, 0x0a, // PNG sig
      0x00, 0x00, 0x00, 0x0d, 0x49, 0x48, 0x44, 0x52, // IHDR length + type
      0x00, 0x00, 0x01, 0x00, // width 256
      0x00, 0x00, 0x00, 0x80, // height 128
      0x08, 0x02, 0x00, 0x00, 0x00, // rest of IHDR
    ]);
    const size = imageSize(png);
    assert.deepEqual(size, { width: 256, height: 128 });
  });
});

// ===========================================================================
// zip.ts
// ===========================================================================

describe('zip.ts', () => {
  it('isZip detects PK header', () => {
    assert.ok(isZip(new Uint8Array([0x50, 0x4b, 0x03, 0x04, 0x00])));
    assert.ok(!isZip(new Uint8Array([0x7b, 0x22])));
    assert.ok(!isZip(new Uint8Array([0x50, 0x4b])));
  });

  it('isSafeEntryPath rejects dangerous paths', () => {
    assert.ok(isSafeEntryPath('assets/foo.png'));
    assert.ok(!isSafeEntryPath(''));
    assert.ok(!isSafeEntryPath('/absolute'));
    assert.ok(!isSafeEntryPath('../escape'));
    assert.ok(!isSafeEntryPath('a/../b'));
    assert.ok(!isSafeEntryPath('a\\b'));
    assert.ok(!isSafeEntryPath('a:b'));
    assert.ok(!isSafeEntryPath('a/./b'));
    assert.ok(!isSafeEntryPath('a//b'));
  });
});

// ===========================================================================
// clock.ts
// ===========================================================================

describe('clock.ts', () => {
  it('clockAt with no controls returns zeroed clocks', () => {
    const tl = new Timeline({ playing: false, calm: false });
    const c = tl.clockAt(5);
    assert.equal(c.transition_secs, 5);
    assert.equal(c.cue_clock.secs, 0);
    assert.equal(c.ambient_secs, 0);
    assert.equal(c.cue_clock.mode, 'paused');
  });

  it('clockAt advances cue and ambient while playing', () => {
    const tl = new Timeline({ playing: true, calm: false });
    const c = tl.clockAt(3);
    assert.equal(c.transition_secs, 3);
    assert.equal(c.cue_clock.secs, 3);
    assert.equal(c.ambient_secs, 3);
    assert.equal(c.cue_clock.mode, 'free_running');
  });

  it('clockAt stops ambient when calm', () => {
    const tl = new Timeline({ playing: true, calm: false });
    tl.push(1, { kind: 'calm', value: true });
    const c = tl.clockAt(3);
    assert.equal(c.cue_clock.secs, 3); // cue still runs
    assert.equal(c.ambient_secs, 1); // ambient froze at t=1
  });

  it('clockAt stops cue and ambient when paused', () => {
    const tl = new Timeline({ playing: true, calm: false });
    tl.push(2, { kind: 'playing', value: false });
    const c = tl.clockAt(5);
    assert.equal(c.cue_clock.secs, 2);
    assert.equal(c.ambient_secs, 2);
    assert.equal(c.cue_clock.mode, 'paused');
  });

  it('since_last_input_secs tracks input controls', () => {
    const tl = new Timeline({ playing: true, calm: false });
    tl.push(1, { kind: 'param', id: 'x', value: 0.5 });
    const c = tl.clockAt(4);
    assert.equal(c.since_last_input_secs, 3);
  });

  it('crossedCues fires on forward crossing', () => {
    const cues = [{ id: 'c1', at_progress: 0.5, crossing: 'forward' }];
    assert.deepEqual(crossedCues(cues, 0.3, 0.6), ['c1']);
    assert.deepEqual(crossedCues(cues, 0.6, 0.3), []);
  });

  it('crossedCues fires both directions', () => {
    const cues = [{ id: 'c1', at_progress: 0.5, crossing: 'both' }];
    assert.deepEqual(crossedCues(cues, 0.3, 0.6), ['c1']);
    assert.deepEqual(crossedCues(cues, 0.6, 0.3), ['c1']);
  });

  it('crossedCues does not fire without crossing', () => {
    const cues = [{ id: 'c1', at_progress: 0.5 }];
    assert.deepEqual(crossedCues(cues, 0.1, 0.4), []);
  });

  it('Timeline deduplicates identical driver values', () => {
    const tl = new Timeline({ playing: true, calm: false });
    tl.push(0, { kind: 'driver', id: 'scroll', value: 0.5 });
    tl.push(1, { kind: 'driver', id: 'scroll', value: 0.5 });
    // The second push with same value returns the existing entry
    assert.equal(tl.controls.length, 1);
  });

  it('Timeline.between returns controls in range', () => {
    const tl = new Timeline({ playing: true, calm: false });
    tl.push(1, { kind: 'param', id: 'a', value: 1 });
    tl.push(2, { kind: 'param', id: 'b', value: 2 });
    tl.push(3, { kind: 'param', id: 'c', value: 3 });
    const range = tl.between(1, 3);
    assert.equal(range.length, 2);
    assert.equal(range[0]!.control.kind, 'param');
  });

  it('MAX_STEP_SECS is 0.25', () => {
    assert.equal(MAX_STEP_SECS, 0.25);
  });
});

// ===========================================================================
// layout.ts
// ===========================================================================

describe('layout.ts', () => {
  it('parseAspect handles ratio strings', () => {
    assert.equal(parseAspect('16/9'), 16 / 9);
    assert.equal(parseAspect('16:9'), 16 / 9);
    assert.equal(parseAspect('16x9'), 16 / 9);
  });

  it('parseAspect handles numbers', () => {
    assert.equal(parseAspect(1.5), 1.5);
    assert.equal(parseAspect(0), null);
    assert.equal(parseAspect(-1), null);
    assert.equal(parseAspect(Infinity), null);
  });

  it('parseAspect handles decimal strings', () => {
    assert.equal(parseAspect('1.5'), 1.5);
  });

  it('parseAspect returns null for garbage', () => {
    assert.equal(parseAspect(''), null);
    assert.equal(parseAspect(null), null);
    assert.equal(parseAspect(undefined), null);
    assert.equal(parseAspect('abc'), null);
  });

  it('fitBox contain letterboxes a wide artwork in a tall box', () => {
    const r = fitBox(100, 200, 2, 'contain');
    assert.equal(r.width, 100);
    assert.equal(r.height, 50);
    assert.equal(r.y, 75);
  });

  it('fitBox cover crops a wide artwork in a tall box', () => {
    const r = fitBox(100, 200, 2, 'cover');
    assert.equal(r.height, 200);
    assert.equal(r.width, 400);
    assert.equal(r.x, -150);
  });

  it('fitBox fill ignores aspect', () => {
    const r = fitBox(100, 200, 2, 'fill');
    assert.deepEqual(r, { x: 0, y: 0, width: 100, height: 200 });
  });

  it('backingSize caps at maxDpr and 8192', () => {
    const s = backingSize(100, 100, 4, 2);
    assert.equal(s.width, 200);
    assert.equal(s.dpr, 2);
  });

  it('backingSize caps per-side at 8192', () => {
    const s = backingSize(10000, 100, 1, 1);
    assert.equal(s.width, 8192);
  });

  it('mmPerPx auto is 25.4/96 / dpr', () => {
    const v = mmPerPx('auto', 2);
    assert.ok(v !== null && Math.abs(v - 25.4 / 96 / 2) < 1e-9);
  });

  it('mmPerPx undefined is null', () => {
    assert.equal(mmPerPx(undefined, 2), null);
  });

  it('containerStyle sets aspectRatio when given', () => {
    const s = containerStyle(16 / 9);
    assert.ok(s.aspectRatio !== undefined);
  });

  it('posterStyle sets object-fit', () => {
    const s = posterStyle('contain');
    assert.equal(s.objectFit, 'contain');
  });
});

// ===========================================================================
// hash.ts
// ===========================================================================

describe('hash.ts', () => {
  it('sha256Hex hashes empty buffer', () => {
    const hex = sha256Hex(new Uint8Array(0));
    assert.equal(hex, 'e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855');
  });

  it('sha256Hex hashes "hello"', () => {
    const hex = sha256Hex(new TextEncoder().encode('hello'));
    assert.equal(hex, '2cf24dba5fb0a30e26e83b2ac5b9e29e1b161e5c1fa7425e73043362938b9824');
  });
});

// ===========================================================================
// import guard: the root barrel must not pull in engines or studio
// ===========================================================================

describe('import guard', () => {
  it('index.ts does not import engine modules', async () => {
    const { readFileSync } = await import('node:fs');
    const src = readFileSync(new URL('../src/index.ts', import.meta.url), 'utf8');
    assert.ok(!src.includes('./engines/wgsl'), 'index.ts must not import wgsl engine');
    assert.ok(!src.includes('./engines/brushwork'), 'index.ts must not import brushwork engine');
    assert.ok(!src.includes('./engines/web-frame'), 'index.ts must not import web-frame engine');
    assert.ok(!src.includes('@dotwork/render-host/runtime'), 'index.ts must not import render-host runtime');
  });

  it('player.ts uses dynamic import for engines', async () => {
    const { readFileSync } = await import('node:fs');
    const src = readFileSync(new URL('../src/player.ts', import.meta.url), 'utf8');
    // All engine imports should be dynamic import() calls, not static imports
    assert.ok(!src.match(/^import .* from ['"]\.\/engines\/(wgsl|brushwork|web-frame)/m),
      'player.ts must not statically import engine modules');
    // But it should have dynamic imports
    assert.ok(src.includes("import('./engines/wgsl"), 'player.ts should dynamically import wgsl');
    assert.ok(src.includes("import('./engines/brushwork"), 'player.ts should dynamically import brushwork');
    assert.ok(src.includes("import('./engines/web-frame"), 'player.ts should dynamically import web-frame');
  });
});

// ===========================================================================
// SSR: poster-derived aspect-ratio for zero CLS
// ===========================================================================

describe('SSR poster aspect-ratio', () => {
  it('containerStyle omits aspectRatio when no aspect is known', () => {
    const s = containerStyle(null);
    assert.equal(s.aspectRatio, undefined);
  });

  it('posterOf returns poster dimensions from an inline bundle', () => {
    // Build a bundle with a 256x192 WebP poster (we use a PNG header since that's what imageSize reads).
    const b = minimalBundle();
    // Minimal PNG 256x192 header bytes
    const pngHeader = new Uint8Array([
      0x89, 0x50, 0x4e, 0x47, 0x0d, 0x0a, 0x1a, 0x0a,
      0x00, 0x00, 0x00, 0x0d, 0x49, 0x48, 0x44, 0x52,
      0x00, 0x00, 0x01, 0x00, // width 256
      0x00, 0x00, 0x00, 0xc0, // height 192
      0x08, 0x02, 0x00, 0x00, 0x00,
    ]);
    const hash = `sha256:${sha256Hex(pngHeader)}`;
    b.baked = {
      poster: 'poster.png',
      assets: {
        'poster.png': { mimeType: 'image/png', hash, dataBase64: bytesToBase64(pngHeader), bytes: pngHeader.length },
      },
    };
    const loaded = openBytes(new TextEncoder().encode(JSON.stringify(b)));
    const poster = loaded.poster();
    assert.ok(poster, 'poster should be readable');
    assert.equal(poster!.width, 256);
    assert.equal(poster!.height, 192);

    // Derive aspect from poster and use it in containerStyle (the SSR path)
    const posterAspect = poster!.width && poster!.height ? poster!.width / poster!.height : null;
    const style = containerStyle(posterAspect);
    assert.ok(style.aspectRatio, 'SSR container must have aspect-ratio from poster dimensions');
    assert.ok(style.aspectRatio!.includes('1.333'), `Expected ~1.333, got ${style.aspectRatio}`);
  });

  it('react.ts DotworkCanvas derives aspect from poster when no explicit aspect is given', async () => {
    // Verify the source code path: when aspect is null and poster has dimensions,
    // effectiveAspect should be computed from poster.
    const { readFileSync } = await import('node:fs');
    const src = readFileSync(new URL('../src/react.ts', import.meta.url), 'utf8');
    assert.ok(src.includes('effectiveAspect'), 'DotworkCanvas should compute effectiveAspect from poster dimensions');
    assert.ok(src.includes('poster?.width'), 'effectiveAspect should use poster.width');
    assert.ok(src.includes('containerStyle(effectiveAspect)'), 'containerStyle should use effectiveAspect');
  });
});

// ===========================================================================
// T42: behavior.js ScriptTrustPolicy gate
// ===========================================================================

describe('scriptTrustPolicy', () => {
  const sampleHash = sha256Hex(new TextEncoder().encode('var __dotworkBehavior = {};'));

  it('defaults to refusing unverified behavior.js', () => {
    assert.equal(isBehaviorScriptAllowed(undefined, sampleHash), false);
    assert.equal(isBehaviorScriptAllowed({ mode: 'refuse' }, sampleHash), false);
  });

  it('allows matching sha256 (case-insensitive) under allow-verified and rejects mismatches', () => {
    assert.equal(
      isBehaviorScriptAllowed({ mode: 'allow-verified', sha256: [sampleHash.toUpperCase()] }, sampleHash),
      true,
    );
    assert.equal(
      isBehaviorScriptAllowed({ mode: 'allow-verified', sha256: ['0'.repeat(64)] }, sampleHash),
      false,
    );
    assert.equal(
      isBehaviorScriptAllowed({ mode: 'allow-verified', sha256: [sampleHash] }, null),
      false,
    );
  });

  it('allows any script only when explicitly configured with allow-all', () => {
    assert.equal(isBehaviorScriptAllowed({ mode: 'allow-all' }, sampleHash), true);
    assert.equal(isBehaviorScriptAllowed({ mode: 'allow-all' }, null), true);
  });
});

describe('portable-gpu bundle contract parity', () => {
  it('recognizes compiler-emitted portable-gpu dotwork.bundle envelopes cleanly without rejecting as invalid-bundle', async () => {
    const portableGpuBundle = {
      format: 'dotwork.bundle',
      version: 1,
      runtimeClass: 'portable-gpu',
      capabilities: ['portable-gpu', 'gpu-engine-js'],
      id: 'marker',
      title: 'Marker Engine',
      portableGpu: {
        profile: 'portable-gpu/v1',
        maxInstances: 1024,
        strideBytes: 20,
        fixedStepSecs: 1 / 60,
        seed: 42,
        passes: [{ id: 'main', targets: { wgsl: '// shader' } }],
      },
      scripts: [{ role: 'gpu-engine', path: 'engine.js', sha256: `sha256:${'a'.repeat(64)}`, source: '' }],
    };
    const loaded = openSync(portableGpuBundle as unknown as DotworkBundleJson);
    assert.ok(loaded, 'openSync must return LoadedDotwork for portable-gpu bundle');
    assert.equal(loaded.bundle.runtimeClass, 'portable-gpu');
    assert.deepEqual(bundleProblems(loaded.bundle), []);
    assert.equal(engineKind(loaded.bundle), 'portable-gpu');
    assert.deepEqual(requiredCapabilities(loaded.bundle), ['portable-gpu', 'gpu-engine-js']);
    const iface = resolveInterface(loaded.bundle, ['wgsl']);
    assert.equal(iface.engine, 'portable-gpu');
    assert.deepEqual(iface.capabilities.required, ['portable-gpu', 'gpu-engine-js']);
  });

  it('decodes the shared compiler-emitted golden portable-gpu fixture identically to Rust, Swift, and Android', async () => {
    const { readFileSync } = await import('node:fs');
    const fixtureUrl = new URL(
      '../../rust/dotwork-compiler/tests/fixtures/golden_portable_gpu.dotwork.json',
      import.meta.url,
    );
    const bytes = readFileSync(fixtureUrl);
    const loaded = openBytes(new Uint8Array(bytes));
    assert.equal(loaded.bundle.format, 'dotwork.bundle');
    assert.equal(loaded.bundle.runtimeClass, 'portable-gpu');
    assert.equal(loaded.bundle.id, 'custom/watercolor');
    assert.deepEqual(bundleProblems(loaded.bundle), []);
    assert.equal(engineKind(loaded.bundle), 'portable-gpu');
    assert.ok(requiredCapabilities(loaded.bundle).includes('portable-gpu'));
    const pg = loaded.bundle.portableGpu as {
      strideBytes: number;
      maxInstances: number;
      passes: Array<{ id: string; wgsl?: string; metalMsl?: string; glslEs300Vs?: string; glslEs300Fs?: string }>;
      scene?: { tokens?: Record<string, string>; nodes?: Array<{ tag: string }> };
    };
    assert.equal(pg.strideBytes, 20);
    assert.ok(pg.passes.length >= 2);
    assert.ok(pg.passes.every((p) => p.wgsl?.includes('vs_main') && p.metalMsl?.includes('vs_main')));
    assert.ok(pg.passes.every((p) => p.glslEs300Vs?.includes('#version 300 es') && p.glslEs300Fs?.includes('#version 300 es')));
    assert.equal(pg.scene?.tokens?.accent, '#52ffd8');
    assert.equal(pg.scene?.nodes?.[0]?.tag, 'Paper');
  });
});
