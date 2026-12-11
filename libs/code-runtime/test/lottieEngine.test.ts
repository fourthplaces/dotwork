import assert from 'node:assert/strict';
import fs from 'node:fs';
import path from 'node:path';
import test from 'node:test';
import { fileURLToPath } from 'node:url';
import zlib from 'node:zlib';

import {
  classifyDropSourceKind,
  type LayerNode,
  type RendererFact,
} from '@dotwork/stage-protocol';
import {
  buildWebEngineScene,
  compileSchemaToControls,
  createSchemaPcStyleSchema,
  defineWebEngine,
  type EngineTargetSchema,
} from '../src/index.ts';
import { lottieController } from '../../../examples/paperclip/engines/lottie/controller.ts';
import {
  compileSceneToLottieDocument,
  evalMulti,
  evalNumber,
  exportLottieJson,
  makeLottieVirtualLayerId,
  packDotLottie,
  parseLottieJson,
  parseLottieVirtualLayerId,
  parseSvgPathToLottieBezier,
  resolveFrameForTime,
  solveCubicBezier,
  unpackDotLottie,
  type LottieJson,
} from '../../../examples/paperclip/engines/lottie/model.ts';
import { renderLottieFrame } from '../../../examples/paperclip/engines/lottie/renderer.ts';

const ROOT = path.resolve(path.dirname(fileURLToPath(import.meta.url)), '../../..');
const LOTTIE_DIR = path.join(ROOT, 'examples/paperclip/engines/lottie');

function makeMinimalStoredZip(entries: Array<{ name: string; data: Uint8Array; deflate?: boolean }>): Uint8Array {
  const localParts: Uint8Array[] = [];
  const centralParts: Uint8Array[] = [];
  let offset = 0;

  for (const entry of entries) {
    const nameBytes = new TextEncoder().encode(entry.name);
    const body = entry.deflate ? new Uint8Array(zlib.deflateRawSync(entry.data)) : entry.data;
    const method = entry.deflate ? 8 : 0;

    const local = new Uint8Array(30 + nameBytes.length + body.length);
    const ldv = new DataView(local.buffer);
    ldv.setUint32(0, 0x04034b50, true);
    ldv.setUint16(4, 20, true);
    ldv.setUint16(8, method, true);
    ldv.setUint32(18, body.length, true);
    ldv.setUint32(22, entry.data.length, true);
    ldv.setUint16(26, nameBytes.length, true);
    local.set(nameBytes, 30);
    local.set(body, 30 + nameBytes.length);
    localParts.push(local);

    const central = new Uint8Array(46 + nameBytes.length);
    const cdv = new DataView(central.buffer);
    cdv.setUint32(0, 0x02014b50, true);
    cdv.setUint16(4, 20, true);
    cdv.setUint16(6, 20, true);
    cdv.setUint16(10, method, true);
    cdv.setUint32(20, body.length, true);
    cdv.setUint32(24, entry.data.length, true);
    cdv.setUint16(28, nameBytes.length, true);
    cdv.setUint32(42, offset, true);
    central.set(nameBytes, 46);
    centralParts.push(central);

    offset += local.length;
  }

  const centralSize = centralParts.reduce((s, p) => s + p.length, 0);
  const eocd = new Uint8Array(22);
  const edv = new DataView(eocd.buffer);
  edv.setUint32(0, 0x06054b50, true);
  edv.setUint16(8, entries.length, true);
  edv.setUint16(10, entries.length, true);
  edv.setUint32(12, centralSize, true);
  edv.setUint32(16, offset, true);

  const total = offset + centralSize + eocd.length;
  const out = new Uint8Array(total);
  let pos = 0;
  for (const p of [...localParts, ...centralParts, eocd]) {
    out.set(p, pos);
    pos += p.length;
  }
  return out;
}

function createMock2DContext() {
  const ops: string[] = [];
  const ctx = {
    fillStyle: '' as unknown,
    strokeStyle: '' as unknown,
    lineWidth: 1,
    lineCap: 'butt',
    lineJoin: 'miter',
    miterLimit: 10,
    lineDashOffset: 0,
    globalAlpha: 1,
    globalCompositeOperation: 'source-over',
    font: '',
    textAlign: 'left',
    textBaseline: 'alphabetic',
    save: () => ops.push('save'),
    restore: () => ops.push('restore'),
    setTransform: () => {},
    transform: () => {},
    translate: () => {},
    scale: () => {},
    clearRect: () => ops.push('clearRect'),
    fillRect: () => ops.push('fillRect'),
    strokeRect: () => ops.push('strokeRect'),
    beginPath: () => ops.push('beginPath'),
    moveTo: () => {},
    lineTo: () => {},
    bezierCurveTo: () => ops.push('bezierCurveTo'),
    rect: () => {},
    roundRect: () => {},
    closePath: () => {},
    clip: () => ops.push('clip'),
    fill: () => ops.push('fill'),
    stroke: () => ops.push('stroke'),
    setLineDash: () => {},
    fillText: (t: string) => ops.push(`fillText:${t}`),
    measureText: (t: string) => ({ width: t.length * 8 }),
    createLinearGradient: () => ({ addColorStop: () => {} }),
    createRadialGradient: () => ({ addColorStop: () => {} }),
  };
  return { ctx: ctx as unknown as CanvasRenderingContext2D, ops };
}

test('Lottie schema.json synthesizes grouped Lego Inspector controls, tokenRef support, AI manifest, and pipeline metadata', () => {
  const raw = JSON.parse(fs.readFileSync(path.join(LOTTIE_DIR, 'schema.json'), 'utf8')) as EngineTargetSchema & {
    pipeline?: { promptGuide?: string; styles?: unknown[]; stages?: unknown[] };
    platformBindings?: Record<string, { import?: string; view?: string; engine?: string; assetArg?: string }>;
  };
  assert.equal(raw.id, 'custom/lottie');
  assert.equal(raw.runtime, 'platform-adapter');
  assert.equal(raw.mountable, true);
  assert.equal(raw.platformBindings?.swiftui?.view, 'DotworkLottieView');
  assert.equal(raw.platformBindings?.swiftui?.assetArg, 'name');
  assert.equal(raw.platformBindings?.web?.engine, './engine.ts');
  assert.ok(raw.pipeline?.promptGuide && raw.pipeline.promptGuide.length > 40);
  assert.ok((raw.pipeline?.styles?.length ?? 0) >= 3);

  const lottieSections = compileSchemaToControls(raw, 'Lottie', {
    src: 'rocket-launch',
    progress: 0.4,
    speed: 1.25,
    loopMode: 'bounce',
  });
  assert.deepEqual(
    lottieSections.map((s) => s.title),
    ['Playback', 'Stage', 'Composition'],
  );
  const allLottieControls = lottieSections.flatMap((s) => s.controls);
  assert.equal(allLottieControls.find((c) => c.id === 'schemaArg.src')?.kind, 'select');
  assert.equal(allLottieControls.find((c) => c.id === 'schemaArg.progress')?.kind, 'slider');
  assert.equal(allLottieControls.find((c) => c.id === 'schemaArg.playing')?.kind, 'toggle');
  assert.equal(allLottieControls.find((c) => c.id === 'schemaArg.loopMode')?.kind, 'segmented');
  assert.equal(allLottieControls.find((c) => c.id === 'schemaArg.direction')?.kind, 'segmented');
  const bgCtrl = allLottieControls.find((c) => c.id === 'schemaArg.background');
  assert.equal(bgCtrl?.kind, 'color');
  assert.equal(bgCtrl?.kind === 'color' && bgCtrl.supportsTokenRef, true);
  const widthCtrl = allLottieControls.find((c) => c.id === 'schemaArg.width');
  assert.equal(widthCtrl?.kind, 'number');
  assert.equal(widthCtrl?.kind === 'number' && widthCtrl.rowGroup, 'size');

  // Distinct semantic tag `Star` has crisp grouped sections with zero irrelevant fields
  const starSections = compileSchemaToControls(raw, 'Star', {
    x: 410,
    y: 376,
    radius: 22,
    points: 4,
    fill: '#ffab1f',
  });
  assert.deepEqual(
    starSections.map((s) => s.title),
    ['Appearance', 'Transform', 'Motion'],
  );
  const starControls = starSections.flatMap((s) => s.controls);
  assert.equal(starControls.find((c) => c.id === 'schemaArg.rotation')?.kind, 'angle');
  assert.equal(starControls.find((c) => c.id === 'schemaArg.cornerRadius'), undefined);
  assert.equal(starControls.find((c) => c.id === 'schemaArg.pathData'), undefined);
});

