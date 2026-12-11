import test from 'node:test';
import assert from 'node:assert/strict';
import type {
  ComputedNodeState,
  InspectorSection,
  PcInspectedNode,
  PcPropertyStack,
} from '@dotwork/stage-protocol';
import {
  aggregateProps,
  buildControlProvenanceFromReconciled,
  dedupeWritableEditRoutes,
  enrichSectionsWithPropertyStacks,
  pruneNestedTransformRoots,
  reconcileProperty,
  resolveEditRoute,
  resolveNodeProp,
} from '../src/domains/stage/propResolution.ts';

test('resolveNodeProp merges live computed fallbacks while preserving authored units, tokens, and slot isolation', () => {
  const computed: ComputedNodeState = {
    nodeId: 'title_1',
    sourceId: 'title_1',
    kind: 'element',
    properties: {
      'font-family': 'Inter, sans-serif',
      color: 'rgb(244, 238, 255)',
      width: '142px',
    },
  };

  // 1. Unauthored inherited property surfaces live computed truth
  const fontProp = resolveNodeProp({
    propKey: 'font-family',
    authored: null,
    computed,
    editable: true,
  });
  assert.equal(fontProp.authoredValue, null);
  assert.equal(fontProp.computedValue, 'Inter, sans-serif');
  assert.equal(fontProp.source.kind, 'computed');

  // 2. Authored token expression stays primary while live computed stays attached
  const colorProp = resolveNodeProp({
    propKey: 'color',
    authored: {
      value: '#f4eeff',
      tokenRef: 'var(midnight.ink)',
      origin: { kind: 'baseStyle', styleId: 's1' },
    },
    computed,
    editable: true,
  });
  assert.equal(colorProp.authoredValue, 'var(midnight.ink)');
  assert.equal(colorProp.computedValue, 'rgb(244, 238, 255)');
  assert.equal(colorProp.source.kind, 'local');

  // 3. Ephemeral slots NEVER borrow parent computed styles
  const slotComputed: ComputedNodeState = {
    nodeId: 'card.slot_header',
    sourceId: 'slot_header',
    kind: 'slot',
    slotState: 'empty',
    properties: { width: '120px', color: '#ff0000' },
  };
  const slotColor = resolveNodeProp({
    propKey: 'color',
    authored: null,
    computed: slotComputed,
    editable: false,
  });
  assert.equal(slotColor.computedValue, null);
});

test('aggregateProps monoid handles single-select, uniform inherited+authored match, and Mixed summaries', () => {
  const localWhite = resolveNodeProp({
    propKey: 'color',
    authored: { value: '#ffffff', origin: { kind: 'baseStyle', styleId: 's1' } },
    computed: { nodeId: 'a', sourceId: 'a', properties: { color: '#ffffff' } },
    editable: true,
  });
  const inheritedWhite = resolveNodeProp({
    propKey: 'color',
    authored: null,
    computed: { nodeId: 'b', sourceId: 'b', properties: { color: '#ffffff' } },
    editable: true,
  });
  const localGold = resolveNodeProp({
    propKey: 'color',
    authored: { value: '#ffab1f', origin: { kind: 'baseStyle', styleId: 's2' } },
    computed: { nodeId: 'c', sourceId: 'c', properties: { color: '#ffab1f' } },
    editable: false,
  });

  // Single-select passes through identical monoid path
  const single = aggregateProps([localWhite]);
  assert.equal(single?.state, 'uniform');
  assert.equal(single?.authoredState, 'all');

  // Inherited + locally authored same visual color = Uniform with authoredState: 'some' (no false Mixed!)
  const sameVisual = aggregateProps([localWhite, inheritedWhite]);
  assert.equal(sameVisual?.state, 'uniform');
  assert.equal(sameVisual?.authoredState, 'some');
  assert.equal(sameVisual?.editableCount, 2);

  // Distinct values = Mixed with accurate read-only/editable counts
  const mixed = aggregateProps([localWhite, localGold]);
  assert.equal(mixed?.state, 'mixed');
  if (mixed?.state === 'mixed') {
    assert.deepEqual(mixed.samples, ['#ffffff', '#ffab1f']);
    assert.equal(mixed.editableCount, 1);
    assert.equal(mixed.totalCount, 2);
  }
});

