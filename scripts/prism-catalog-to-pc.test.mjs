import assert from 'node:assert/strict';
import test from 'node:test';
import { generatePrismPc, generatePrismScaleTokensPc } from './prism-catalog-to-pc.mjs';

test('generatePrismPc emits declaration-only .pc with React Aria attr provenance, headless none, charts entry, and slots', () => {
  const catalog = {
    version: '1.0.0',
    parts: [
      {
        name: 'Button',
        entry: 'root',
        group: 'actions',
        doc: 'Trigger an action.',
        props: [
          { name: 'variant', role: 'config', type: 'string', options: ['primary', 'secondary'], default: 'secondary' },
          { name: 'icon', role: 'config', kind: 'icon', type: 'IconComponent' },
          { name: 'onPress', role: 'action', type: '(e: PressEvent) => void', doc: 'Triggered on press.' },
          { name: 'onChange', role: 'action', type: '(value: string) => void' },
          { name: 'onSelectionChange', role: 'action', type: '(key: Key | null) => void' },
          { name: 'onCreate', role: 'action', type: '(name: string, typeId?: string) => Key | void' },
          { name: 'onCreateTag', role: 'action', type: '(label: string) => string' },
          { name: 'onPreviewRegenerate', role: 'action', type: '() => Promise<RegeneratePreview>' },
          { name: 'onExpandedChange', role: 'action', type: '(keys: Set<Key>) => void' },
          { name: 'aria-label', role: 'content', type: 'string' },
        ],
        slots: [{ name: 'label', kind: 'text', isRequired: true, doc: 'Visible label.' }],
      },
      {
        name: 'SelectItem',
        entry: 'root',
        group: 'inputs',
        props: [{ name: 'id', role: 'content', type: 'string', isRequired: true }],
        slots: [{ name: 'children', kind: 'parts' }],
      },
      {
        name: 'DialogTrigger',
        entry: 'root',
        group: 'overlays',
        props: [],
        slots: [{ name: 'children', kind: 'parts' }],
      },
      {
        name: 'Dialog',
        entry: 'root',
        group: 'overlays',
        props: [{ name: 'isOpen', role: 'state', type: 'boolean', default: false }],
        slots: [
          { name: 'title', kind: 'text' },
          { name: 'children', kind: 'parts' },
          { name: 'footer', kind: 'parts', accepts: ['Button'] },
        ],
      },
      {
        name: 'ChartCard',
        entry: 'charts',
        group: 'charts',
        props: [{ name: 'layout', role: 'config', type: 'string', options: ['lede', 'ledger'] }],
        slots: [{ name: 'children', kind: 'parts' }],
      },
    ],
  };

  const { source, stats } = generatePrismPc(catalog);
  assert.equal(stats.totalParts, 5);
  assert.equal(stats.rootParts, 4);
  assert.equal(stats.chartParts, 1);
  assert.equal(stats.attrProvenanceParts, 1);
  assert.equal(stats.headlessParts, 1);

  assert.match(source, /script\(src: "@fourthplaces\/prism-ui", target: "react", name: "Button", styleMode: "wrapper"\)/);
  assert.match(source, /@control\("icon"\)/);
  assert.match(source, /prop icon\?: asset/);
  assert.match(source, /prop label: string/);
  assert.match(source, /signal press\n/);
  assert.match(source, /signal change\(value: string\)\n/);
  assert.match(source, /signal selectionChange\(key: string\)\n/);
  assert.match(source, /signal create\(name: string\)\n/);
  assert.doesNotMatch(source, /signal createTag/);
  assert.doesNotMatch(source, /signal previewRegenerate/);
  assert.doesNotMatch(source, /signal expandedChange/);
  assert.doesNotMatch(source, /prop onPress/);
  assert.doesNotMatch(source, /aria-label/);
  assert.equal(stats.emittedSignals, 4);

  assert.match(
    source,
    /script\(src: "@fourthplaces\/prism-ui", target: "react", name: "SelectItem", styleMode: "wrapper", provenanceMode: "attr"\)/,
  );
  assert.match(
    source,
    /script\(src: "@fourthplaces\/prism-ui", target: "react", name: "DialogTrigger", styleMode: "wrapper", provenanceMode: "none"\)/,
  );
  assert.match(source, /@reveal\(ancestor: Dialog, prop: isOpen, value: true\)/);
  assert.match(source, /@accepts\(Button\)/);
  assert.match(
    source,
    /script\(src: "@fourthplaces\/prism-ui\/charts", target: "react", name: "ChartCard", styleMode: "wrapper"\)/,
  );
});

test('generatePrismScaleTokensPc converts W3C DTCG 2025.10 tokens.json into target-agnostic .pc tokens', () => {
  const { source, count } = generatePrismScaleTokensPc({
    space: { s4: { $type: 'dimension', $value: { value: 16, unit: 'px' } } },
    radius: { md: { $type: 'dimension', $value: { value: 9, unit: 'px' } } },
    font: {
      body: { $type: 'fontFamily', $value: ['SF Pro Text', 'sans-serif'] },
      weightSemibold: { $type: 'fontWeight', $value: 600 },
    },
    motion: {
      durationFast: { $type: 'duration', $value: { value: 120, unit: 'ms' } },
    },
  });

  assert.equal(count, 5);
  assert.match(source, /public token s4 = 16px/);
  assert.match(source, /public token radiusMd = 9px/);
  assert.match(source, /public token fontBody = "\\"SF Pro Text\\", sans-serif"/);
  assert.match(source, /public token fontWeightSemibold = 600/);
  assert.match(source, /public token motionDurationFast = 120ms/);
});