test('Bundled Lottie JSON animations parse cleanly and render frames without errors', () => {
  const animFiles = ['rocket-launch.json', 'pulse-orb.json', 'success-check.json', 'music-equalizer.json'];
  for (const file of animFiles) {
    const raw = fs.readFileSync(path.join(LOTTIE_DIR, 'animations', file), 'utf8');
    const parsed = parseLottieJson(raw);
    assert.ok(parsed, `Expected ${file} to parse as valid LottieJson`);
    assert.ok(parsed.layers.length >= 3, `${file} should contain multiple layers`);
    assert.ok((parsed.markers?.length ?? 0) >= 2, `${file} should define timeline markers`);

    const scene = buildWebEngineScene(
      { root: { id: 'r1', tag: 'Lottie', args: { src: file.replace('.json', '') }, children: [] } },
      {},
      {},
      {},
    );
    const presets: Record<string, LottieJson> = { [file.replace('.json', '')]: parsed };
    const compiled = compileSceneToLottieDocument(scene, presets, null, {});
    const { ctx, ops } = createMock2DContext();
    const res = renderLottieFrame(ctx, {
      compiled,
      frame: (parsed.ip + parsed.op) * 0.5,
      width: 512,
      height: 512,
      dpr: 1,
      mode: 'design',
    });
    assert.ok(ops.includes('fill') || ops.includes('stroke'), `${file} should draw vector geometry`);
    assert.ok(res.compTransform.scaleX > 0);
  }
});

test('Cubic Bezier easing, keyframe interpolation, spatial paths, and SVG path conversion work accurately', () => {
  assert.equal(solveCubicBezier(0.42, 0, 0.58, 1, 0), 0);
  assert.equal(solveCubicBezier(0.42, 0, 0.58, 1, 1), 1);
  assert.ok(Math.abs(solveCubicBezier(0.42, 0, 0.58, 1, 0.5) - 0.5) < 0.02);

  const valMid = evalNumber(
    {
      a: 1,
      k: [
        { t: 0, s: [0], e: [100], o: { x: 0.42, y: 0 }, i: { x: 0.58, y: 1 } },
        { t: 60, s: [100] },
      ],
    },
    30,
    0,
  );
  assert.ok(valMid > 45 && valMid < 55);

  // Separated X/Y tracks
  const sepPos = evalMulti(
    {
      a: 1,
      s: true,
      k: [0, 0],
      x: { a: 0, k: 120 },
      y: { a: 0, k: 240 },
    },
    10,
    [0, 0],
  );
  assert.deepEqual(sepPos, [120, 240]);

  // SVG path parser -> Lottie cubic Bezier
  const bez = parseSvgPathToLottieBezier('M 0 0 L 100 0 C 120 20 120 80 100 100 Z');
  assert.equal(bez.c, true);
  assert.equal(bez.v.length, 3);
  assert.deepEqual(bez.v[0], [0, 0]);
  assert.deepEqual(bez.v[2], [100, 100]);
});

test('Pure TS .lottie (dotLottie ZIP) unpacker extracts stored and deflate-raw archives', async () => {
  const rocketRaw = fs.readFileSync(path.join(LOTTIE_DIR, 'animations', 'rocket-launch.json'));
  const manifest = new TextEncoder().encode(
    JSON.stringify({ version: '1.0', animations: [{ id: 'rocket', name: 'Rocket ZIP' }] }),
  );

  // Stored ZIP
  const storedZip = makeMinimalStoredZip([
    { name: 'manifest.json', data: manifest, deflate: false },
    { name: 'animations/rocket.json', data: rocketRaw, deflate: false },
  ]);
  const storedEntries = await unpackDotLottie(storedZip);
  assert.equal(storedEntries.length, 1);
  assert.equal(storedEntries[0]!.id, 'rocket');
  assert.equal(storedEntries[0]!.name, 'Rocket ZIP');
  assert.equal(storedEntries[0]!.data.layers.length, 5);

  // Deflate-raw ZIP (when Web DecompressionStream is available in Node 22+)
  if (typeof DecompressionStream !== 'undefined') {
    const deflateZip = makeMinimalStoredZip([
      { name: 'manifest.json', data: manifest, deflate: true },
      { name: 'animations/rocket.json', data: rocketRaw, deflate: true },
    ]);
    const deflateEntries = await unpackDotLottie(deflateZip);
    assert.equal(deflateEntries.length, 1);
    assert.equal(deflateEntries[0]!.data.nm, 'Rocket Launch');
  }
});

