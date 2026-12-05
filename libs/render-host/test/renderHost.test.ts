import { describe, it } from 'node:test';
import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import type { RendererFact } from '@dotwork/stage-protocol';
import {
  RenderWasmSession,
  STARTER_RENDER_PROJECTS,
  buildDefaultRenderDocument,
  buildRenderInspectorSections,
  createRenderBoardHost,
  extractRenderParamId,
  resolveBlendedPass,
  translateRenderControlChange,
  type LoadedRenderModule,
} from '../src/index.ts';
import type { CompiledShaderBundle, ModuleManifest } from '../src/runtime/types.ts';
import { flatParamsFromPass } from '../src/runtime/utils.ts';
import { initSync, upgradeLegacyModuleJson, WasmRenderPlayer } from '../wasm/pkg-studio/runtime_wasm.js';

let wasmReady = false;
function ensureNodeWasm() {
  if (wasmReady) return;
  const wasmBytes = readFileSync(new URL('../wasm/pkg-studio/runtime_wasm_bg.wasm', import.meta.url));
  initSync({ module: wasmBytes });
  wasmReady = true;
}

function loadDiskOmonoModule(): LoadedRenderModule {
  ensureNodeWasm();
  const spec = STARTER_RENDER_PROJECTS.find((p) => p.moduleId === 'omono-icon-wgsl')!;
  const rawText = readFileSync(
    new URL('../assets/modules/omono-icon-wgsl/module.json', import.meta.url),
    'utf8',
  );
  const rawManifestJson = JSON.parse(rawText) as Record<string, unknown>;
  const manifest = JSON.parse(upgradeLegacyModuleJson(rawText)) as ModuleManifest;
  const glsl = readFileSync(
    new URL('../assets/compiled/omono-icon-wgsl/shader.glsl', import.meta.url),
    'utf8',
  );
  const compiledShader: CompiledShaderBundle = {
    targets: { glsl_es300: glsl },
    entry_points: ['vs_main', 'fs_main'],
  };
  return {
    spec,
    manifest,
    rawManifestJson,
    compiledShader,
  };
}