test('resolveEditRoute & dedupeWritableEditRoutes prevent double mutations and protect read-only nodes', () => {
  const baseNode = (overrides: Partial<PcInspectedNode>): PcInspectedNode => ({
    virtId: 'v1',
    sourceId: 'el1',
    sourceFile: 'app.pc',
    kind: 'element',
    tag: 'div',
    revision: 1,
    isReadOnly: false,
    isFallbackPreview: false,
    args: {},
    styles: {},
    activeVariants: [],
    resolvedTokens: {},
    warnings: [],
    diagnostics: [],
    ...overrides,
  });

  // Two virtual occurrences pointing to the same direct AST node deduplicate to 1 route
  const dupA = { editRoute: resolveEditRoute(baseNode({ virtId: 'instA.el1', sourceId: 'el1' })) };
  const dupB = { editRoute: resolveEditRoute(baseNode({ virtId: 'instB.el1', sourceId: 'el1' })) };
  assert.equal(dedupeWritableEditRoutes([dupA, dupB]).length, 1);

  // Distinct instance shadow overrides keep separate override routes
  const ovA = {
    editRoute: resolveEditRoute(
      baseNode({
        virtId: 'btnA.label',
        sourceId: 'label',
        name: 'label',
        isReadOnly: true,
        ownerInstanceSourceId: 'btnA',
      }),
    ),
  };
  const ovB = {
    editRoute: resolveEditRoute(
      baseNode({
        virtId: 'btnB.label',
        sourceId: 'label',
        name: 'label',
        isReadOnly: true,
        ownerInstanceSourceId: 'btnB',
      }),
    ),
  };
  assert.equal(ovA.editRoute.kind, 'override');
  assert.equal(dedupeWritableEditRoutes([ovA, ovB]).length, 2);

  // Pure imported read-only node & slots are filtered out
  const ro = { editRoute: resolveEditRoute(baseNode({ isReadOnly: true })) };
  const slot = { editRoute: resolveEditRoute(baseNode({ kind: 'slot' })) };
  assert.equal(dedupeWritableEditRoutes([ro, slot]).length, 0);
});

test('pruneNestedTransformRoots strips selected descendants covered by a selected ancestor', () => {
  const parents: Record<string, string | null> = {
    frame: null,
    header: 'frame',
    title: 'header',
    footer: 'frame',
    otherCard: null,
  };
  const roots = pruneNestedTransformRoots(
    ['frame', 'title', 'footer', 'otherCard'],
    (id) => parents[id] ?? null,
  );
  assert.deepEqual(roots, ['frame', 'otherCard']);
});