test('Declarative .pc vibe-coded Lottie compiles to valid Bodymovin JSON and exports cleanly', () => {
  const scene = buildWebEngineScene(
    {
      tokens: { accent: '#52ffd8', surface: '#0b1020' },
      root: {
        id: 'root',
        sourceId: 'root',
        tag: 'Lottie',
        args: { src: 'procedural', width: 512, height: 512, fps: 60, duration: 2.0 },
        children: [
          {
            id: 's1',
            sourceId: 's1',
            tag: 'ShapeLayer',
            name: 'ringTrack',
            args: { shape: 'ring', x: 256, y: 256, width: 240, height: 240, stroke: '#52ffd8', strokeWidth: 8, motion: 'draw' },
            children: [],
          },
          {
            id: 's2',
            sourceId: 's2',
            tag: 'ShapeLayer',
            name: 'bolt',
            args: { shape: 'bolt', x: 256, y: 256, radius: 50, fill: '#fbbf24', motion: 'bounce' },
            children: [],
          },
          {
            id: 't1',
            sourceId: 't1',
            tag: 'TextLayer',
            name: 'headline',
            args: { text: 'VIBE LOTTIE', x: 256, y: 420, size: 24, color: '#f8fafc', motion: 'pop' },
            children: [],
          },
          {
            id: 'm1',
            sourceId: 'm1',
            tag: 'Marker',
            name: 'intro',
            args: { name: 'intro', start: 0, duration: 40 },
            children: [],
          },
        ],
      },
    },
    {},
    {},
    {},
  );

  const compiled = compileSceneToLottieDocument(scene, {}, null, {});
  assert.equal(compiled.json.w, 512);
  assert.equal(compiled.json.fr, 60);
  assert.equal(compiled.json.layers.length, 3);
  assert.equal(compiled.markers.length, 1);
  assert.equal(compiled.markers[0]!.cm, 'intro');

  // Render & track exact layer bounds for Studio direct manipulation
  const { ctx, ops } = createMock2DContext();
  const res = renderLottieFrame(ctx, {
    compiled,
    frame: 30,
    width: 512,
    height: 512,
    dpr: 1,
    mode: 'design',
  });
  assert.ok(ops.includes('fillText:VIBE LOTTIE'));
  assert.ok(res.boundsBySourceId['s1'], 'ringTrack should report canvas bounds');
  assert.ok(res.boundsBySourceId['s2'], 'bolt should report canvas bounds');
  assert.ok(res.boundsBySourceId['t1'], 'headline should report canvas bounds');

  // Export clean standard Bodymovin JSON with runtime color override baked in
  const exportedStr = exportLottieJson(compiled, { '#fbbf24': '#ff5a93' });
  assert.ok(!exportedStr.includes('_dwSourceId'), 'exported JSON must strip internal metadata');
  const reparsed = parseLottieJson(exportedStr);
  assert.ok(reparsed, 'exported Lottie JSON must re-parse cleanly');
  assert.equal(reparsed.layers.length, 3);

  // Marker segment resolution
  const seg = resolveFrameForTime(reparsed, 0.25, {
    speed: 1,
    loopMode: 'loop',
    direction: 'forward',
    marker: 'intro',
  });
  assert.ok(seg.frame >= 0 && seg.frame <= 40);

  // Runtime preset switching to 'procedural' overrides static src cleanly
  const rocketRaw = fs.readFileSync(path.join(LOTTIE_DIR, 'animations', 'rocket-launch.json'), 'utf8');
  const rocketDoc = parseLottieJson(rocketRaw)!;
  const presetScene = buildWebEngineScene(
    {
      root: {
        id: 'root',
        sourceId: 'root',
        tag: 'Lottie',
        args: { src: 'rocket-launch' },
        children: [
          {
            id: 's1',
            sourceId: 's1',
            tag: 'ShapeLayer',
            name: 'badge',
            args: { shape: 'star', x: 256, y: 256, radius: 60, fill: '#52ffd8', motion: 'pulse' },
            children: [],
          },
        ],
      },
    },
    {},
    {},
    {},
  );
  const withRocket = compileSceneToLottieDocument(presetScene, { 'rocket-launch': rocketDoc }, null, {}, null);
  assert.equal(withRocket.json.layers.length, 6);
  const switchedToProcedural = compileSceneToLottieDocument(
    presetScene,
    { 'rocket-launch': rocketDoc },
    null,
    {},
    'procedural',
  );
  assert.equal(switchedToProcedural.json.layers.length, 1);
  assert.equal(switchedToProcedural.json.layers[0]!.nm, 'badge');

  // Distinct semantic tags (`Ring`, `Star`, `Bolt`, `Text`) compile cleanly in painter's order
  const semanticScene = buildWebEngineScene(
    {
      root: {
        id: 'r',
        sourceId: 'r',
        tag: 'Lottie',
        args: { src: 'procedural' },
        children: [
          { id: 'ring1', sourceId: 'ring1', tag: 'Ring', name: 'halo', args: { x: 256, y: 256, width: 240, height: 240, stroke: '#52ffd8', strokeWidth: 8, motion: 'draw' }, children: [] },
          { id: 'star1', sourceId: 'star1', tag: 'Star', name: 'spark', args: { x: 380, y: 120, radius: 20, points: 4, fill: '#ffab1f', motion: 'pulse' }, children: [] },
          { id: 'bolt1', sourceId: 'bolt1', tag: 'Bolt', name: 'zap', args: { x: 256, y: 256, radius: 48, fill: '#ff5a93', motion: 'bounce' }, children: [] },
          { id: 'txt1', sourceId: 'txt1', tag: 'Text', name: 'label', args: { text: 'CLEAN TAGS', x: 256, y: 440, size: 22, color: '#f8fafc', motion: 'pop' }, children: [] },
        ],
      },
    },
    {},
    {},
    {},
  );
  const semanticCompiled = compileSceneToLottieDocument(semanticScene, {}, null, {});
  assert.equal(semanticCompiled.json.layers.length, 4);
  // Reverse painter order: topmost (index 0) is last sibling `label` (ty: 5)
  assert.equal(semanticCompiled.json.layers[0]!.nm, 'label');
  assert.equal(semanticCompiled.json.layers[0]!.ty, 5);
  assert.equal(semanticCompiled.json.layers[3]!.nm, 'halo');
  assert.equal(semanticCompiled.json.layers[3]!.ty, 4);
});

test('Large (>140KB) deflate-compressed .lottie ZIP unpacks without DecompressionStream deadlock', async () => {
  if (typeof DecompressionStream === 'undefined') return;
  const rocketRaw = JSON.parse(
    fs.readFileSync(path.join(LOTTIE_DIR, 'animations', 'rocket-launch.json'), 'utf8'),
  ) as LottieJson;
  rocketRaw.markers = Array.from({ length: 1200 }, (_, i) => ({
    cm: `marker-${i}-${'x'.repeat(110)}`,
    tm: i % 60,
    dr: 10,
  }));
  const largeBytes = new TextEncoder().encode(JSON.stringify(rocketRaw));
  assert.ok(largeBytes.byteLength > 140_000);
  const manifest = new TextEncoder().encode(
    JSON.stringify({ version: '1.0', animations: [{ id: 'large', name: 'Large Rocket' }] }),
  );
  const zip = makeMinimalStoredZip([
    { name: 'manifest.json', data: manifest, deflate: true },
    { name: 'animations/large.json', data: largeBytes, deflate: true },
  ]);
  const entries = await unpackDotLottie(zip);
  assert.equal(entries.length, 1);
  assert.equal(entries[0]!.id, 'large');
  assert.equal(entries[0]!.data.markers?.length, 1200);
});