describe('@dotwork/render-host', () => {
  it('exposes all 8 starter style-function projects including Currents, Tide, Screen, Poster, and Omono', () => {
    const ids = STARTER_RENDER_PROJECTS.map((p) => p.moduleId);
    assert.deepEqual(ids, [
      'currents-wgsl',
      'tide-wgsl',
      'screen-wgsl',
      'poster',
      'omono-icon-wgsl',
      'specks-wgsl',
      'riso-print',
      'pop',
    ]);
    const omono = STARTER_RENDER_PROJECTS.find((p) => p.moduleId === 'omono-icon-wgsl');
    assert.equal(omono?.supportsCutout, true);
  });

  it('builds playable preset scenes, cues, scroll driver, and InspectorSections from module manifest', () => {
    const manifestPath = new URL('../assets/modules/omono-icon-wgsl/module.json', import.meta.url);
    const manifest = JSON.parse(readFileSync(manifestPath, 'utf8')) as ModuleManifest;

    const doc = buildDefaultRenderDocument(manifest);
    assert.equal(doc.schema, 'render-document/v2');
    assert.equal(doc.scenes.length, 4);
    assert.equal(doc.interface.drivers.length, 1);
    assert.equal(doc.interface.drivers[0].id, 'scroll');

    const sections = buildRenderInspectorSections(manifest, { outline: 1.4, useMask: true }, 'blueprint');
    assert.equal(sections[0].id, 'render-preset');
    assert.equal(sections[0].controls[0].kind, 'select');
    const lineSec = sections.find((s) => s.title === 'Line & Tone');
    assert.ok(lineSec);
    const outlineCtrl = lineSec.controls.find((c) => c.id === 'render.param.outline');
    assert.ok(outlineCtrl && outlineCtrl.kind === 'slider' && outlineCtrl.value === 1.4);

    assert.deepEqual(translateRenderControlChange('render.preset', 'forest-stamp'), {
      kind: 'preset',
      presetId: 'forest-stamp',
    });
    assert.deepEqual(translateRenderControlChange('render.param.outline', 1.8), {
      kind: 'param',
      paramId: 'outline',
      value: 1.8,
    });
  });

  it('exposes Pass A controls: seed dial, sweetRange, locked state, layer States pills, and source/headline slots', () => {
    const manifestPath = new URL('../assets/modules/omono-icon-wgsl/module.json', import.meta.url);
    const omono = JSON.parse(readFileSync(manifestPath, 'utf8')) as ModuleManifest;
    const sections = buildRenderInspectorSections(
      omono,
      { outline: 1.2, seed: 'omono1' },
      'studio-mono',
      { lockedParams: new Set(['paper']), activeSample: 'arch' },
    );

    const slotsSec = sections.find((s) => s.id === 'render-slots');
    assert.ok(slotsSec);
    assert.equal(slotsSec.controls[0].kind, 'image');
    assert.equal(slotsSec.controls[0].value, 'arch');

    const paletteSec = sections.find((s) => s.title === 'Palette');
    const paperCtrl = paletteSec?.controls.find((c) => c.id === 'render.param.paper');
    assert.ok(paperCtrl && paperCtrl.kind === 'color' && paperCtrl.locked === true);

    const lineSec = sections.find((s) => s.title === 'Line & Tone');
    const outlineCtrl = lineSec?.controls.find((c) => c.id === 'render.param.outline');
    assert.ok(outlineCtrl && outlineCtrl.kind === 'slider');
    assert.deepEqual(outlineCtrl.sweetRange, [0.5, 1.8]);

    const texSec = sections.find((s) => s.title === 'Texture');
    const seedCtrl = texSec?.controls.find((c) => c.id === 'render.param.seed');
    assert.ok(seedCtrl && seedCtrl.kind === 'seed' && seedCtrl.value === 'omono1');

    const popPath = new URL('../assets/modules/pop/module.json', import.meta.url);
    const pop = JSON.parse(readFileSync(popPath, 'utf8')) as ModuleManifest;
    const popSections = buildRenderInspectorSections(pop, {}, 'editorial', {
      layerStates: { motion: 'open' },
    });
    const statesSec = popSections.find((s) => s.id === 'render-states');
    assert.ok(statesSec);
    const motionCtrl = statesSec.controls[0];
    assert.ok(motionCtrl && motionCtrl.kind === 'pills' && motionCtrl.value === 'open');

    assert.equal(extractRenderParamId('render.param.paper'), 'paper');
    assert.deepEqual(translateRenderControlChange('render.state.motion', 'shut'), {
      kind: 'state',
      layerId: 'motion',
      stateId: 'shut',
    });
    assert.deepEqual(translateRenderControlChange('render.slot.image.source', 'sample:flower'), {
      kind: 'demoSample',
      sampleId: 'flower',
    });
    assert.deepEqual(translateRenderControlChange('render.slot.text.headline', 'LIVING LIGHT'), {
      kind: 'slotText',
      slot: 'headline',
      text: 'LIVING LIGHT',
    });
  });

  it('wires Currents 6 dial groups + water states and preserves Tide native scroll blend without duplicate driver bindings', () => {
    const currents = JSON.parse(
      readFileSync(new URL('../assets/modules/currents-wgsl/module.json', import.meta.url), 'utf8'),
    ) as ModuleManifest;
    const cSections = buildRenderInspectorSections(currents, {}, 'currents-classic', {
      layerStates: { water: 'stirred' },
    });
    const titles = cSections.map((s) => s.title);
    for (const g of ['States', 'Camera', 'Flow', 'Ball', 'Stream', 'Ink', 'Finish']) {
      assert.ok(titles.includes(g), `missing Currents section ${g}`);
    }

    const tide = JSON.parse(
      readFileSync(new URL('../assets/modules/tide-wgsl/module.json', import.meta.url), 'utf8'),
    ) as ModuleManifest;
    const tideDoc = buildDefaultRenderDocument(tide);
    assert.equal(tideDoc.interface.drivers.length, 1);
    assert.equal(tideDoc.interface.drivers[0].id, 'scroll');
    assert.equal(tideDoc.drivers.length, 0, 'native scroll blend layer must not get a duplicate synthetic DriverBinding');
    const tSections = buildRenderInspectorSections(tide, {}, 'amber-indigo', {
      layerStates: { motion: 'calm' },
    });
    const tStates = tSections.find((s) => s.id === 'render-states');
    assert.ok(tStates && tStates.controls.length === 1 && tStates.controls[0].id === 'render.state.motion');
  });

  it('executes real Rust StudioCommand::Undo and Redo on RenderWasmSession and exports valid render-bundle/v2 JSON', () => {
    ensureNodeWasm();
    const mod = loadDiskOmonoModule();
    const session = new RenderWasmSession(mod, 'studio-mono');

    const clock = {
      transition_secs: 0,
      cue_clock: { mode: 'paused' as const, secs: 0 },
      ambient_secs: 0,
      since_last_input_secs: 0,
      calm: false,
    };

    const readOutline = () => {
      const plan = session.evaluate(320, 320, 1, clock);
      if (!plan?.passes[0]) return Number.NaN;
      const flat = flatParamsFromPass(plan.passes[0]);
      return Number(flat.outline);
    };

    const initialOutline = readOutline();
    assert.ok(Number.isFinite(initialOutline));
    assert.equal(session.canUndo, false);
    assert.equal(session.canRedo, false);

    // Mutate outline dial
    session.setParam('outline', 2.25);
    assert.equal(session.canUndo, true);
    assert.equal(session.canRedo, false);
    assert.ok(Math.abs(readOutline() - 2.25) < 0.01);

    // Real Rust Undo reverts outline
    assert.equal(session.undo(), true);
    assert.equal(session.canUndo, false);
    assert.equal(session.canRedo, true);
    assert.ok(Math.abs(readOutline() - initialOutline) < 0.01);

    // Real Rust Redo restores 2.25
    assert.equal(session.redo(), true);
    assert.equal(session.canUndo, true);
    assert.equal(session.canRedo, false);
    assert.ok(Math.abs(readOutline() - 2.25) < 0.01);

    // Exported bundle is valid render-bundle/v2 and round-trips through WasmRenderPlayer
    const exported = session.exportBundle();
    assert.equal(exported.ok, true);
    if (exported.ok) {
      const parsed = JSON.parse(exported.bundleJson) as { schema?: string };
      assert.equal(parsed.schema, 'render-bundle/v2');
      const player = new WasmRenderPlayer(exported.bundleJson);
      const iface = JSON.parse(player.getInterfaceJson()) as { drivers?: unknown[] };
      assert.ok(Array.isArray(iface.drivers));
      player.free();
    }

    session.dispose();
  });

  it('manages multi-canvas board lifecycle and typed exportBundle/readSourceSlot on createRenderBoardHost', async () => {
    ensureNodeWasm();
    const mod = loadDiskOmonoModule();
    const facts: RendererFact[] = [];
    const host = createRenderBoardHost({
      moduleId: 'omono-icon-wgsl',
      ensureWasm: async () => ensureNodeWasm(),
      loadModule: async () => mod,
    });
    assert.ok(host.authoring, 'RenderBoardHost must expose optional authoring capability');
    host.subscribe((fact) => facts.push(fact));
    host.send({ kind: 'mount', width: 1280, height: 800, dpr: 1 });

    // Wait for async module boot microtasks
    await new Promise((r) => setTimeout(r, 30));

    const boardFacts = () =>
      facts.filter((f): f is Extract<RendererFact, { kind: 'boardSynced' }> => f.kind === 'boardSynced');
    const latestBoard = () => boardFacts().at(-1)!;

    // Omono boots 3 side-by-side preset canvases, each emitting its real pass + source + toggleable mask layers
    assert.equal(latestBoard().canvases.length, 3);
    const [first, second] = latestBoard().canvases;
    assert.equal(latestBoard().activeCanvasId, first.id);
    assert.deepEqual(
      (first.layers ?? []).map((l) => l.id),
      ['pass:main', 'input:source', 'input:mask'],
    );
    const maskLayerBefore = first.layers!.find((l) => l.id === 'input:mask')!;
    assert.equal(maskLayerBefore.toggleable, true);
    assert.equal(maskLayerBefore.hidden, false);
    host.authoring!.toggleCanvasLayer?.(first.id, 'input:mask');
    const maskLayerAfter = latestBoard().canvases[0].layers!.find((l) => l.id === 'input:mask')!;
    assert.equal(maskLayerAfter.hidden, true);
    host.authoring!.toggleCanvasLayer?.(first.id, 'input:mask');

    // Select second canvas
    host.authoring!.selectCanvas?.(second.id);
    assert.equal(latestBoard().activeCanvasId, second.id);

    // Move second canvas
    host.authoring!.moveCanvas?.(second.id, 420, 180);
    const moved = latestBoard().canvases.find((c) => c.id === second.id)!;
    assert.equal(moved.x, 420);
    assert.equal(moved.y, 180);

    // Add 4th canvas and duplicate it -> 5 canvases
    host.authoring!.addCanvas?.();
    assert.equal(latestBoard().canvases.length, 4);
    const addedId = latestBoard().activeCanvasId;
    host.authoring!.duplicateCanvas?.(addedId);
    assert.equal(latestBoard().canvases.length, 5);
    const dupId = latestBoard().activeCanvasId;

    // Remove duplicated canvas -> back to 4
    host.authoring!.removeCanvas?.(dupId);
    assert.equal(latestBoard().canvases.length, 4);

    // Real Undo/Redo syncs historySynced fact independently per canvas
    host.authoring!.selectCanvas?.(addedId);
    host.authoring!.setParam?.('outline', 1.9);
    const histAfterEdit = facts
      .filter((f): f is Extract<RendererFact, { kind: 'historySynced' }> => f.kind === 'historySynced')
      .at(-1)!;
    assert.equal(histAfterEdit.canUndo, true);
    host.authoring!.undo?.();
    const histAfterUndo = facts
      .filter((f): f is Extract<RendererFact, { kind: 'historySynced' }> => f.kind === 'historySynced')
      .at(-1)!;
    assert.equal(histAfterUndo.canUndo, false);
    assert.equal(histAfterUndo.canRedo, true);

    // Typed exportBundle (no magic string prefixes)
    host.authoring!.exportBundle?.('req-embed-1', 'embed');
    const exportedFact = facts.find(
      (f): f is Extract<RendererFact, { kind: 'bundleExported' }> =>
        f.kind === 'bundleExported' && f.requestId === 'req-embed-1',
    );
    assert.ok(exportedFact);
    assert.equal(exportedFact.destination, 'embed');
    assert.equal(JSON.parse(exportedFact.bundleJson).schema, 'render-bundle/v2');

    // Typed readSourceSlot cleanly reports exportFailed when headless (no canvas/source image)
    host.authoring!.readSourceSlot?.('req-src-1');
    const failedFact = facts.find(
      (f): f is Extract<RendererFact, { kind: 'exportFailed' }> =>
        f.kind === 'exportFailed' && f.requestId === 'req-src-1',
    );
    assert.ok(failedFact);

    host.dispose();
  });

  it('supports 6-block DSL parity: Roll modes, Save/Edit/Remove Takes, Checkpoint Undo across Save, Transition controls, Spawn Variant, and Persistence Round-Trip', async () => {
    ensureNodeWasm();
    const mod = loadDiskOmonoModule();
    const facts: RendererFact[] = [];
    const host = createRenderBoardHost({
      moduleId: 'omono-icon-wgsl',
      ensureWasm: async () => ensureNodeWasm(),
      loadModule: async () => mod,
    });
    host.subscribe((f) => facts.push(f));
    host.send({ kind: 'mount', width: 1280, height: 800, dpr: 1 });
    await new Promise((r) => setTimeout(r, 30));

    const latestPlaytest = () =>
      facts
        .filter((f): f is Extract<RendererFact, { kind: 'playtestSynced' }> => f.kind === 'playtestSynced')
        .at(-1)!.playtest;
    const latestSections = () =>
      facts
        .filter((f): f is Extract<RendererFact, { kind: 'inspectorUpdated' }> => f.kind === 'inspectorUpdated')
        .at(-1)!.sections;
    const latestSnapshot = () =>
      facts
        .filter((f): f is Extract<RendererFact, { kind: 'boardStateSnapshotted' }> => f.kind === 'boardStateSnapshotted')
        .at(-1)!.snapshot;
    const latestBoard = () =>
      facts
        .filter((f): f is Extract<RendererFact, { kind: 'boardSynced' }> => f.kind === 'boardSynced')
        .at(-1)!;

    // 1. Edit a dial and save it as a named Take
    host.authoring!.setControl?.('render.param.outline', 2.4);
    host.authoring!.saveCurrentVariant?.('Bold Ink');
    const saved = latestPlaytest().variants?.find((v) => v.lifecycle === 'saved');
    assert.ok(saved, 'saved variant should appear in playtest.variants');
    assert.equal(saved.id, 'take-1');
    assert.equal(saved.label, 'Bold Ink');
    assert.equal(saved.active, true);

    // 2. Editing a dial WHILE active on custom `take-1` updates `take-1` IN PLACE (keeps take-1 active & preserves outline=2.4!)
    host.authoring!.setControl?.('render.param.tooth', 0.72);
    const savedStillActive = latestPlaytest().variants?.find((v) => v.id === 'take-1');
    assert.equal(savedStillActive?.active, true, 'take-1 must stay active during in-place dial edit');
    const lineSec = latestSections().find((s) => s.title === 'Line & Tone');
    const outlineAfterEdit = lineSec?.controls.find((c) => c.id === 'render.param.outline');
    assert.ok(outlineAfterEdit && outlineAfterEdit.kind === 'slider');
    assert.ok(
      Math.abs(outlineAfterEdit.value - 2.4) < 0.05,
      `expected outline to stay ~2.4 after editing on take-1, got ${outlineAfterEdit.value}`,
    );

    // Switching away to preset 0 and back to take-1 must preserve the in-place tooth=0.72 edit!
    host.send({ kind: 'goToScene', sceneIndex: 0, durationSecs: 0 });
    host.send({ kind: 'goToVariant', variantId: 'take-1', durationSecs: 0 });
    const allControlsOnReturn = latestSections().flatMap((s) => s.controls);
    const toothOnReturn = allControlsOnReturn.find((c) => c.id === 'render.param.tooth');
    assert.ok(toothOnReturn && toothOnReturn.kind === 'slider');
    assert.ok(
      Math.abs(toothOnReturn.value - 0.72) < 0.05,
      `expected tooth=0.72 to persist in take-1 after round-trip, got ${toothOnReturn.value}`,
    );

    // Rename take-1 cleanly
    host.authoring!.renameVariant?.('take-1', 'Bold Ink v2');
    assert.equal(latestPlaytest().variants?.find((v) => v.id === 'take-1')?.label, 'Bold Ink v2');
    host.authoring!.renameVariant?.('take-1', 'Bold Ink');

    // 3. Checkpoint-backed Undo reverts cleanly even across saveCurrentVariant
    host.authoring!.undo?.(); // undo grain edit
    host.authoring!.undo?.(); // undo saveCurrentVariant on active session
    const histAfterUndo = facts
      .filter((f): f is Extract<RendererFact, { kind: 'historySynced' }> => f.kind === 'historySynced')
      .at(-1)!;
    assert.equal(histAfterUndo.canRedo, true);
    host.authoring!.redo?.(); // redo saveCurrentVariant

    // 4. Transition controls update role:'transition' section & persist in snapshot
    host.authoring!.setControl?.('render.transition.duration', 1.35);
    host.authoring!.setControl?.('render.transition.curve', 'spring(0.4)');
    const transSec = latestSections().find((s) => s.role === 'transition');
    assert.ok(transSec);
    const transDur = transSec.controls.find((c) => c.id === 'render.transition.duration');
    const transCurve = transSec.controls.find((c) => c.id === 'render.transition.curve');
    assert.ok(transDur && transDur.kind === 'slider' && transDur.value === 1.35);
    assert.ok(transCurve && (transCurve.kind === 'pills' || transCurve.kind === 'select') && transCurve.value === 'spring(0.4)');

    // 5. Spawn sibling canvas from saved variant `take-1`
    const countBeforeSpawn = latestBoard().canvases.length;
    host.authoring!.spawnSurface?.('canvas-take-1', { kind: 'variant', variantId: 'take-1' });
    assert.equal(latestBoard().canvases.length, countBeforeSpawn + 1);
    assert.equal(latestBoard().activeCanvasId, 'canvas-take-1');

    // 6. Roll modes (`sweet_only`, `full_range`) + Sweep 4 + promote candidate
    host.authoring!.rollParams?.('sweet_only');
    host.authoring!.sweepCandidates?.(4, true, 'explore15');
    const ephemeral = (latestPlaytest().variants ?? []).filter((v) => v.lifecycle === 'ephemeral');
    assert.equal(ephemeral.length, 4);
    host.authoring!.promoteCandidate?.(ephemeral[0].id, 'Sweep Winner');
    assert.ok(latestPlaytest().variants?.some((v) => v.label === 'Sweep Winner' && v.lifecycle === 'saved'));

    // 7. PersistedBoardSnapshot round-trips cleanly into a brand-new host
    const persisted = latestSnapshot();
    assert.equal(persisted.moduleId, 'omono-icon-wgsl');
    assert.equal(persisted.variants.length, 2);
    assert.equal(persisted.transitionDurationSecs, 1.35);
    assert.equal(persisted.transitionCurve, 'spring(0.4)');
    assert.equal(persisted.surfaces.length, countBeforeSpawn + 1);

    // 8. Exported bundle containing custom takes still validates in WasmRenderPlayer
    host.authoring!.exportBundle?.('req-custom-takes', 'download');
    const bundleFact = facts.find(
      (f): f is Extract<RendererFact, { kind: 'bundleExported' }> =>
        f.kind === 'bundleExported' && f.requestId === 'req-custom-takes',
    );
    assert.ok(bundleFact);
    const parsedBundle = JSON.parse(bundleFact.bundleJson) as {
      schema?: string;
      document?: { scenes?: unknown[] };
    };
    assert.equal(parsedBundle.schema, 'render-bundle/v2');
    assert.ok(Array.isArray(parsedBundle.document?.scenes) && parsedBundle.document!.scenes!.length >= 6);
    const player = new WasmRenderPlayer(bundleFact.bundleJson);
    const iface = JSON.parse(player.getInterfaceJson()) as { drivers?: unknown[] };
    assert.ok(Array.isArray(iface.drivers));
    player.free();

    host.dispose();

    // Hydrate a brand-new RenderBoardHost from `persisted`
    const restoredFacts: RendererFact[] = [];
    const restored = createRenderBoardHost({
      moduleId: 'omono-icon-wgsl',
      initialSnapshot: persisted,
      ensureWasm: async () => ensureNodeWasm(),
      loadModule: async () => mod,
    });
    restored.subscribe((f) => restoredFacts.push(f));
    restored.send({ kind: 'mount', width: 1280, height: 800, dpr: 1 });
    await new Promise((r) => setTimeout(r, 30));

    const restoredBoard = restoredFacts
      .filter((f): f is Extract<RendererFact, { kind: 'boardSynced' }> => f.kind === 'boardSynced')
      .at(-1)!;
    assert.equal(restoredBoard.canvases.length, persisted.surfaces.length);
    assert.equal(restoredBoard.activeCanvasId, 'canvas-take-1');

    const restoredPlaytest = restoredFacts
      .filter((f): f is Extract<RendererFact, { kind: 'playtestSynced' }> => f.kind === 'playtestSynced')
      .at(-1)!.playtest;
    assert.ok(restoredPlaytest.variants?.some((v) => v.label === 'Bold Ink' && v.lifecycle === 'saved'));
    assert.ok(restoredPlaytest.variants?.some((v) => v.label === 'Sweep Winner' && v.lifecycle === 'saved'));

    restored.dispose();
  });

  it('resolveBlendedPass interpolates scalars with real spring physics overshoot and clamps colors cleanly across States', async () => {
    ensureNodeWasm();
    const spec = STARTER_RENDER_PROJECTS.find((p) => p.moduleId === 'currents-wgsl')!;
    const rawText = readFileSync(
      new URL('../assets/modules/currents-wgsl/module.json', import.meta.url),
      'utf8',
    );
    const mod: LoadedRenderModule = {
      spec,
      rawManifestJson: JSON.parse(rawText) as Record<string, unknown>,
      manifest: JSON.parse(upgradeLegacyModuleJson(rawText)) as ModuleManifest,
      compiledShader: null,
    };

    const clk = (t: number) => ({
      transition_secs: t,
      cue_clock: { mode: 'free_running' as const, secs: t },
      ambient_secs: t,
      since_last_input_secs: 0,
      calm: false,
    });

    // 1. Critically damped `spring(0)` settles monotonically with zero overshoot
    const smoothSess = new RenderWasmSession(mod, null);
    smoothSess.goToScene(1, 0, clk(0), 'linear'); // Amber Dusk: wake 0.16, deep #8c4a1f
    smoothSess.evaluate(400, 400, 1, clk(0));
    smoothSess.goToScene(2, 0.6, clk(0), 'spring(0)'); // Cyan Wake: wake 0.21, deep #1f5d8c
    const smoothMidPlan = smoothSess.evaluate(400, 400, 1, clk(0.25))!;
    const smoothMidPass = resolveBlendedPass(smoothMidPlan)!;
    const smoothWake = Number(flatParamsFromPass(smoothMidPass).wake);
    const smoothDeep = String(flatParamsFromPass(smoothMidPass).deep);
    assert.ok(smoothWake > 0.165 && smoothWake < 0.21, `expected smooth mid wake in (0.165, 0.21), got ${smoothWake}`);
    assert.notEqual(smoothDeep, '#8c4a1f', 'mid-transition color must interpolate away from start');
    assert.notEqual(smoothDeep, '#1f5d8c', 'mid-transition color must not snap to end early');
    // Packed UBO float for `wake` (offset 5) must match blended scalar
    const wakeField = smoothMidPass.packed.layout.find((f) => f.param === 'wake')!;
    assert.ok(Math.abs(smoothMidPass.packed.floats[wakeField.offset] - smoothWake) < 1e-5);
    smoothSess.dispose();

    // 2. Underdamped `spring(0.4)` genuinely overshoots scalar target (`> 0.21`) while keeping RGBA colors in [0, 1]
    const bouncySess = new RenderWasmSession(mod, null);
    bouncySess.goToScene(1, 0, clk(0), 'linear');
    bouncySess.evaluate(400, 400, 1, clk(0));
    bouncySess.goToScene(2, 0.6, clk(0), 'spring(0.4)');
    const peakPlan = bouncySess.evaluate(400, 400, 1, clk(0.35))!;
    const peakPass = resolveBlendedPass(peakPlan)!;
    const peakWake = Number(flatParamsFromPass(peakPass).wake);
    assert.ok(peakWake > 0.21, `expected Bouncy spring(0.4) to overshoot 0.21 at t=0.35, got ${peakWake}`);
    const deepField = peakPass.packed.layout.find((f) => f.param === 'deep')!;
    for (let k = 0; k < 4; k++) {
      const ch = peakPass.packed.floats[deepField.offset + k];
      assert.ok(ch >= 0 && ch <= 1, `packed color channel ${k} must stay clamped in [0, 1], got ${ch}`);
    }
    bouncySess.dispose();

    // 3. Per-State transition override (`Only Amber Dusk`) isolates curve/duration to that State
    const facts: RendererFact[] = [];
    const host = createRenderBoardHost({
      moduleId: 'currents-wgsl',
      ensureWasm: async () => ensureNodeWasm(),
      loadModule: async () => mod,
    });
    host.subscribe((f) => facts.push(f));
    host.send({ kind: 'mount', width: 1280, height: 800, dpr: 1 });
    await new Promise((r) => setTimeout(r, 30));

    const latestTransitionSummary = () =>
      facts
        .filter((f): f is Extract<RendererFact, { kind: 'inspectorUpdated' }> => f.kind === 'inspectorUpdated')
        .at(-1)
        ?.sections.find((s) => s.role === 'transition')?.summary;

    assert.equal(latestTransitionSummary(), 'Smooth · 0.55s');
    host.send({ kind: 'goToScene', sceneIndex: 1, durationSecs: 0 });
    host.authoring!.setControl!('render.transition.scope', 'state');
    host.authoring!.setControl!('render.transition.curve', 'spring(0.4)');
    assert.equal(latestTransitionSummary(), 'Bouncy · 0.55s');

    // Switching to Cyan Wake (scene 2) keeps the All States default (`Smooth · 0.55s`)!
    host.send({ kind: 'goToScene', sceneIndex: 2, durationSecs: 0 });
    assert.equal(latestTransitionSummary(), 'Smooth · 0.55s');

    // Switching back to Amber Dusk restores its per-State `Bouncy · 0.55s` override!
    host.send({ kind: 'goToScene', sceneIndex: 1, durationSecs: 0 });
    assert.equal(latestTransitionSummary(), 'Bouncy · 0.55s');
    host.dispose();
  });

  it('supports checking multiple variants simultaneously and authoring combo-specific overrides', async () => {
    ensureNodeWasm();
    const mod = loadDiskOmonoModule();
    const facts: RendererFact[] = [];
    const host = createRenderBoardHost({
      moduleId: 'omono-icon-wgsl',
      ensureWasm: async () => ensureNodeWasm(),
      loadModule: async () => mod,
    });
    host.subscribe((f) => facts.push(f));
    host.send({ kind: 'mount', width: 1280, height: 800, dpr: 1 });
    await new Promise((r) => setTimeout(r, 30));

    const latestPlaytest = () =>
      facts
        .filter((f): f is Extract<RendererFact, { kind: 'playtestSynced' }> => f.kind === 'playtestSynced')
        .at(-1)!.playtest;
    const latestSections = () =>
      facts
        .filter((f): f is Extract<RendererFact, { kind: 'inspectorUpdated' }> => f.kind === 'inspectorUpdated')
        .at(-1)!.sections;
    const latestSnapshot = () =>
      facts
        .filter((f): f is Extract<RendererFact, { kind: 'boardStateSnapshotted' }> => f.kind === 'boardStateSnapshotted')
        .at(-1)!.snapshot;
    const paramVal = (id: string) => {
      const ctrl = latestSections().flatMap((s) => s.controls).find((c) => c.id === `render.param.${id}`);
      return ctrl && ctrl.kind === 'slider' ? ctrl.value : NaN;
    };

    // 1. Create Variant A ("Thick") changing `outline`
    host.authoring!.saveCurrentVariant?.('Thick');
    host.authoring!.setControl?.('render.param.outline', 1.9);

    // 2. Return to Base and create Variant B ("Grained") changing `tooth`
    host.send({ kind: 'setVariants', variants: { 'take-1': false } });
    host.authoring!.saveCurrentVariant?.('Grained');
    host.authoring!.setControl?.('render.param.tooth', 0.8);

    // 3. Check BOTH Variant A + Variant B simultaneously -> both deltas compose!
    host.send({ kind: 'setVariants', variants: { 'take-1': true, 'take-2': true } });
    const activeFlags = (latestPlaytest().variants ?? []).filter((v) => v.kind === 'flag' && v.active);
    assert.deepEqual(activeFlags.map((v) => v.id), ['take-1', 'take-2']);
    assert.ok(Math.abs(paramVal('outline') - 1.9) < 0.05, `expected outline ~1.9 in combo, got ${paramVal('outline')}`);
    assert.ok(Math.abs(paramVal('tooth') - 0.8) < 0.05, `expected tooth ~0.8 in combo, got ${paramVal('tooth')}`);

    // 4. Edit a dial WHILE both are checked -> recorded specifically as a combo override!
    host.authoring!.setControl?.('render.param.outline', 2.45);
    const combos = latestPlaytest().variantCombos ?? [];
    assert.equal(combos.length, 1);
    assert.equal(combos[0].id, 'take-1+take-2');
    assert.equal(combos[0].label, 'Thick + Grained');
    assert.equal(combos[0].overrideCount, 1);
    assert.equal(combos[0].active, true);
    assert.ok(Math.abs(paramVal('outline') - 2.45) < 0.05);

    // 5. Uncheck Variant B -> Variant A alone still has its original outline=1.9!
    host.send({ kind: 'setVariants', variants: { 'take-1': true, 'take-2': false } });
    assert.ok(Math.abs(paramVal('outline') - 1.9) < 0.05, `expected Thick alone to remain 1.9, got ${paramVal('outline')}`);

    // 6. Re-check both -> combo override outline=2.45 returns!
    host.send({ kind: 'setVariants', variants: { 'take-1': true, 'take-2': true } });
    assert.ok(Math.abs(paramVal('outline') - 2.45) < 0.05);

    // 7. PersistedBoardSnapshot preserves comboOverrides + activeVariantIds across reload
    const snap = latestSnapshot();
    assert.ok(snap.comboOverrides?.['take-1+take-2']);
    const host2 = createRenderBoardHost({
      moduleId: 'omono-icon-wgsl',
      initialSnapshot: snap,
      ensureWasm: async () => ensureNodeWasm(),
      loadModule: async () => mod,
    });
    const facts2: RendererFact[] = [];
    host2.subscribe((f) => facts2.push(f));
    host2.send({ kind: 'mount', width: 1280, height: 800, dpr: 1 });
    await new Promise((r) => setTimeout(r, 30));
    const pt2 = facts2
      .filter((f): f is Extract<RendererFact, { kind: 'playtestSynced' }> => f.kind === 'playtestSynced')
      .at(-1)!.playtest;
    assert.equal(pt2.variantCombos?.length, 1);
    assert.equal(pt2.variantCombos?.[0].active, true);

    // 8. Clearing the combo override falls back cleanly to composed Thick (1.9) + Grained (0.8)
    host.authoring!.removeVariantCombo?.('take-1+take-2');
    assert.equal(latestPlaytest().variantCombos?.length ?? 0, 0);
    assert.ok(Math.abs(paramVal('outline') - 1.9) < 0.05);

    host2.dispose();
    host.dispose();
  });
});
