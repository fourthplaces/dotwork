import test from 'node:test';
import assert from 'node:assert/strict';
import {
  RenderEngineRegistry,
  evaluateDropCompatibility,
  nodeRefKey,
  validateEnginePluginCapabilities,
  type ComponentPreviewFrame,
  type ComponentPreviewProvider,
  type DropTarget,
  type EngineCapabilities,
  type HitCandidate,
  type NodeRef,
  type OverlayPrimitive,
  type RenderEnginePlugin,
  type StageHost,
  type StageInteractionHost,
} from '../src/index.ts';

/**
 * Deliberately awkward fourth engine (`test/remote-3d`) used to prove the
 * universal protocol never assumes HTML/DOM, 2D axis-aligned rects, or synchronous hit tests.
 */
function createRemote3dPlugin(): RenderEnginePlugin {
  const capabilities: EngineCapabilities = {
    targetId: 'test/remote-3d',
    label: 'Remote 3D Viewport',
    categoryLabel: '3D',
    pluralLabel: '3D Scenes',
    surfaceKind: 'remote',
    defaultEntryFile: 'scene3d.pc',
    defaultElementTag: 'Mesh',
    clockModel: 'simulation',
    modes: [
      { id: 'design', label: 'Design', pointer: 'studio', clock: 'paused' },
      { id: 'preview', label: 'Preview', pointer: 'content', clock: 'running' },
    ],
    interaction: {
      hitTest: true,
      drillIn: true,
      geometryCadence: 'per-frame',
      measurements: ['distance'],
      dropPlacements: ['spatial3d'],
    },
    composition: {
      mountable: true,
      acceptsChildTargets: ['test/remote-3d'],
      intrinsicAspect: 16 / 9,
    },
    previewPolicy: {
      poster: 'settled',
      settleSteps: 12,
      cost: 'remote',
    },
    supportsNodeRects: true,
    supportsComputedProps: true,
    supportsVariants: false,
    supportsTimeline: true,
    supportsScenes: true,
    supportsDrivers: true,
    supportsCues: false,
    supportsRollSweep: false,
    supportsCutout: false,
    supportsMultiSurface: false,
    supportsChildMounts: false,
    supportsBundleExport: false,
  };

  const quadShape = {
    kind: 'quad' as const,
    points: [
      { x: 100, y: 80 },
      { x: 260, y: 92 },
      { x: 245, y: 210 },
      { x: 88, y: 196 },
    ] as const,
  };

  const interaction: StageInteractionHost = {
    async hitTest(req) {
      // Simulate async IPC round-trip to a remote native renderer
      await Promise.resolve();
      if (req.point.x >= 88 && req.point.x <= 260 && req.point.y >= 80 && req.point.y <= 210) {
        const ref: NodeRef = {
          targetId: 'test/remote-3d',
          surfaceId: req.surfaceId,
          mountPath: ['mount-viewport-1'],
          runtimeId: 'mesh-hero-1',
          sourceId: 'src-mesh-1',
          instancePath: ['SceneRoot', 'HeroRig'],
        };
        const candidate: HitCandidate = {
          ref,
          label: 'HeroRig',
          role: 'object',
          selectable: true,
          drillable: true,
          overlays: [
            {
              id: 'hit-quad-1',
              shape: quadShape,
              tone: 'hover',
              label: 'HeroRig',
            },
          ],
        };
        return {
          requestId: req.requestId,
          revision: 42,
          frameId: 7,
          target: candidate,
          path: [candidate],
        };
      }
      return { requestId: req.requestId, revision: 42, target: null, path: [] };
    },
    async measure(req) {
      await Promise.resolve();
      const prim: OverlayPrimitive = {
        id: `dist-${req.from.runtimeId}-${req.to?.runtimeId ?? 'origin'}`,
        tone: 'measurement',
        shape: {
          kind: 'polyline',
          points: [
            { x: 170, y: 140 },
            { x: 320, y: 140 },
          ],
        },
        label: '150px',
      };
      return [prim];
    },
    async resolveDropTargets(req) {
      await Promise.resolve();
      if (req.source.target !== 'test/remote-3d') return [];
      const owner: NodeRef = {
        targetId: 'test/remote-3d',
        surfaceId: req.surfaceId,
        mountPath: [],
        runtimeId: 'scene-root',
      };
      const target: DropTarget = {
        id: 'drop-3d-floor',
        label: 'Place in 3D scene',
        surfaceId: req.surfaceId,
        revision: req.documentRevision,
        zone: {
          id: 'zone-3d-floor',
          owner,
          targetId: 'test/remote-3d',
          acceptsTargets: ['test/remote-3d'],
          acceptsChildMounts: false,
        },
        placement: { kind: 'spatial3d', position: [req.point.x, req.point.y, 0] },
        overlays: [
          {
            id: 'drop-3d-indicator',
            tone: 'drop',
            shape: { kind: 'point', x: req.point.x, y: req.point.y, radius: 14 },
            label: `Drop ${req.source.name}`,
          },
        ],
        acceptance: {
          status: 'accepted',
          composition: 'inline',
          commitToken: `tok-${req.documentRevision}`,
        },
      };
      return [target];
    },
    observeSelection(refs, onUpdate) {
      onUpdate({
        surfaceId: refs[0]?.surfaceId ?? 'main',
        revision: 42,
        frameId: 8,
        overlays: refs.map((ref) => ({
          id: `sel-${ref.runtimeId}`,
          tone: 'selection',
          shape: quadShape,
          label: ref.sourceId ?? ref.runtimeId,
        })),
      });
      return () => {};
    },
  };

  const previewProvider: ComponentPreviewProvider = {
    acquire(req, onFrame) {
      const frame: ComponentPreviewFrame = {
        dataUrl: `data:image/png;base64,fake-${req.name}`,
        width: req.width,
        height: req.height,
        format: 'png',
        revision: req.compiledRevision,
        environmentKey: req.environmentKey,
      };
      onFrame(frame);
      return {
        update(next) {
          onFrame({
            ...frame,
            revision: next.compiledRevision,
            environmentKey: next.environmentKey,
          });
        },
        release() {},
      };
    },
    dispose() {},
  };

  return {
    targetId: 'test/remote-3d',
    capabilities,
    createHost(): StageHost {
      return {
        send() {},
        subscribe: () => () => {},
        dispose() {},
        interaction,
      };
    },
    createPreviewProvider: () => previewProvider,
  };
}