test('Lottie engine selectionManipulator adheres to StageProtocol SelectionTransformGesture and pcMutate contract', () => {
  const engineSrc = fs.readFileSync(path.join(LOTTIE_DIR, 'engine.ts'), 'utf8');
  assert.ok(!engineSrc.includes('deltaWorld'), 'engine.ts must not read nonexistent gesture.deltaWorld');
  assert.ok(engineSrc.includes("gesture.kind === 'resizeBox'"), 'engine.ts must handle resizeBox gesture');
  assert.ok(engineSrc.includes("gesture.kind === 'scale'"), 'engine.ts must handle scale gesture');
  assert.ok(engineSrc.includes("kind: 'pcMutate'"), 'engine.ts must return kind: pcMutate plans');

  // Verify reverse + once playback at t=0 starts at progress 1.0 and advances cleanly without halting on frame 0
  const rocketRaw = fs.readFileSync(path.join(LOTTIE_DIR, 'animations', 'rocket-launch.json'), 'utf8');
  const rocket = parseLottieJson(rocketRaw)!;
  const atZero = resolveFrameForTime(rocket, 0, {
    speed: 1,
    loopMode: 'once',
    direction: 'reverse',
    marker: '',
  });
  const atMid = resolveFrameForTime(rocket, 0.5, {
    speed: 1,
    loopMode: 'once',
    direction: 'reverse',
    marker: '',
  });
  assert.ok(atZero.progress >= 0.99);
  assert.ok(atMid.frame < atZero.frame, 'reverse playback must advance backward from out-frame');
});

test('classifyDropSourceKind, defineWebEngine virtual sub-layers, lazy promote, and Lottie replace=true', async () => {
  // 1. Universal file drop classification
  assert.equal(classifyDropSourceKind('rocket.json'), 'json');
  assert.equal(classifyDropSourceKind('badge.lottie'), 'archive');
  assert.equal(classifyDropSourceKind('avatar.riv'), 'archive');
  assert.equal(classifyDropSourceKind('icon.svg'), 'svg');
  assert.equal(classifyDropSourceKind('helmet.glb'), 'model3d');
  assert.equal(classifyDropSourceKind('hero.png'), 'image');

  // 2. Lottie virtual IDs + `<Layer replace=true />` hides matched imported layer cleanly
  const vid = makeLottieVirtualLayerId(2, 'Rocket Body');
  assert.deepEqual(parseLottieVirtualLayerId(vid), { index: 2, name: 'Rocket Body' });
  assert.equal(parseLottieVirtualLayerId('not-virtual'), null);

  const rocketRaw = fs.readFileSync(path.join(LOTTIE_DIR, 'animations', 'rocket-launch.json'), 'utf8');
  const rocketDoc = parseLottieJson(rocketRaw)!;
  const firstLayerName = rocketDoc.layers[0]!.nm ?? 'Layer 1';
  const replaceScene = buildWebEngineScene(
    {
      root: {
        id: 'root-lottie',
        sourceId: 'root-lottie',
        tag: 'Lottie',
        args: { src: 'rocket-launch' },
        children: [
          {
            id: 'ov1',
            sourceId: 'ov1',
            tag: 'Layer',
            args: { match: firstLayerName, replace: true },
            children: [],
          },
        ],
      },
    },
    {},
    {},
    {},
  );
  const compiledReplace = compileSceneToLottieDocument(
    replaceScene,
    { 'rocket-launch': rocketDoc },
    null,
    {},
  );
  assert.equal(compiledReplace.layerOverrides[0]!.replace, true);
  assert.equal(compiledReplace.layerOverrides[0]!.visible, false);
  // Layer 0 was promoted to `ov1`, while unpromoted layer 1 receives a stable virtual layer ID
  assert.equal(compiledReplace.sourceIdByLayerIndex[0], 'ov1');
  assert.ok(compiledReplace.sourceIdByLayerIndex[1]?.startsWith('lottie-layer:1:'));

  // 3. Universal defineWebEngine virtual sub-layer lifecycle: layersSynced, hitTest, inspector, toggle, drop
  const emittedFacts: RendererFact[] = [];
  const demoPlugin = defineWebEngine<{ hidden: boolean; assetName: string }>({
    targetId: 'custom/demo-asset',
    animate: false,
    init: () => ({ hidden: false, assetName: 'initial.json' }),
    dropActions: (kind) =>
      kind === 'json' ? [{ id: 'load', label: 'Load JSON', defaultAction: true }] : [],
    onDropAction: (_actionId, source, _scene, state) => {
      state.assetName = source.filename ?? 'dropped.json';
    },
    render: () => {},
    getNodeBounds: () => ({
      'vlayer:0:Hero': { x: 40, y: 40, width: 120, height: 120 },
    }),
    getLayers: (scene, state): LayerNode[] => [
      {
        id: 'vlayer:0:Hero',
        parentId: scene.nodes[0]?.sourceId ?? null,
        name: `Hero (${state.assetName})`,
        kind: 'element',
        hidden: state.hidden,
        toggleable: true,
        virtual: true,
        meta: { colors: ['#52ffd8'] },
      },
    ],
    onToggleLayer: (layerId, _scene, state, mutate) => {
      state.hidden = !state.hidden;
      mutate(
        [{ op: 'setElementArg', elementId: layerId, arg: 'visible', value: { kind: 'bool', value: !state.hidden } } as never],
        'Toggle Hero',
      );
    },
    onInspectLayer: (layerId, _scene, state) =>
      layerId === 'vlayer:0:Hero'
        ? [
            {
              id: 'vlayer.hero',
              title: 'Hero',
              scope: 'entity',
              targetId: layerId,
              controls: [{ kind: 'toggle', id: 'vlayer.visible', label: 'Visible', value: !state.hidden }],
            },
          ]
        : [],
    onLayerControl: (_layerId, controlId, value, _scene, state, mutate) => {
      if (controlId === 'vlayer.visible' && typeof value === 'boolean') {
        state.hidden = !value;
        mutate([{ op: 'deleteNode', nodeId: 'noop' } as never], 'Promote Hero');
        return true;
      }
      return false;
    },
  });

  const host = demoPlugin.createHost({} as never);
  host.subscribe((fact) => emittedFacts.push(fact));
  host.send({
    kind: 'applyPayload',
    payload: { root: { id: 'host-root', sourceId: 'host-root', tag: 'Asset', args: {}, children: [] } },
  });

  const layersFact = emittedFacts.find((f) => f.kind === 'layersSynced');
  assert.ok(layersFact && layersFact.kind === 'layersSynced');
  assert.equal(layersFact.layers.length, 1);
  assert.equal(layersFact.layers[0]!.parentId, 'host-root');
  assert.equal(layersFact.layers[0]!.name, 'Hero (initial.json)');

  // Canvas hitTest resolves display label from virtual sub-layer
  const hit = await host.interaction!.hitTest({
    requestId: 1,
    surfaceId: 'main',
    point: { x: 80, y: 80 },
    intent: 'select',
  });
  assert.equal(hit.target?.ref.runtimeId, 'vlayer:0:Hero');
  assert.equal(hit.target?.label, 'Hero (initial.json)');

  // Selecting virtual layer emits curated Inspector sections
  host.send({ kind: 'setHighlight', entityIds: ['vlayer:0:Hero'] });
  const inspFact = [...emittedFacts].reverse().find((f) => f.kind === 'inspectorUpdated');
  assert.ok(inspFact && inspFact.kind === 'inspectorUpdated');
  assert.equal(inspFact.sections[0]?.title, 'Hero');

  // Toggling virtual layer emits pcMutationRequested with undo label + updated layersSynced
  host.authoring!.toggleCanvasLayer!('main', 'vlayer:0:Hero');
  const mutFact = emittedFacts.find((f) => f.kind === 'pcMutationRequested');
  assert.ok(mutFact && mutFact.kind === 'pcMutationRequested');
  assert.equal(mutFact.label, 'Toggle Hero');

  // Dropping a file invokes onDropAction and re-emits updated layersSynced
  await host.authoring!.onDropAction!('load', {
    id: 'd1',
    kind: 'json',
    filename: 'rocket.json',
    text: '{}',
  });
  const afterDropLayers = [...emittedFacts].reverse().find((f) => f.kind === 'layersSynced');
  assert.ok(afterDropLayers && afterDropLayers.kind === 'layersSynced');
  assert.equal(afterDropLayers.layers[0]!.name, 'Hero (rocket.json)');
  host.dispose();
});