test('reconcileProperty enforces revision/selectionRev fences, clamping, host overrides, animation, and hover-reset preview', () => {
  const stack: PcPropertyStack = {
    layers: [
      {
        value: '#000000',
        origin: { kind: 'platformDefault', platform: 'html', label: 'Browser Default (<span>)' },
        status: { kind: 'shadowed', by: 2 },
        fidelity: 'baseline',
      },
      {
        value: '#6b7280',
        rawExpr: 't.inkMuted',
        tokenRef: 't.inkMuted',
        origin: { kind: 'baseStyle', file: 'badge.pc', styleId: 's1' },
        status: { kind: 'shadowed', by: 2 },
        fidelity: 'authored',
      },
      {
        value: '#ff3b30',
        rawExpr: '#ff3b30',
        origin: {
          kind: 'override',
          authorFile: 'page.pc',
          authorComponent: 'OverviewPage',
          authorInstanceVirtId: 'hero1',
          authorInstanceSourceId: 'hero1',
          originalPath: ['primary', 'status', 'pill'],
          overrideId: 'ov3',
          callerDepth: 0,
        },
        status: { kind: 'active' },
        fidelity: 'authored',
      },
    ],
    inactive: [
      {
        reason: { kind: 'variantOff', combos: [['dark']] },
        value: '#ffffff',
        rawExpr: 't.inkDark',
        tokenRef: 't.inkDark',
        origin: { kind: 'variantStyle', file: 'badge.pc', combo: ['dark'], styleId: 's2' },
      },
    ],
  };

  // 1. Live DOM matches `#ff3b30` via normalized `rgb(255, 59, 48)` -> NO false host override!
  const matching = reconcileProperty({
    propKey: 'color',
    tag: 'span',
    stack,
    computed: {
      nodeId: 'pill1',
      sourceId: 'pill1',
      kind: 'element',
      properties: { color: 'rgb(255, 59, 48)' },
      fidelity: 'live-dom',
      revision: 7,
      selectionRev: 3,
    },
    expectedNodeId: 'pill1',
    expectedRevision: 7,
    expectedSelectionRev: 3,
    editable: true,
  });
  assert.equal(matching.layers.length, 3);
  assert.equal(matching.effectiveValue, '#ff3b30');
  assert.equal(matching.resetPreviewValue, 't.inkMuted');
  assert.equal(matching.resetTarget?.kind, 'overrideStyle');
  assert.equal(matching.inactive.length, 1);

  // 2. Stale async Simulator snapshot (wrong selectionRev) is strictly discarded!
  const stale = reconcileProperty({
    propKey: 'color',
    tag: 'span',
    stack,
    computed: {
      nodeId: 'pill1',
      sourceId: 'pill1',
      kind: 'element',
      properties: { color: 'rgb(1, 2, 3)' },
      fidelity: 'live-simulator',
      revision: 7,
      selectionRev: 2, // stale!
    },
    expectedNodeId: 'pill1',
    expectedRevision: 7,
    expectedSelectionRev: 3,
    editable: true,
  });
  assert.equal(stale.layers.length, 3);
  assert.equal(stale.renderedValue, null);
  assert.equal(stale.effectiveValue, '#ff3b30');

  // 3. External host app CSS rule overrides `#ff3b30` -> `#00ff00` at runtime -> surfaced honestly!
  const hostOverridden = reconcileProperty({
    propKey: 'color',
    tag: 'span',
    stack,
    computed: {
      nodeId: 'pill1',
      sourceId: 'pill1',
      kind: 'element',
      properties: { color: 'rgb(0, 255, 0)' },
      fidelity: 'live-dom',
      revision: 7,
      selectionRev: 3,
    },
    expectedNodeId: 'pill1',
    expectedRevision: 7,
    expectedSelectionRev: 3,
    editable: true,
  });
  assert.equal(hostOverridden.layers.length, 4);
  assert.equal(hostOverridden.layers[3]?.origin.kind, 'runtimeHostOverride');
  assert.equal(hostOverridden.layers[2]?.status, 'shadowed');
  assert.equal(hostOverridden.effectiveValue, 'rgb(0, 255, 0)');

  // 4. Clamped width (`width: 600px` clamped by `max-width: 320px`) -> annotated as clamped, NOT host override!
  const widthStack: PcPropertyStack = {
    layers: [
      {
        value: '600px',
        rawExpr: '600px',
        origin: { kind: 'baseStyle', file: 'card.pc', styleId: 'w1' },
        status: { kind: 'active' },
        fidelity: 'authored',
      },
    ],
  };
  const clamped = reconcileProperty({
    propKey: 'width',
    tag: 'div',
    stack: widthStack,
    computed: {
      nodeId: 'card1',
      sourceId: 'card1',
      kind: 'element',
      properties: { width: '320px', 'max-width': '320px' },
      fidelity: 'live-dom',
      revision: 1,
      selectionRev: 1,
    },
    expectedNodeId: 'card1',
    expectedRevision: 1,
    expectedSelectionRev: 1,
    editable: true,
  });
  assert.deepEqual(clamped.clamped, {
    authored: '600px',
    rendered: '320px',
    byProp: 'max-width',
  });
  assert.equal(clamped.layers.length, 1);

  // 5. Meaningless UA transparent background on `<div>` is filtered out when unauthored
  const emptyBg = reconcileProperty({
    propKey: 'background-color',
    tag: 'div',
    stack: null,
    computed: {
      nodeId: 'box1',
      sourceId: 'box1',
      kind: 'element',
      properties: { 'background-color': 'rgba(0, 0, 0, 0)' },
      fidelity: 'live-dom',
    },
    editable: true,
  });
  assert.equal(emptyBg.effectiveValue, null);
  assert.equal(emptyBg.layers.length, 0);

  // 6. Active timeline animation layers above static resting winner
  const animated = reconcileProperty({
    propKey: 'color',
    tag: 'span',
    stack,
    computed: {
      nodeId: 'pill1',
      sourceId: 'pill1',
      kind: 'element',
      properties: { color: '#aa00ff' },
      fidelity: 'live-gpu',
      revision: 7,
      selectionRev: 3,
    },
    expectedNodeId: 'pill1',
    expectedRevision: 7,
    expectedSelectionRev: 3,
    editable: true,
    animatedInfo: { timelineId: 'tl1', timelineLabel: 'pulse', atSeconds: 0.25 },
  });
  assert.equal(animated.layers[animated.winningLayerIndex]?.origin.kind, 'runtimeAnimated');
  assert.equal(animated.layers[2]?.status, 'shadowed');
});

