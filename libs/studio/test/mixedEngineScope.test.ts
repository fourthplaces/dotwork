import assert from 'node:assert/strict';
import test from 'node:test';
import { createStudioRuntime } from '../src/studio/studioRuntime.ts';
import type { CompiledMountArtifact } from '@dotwork/stage-protocol';
import { selectInspectorSections } from '../src/app/selectors.ts';
import { buildMountedInterfaceSections } from '../src/session/pcInspector.ts';
import {
  listAvailableComponents,
  splitPcLayerTree,
} from '../src/session/pcLayerTree.ts';
import { selectMountedArtifactsCommand } from '../src/session/pcHtmlUpdate.ts';
import type { DotworkSessionClient } from '../src/session/client.ts';
import type { PcGraphInterface, PcLayerTree } from '../src/session/types.ts';

const sampleArtifact: CompiledMountArtifact = {
  artifactKey: { sourceFile: 'bg.pc', componentName: 'BgArtwork', contentHash: 'abc123' },
  targetId: 'dotwork/brushwork',
  capabilities: {
    targetId: 'dotwork/brushwork',
    label: 'Dotwork Brushwork',
    categoryLabel: 'Brushwork',
    surfaceKind: 'canvas',
    supportsNodeRects: true,
    supportsComputedProps: true,
    supportsVariants: true,
    supportsTimeline: true,
    supportsScenes: true,
    supportsDrivers: true,
    supportsCues: true,
    supportsRollSweep: false,
    supportsCutout: true,
    supportsMultiSurface: false,
    supportsChildMounts: false,
    supportsBundleExport: true,
  },
  nodes: [
    {
      id: 'orb',
      sourceId: 'orb',
      label: 'Glowing Orb',
      kind: 'Entity',
      children: [],
    },
  ],
  payload: { entities: { orb: {} }, scenes: [] },
  interface: {
    targetId: 'dotwork/brushwork',
    componentName: 'BgArtwork',
    params: [
      { name: 'ink', paramType: 'color', default: '#22d3ee', constraints: { role: 'ink' } },
      { name: 'density', paramType: 'number', default: 1.0, constraints: { range: [0.2, 2.0] } },
    ],
  },
  readOnly: false,
};

test('unified scopeStack pushes child mount scope, pops cleanly on Esc, and auto-pops on mount deletion', () => {
  const m = createStudioRuntime({ autoStartHostEffects: false });

  m.contexts.selection.in.scopeReset({
    root: {
      instanceVirtId: null,
      artifactKey: null,
      targetId: 'html',
      label: 'stage.pc',
      sourceFile: 'stage.pc',
      readOnly: false,
      usageCount: 1,
    },
  });
  m.actions.pushScope({
    instanceVirtId: 'mount-v1',
    artifactKey: 'bg.pc::BgArtwork',
    targetId: 'dotwork/brushwork',
    label: 'BgArtwork',
    sourceFile: 'bg.pc',
    readOnly: false,
    usageCount: 2,
  });

  assert.equal(m.getState().selection.scopeStack.length, 2);
  assert.equal(m.getState().selection.scopeStack[1]?.instanceVirtId, 'mount-v1');

  // Selecting an inner entity, then pressing Esc once clears inner selection; second Esc pops scope back to mount!
  m.actions.selectEntity('orb');
  assert.equal(m.getState().selection.entityId, 'orb');

  m.actions.escapePressed();
  assert.equal(m.getState().selection.entityId, null);
  assert.equal(m.getState().selection.scopeStack.length, 2);

  m.actions.escapePressed();
  assert.equal(m.getState().selection.scopeStack.length, 1);
  assert.equal(m.getState().selection.entityId, 'mount-v1');

  // Re-drill in, remap virtId, then delete mount -> scope auto-pops cleanly!
  m.actions.pushScope({
    instanceVirtId: 'mount-v1',
    artifactKey: 'bg.pc::BgArtwork',
    targetId: 'dotwork/brushwork',
    label: 'BgArtwork',
    sourceFile: 'bg.pc',
    readOnly: false,
    usageCount: 2,
  });
  m.actions.remapScope({ 'mount-v1': 'mount-v2' }, ['mount-v2']);
  assert.equal(m.getState().selection.scopeStack[1]?.instanceVirtId, 'mount-v2');

  m.actions.remapScope({}, ['other-node']);
  assert.equal(m.getState().selection.scopeStack.length, 1);
  m.dispose();
});