test('defineWebEngine getPlaytestState & onFireCue emit playtestSynced and cueFired', () => {
  const facts: RendererFact[] = [];
  const cuePlugin = defineWebEngine<{ activeCue: string }>({
    targetId: 'custom/demo-cues',
    animate: false,
    init: () => ({ activeCue: 'idle' }),
    render: () => {},
    getPlaytestState: (_scene, state) => ({
      scenes: [],
      activeSceneIndex: 0,
      cues: [
        { id: 'idle', label: 'Idle', active: state.activeCue === 'idle' },
        { id: 'launch', label: 'Launch', active: state.activeCue === 'launch' },
      ],
      drivers: [],
      calm: false,
      supportsCutout: false,
      supportsExportBundle: false,
      variants: [],
      candidates: [],
      previewCandidateId: null,
    }),
    onFireCue: (cueId, _scene, state) => {
      state.activeCue = cueId;
    },
  });
  const host = cuePlugin.createHost({} as never);
  host.subscribe((f) => facts.push(f));
  host.send({ kind: 'applyPayload', payload: { root: { id: 'r', sourceId: 'r', tag: 'Root', args: {}, children: [] } } });
  const initialPlaytest = [...facts].reverse().find((f) => f.kind === 'playtestSynced');
  assert.ok(initialPlaytest && initialPlaytest.kind === 'playtestSynced');
  assert.equal(initialPlaytest.playtest.cues[0]!.active, true);

  host.send({ kind: 'fireCue', cueId: 'launch' });
  const fired = facts.find((f) => f.kind === 'cueFired');
  assert.ok(fired && fired.kind === 'cueFired');
  assert.equal(fired.cueId, 'launch');
  const updatedPlaytest = [...facts].reverse().find((f) => f.kind === 'playtestSynced');
  assert.ok(updatedPlaytest && updatedPlaytest.kind === 'playtestSynced');
  assert.equal(updatedPlaytest.playtest.cues[1]!.active, true);
  host.dispose();
});

test('defineWebEngine scrubbable seek re-emits playtestSynced timeline snapshot cleanly', () => {
  const facts: RendererFact[] = [];
  const scrubPlugin = defineWebEngine<{ t: number }>({
    targetId: 'custom/demo-scrub',
    clockModel: 'scrubbable',
    animate: true,
    init: () => ({ t: 0 }),
    onSeek: (secs, _scene, state) => {
      state.t = secs;
    },
    render: () => {},
    getPlaytestState: (_scene, state) => ({
      scenes: [],
      activeSceneIndex: 0,
      cues: [],
      drivers: [],
      calm: false,
      supportsCutout: false,
      supportsExportBundle: false,
      candidates: [],
      previewCandidateId: null,
      timeline: {
        durationSeconds: 2.0,
        currentTimeSeconds: state.t,
        fps: 60,
        markers: [{ id: 'launch', label: 'launch', timeSeconds: 0.67 }],
      },
    }),
  });
  const host = scrubPlugin.createHost({} as never);
  host.subscribe((f) => facts.push(f));
  host.send({ kind: 'applyPayload', payload: { root: { id: 'r', sourceId: 'r', tag: 'Root', args: {}, children: [] } } });
  facts.length = 0;
  host.send({ kind: 'seek', timeSeconds: 1.25 });
  const synced = [...facts].reverse().find((f) => f.kind === 'playtestSynced');
  assert.ok(synced && synced.kind === 'playtestSynced');
  assert.equal(synced.playtest.timeline?.currentTimeSeconds, 1.25);
  assert.equal(synced.playtest.timeline?.durationSeconds, 2.0);
  assert.equal(synced.playtest.timeline?.markers?.[0]?.id, 'launch');
  host.dispose();
});

test('packDotLottie round-trips cleanly through unpackDotLottie and defineWebEngine exportArtifact', async () => {
  const rocketRaw = fs.readFileSync(path.join(LOTTIE_DIR, 'animations', 'rocket-launch.json'), 'utf8');
  const rocketDoc = parseLottieJson(rocketRaw)!;
  const scene = buildWebEngineScene(
    { root: { id: 'r', sourceId: 'r', tag: 'Lottie', args: { src: 'rocket-launch' }, children: [] } },
    {},
    {},
    {},
  );
  const compiled = compileSceneToLottieDocument(scene, { 'rocket-launch': rocketDoc }, null, {});
  const packed = packDotLottie(compiled, {}, {}, 'rocket-launch');
  assert.equal(packed.filename, 'rocket-launch.lottie');
  assert.ok(packed.bytes.byteLength > 200);
  const unpacked = await unpackDotLottie(packed.bytes);
  assert.equal(unpacked.length, 1);
  assert.equal(unpacked[0]!.id, 'rocket-launch');
  assert.equal(unpacked[0]!.data.layers.length, compiled.json.layers.length);

  // Universal defineWebEngine exportFormats + authoring.exportArtifact
  const exportPlugin = defineWebEngine({
    targetId: 'custom/demo-export',
    animate: false,
    exportFormats: [
      { id: 'json', label: 'JSON', filename: 'out.json', mimeType: 'application/json', language: 'json' },
    ],
    render: () => {},
    onExportArtifact: (formatId) =>
      formatId === 'json'
        ? { filename: 'out.json', mimeType: 'application/json', language: 'json', text: '{"ok":true}' }
        : null,
  });
  assert.equal(exportPlugin.exportFormats?.length, 1);
  const host = exportPlugin.createHost({} as never);
  const res = await host.authoring!.exportArtifact!('json');
  assert.equal(res?.text, '{"ok":true}');
  host.dispose();
});