test('fuzz 200 random reconcileProperty combinations preserve layer bounds and invariants', () => {
  let state = 0x12345678;
  const next = () => {
    state ^= state << 13;
    state ^= state >>> 17;
    state ^= state << 5;
    return (state >>> 0) / 0xffffffff;
  };
  const pick = <T,>(arr: readonly T[]): T => arr[Math.floor(next() * arr.length)]!;
  const props = ['color', 'width', 'padding', 'background-color', 'font-size', 'gap'];
  const vals = ['#ff0000', 'rgb(255, 0, 0)', '16px', '50%', '320px', '600px', 'rgba(0, 0, 0, 0)', '17pt'];
  const tags = ['div', 'span', 'button', 'Text', 'Button'];
  const fidelities = ['live-dom', 'live-simulator', 'live-device', 'live-gpu', 'baseline'] as const;

  for (let i = 0; i < 200; i++) {
    const propKey = pick(props);
    const layerCount = Math.floor(next() * 5);
    const layers: NonNullable<PcPropertyStack['layers']> = [];
    for (let j = 0; j < layerCount; j++) {
      const isLast = j === layerCount - 1;
      layers.push({
        value: pick(vals),
        rawExpr: pick(vals),
        origin:
          j === 0
            ? { kind: 'platformDefault', platform: 'html', label: 'Default' }
            : { kind: 'baseStyle', file: 'a.pc', styleId: `s${j}` },
        status: isLast ? { kind: 'active' } : { kind: 'shadowed', by: layerCount - 1 },
        fidelity: j === 0 ? 'baseline' : 'authored',
      });
    }
    const rev = Math.floor(next() * 3);
    const selRev = Math.floor(next() * 3);
    const res = reconcileProperty({
      propKey,
      tag: pick(tags),
      stack: layerCount > 0 ? { layers } : null,
      computed:
        next() > 0.2
          ? {
              nodeId: 'n1',
              sourceId: 'n1',
              kind: 'element',
              properties: { [propKey]: pick(vals), 'max-width': '320px' },
              fidelity: pick(fidelities),
              revision: Math.floor(next() * 3),
              selectionRev: Math.floor(next() * 3),
            }
          : null,
      expectedNodeId: 'n1',
      expectedRevision: rev,
      expectedSelectionRev: selRev,
      editable: next() > 0.3,
      animatedInfo:
        next() > 0.8 ? { timelineId: 't1', timelineLabel: 'intro', atSeconds: 0.5 } : null,
    });

    // Winning index must always be in range (or -1 when empty)
    assert.ok(
      res.winningLayerIndex === -1 ||
        (res.winningLayerIndex >= 0 && res.winningLayerIndex < res.layers.length),
      `seed ${i}: invalid winningLayerIndex ${res.winningLayerIndex} for len ${res.layers.length}`,
    );
    for (const l of res.layers) {
      if (l.status === 'shadowed') {
        assert.ok(
          l.shadowedBy !== undefined && l.shadowedBy >= 0 && l.shadowedBy < res.layers.length,
          `seed ${i}: out-of-bounds shadowedBy ${l.shadowedBy}`,
        );
      }
    }
  }
});