test('test/remote-3d satisfies universal StageInteractionHost & ComponentPreviewProvider contracts', async () => {
  const registry = new RenderEngineRegistry();
  const plugin = createRemote3dPlugin();
  registry.register(plugin);

  const host = registry.createHost('test/remote-3d');
  assert.ok(host);
  assert.ok(host.interaction);

  // Truthful capability validation passes with zero errors
  const issues = validateEnginePluginCapabilities(plugin, host);
  assert.deepEqual(issues, []);

  // Async hitTest returns non-axis-aligned quad geometry
  const hit = await host.interaction.hitTest({
    requestId: 1,
    surfaceId: 'main',
    point: { x: 150, y: 130 },
    intent: 'select',
  });
  assert.equal(hit.revision, 42);
  assert.ok(hit.target);
  assert.equal(hit.target.overlays[0].shape.kind, 'quad');
  assert.equal(
    nodeRefKey(hit.target.ref),
    'test/remote-3d@main#mount-viewport-1:mesh-hero-1',
  );

  // Drop resolution produces spatial3d placement + point overlay
  const targets = await host.interaction.resolveDropTargets!({
    requestId: 2,
    surfaceId: 'main',
    point: { x: 200, y: 120 },
    documentRevision: 42,
    source: {
      kind: 'component',
      id: 'comp-lantern',
      file: 'props.pc',
      name: 'Lantern',
      target: 'test/remote-3d',
    },
  });
  assert.equal(targets.length, 1);
  assert.equal(targets[0].placement.kind, 'spatial3d');
  assert.equal(targets[0].overlays[0].shape.kind, 'point');

  // Preview provider yields bounded lease frame
  const previewer = plugin.createPreviewProvider?.({ registry });
  assert.ok(previewer);
  let captured: ComponentPreviewFrame | null = null;
  const lease = previewer.acquire(
    {
      componentId: 'props.pc::Lantern',
      file: 'props.pc',
      name: 'Lantern',
      targetId: 'test/remote-3d',
      compiledRevision: 7,
      environmentKey: 'dark:default',
      width: 160,
      height: 96,
      dpr: 2,
      mode: 'thumbnail',
    },
    (frame) => {
      captured = frame;
    },
  );
  assert.ok(captured);
  assert.equal((captured as ComponentPreviewFrame).revision, 7);
  lease.release();
});

