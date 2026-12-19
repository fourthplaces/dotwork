import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import { resolve } from 'node:path';
import test from 'node:test';
import { DEFAULT_WORKSPACE_AI_STANDARDS } from '../src/domains/workspace/state.ts';
import {
  classifyPcOrigin,
  formatPcRawValue,
  formatPcValue,
  parseRawToPcExpr,
} from '../src/domains/inspector/pcExprFormat.ts';
import {
  formatTokenJsonValue,
  projectQuickFindItems,
} from '../src/containers/quickFindProjection.ts';
import { stripGeneratedMachineSchemas } from '../../../scripts/vite-strip-machine-schemas.mjs';
import { createStudioRuntime } from '../src/studio/studioRuntime.ts';
import type { StageHost } from '@dotwork/stage-protocol';

test('pcExprFormat formats structured values, classifies origins, and parses expressions', () => {
  assert.equal(formatPcRawValue(['10px', '20px'], 'padding'), '10px 20px');
  assert.equal(formatPcRawValue(['Inter', 'sans-serif'], 'font-family'), 'Inter, sans-serif');
  assert.equal(
    formatPcRawValue({ kind: 'rgba', arg0: 255, arg1: 0, arg2: 128, arg3: 0.5 }),
    'rgba(255, 0, 128, 0.5)',
  );

  assert.equal(
    formatPcValue({
      value: '#3b82f6',
      tokenRef: 'theme.accent',
      origin: { kind: 'baseStyle', styleId: 's1' },
    }),
    'theme.accent',
  );
  assert.deepEqual(
    classifyPcOrigin({
      value: '#3b82f6',
      tokenRef: 'theme.accent',
      origin: { kind: 'override', path: ['card', 'header'], overrideId: 'ov1' },
    }),
    { kind: 'overridden', summary: 'Override at card.header · Token theme.accent' },
  );
  assert.deepEqual(parseRawToPcExpr('theme.accent'), {
    kind: 'var',
    value: { segments: ['theme', 'accent'] },
  });
  assert.deepEqual(parseRawToPcExpr('42.5'), { kind: 'number', value: 42.5 });
  assert.deepEqual(parseRawToPcExpr('true'), { kind: 'bool', value: true });
  assert.deepEqual(parseRawToPcExpr('1px solid red'), { kind: 'raw', value: '1px solid red' });
});

test('quickFindProjection projects deduplicated components, tokens, files, folders, and commands', () => {
  assert.equal(formatTokenJsonValue({ kind: 'rgb', arg0: 10, arg1: 20, arg2: 30 }), 'rgb(10, 20, 30)');

  const items = projectQuickFindItems({
    pcIndex: {
      canvases: [
        {
          path: 'kit/button.pc',
          target: 'html',
          label: 'Button',
          components: ['PrimaryButton', 'PrimaryButton'],
        },
      ],
      tokenFiles: [{ path: 'kit/tokens.pc', tokens: { accent: '#3b82f6' } }],
      styleLibraries: [{ path: 'kit/styles.pc', target: 'html', styles: ['cardBase'], triggers: [] }],
      componentUsedBy: {
        'kit/button.pc::PrimaryButton': [{ file: 'app.pc', component: 'App', nodeId: 'n1' }],
      },
    },
    pcPages: [{ id: 'kit/button.pc', path: 'kit/button.pc', label: 'Button', target: 'html', active: true }],
    standards: DEFAULT_WORKSPACE_AI_STANDARDS,
    leftPanelOpen: true,
    rightPanelOpen: true,
  });

  const comps = items.filter((i) => i.kind === 'component');
  assert.equal(comps.length, 1);
  assert.equal(comps[0]?.name, 'PrimaryButton');
  assert.equal(comps[0]?.usageCount, 1);

  const tokens = items.filter((i) => i.kind === 'token');
  assert.equal(tokens.length, 1);
  assert.equal(tokens[0]?.tokenValue, '#3b82f6');

  const folders = items.filter((i) => i.kind === 'folder');
  assert.equal(folders.length, 1);
  assert.equal(folders[0]?.name, 'kit');
  assert.equal(folders[0]?.folderChildren?.length, 2);

  assert.ok(items.some((i) => i.kind === 'command'), 'expected spotlight commands');
});