test('buildControlProvenanceFromReconciled & enrichSectionsWithPropertyStacks project multi-hop stacks, causality, inactive variants, clamped, and ineffective hints', () => {
  const bgStack: PcPropertyStack = {
    layers: [
      {
        value: '#1d4ed8',
        rawExpr: 'var(theme.primary)',
        tokenRef: 'theme.primary',
        tokenMode: 'light',
        origin: { kind: 'baseStyle', file: 'components/badge.pc', styleId: 's_base' },
        status: { kind: 'shadowed', by: 1 },
        fidelity: 'authored',
      },
      {
        value: '#dc2626',
        rawExpr: '#dc2626',
        origin: { kind: 'variantStyle', file: 'components/badge.pc', combo: ['danger'], styleId: 's_danger' },
        status: { kind: 'shadowed', by: 2 },
        causedBy: {
          kind: 'overrideVariant',
          variant: 'danger',
          authorFile: 'pages/home.pc',
          authorInstanceVirtId: 'inst_hero',
          originalPath: ['hero', 'card', 'badge'],
          overrideId: 'ov_var_danger',
        },
        fidelity: 'authored',
      },
      {
        value: '#ff3b30',
        rawExpr: '#ff3b30',
        origin: {
          kind: 'override',
          authorFile: 'pages/home.pc',
          authorInstanceVirtId: 'inst_page',
          authorInstanceSourceId: 'page_1',
          originalPath: ['hero', 'card', 'badge'],
          overrideId: 'ov_bg',
          callerDepth: 2,
        },
        status: { kind: 'active' },
        fidelity: 'authored',
      },
    ],
    inactive: [
      {
        value: '#16181d',
        rawExpr: '#16181d',
        reason: { kind: 'variantOff', combos: [['dark']] },
        origin: { kind: 'variantStyle', file: 'components/badge.pc', combo: ['dark'], styleId: 's_dark' },
      },
      {
        value: 'Color.red',
        rawExpr: 'Color.red',
        reason: { kind: 'platformBranch', platform: 'swiftui' },
        origin: { kind: 'baseStyle', file: 'components/badge.pc', styleId: 's_sw' },
      },
    ],
  };

  const gapStack: PcPropertyStack = {
    layers: [
      {
        value: '12px',
        rawExpr: '12px',
        origin: { kind: 'baseStyle', file: 'pages/home.pc', styleId: 's_gap' },
        status: { kind: 'active' },
        fidelity: 'authored',
      },
    ],
    ineffective: {
      code: 'gap-without-flex-or-grid',
      message: '`gap` has no effect when `display` is `block`.',
      suggestedFix: 'Set `display: flex` or `display: grid`.',
    },
  };

  const widthStack: PcPropertyStack = {
    layers: [
      {
        value: '600px',
        rawExpr: '600px',
        origin: { kind: 'baseStyle', file: 'pages/home.pc', styleId: 's_w' },
        status: { kind: 'active' },
        fidelity: 'authored',
      },
    ],
  };

  const node: PcInspectedNode = {
    virtId: 'page_1.hero.card.badge',
    sourceId: 'badge_root',
    sourceFile: 'components/badge.pc',
    revision: 1,
    tag: 'div',
    kind: 'element',
    name: 'badge',
    styles: {},
    args: {},
    propertyStacks: {
      'background-color': bgStack,
      gap: gapStack,
      width: widthStack,
    },
  };

  const computed: ComputedNodeState = {
    nodeId: 'page_1.hero.card.badge',
    sourceId: 'badge_root',
    kind: 'element',
    properties: {
      'background-color': '#ff3b30',
      width: '320px',
      'max-width': '320px',
    },
    fidelity: 'live-dom',
  };

  const sections: InspectorSection[] = [
    {
      id: 'appearance',
      title: 'Appearance',
      scope: 'entity',
      controls: [
        {
          kind: 'color',
          id: 'html:bg',
          label: 'Fill',
          value: '#ff3b30',
        },
        {
          kind: 'number',
          id: 'html:gap',
          label: 'Gap',
          value: '12px',
        },
        {
          kind: 'number',
          id: 'html:width',
          label: 'Width',
          value: '600px',
        },
      ],
    },
  ];

  const enriched = enrichSectionsWithPropertyStacks(sections, node, computed);
  const [fillCtl, gapCtl, widthCtl] = enriched[0]!.controls;

  assert.ok(fillCtl && 'provenance' in fillCtl && fillCtl.provenance);
  const fillProv = fillCtl.provenance!;
  assert.equal(fillProv.propKey, 'background-color');
  assert.equal(fillProv.kind, 'override');
  assert.equal(fillProv.resettable, true);
  assert.equal(fillProv.resetPreviewValue, '#dc2626');
  assert.equal(fillProv.layers?.length, 3);
  assert.equal(fillProv.layers?.[2]?.overridePath?.join(' › '), 'hero › card › badge');
  assert.ok(fillProv.layers?.[1]?.causedByLabel?.includes('danger'));
  assert.ok(fillProv.layers?.[0]?.shadowedReason?.includes('Overridden by'));
  assert.equal(fillProv.inactive?.length, 2);
  assert.deepEqual(fillProv.inactive?.[0]?.variantNames, ['dark']);
  assert.equal(fillProv.inactive?.[1]?.variantNames, undefined);

  assert.ok(gapCtl && 'provenance' in gapCtl && gapCtl.provenance?.ineffective);
  assert.equal(gapCtl.provenance!.ineffective!.code, 'gap-without-flex-or-grid');

  assert.ok(widthCtl && 'provenance' in widthCtl && widthCtl.provenance?.clamped);
  assert.deepEqual(widthCtl.provenance!.clamped, {
    authored: '600px',
    rendered: '320px',
    byProp: 'max-width',
  });

  // Also test direct projection preserves existing provenance fallback when stack is empty
  const fallbackProv = buildControlProvenanceFromReconciled(
    reconcileProperty({ propKey: 'opacity', tag: 'div', stack: null, computed: null, editable: true }),
    { label: 'Default', kind: 'default' },
  );
  assert.equal(fallbackProv.kind, 'default');
  assert.equal(fallbackProv.propKey, 'opacity');
});