test('custom/lottie virtual sub-layers support capability-toggled Move, Scale, Rotate, and Nudge', async () => {
  // 1. Verify Lottie renderer applies live runtimeLayerTransforms to boundsBySourceId & preserves virtual ID bounds
  const rocketRaw = fs.readFileSync(path.join(LOTTIE_DIR, 'animations', 'rocket-launch.json'), 'utf8');
  const rocketDoc = parseLottieJson(rocketRaw)!;
  const baseScene = buildWebEngineScene(
    { root: { id: 'lottie-stage', sourceId: 'lottie-stage', tag: 'Lottie', args: { src: 'rocket-launch' }, children: [] } },
    {},
    {},
    {},
  );
  const compiled = compileSceneToLottieDocument(baseScene, { 'rocket-launch': rocketDoc }, null, {});
  const rocketSummary = compiled.layers.find((l) => l.name.toLowerCase().includes('rocket'))!;
  assert.ok(rocketSummary, 'Rocket layer exists in bundled animation');
  const rocketVid = compiled.sourceIdByLayerIndex[rocketSummary.index]!;
  assert.ok(rocketVid.startsWith('lottie-layer:'), 'unpromoted layer uses virtual ID');

  const noopCtx = {
    save() {},
    restore() {},
    setTransform() {},
    transform() {},
    translate() {},
    scale() {},
    rotate() {},
    clearRect() {},
    fillRect() {},
    strokeRect() {},
    beginPath() {},
    closePath() {},
    moveTo() {},
    lineTo() {},
    bezierCurveTo() {},
    rect() {},
    clip() {},
    fill() {},
    stroke() {},
    fillText() {},
    setLineDash() {},
    roundRect() {},
    measureText: (t: string) => ({ width: t.length * 8 }),
  } as unknown as CanvasRenderingContext2D;

  const baseRender = renderLottieFrame(noopCtx, {
    compiled,
    frame: 15,
    width: 560,
    height: 560,
    dpr: 1,
    mode: 'design',
  });
  const baseBox = baseRender.boundsBySourceId[rocketVid];
  assert.ok(baseBox, 'baseline render computes virtual layer bounds');

  const shiftedRender = renderLottieFrame(noopCtx, {
    compiled,
    frame: 15,
    width: 560,
    height: 560,
    dpr: 1,
    mode: 'design',
    runtimeLayerTransforms: {
      [rocketSummary.name]: { x: 340, y: 180, scale: 1.35, rotation: 25 },
    },
  });
  const shiftedBox = shiftedRender.boundsBySourceId[rocketVid];
  assert.ok(shiftedBox, 'live transform render computes updated virtual layer bounds');
  assert.notEqual(Math.round(shiftedBox.x), Math.round(baseBox.x), 'runtime x override shifts layer bounds');
  assert.ok(shiftedBox.width > baseBox.width, 'runtime scale override enlarges layer bounds');

  // 2. Verify promoted <Layer> keeps virtual layer ID bounds warm so selection never vanishes after first drag
  const promotedScene = buildWebEngineScene(
    {
      root: {
        id: 'lottie-stage',
        sourceId: 'lottie-stage',
        tag: 'Lottie',
        args: { src: 'rocket-launch' },
        children: [
          {
            id: 'ov-rocket',
            sourceId: 'ov-rocket',
            tag: 'Layer',
            args: { match: rocketSummary.name, x: 340, y: 180, rotation: 25 },
            children: [],
          },
        ],
      },
    },
    {},
    {},
    {},
  );
  const compiledPromoted = compileSceneToLottieDocument(promotedScene, { 'rocket-launch': rocketDoc }, null, {});
  const promotedRender = renderLottieFrame(noopCtx, {
    compiled: compiledPromoted,
    frame: 15,
    width: 560,
    height: 560,
    dpr: 1,
    mode: 'design',
  });
  assert.ok(promotedRender.boundsBySourceId['ov-rocket'], 'promoted <Layer> has bounds');
  assert.ok(promotedRender.boundsBySourceId[rocketVid], 'virtual ID bounds remain warm after promotion');

  // 3. Verify custom/lottie engine.ts declares canMove/canScale/canRotate virtual layer manipulation + Transform controls
  const engineSrc = fs.readFileSync(path.join(LOTTIE_DIR, 'engine.ts'), 'utf8');
  assert.ok(engineSrc.includes('canRotate: true'), 'engine.ts enables canRotate capability');
  assert.ok(engineSrc.includes('onLayerTransform('), 'engine.ts implements onLayerTransform');
  assert.ok(engineSrc.includes("gesture.kind === 'rotate'"), 'engine.ts handles rotate gesture');
  assert.ok(engineSrc.includes("'vlayer.rotation'"), 'engine.ts exposes Rotate control in virtual layer Inspector');

  // 4. Verify universal defineWebEngine selectionManipulator routes canRotate + rotate gesture cleanly
  const facts: RendererFact[] = [];
  let liveAngle = 0;
  const rotPlugin = defineWebEngine<{ angle: number }>({
    targetId: 'custom/demo-rotate-vlayer',
    animate: false,
    init: () => ({ angle: 0 }),
    render: () => {},
    getLayers: (scene) => [
      {
        id: 'vlayer:0:Rocket',
        parentId: scene.nodes[0]?.sourceId ?? null,
        name: 'Rocket',
        kind: 'element',
        virtual: true,
        transformCaps: { canMove: true, canScale: true, canRotate: true },
      },
    ],
    onLayerTransform: (_layerId, gesture, _scene, state, _viewport, mutate) => {
      if (gesture.kind === 'rotate') {
        state.angle = gesture.deltaDeg;
        liveAngle = state.angle;
        if (gesture.phase === 'end') {
          mutate(
            [{ op: 'setElementArg', elementId: 'r', arg: 'rotation', value: { kind: 'number', value: state.angle } } as never],
            'Rotate Rocket',
          );
        }
      }
      return null;
    },
  });
  const host = rotPlugin.createHost({} as never);
  const unsub = host.subscribe((f) => facts.push(f));
  host.send({ kind: 'applyPayload', payload: { root: { id: 'r', sourceId: 'r', tag: 'Lottie', args: {}, children: [] } } });
  const manipCtx = {
    entityId: 'vlayer:0:Rocket',
    entityLabel: 'Rocket',
    box: { x: 100, y: 100, width: 120, height: 120 },
    stageSize: { width: 560, height: 560 },
    zoom: 1,
    inspectorSections: [],
  };
  assert.deepEqual(rotPlugin.selectionManipulator!.describeSelection(manipCtx), {
    canMove: true,
    canResizeBox: false,
    canScale: true,
    canRotate: true,
  });
  facts.length = 0;
  rotPlugin.selectionManipulator!.planTransform(
    { kind: 'rotate', phase: 'move', deltaDeg: 30, startBox: manipCtx.box, coalesceKey: 'rot' },
    manipCtx,
  );
  assert.equal(liveAngle, 30);
  assert.equal(facts.filter((f) => f.kind === 'pcMutationRequested').length, 0);
  rotPlugin.selectionManipulator!.planTransform(
    { kind: 'rotate', phase: 'end', deltaDeg: 45, startBox: manipCtx.box, coalesceKey: 'rot' },
    manipCtx,
  );
  assert.equal(liveAngle, 45);
  const muts = facts.filter((f) => f.kind === 'pcMutationRequested');
  assert.equal(muts.length, 1);
  assert.equal(muts[0]!.label, 'Rotate Rocket');
  unsub();
  host.dispose();
});