test('stripGeneratedMachineSchemas cleanly removes test-only schemas from generated specs without breaking braces or strings', () => {
  const sample = [
    'export const DemoSpec = {',
    "  name: 'demo',",
    '  views: [],',
    '  schemas: {',
    "    inFacts: { tricky: { brace: '} not end', nested: { a: 1 } } },",
    '    // comment with }',
    '    /* block } */',
    '  },',
    '};',
    'export const after = 1;',
  ].join('\n');

  const out = stripGeneratedMachineSchemas(sample);
  assert.ok(!out.includes('schemas:'), 'schemas block must be stripped');
  assert.ok(out.includes("name: 'demo',"));
  assert.ok(out.includes('export const after = 1;'));

  const realStageGen = readFileSync(
    resolve(import.meta.dirname, '../src/machines/contexts/stage.gen.ts'),
    'utf8',
  );
  const strippedStage = stripGeneratedMachineSchemas(realStageGen);
  assert.ok(realStageGen.includes('\n  schemas: {'));
  assert.ok(!strippedStage.includes('\n  schemas: {'));
  assert.ok(strippedStage.includes('export function createStageContext<'));
  assert.ok(realStageGen.length - strippedStage.length > 10_000, 'should strip >10 KB from stage.gen.ts');
});

test('studio.actions.changeInspectorControl dispatches through top-level host.setControl (WGSL/Skin parity)', () => {
  const calls: Array<{ id: string; value: unknown; opts: unknown }> = [];
  const sent: unknown[] = [];
  const fakeHost: StageHost = {
    send(cmd) {
      sent.push(cmd);
    },
    subscribe() {
      return () => {};
    },
    setControl(controlId, value, opts) {
      calls.push({ id: controlId, value, opts });
    },
    dispose() {},
  };

  const rt = createStudioRuntime({
    getStageHost: () => fakeHost,
  });
  rt.startHostEffects();
  rt.actions.appOpened({
    projectId: 'wgsl-test',
    projects: [
      {
        id: 'wgsl-test',
        title: 'Currents WGSL',
        collectionTitle: 'Test',
        bookId: 'wgsl-test',
        sceneIndex: 0,
        defaultLook: '',
        pipeline: {},
        engine: 'render-module',
        renderModuleId: 'currents-wgsl',
      },
    ],
  });

  rt.actions.changeInspectorControl({
    targetId: null,
    controlId: 'param.tilt',
    value: 65,
  });

  assert.equal(calls.length, 1, 'host.setControl must be called for skin/WGSL hosts without authoring.setControl');
  assert.deepEqual(calls[0], { id: 'param.tilt', value: 65, opts: { targetId: null } });
  assert.ok(!sent.some((c) => (c as { kind?: string }).kind === 'setControl'), 'should not fall through to host.send when host.setControl exists');
  rt.dispose();
});

test('studioRuntime 120Hz pan/zoom across 500 canvases mutates ONLY st.canvas while preserving === on all other slices', () => {
  const rt = createStudioRuntime();
  rt.actions.appOpened({
    projectId: 'stress-500',
    projects: [
      {
        id: 'stress-500',
        title: 'Stress 500',
        collectionTitle: 'Test',
        bookId: 'stress-500',
        sceneIndex: 0,
        defaultLook: '',
        pipeline: {},
        engine: 'html',
        targetId: 'html',
      },
    ],
  });

  const rects: Record<string, { x: number; y: number; width: number; height: number }> = {};
  for (let i = 0; i < 500; i += 1) {
    rects[`frame:${i}`] = { x: (i % 25) * 420, y: Math.floor(i / 25) * 320, width: 360, height: 260 };
  }
  rt.contexts.stage.in.rectsCaptured({ rects });
  rt.actions.resizeCanvas({ size: { width: 1280, height: 800 }, viewportWidth: 1280 });

  const before = rt.getState();
  const t0 = performance.now();
  for (let i = 0; i < 120; i += 1) {
    rt.actions.panCanvas({
      delta: { x: -12, y: -8 },
      mousePosition: { x: 640, y: 400 },
      metaKey: i % 10 === 0,
      ctrlKey: false,
      ...(i % 10 === 0 ? { zoomFactor: 1.03 } : {}),
    });
  }
  const elapsedMs = performance.now() - t0;
  const after = rt.getState();

  assert.notEqual(after.canvas, before.canvas, 'canvas slice should advance on pan/zoom');
  assert.equal(after.stage, before.stage);
  assert.equal(after.selection, before.selection);
  assert.equal(after.workspace, before.workspace);
  assert.equal(after.session, before.session);
  assert.equal(after.notes, before.notes);
  assert.equal(after.designer, before.designer);
  assert.equal(after.pipeline, before.pipeline);
  assert.ok(elapsedMs < 80, `120 pan/zoom steps over 500 canvases took ${elapsedMs.toFixed(2)}ms`);
  rt.dispose();
});