test('enrichSectionsWithPropertyStacks maps real pc.html.* & schemaArg.* IDs, preserves sourcePath for jump-to-source, and enforces expectedSelectionRev fencing', () => {
  const node: PcInspectedNode = {
    virtId: 'inst_card.header',
    sourceId: 'hdr_1',
    sourceFile: 'components/card.pc',
    revision: 4,
    tag: 'div',
    kind: 'element',
    name: 'header',
    styles: {},
    args: {},
    propertyStacks: {
      'background-color': {
        layers: [
          {
            value: '#1d4ed8',
            rawExpr: '#1d4ed8',
            origin: { kind: 'baseStyle', file: 'components/card.pc', styleId: 's1' },
            status: { kind: 'active' },
            fidelity: 'authored',
          },
        ],
      },
      width: {
        layers: [
          {
            value: '600px',
            rawExpr: '600px',
            origin: { kind: 'baseStyle', file: 'components/card.pc', styleId: 's2' },
            status: { kind: 'active' },
            fidelity: 'authored',
          },
        ],
      },
      'border-width': {
        layers: [
          {
            value: '2px',
            rawExpr: '2px',
            origin: { kind: 'baseStyle', file: 'components/card.pc', styleId: 's3' },
            status: { kind: 'active' },
            fidelity: 'authored',
          },
        ],
      },
      cornerRadius: {
        layers: [
          {
            value: '16',
            rawExpr: '16',
            origin: { kind: 'baseStyle', file: 'ios/CardView.pc', styleId: 's4' },
            status: { kind: 'active' },
            fidelity: 'authored',
          },
        ],
      },
    },
  };

  const sections: InspectorSection[] = [
    {
      id: 'pc.html.size',
      title: 'Size',
      scope: 'entity',
      controls: [
        { kind: 'color', id: 'pc.html.background', label: 'Fill', value: '#1d4ed8' },
        { kind: 'number', id: 'pc.html.width', label: 'Width', value: '600px' },
        { kind: 'number', id: 'pc.html.border.width', label: 'Border Width', value: '2px' },
        { kind: 'number', id: 'schemaArg.cornerRadius', label: 'Corner Radius', value: 16 },
      ],
    },
  ];

  // Stale simulator snapshot (selectionRev 2 vs expected 5) must NOT clamp or overwrite renderedValue
  const staleComputed: ComputedNodeState = {
    nodeId: 'inst_card.header',
    sourceId: 'hdr_1',
    kind: 'element',
    properties: { width: '320px', 'max-width': '320px' },
    fidelity: 'live-simulator',
    revision: 4,
    selectionRev: 2,
  };
  const enrichedStale = enrichSectionsWithPropertyStacks(sections, node, staleComputed, {
    expectedSelectionRev: 5,
  });
  const staleWidth = enrichedStale[0]!.controls[1]!;
  assert.ok('provenance' in staleWidth && staleWidth.provenance);
  assert.equal(staleWidth.provenance!.renderedValue, null);
  assert.equal(staleWidth.provenance!.clamped, null);

  // Fresh simulator snapshot (selectionRev 5) engages live-simulator clamping & sourceFile/sourcePath split
  const freshComputed: ComputedNodeState = { ...staleComputed, selectionRev: 5 };
  const enrichedFresh = enrichSectionsWithPropertyStacks(sections, node, freshComputed, {
    expectedSelectionRev: 5,
  });
  const [bgCtl, widthCtl, borderCtl, radiusCtl] = enrichedFresh[0]!.controls;

  assert.ok('provenance' in bgCtl && bgCtl.provenance);
  assert.equal(bgCtl.provenance!.propKey, 'background-color');
  assert.equal(bgCtl.provenance!.layers?.[0]?.sourceFile, 'card.pc');
  assert.equal(bgCtl.provenance!.layers?.[0]?.sourcePath, 'components/card.pc');

  assert.ok('provenance' in widthCtl && widthCtl.provenance);
  assert.equal(widthCtl.provenance!.fidelity, 'live-simulator');
  assert.deepEqual(widthCtl.provenance!.clamped, {
    authored: '600px',
    rendered: '320px',
    byProp: 'max-width',
  });

  assert.ok('provenance' in borderCtl && borderCtl.provenance);
  assert.equal(borderCtl.provenance!.propKey, 'border-width');

  assert.ok('provenance' in radiusCtl && radiusCtl.provenance);
  assert.equal(radiusCtl.provenance!.propKey, 'cornerRadius');
  assert.equal(radiusCtl.provenance!.layers?.[0]?.sourceFile, 'CardView.pc');
  assert.equal(radiusCtl.provenance!.layers?.[0]?.sourcePath, 'ios/CardView.pc');
});