test('validateEnginePluginCapabilities catches capability-vs-host drift', () => {
  const brokenPlugin = createRemote3dPlugin();
  const hostWithoutInteraction: StageHost = {
    send() {},
    subscribe: () => () => {},
    dispose() {},
  };
  const issues = validateEnginePluginCapabilities(brokenPlugin, hostWithoutInteraction);
  assert.ok(
    issues.some((msg) => msg.includes('interaction.hitTest=true')),
    `expected hitTest mismatch, got: ${issues.join('; ')}`,
  );
  assert.ok(
    issues.some((msg) => msg.includes('dropPlacements')),
    `expected dropPlacements mismatch, got: ${issues.join('; ')}`,
  );
});

test('evaluateDropCompatibility resolves inline, mount, and incompatible targets deterministically', () => {
  const registry = new RenderEngineRegistry();
  const stubHost = (): StageHost => ({
    send() {},
    subscribe: () => () => {},
    dispose() {},
  });
  const htmlCaps: EngineCapabilities = {
    targetId: 'html',
    label: 'HTML',
    composition: { mountable: true, acceptsChildTargets: ['html', 'dotwork/brushwork', 'dotwork/skin'] },
    supportsNodeRects: true,
    supportsComputedProps: true,
    supportsVariants: true,
    supportsTimeline: false,
    supportsScenes: false,
    supportsDrivers: true,
    supportsCues: false,
    supportsRollSweep: false,
    supportsCutout: false,
    supportsMultiSurface: true,
    supportsChildMounts: true,
    supportsBundleExport: true,
  };
  const brushworkCaps: EngineCapabilities = {
    targetId: 'dotwork/brushwork',
    label: 'Brushwork',
    composition: { mountable: true, acceptsChildTargets: ['dotwork/brushwork'], intrinsicAspect: 16 / 9 },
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
  };
  registry.register({ targetId: 'html', capabilities: htmlCaps, createHost: stubHost });
  registry.register({ targetId: 'dotwork/brushwork', capabilities: brushworkCaps, createHost: stubHost });

  const htmlZone = {
    id: 'z-html',
    owner: { targetId: 'html', surfaceId: 'main', mountPath: [], runtimeId: 'root' },
    targetId: 'html',
    acceptsTargets: ['html'],
    acceptsChildMounts: true,
  };
  const brushworkZone = {
    id: 'z-bw',
    owner: { targetId: 'dotwork/brushwork', surfaceId: 'main', mountPath: [], runtimeId: 'root' },
    targetId: 'dotwork/brushwork',
    acceptsTargets: ['dotwork/brushwork'],
    acceptsChildMounts: false,
  };

  // Same target -> inline
  assert.deepEqual(
    evaluateDropCompatibility({ target: 'html', isPublic: true }, htmlZone, registry),
    { ok: true, mode: 'inline' },
  );

  // Brushwork into HTML -> cross-target <Mount>
  assert.deepEqual(
    evaluateDropCompatibility({ target: 'dotwork/brushwork', isPublic: true }, htmlZone, registry),
    { ok: true, mode: 'mount', childTarget: 'dotwork/brushwork' },
  );

  // Private Brushwork component into HTML -> rejected
  const priv = evaluateDropCompatibility(
    { target: 'dotwork/brushwork', isPublic: false },
    htmlZone,
    registry,
  );
  assert.equal(priv.ok, false);

  // HTML into Brushwork -> rejected with reason
  const reversed = evaluateDropCompatibility(
    { target: 'html', isPublic: true },
    brushworkZone,
    registry,
  );
  assert.equal(reversed.ok, false);
  if (!reversed.ok) {
    assert.ok(reversed.reason.includes('dotwork/brushwork'));
  }
});