test('pcLayerTree expands mounted child layers inline and exposes mountable cross-target components', () => {
  const tree: PcLayerTree = {
    entry: 'stage.pc',
    target: 'html',
    nodes: [
      {
        virtId: 'comp-stage',
        sourceId: 's0',
        kind: 'component',
        label: 'Stage',
        tagType: 'div',
        children: [
          {
            virtId: 'mount-1',
            sourceId: 'm1',
            kind: 'instance',
            label: 'BgArtwork',
            tagType: 'BgArtwork',
            componentRef: 'BgArtwork',
            children: [],
          },
        ],
      },
    ],
  };
  const iface: PcGraphInterface = {
    entry: 'stage.pc',
    target: 'html',
    tokens: [],
    components: [
      {
        name: 'BgArtwork',
        file: 'bg.pc',
        target: 'dotwork/brushwork',
        rootTag: 'Book',
        isPublic: true,
        props: [],
        slots: [],
      },
    ],
  };

  const split = splitPcLayerTree(tree, iface, {
    entities: [],
    selectedEntityId: null,
    focusedEntityId: null,
    activeSceneIndex: 0,
    mountedArtifacts: { 'bg.pc::BgArtwork': sampleArtifact },
  });
  const mountLayer = split.canvasLayers.find((l) => l.virtId === 'mount-1');
  assert.ok(mountLayer);
  assert.equal(mountLayer.badge, 'Brushwork');
  assert.equal(mountLayer.hasChildren, true);

  const nestedOrb = split.canvasLayers.find((l) => l.id === 'mount-1::orb');
  assert.ok(nestedOrb, 'nested Brushwork entity layer must appear inline under the HTML <Mount>!');
  assert.equal(nestedOrb.name, 'Glowing Orb');
  assert.equal(nestedOrb.parentId, 'mount-1');

  // Component palette includes cross-target mountable components ONLY when parent accepts them!
  const withoutMounts = listAvailableComponents(tree, iface);
  assert.equal(
    withoutMounts.some((c) => c.name === 'BgArtwork'),
    false,
  );
  const withMounts = listAvailableComponents(tree, iface, ['dotwork/brushwork', 'dotwork/skin']);
  const bgComp = withMounts.find((c) => c.name === 'BgArtwork');
  assert.ok(bgComp, 'expected BgArtwork in mountable component palette');
  assert.equal(bgComp.isCrossTargetMount, true);
});

test('pcInspector flags overridden props on drill-in and selectMountedArtifactsCommand extracts delta', () => {
  const outer = buildMountedInterfaceSections(sampleArtifact, { density: 1.6 }, false);
  assert.equal(outer.length, 1);
  const outerDensity = outer[0]?.controls[1];
  assert.equal(outerDensity?.kind, 'slider');
  assert.equal(outerDensity?.id, 'pc.arg:density');
  assert.equal(outerDensity.value, 1.6);

  const inner = buildMountedInterfaceSections(sampleArtifact, { density: 1.6 }, true);
  const innerInk = inner[0]?.controls[0];
  const innerDensity = inner[0]?.controls[1];
  assert.equal(innerDensity?.kind, 'slider');
  assert.equal(innerDensity?.id, 'pc.prop:density');
  assert.equal(innerDensity.provenance?.label, 'Overridden at call site');
  assert.equal(innerInk?.kind, 'color');
  assert.equal(innerInk.provenance?.label, 'Default');

  const cmd = selectMountedArtifactsCommand({
    mountedArtifactsUpdated: { 'bg.pc::BgArtwork': sampleArtifact },
  });
  assert.ok(cmd);
  assert.equal(cmd.kind, 'updateMountedArtifacts');
  assert.ok(cmd.artifacts['bg.pc::BgArtwork']);
});

test('selectInspectorSections wires live Mounted Interface for both outer mount click and inner drill-in', async () => {
  const tree: PcLayerTree = {
    entry: 'stage.pc',
    target: 'html',
    nodes: [
      {
        virtId: 'mount-1',
        sourceId: 'm1',
        kind: 'instance',
        label: 'BgArtwork',
        tagType: 'BgArtwork',
        componentRef: 'BgArtwork',
        children: [],
      },
    ],
  };
  const sessionClient = {
    onLiveSignal: () => () => {},
    pcTreeLiveView: () => ({
      read: async () => ({ cursor: '1', value: tree }),
    }),
    getSnapshot: async () => ({ rev: 1, history: [], cursor: 0, canUndo: false, canRedo: false, sources: [] }),
    getPcInterface: async () => null,
    listPcFiles: async () => ({ entries: [], index: null }),
  } as unknown as DotworkSessionClient;
  const m = createStudioRuntime({
    sessionClient,
    autoStartHostEffects: true,
    standardsEndpoint: null,
  });
  await new Promise((r) => setImmediate(r));
  m.contexts.stage.in.mountedArtifactsSynced({
    artifacts: { 'bg.pc::BgArtwork': sampleArtifact },
    merge: false,
  });
  m.actions.selectEntity('mount-1');
  const outerSections = selectInspectorSections(m.getState());
  const outerMountSec = outerSections.find((s) => s.id === 'mount-interface:BgArtwork');
  assert.ok(outerMountSec, 'outer single-click on <Mount> must surface Mounted Interface section');
  assert.equal(outerMountSec.controls[0]?.id, 'pc.arg:ink');

  // Drill into the mount -> selector automatically switches to inner child defaults!
  m.contexts.selection.in.scopeReset({
    root: {
      instanceVirtId: null,
      artifactKey: null,
      targetId: 'html',
      label: 'stage.pc',
      sourceFile: 'stage.pc',
      readOnly: false,
      usageCount: 1,
    },
  });
  m.actions.pushScope({
    instanceVirtId: 'mount-1',
    artifactKey: 'bg.pc::BgArtwork',
    targetId: 'dotwork/brushwork',
    label: 'BgArtwork',
    sourceFile: 'bg.pc',
    readOnly: false,
    usageCount: 1,
  });
  const innerSections = selectInspectorSections(m.getState());
  const innerMountSec = innerSections.find((s) => s.id === 'mount-interface:BgArtwork');
  assert.ok(innerMountSec, 'drilled-in scope must surface child component interface section');
  assert.equal(innerMountSec.controls[0]?.id, 'pc.prop:ink');
  m.dispose();
});
