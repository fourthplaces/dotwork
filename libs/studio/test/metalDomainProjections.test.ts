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