test('T46: Lottie hardening — marker cues, override reconciliation, ZIP safety, Marker(start:1), export baking, and schemaKit', async () => {
  // 1. Marker(start: 1) means frame 1 (not doc.op), while fractional 0.5 means midpoint
  const markerScene = buildWebEngineScene(
    {
      root: {
        id: 'lottie-root',
        sourceId: 'lottie-root',
        tag: 'Lottie',
        args: { src: 'procedural', width: 400, height: 400, duration: 2, fps: 60 },
        children: [
          { id: 'm1', sourceId: 'm1', tag: 'Marker', args: { name: 'frameOne', start: 1, duration: 20 }, children: [] },
          { id: 'm2', sourceId: 'm2', tag: 'Marker', args: { name: 'halfway', start: 0.5, duration: 30 }, children: [] },
        ],
      },
    },
    {},
    {},
    {},
  );
  const compiledMarkers = compileSceneToLottieDocument(markerScene, {}, null, {});
  const m1 = compiledMarkers.markers.find((m) => m.cm === 'frameOne');
  const m2 = compiledMarkers.markers.find((m) => m.cm === 'halfway');
  assert.equal(m1?.tm, 1, 'Marker(start: 1) stays at frame 1 rather than jumping to doc.op');
  assert.equal(m2?.tm, 60, 'Marker(start: 0.5) resolves to fractional midpoint');

  // 2. Preview controller step syncs external runtimeMarkerOverride changes cleanly
  const ctrlState = {
    compiled: compiledMarkers,
    loadedPresets: {},
    activeSrc: 'procedural',
    runtimeSrcOverride: null,
    customJson: null,
    customName: null,
    loadedPackEntries: [],
    externalCache: {},
    externalPending: {},
    externalErrors: {},
    scrubTimeSeconds: null,
    lastFrame: 0,
    layerBounds: {},
    runtimeColorOverrides: {},
    runtimeHiddenLayers: {},
    runtimeLayerTransforms: {},
    dragBaseline: {},
    runtimeProgressOverride: null,
    runtimePlayingOverride: true,
    runtimeSpeedOverride: 1,
    runtimeLoopOverride: 'loop' as const,
    runtimeDirectionOverride: 'forward' as const,
    runtimeMarkerOverride: null as string | null,
    sceneKey: '',
  };
  const runtime = lottieController.create(markerScene, ctrlState);
  ctrlState.runtimeMarkerOverride = 'halfway';
  lottieController.step(
    runtime,
    markerScene,
    ctrlState,
    0.05,
    { keys: new Set(), justPressed: new Set() },
    { width: 400, height: 400, dpr: 1 },
  );
  assert.equal(runtime.marker, 'halfway');
  assert.ok(runtime.currentFrame >= 60 && runtime.currentFrame <= 90, 'preview jumped into halfway marker');
  lottieController.dispose?.(runtime);

  // 3. Export baking: <Layer> transforms/paints, <TextSlot> overrides, and Solid layer (ty === 1) colors
  const solidAndTextDoc: LottieJson = {
    v: '5.9.0',
    fr: 60,
    ip: 0,
    op: 120,
    w: 400,
    h: 400,
    nm: 'BakeTest',
    layers: [
      {
        ddd: 0,
        ind: 1,
        ty: 1,
        nm: 'Bg Solid',
        sc: '#112233',
        sw: 400,
        sh: 400,
        ks: { o: { a: 0, k: 100 }, r: { a: 0, k: 0 }, p: { a: 0, k: [200, 200, 0] }, a: { a: 0, k: [200, 200, 0] }, s: { a: 0, k: [100, 100, 100] } },
        ip: 0,
        op: 120,
        st: 0,
      },
      {
        ddd: 0,
        ind: 2,
        ty: 4,
        nm: 'Hero Badge',
        ks: { o: { a: 0, k: 100 }, r: { a: 0, k: 10 }, p: { a: 0, k: [100, 100, 0] }, a: { a: 0, k: [0, 0, 0] }, s: { a: 0, k: [100, 100, 100] } },
        shapes: [
          { ty: 'rc', nm: 'Box', p: { a: 0, k: [0, 0] }, s: { a: 0, k: [80, 40] }, r: { a: 0, k: 4 } },
          { ty: 'fl', nm: 'Fill', c: { a: 0, k: [1, 0, 0, 1] }, o: { a: 0, k: 100 } },
          { ty: 'st', nm: 'Stroke', c: { a: 0, k: [0, 0, 1, 1] }, w: { a: 0, k: 2 }, o: { a: 0, k: 100 } },
        ],
        ip: 0,
        op: 120,
        st: 0,
      },
      {
        ddd: 0,
        ind: 3,
        ty: 5,
        nm: 'Headline',
        ks: { o: { a: 0, k: 100 }, r: { a: 0, k: 0 }, p: { a: 0, k: [200, 200, 0] }, a: { a: 0, k: [0, 0, 0] }, s: { a: 0, k: [100, 100, 100] } },
        t: { d: { k: [{ t: 0, s: { t: 'Old Title', s: 24, fc: [1, 1, 1] } }] } },
        ip: 0,
        op: 120,
        st: 0,
      },
    ],
  };
  const bakeScene = buildWebEngineScene(
    {
      root: {
        id: 'bake-root',
        sourceId: 'bake-root',
        tag: 'Lottie',
        args: { src: 'bake' },
        children: [
          { id: 'cs1', sourceId: 'cs1', tag: 'ColorSlot', args: { match: '#112233', color: '#0b1020' }, children: [] },
          {
            id: 'ov-hero',
            sourceId: 'ov-hero',
            tag: 'Layer',
            args: {
              match: 'Hero Badge',
              x: 240,
              y: 180,
              scale: 1.5,
              rotation: 25,
              opacity: 0.5,
              fill: '#00ff88',
              stroke: '#ff00aa',
              strokeWidth: 6,
            },
            children: [],
          },
          {
            id: 'ts1',
            sourceId: 'ts1',
            tag: 'TextSlot',
            args: { match: 'Headline', text: 'Shipped!', size: 42, color: '#ffee00' },
            children: [],
          },
        ],
      },
    },
    {},
    {},
    {},
  );
  const compiledBake = compileSceneToLottieDocument(bakeScene, { bake: solidAndTextDoc }, null, {});
  const baked = JSON.parse(exportLottieJson(compiledBake)) as LottieJson;
  assert.equal(baked.layers[0]!.sc, '#0b1020', 'Solid layer color baked via ColorSlot');
  assert.deepEqual(baked.layers[1]!.ks?.p?.k, [240, 180, 0], 'Layer x/y baked');
  assert.deepEqual(baked.layers[1]!.ks?.s?.k, [150, 150, 150], 'Layer scale baked');
  assert.equal(baked.layers[1]!.ks?.r?.k, 35, 'Layer rotation offset baked');
  assert.equal(baked.layers[1]!.ks?.o?.k, 50, 'Layer opacity baked');
  assert.equal(baked.layers[1]!.shapes?.[2]?.w?.k, 6, 'Layer strokeWidth baked');
  assert.equal(baked.layers[2]!.t?.d?.k?.[0]?.s?.t, 'Shipped!', 'TextSlot text baked');
  assert.equal(baked.layers[2]!.t?.d?.k?.[0]?.s?.s, 42, 'TextSlot size baked');
  const packed = packDotLottie(compiledBake, {}, {}, 'bake');
  assert.ok(packed.animationJson.includes('Shipped!'), 'packDotLottie includes baked overrides');

  // 4. Malformed / truncated / non-JSON / oversized deflate-bomb ZIP entries handled safely without hanging
  const nonJsonZip = makeMinimalStoredZip([
    { name: 'images/huge.png', data: new Uint8Array([0x89, 0x50, 0x4e, 0x47]) },
    { name: 'manifest.json', data: Buffer.from(JSON.stringify({ animations: [{ id: 'a' }] })) },
  ]);
  const unpackedNonJson = await unpackDotLottie(nonJsonZip);
  assert.equal(unpackedNonJson.length, 0);
  // Real deflate stream exceeding maxEntryBytes cancels reader + aborts writer cleanly with zero hang
  const hugeJsonStr = JSON.stringify({ ...solidAndTextDoc, nm: 'x'.repeat(200_000) });
  const deflateBombZip = makeMinimalStoredZip([
    { name: 'manifest.json', data: Buffer.from(JSON.stringify({ animations: [{ id: 'bomb' }] })) },
    { name: 'animations/bomb.json', data: Buffer.from(hugeJsonStr), deflate: true },
  ]);
  const t0 = performance.now();
  const bombRes = await unpackDotLottie(deflateBombZip, { maxEntryBytes: 16 * 1024 });
  assert.equal(bombRes.length, 0, 'oversized deflate entry rejected cleanly');
  assert.ok(performance.now() - t0 < 2000, 'oversized deflate abort finished without backpressure deadlock');
  // Partial-axis keyframed position override preserves untouched Y animation keyframes on export
  const keyframedPosDoc: LottieJson = {
    ...solidAndTextDoc,
    layers: [
      {
        ...solidAndTextDoc.layers[1]!,
        ks: {
          ...solidAndTextDoc.layers[1]!.ks,
          p: {
            a: 1,
            k: [
              { t: 0, s: [100, 320, 0], e: [100, 140, 0] },
              { t: 60, s: [100, 140, 0] },
            ],
          },
        },
      },
    ],
  };
  const partialAxisScene = buildWebEngineScene(
    {
      root: {
        id: 'pa-root',
        sourceId: 'pa-root',
        tag: 'Lottie',
        args: { src: 'pa' },
        children: [
          { id: 'ov-x', sourceId: 'ov-x', tag: 'Layer', args: { match: 'Hero Badge', x: 260 }, children: [] },
        ],
      },
    },
    {},
    {},
    {},
  );
  const partialBaked = JSON.parse(
    exportLottieJson(compileSceneToLottieDocument(partialAxisScene, { pa: keyframedPosDoc }, null, {})),
  ) as LottieJson;
  assert.equal(partialBaked.layers[0]!.ks?.p?.a, 1, 'keyframed position stays animated');
  const kfs = partialBaked.layers[0]!.ks?.p?.k as Array<{ s?: number[]; e?: number[] }>;
  assert.deepEqual(kfs[0]!.s, [260, 320, 0], 'X replaced while Y keyframe start preserved');
  assert.deepEqual(kfs[0]!.e, [260, 140, 0], 'X replaced while Y keyframe end preserved');
  // Truncated/corrupt compSize ZIP returns [] cleanly
  const corruptZip = new Uint8Array(nonJsonZip);
  corruptZip[20] = 0xff;
  assert.deepEqual(await unpackDotLottie(corruptZip.subarray(0, 10)), []);

  // 5. Declarative <Layer visible={true}> overrides stale runtimeHiddenLayers in renderer
  const noopCtx = new Proxy(
    {},
    {
      get(_t, prop) {
        if (prop === 'canvas') return { width: 400, height: 400 };
        if (prop === 'measureText') return () => ({ width: 40 });
        return () => {};
      },
    },
  ) as unknown as CanvasRenderingContext2D;
  const visibleScene = buildWebEngineScene(
    {
      root: {
        id: 'vis-root',
        sourceId: 'vis-root',
        tag: 'Lottie',
        args: { src: 'bake' },
        children: [
          { id: 'ov-vis', sourceId: 'ov-vis', tag: 'Layer', args: { match: 'Hero Badge', visible: true }, children: [] },
        ],
      },
    },
    {},
    {},
    {},
  );
  const compiledVis = compileSceneToLottieDocument(visibleScene, { bake: solidAndTextDoc }, null, {});
  const visRender = renderLottieFrame(noopCtx, {
    compiled: compiledVis,
    frame: 0,
    width: 400,
    height: 400,
    dpr: 1,
    mode: 'design',
    runtimeHiddenLayers: { 'Hero Badge': true },
  });
  assert.ok(visRender.boundsBySourceId['ov-vis'], 'explicit declarative visible:true overrides stale runtimeHiddenLayers');

  // 6. <Ring> resize/scale uses width/height (not radius)
  const engineSrc = fs.readFileSync(path.join(LOTTIE_DIR, 'engine.ts'), 'utf8');
  assert.ok(!engineSrc.includes("shapeKind === 'ring'"), 'Ring no longer routed to radius-only resize/scale branch');

  // 7. schemaKit: pills provenance forwarding + per-tag argKindByTag scoping
  const testSchema: EngineTargetSchema = {
    id: 'custom/test-kit',
    elements: [
      {
        tag: 'Alpha',
        args: [
          { name: 'mode', type: 'enum', display: 'pills', options: ['a', 'b'], default: 'a' },
          { name: 'size', type: 'number', default: 10 },
        ],
      },
      {
        tag: 'Beta',
        args: [{ name: 'size', type: 'string', default: 'large' }],
      },
    ],
  };
  const controls = compileSchemaToControls(testSchema, 'Alpha', {
    mode: { value: 'b', origin: { kind: 'baseStyle' }, tokenRef: 'theme.mode' },
  });
  const pillCtrl = controls[0]?.controls.find((c) => c.id === 'schemaArg.mode');
  assert.ok(
    pillCtrl && pillCtrl.kind === 'pills' && pillCtrl.provenance?.kind === 'token' && pillCtrl.provenance.label === 'theme.mode',
    'pills control forwards provenance',
  );

  const pcStyle = createSchemaPcStyleSchema(testSchema);
  const alphaMut = pcStyle.buildMutations('schemaArg.size', 42, {
    elementId: 'a1',
    node: { tag: 'Alpha' } as never,
  });
  const betaMut = pcStyle.buildMutations('schemaArg.size', 'xl', {
    elementId: 'b1',
    node: { tag: 'Beta' } as never,
  });
  assert.deepEqual((alphaMut[0] as { value: unknown }).value, { kind: 'number', value: 42 });
  assert.deepEqual((betaMut[0] as { value: unknown }).value, { kind: 'str', value: 'xl' });
});
