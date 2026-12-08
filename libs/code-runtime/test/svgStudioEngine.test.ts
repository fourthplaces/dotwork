import assert from 'node:assert/strict';
import fs from 'node:fs';
import path from 'node:path';
import test from 'node:test';
import { fileURLToPath } from 'node:url';
import type { RendererFact } from '@dotwork/stage-protocol';
import { defineWebEngine, type EngineTargetSchema } from '../src/index.ts';
import { parseSvgMarkup } from '../../../examples/paperclip/engines/svg-studio/model.ts';
import { createSvgStudioSpec } from '../../../examples/paperclip/engines/svg-studio/spec.ts';

const __dirname = path.dirname(fileURLToPath(import.meta.url));
const svgSchema = JSON.parse(
  fs.readFileSync(
    path.resolve(__dirname, '../../../examples/paperclip/engines/svg-studio/schema.json'),
    'utf8',
  ),
) as EngineTargetSchema;

function makeMockCanvas() {
  const ctx: Record<string, unknown> = {
    save() {},
    restore() {},
    setTransform() {},
    fillRect() {},
    strokeRect() {},
    beginPath() {},
    moveTo() {},
    lineTo() {},
    quadraticCurveTo() {},
    closePath() {},
    arc() {},
    fill() {},
    stroke() {},
    translate() {},
    scale() {},
    rotate() {},
    fillStyle: '',
    strokeStyle: '',
    lineWidth: 1,
    lineCap: 'round',
    lineJoin: 'round',
    globalAlpha: 1,
  };
  return {
    width: 560,
    height: 560,
    clientWidth: 560,
    clientHeight: 560,
    getContext: () => ctx,
    toDataURL: () => 'data:image/png;base64,iVBORw0KGgo=',
  } as unknown as HTMLCanvasElement;
}

test('custom/svg-studio proves Lego Inspector, virtual sub-layers, style cues, .svg drop, and SVG/React export with zero core changes', async () => {
  const plugin = defineWebEngine(createSvgStudioSpec(svgSchema));
  assert.equal(plugin.targetId, 'custom/svg-studio');
  assert.equal(plugin.exportFormats?.length, 3);

  const host = plugin.createHost({});
  const facts: RendererFact[] = [];
  const unsub = host.subscribe((f) => facts.push(f));
  host.authoring?.mountCanvas?.(makeMockCanvas());
  host.send({
    kind: 'applyPayload',
    payload: {
      root: {
        id: 'svg-stage',
        sourceId: 'svg-stage',
        tag: 'SvgCanvas',
        args: {
          src: 'spark-mark',
          styleMode: 'default',
          strokeWidth: 2.25,
          lineCap: 'round',
          accent: '#f472b6',
          background: '#11121a',
          width: 256,
          height: 256,
          padding: 28,
          showGrid: true,
        },
        children: [],
      },
    },
  });

  // 1. Initial load immediately emits grouped Lego Inspector controls (zero "No visual styles")
  const initialInspector = [...facts].reverse().find((f) => f.kind === 'inspectorUpdated');
  assert.ok(initialInspector && initialInspector.kind === 'inspectorUpdated');
  assert.ok(
    initialInspector.sections.length >= 3,
    'initial load should emit grouped Artwork, Stroke & Color, and ViewBox sections',
  );

  // 2. Virtual sub-layers emitted cleanly beneath SvgCanvas host
  const layersFact = [...facts].reverse().find((f) => f.kind === 'layersSynced');
  assert.ok(layersFact && layersFact.kind === 'layersSynced');
  assert.equal(layersFact.layers.length, 5);
  assert.equal(layersFact.layers[2]!.name, 'North Spark');
  assert.equal(layersFact.layers[2]!.badge, 'Path');
  assert.equal(layersFact.layers[2]!.virtual, true);

  // 3. Selecting a virtual sub-layer surfaces curated Appearance + Transform sections and emits lazy LayerOverride
  facts.length = 0;
  host.send({ kind: 'setHighlight', entityIds: [layersFact.layers[2]!.id] });
  const layerInspector = facts.find((f) => f.kind === 'inspectorUpdated');
  assert.ok(layerInspector && layerInspector.kind === 'inspectorUpdated');
  assert.equal(layerInspector.sections.length, 2);
  assert.equal(layerInspector.sections[0]!.controls[0]!.id, 'svg.fill');

  facts.length = 0;
  host.authoring?.setControl?.('svg.fill', '#fbbf24', layersFact.layers[2]!.id);
  const mutFact = facts.find((f) => f.kind === 'pcMutationRequested');
  assert.ok(mutFact && mutFact.kind === 'pcMutationRequested');
  assert.equal(mutFact.ops[0]!.op, 'insertChild');

  // 4. Playtest style-mode cues switch mode cleanly
  facts.length = 0;
  host.send({ kind: 'fireCue', cueId: 'outline' });
  const cueMut = facts.find((f) => f.kind === 'pcMutationRequested');
  assert.ok(cueMut && cueMut.kind === 'pcMutationRequested');
  const playtestFact = facts.find((f) => f.kind === 'playtestSynced');
  assert.ok(playtestFact && playtestFact.kind === 'playtestSynced');
  assert.equal(playtestFact.playtest.cues.length, 4);
  assert.equal(playtestFact.playtest.cues[1]!.active, true);

  // 5. Production exports: Clean SVG, React TSX, and Paperclip Embed
  const svgOut = await host.authoring?.exportArtifact?.('svg');
  assert.ok(svgOut?.text?.includes('<svg xmlns="http://www.w3.org/2000/svg"'));
  assert.ok(svgOut?.text?.includes('data-name="North Spark"'));

  const reactOut = await host.authoring?.exportArtifact?.('react-svg');
  assert.ok(reactOut?.text?.includes('export function SparkMark'));
  assert.ok(reactOut?.text?.includes('strokeWidth='));

  const embedOut = await host.authoring?.exportArtifact?.('embed');
  assert.ok(embedOut?.text?.includes('<Mount'));

  // 6. Universal .svg file drop parses shapes into editable virtual sub-layers
  const rawSvg = `<svg viewBox="0 0 120 120"><rect id="Frame" x="10" y="10" width="100" height="100" rx="16" fill="#1e293b"/><circle id="Orb" cx="60" cy="60" r="24" fill="#38bdf8"/></svg>`;
  const parsed = parseSvgMarkup(rawSvg, 'Badge');
  assert.equal(parsed?.layers.length, 2);
  facts.length = 0;
  await host.authoring?.onDropAction?.('import-svg', {
    kind: 'svg',
    filename: 'badge.svg',
    text: rawSvg,
  });
  const droppedLayers = [...facts].reverse().find((f) => f.kind === 'layersSynced');
  assert.ok(droppedLayers && droppedLayers.kind === 'layersSynced');
  assert.equal(droppedLayers.layers.length, 2);
  assert.equal(droppedLayers.layers[1]!.name, 'Orb');

  unsub();
  host.dispose();
});
