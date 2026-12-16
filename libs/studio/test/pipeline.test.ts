import { describe, it } from 'node:test';
import assert from 'node:assert/strict';
import { createMachine } from '../src/app/machineTypes.ts';
import type { BookDocument } from '@dotwork/particle-host/protocol';
import { initialState, type DotworkState } from '../src/app/state.ts';
import type { DotworkEvent } from '../src/app/events.ts';
import { rootReducer } from '../src/app/reducer.ts';
import { projectBook, listBookEntities } from '../src/domains/stage/projectBook.ts';
import { translateBackendPatch } from '../src/domains/designer/engine.ts';
import { pipelineEngine, type PipelineEngineDeps } from '../src/domains/pipeline/engine.ts';

function makeHybridBook(): BookDocument {
  return {
    name: 'Maple Multiplane',
    backplates: [
      {
        id: 'sky',
        label: 'Dawn Sky',
        role: 'sky',
        imageUrl: '/layered/test/sky.png',
        pixels: new Uint8Array(16).fill(180),
        width: 2,
        height: 2,
        depth: 0.52,
        size: 1.12,
        visible: true,
      },
      {
        id: 'far_mountains',
        label: 'Far Mountains',
        role: 'far_landscape',
        imageUrl: '/layered/test/mountains.png',
        pixels: new Uint8Array(16).fill(120),
        width: 2,
        height: 2,
        depth: 0.30,
        size: 1.12,
        visible: true,
      },
    ],
    entities: {
      maple_foliage: {
        label: 'Maple Foliage',
        dots: 14000,
        forms: { living: { painting: { shape: 'ball', colours: ['#c83b28', '#f5c04a'] } } },
      },
    },
    scenes: [
      {
        name: 'layered_living',
        holds: {
          maple_foliage: { as: 'living', at: [0, 0], size: 1.08, depth: -0.11 },
        },
      },
    ],
  };
}

describe('Dotwork pipeline stage, backplates projection & Playbook', () => {
  it('switches pipeline stages, toggles Plane/Particles mode, adjusts backplate depth with undo, and saves Playbook recipes', async () => {
    const savedEntries: Array<Record<string, unknown>> = [];
    const fakeFetch = (async (url: string, init?: RequestInit) => {
      if (url === '/api/layers/status') {
        return {
          ok: true,
          json: async () => ({
            ok: true,
            activeProvider: 'vision-semantic-layers',
            hasFal: false,
            hasReplicate: false,
            hasCoreML: false,
            coremlDepthModel: null,
            pipelineVersion: 'v8',
          }),
        } as Response;
      }
      if (url === '/api/playbook' && (!init || init.method !== 'POST')) {
        return { ok: true, json: async () => ({ ok: true, entries: savedEntries }) } as Response;
      }
      if (url === '/api/playbook' && init?.method === 'POST') {
        const body = JSON.parse(String(init.body || '{}')) as Record<string, unknown>;
        const entry = { id: 'pb_test_1', ...body };
        savedEntries.unshift(entry);
        return { ok: true, json: async () => ({ ok: true, entry, entries: [...savedEntries] }) } as Response;
      }
      return { ok: false, json: async () => ({ ok: false }) } as Response;
    }) as typeof fetch;

    const machine = createMachine<DotworkState, DotworkEvent, PipelineEngineDeps>({
      reducer: rootReducer,
      engines: [pipelineEngine],
      initialState,
      deps: { fetchPipeline: fakeFetch },
    });

    machine.dispatch({
      type: 'ui/appOpened',
      projectId: 'story:0',
      projects: [
        {
          id: 'story:0',
          title: "The Tree at Land's Edge",
          collectionTitle: 'Story',
          bookId: 'story',
          sceneIndex: 0,
          defaultLook: 'brushed',
          pipeline: { illustration: '/natural-motion/studies/ghibli-maple-tree.jpg', canvas: true },
        },
      ],
    });

    const book = makeHybridBook();
    machine.dispatch({
      type: 'catalog/bookLoaded',
      projectId: 'story:0',
      branchId: 'v1',
      book,
      sceneIndex: 0,
    });

    // 1. Stage switching Doodle -> Study -> Layers -> Canvas
    machine.dispatch({ type: 'ui/pipelineStageSelected', stage: 'layers' });
    assert.equal(machine.getState().pipeline.activeStage, 'layers');

    // 2. Backplates appear in entity list with renderMode: 'plane'
    const rows = listBookEntities(book, 0, machine.getState().stage.overridesByProject['story:0'], {});
    assert.equal(rows[0].id, 'sky');
    assert.equal(rows[0].renderMode, 'plane');
    assert.equal(rows[1].id, 'far_mountains');
    assert.equal(rows[2].id, 'maple_foliage');

    // 3. Adjusting depth updates backplate depth cleanly & supports undo
    machine.dispatch({ type: 'ui/layerDepthAdjusted', projectId: 'story:0', layerId: 'far_mountains', depth: 0.42 });
    const proj1 = projectBook(book, 0, machine.getState().stage.overridesByProject['story:0'], null);
    const mtn1 = proj1.backplates?.find((b) => b.id === 'far_mountains');
    assert.equal(mtn1?.depth, 0.42);
    // Original immutable pixel buffer is preserved by reference without cloning
    assert.equal(mtn1?.pixels, book.backplates?.[1].pixels);

    machine.dispatch({ type: 'ui/historyUndone' });
    const projUndo = projectBook(book, 0, machine.getState().stage.overridesByProject['story:0'], null);
    assert.equal(projUndo.backplates?.find((b) => b.id === 'far_mountains')?.depth, 0.30);

    // 4. Toggling Plane <-> Particles records per-layer mode override
    machine.dispatch({
      type: 'ui/layerRenderModeChanged',
      projectId: 'story:0',
      branchId: 'v1',
      layerId: 'far_mountains',
      mode: 'particles',
    });
    assert.equal(machine.getState().pipeline.layerModesByKey['story:0::v1']?.far_mountains, 'particles');

    // 5. Saving a layer to Studio Playbook persists & updates state
    machine.dispatch({
      type: 'ui/playbookLayerSaved',
      projectId: 'story:0',
      projectTitle: "The Tree at Land's Edge",
      layerId: 'maple_foliage',
      entry: {
        layerId: 'maple_foliage',
        layerLabel: 'Maple Foliage',
        role: 'foliage',
        renderMode: 'particles',
        depth: -0.11,
        note: 'Lush fluttering autumn canopy',
      },
    });
    await new Promise((r) => setTimeout(r, 30));
    assert.equal(machine.getState().pipeline.playbookEntries.length, 1);
    assert.equal(machine.getState().pipeline.playbookEntries[0].role, 'foliage');

    // 6. Designer speedScale slows down flows, effects, arrows, and backplate parallax/drift cleanly
    const richBook: BookDocument = {
      name: 'Windy Maple',
      backplates: [
        {
          id: 'sky',
          label: 'Sky',
          role: 'sky',
          pixels: new Uint8Array(16),
          width: 2,
          height: 2,
          depth: 0.52,
          size: 1.12,
          parallaxDuration: 15,
          drift: [0.004, -0.0004],
        },
      ],
      entities: {
        maple_foliage: {
          label: 'Maple Foliage',
          dots: 14000,
          forms: {
            living: {
              painting: { shape: 'ball', colours: ['#c83b28', '#f5c04a'] },
              flows: [{ kind: 'curl', far: 0.014, duration: 4.0, grain: 4.0 }],
              swing: { about: [0.2, 0.4], angle: 0.02, duration: 8.0 },
            },
          },
        },
      },
      scenes: [
        {
          name: 'layered_living',
          holds: {
            maple_foliage: {
              as: 'living',
              at: [0, 0],
              size: 1.08,
              depth: -0.11,
              effects: [{ move: [0.03, 0.007, 0], duration: 15.0, returns: true }],
            },
          },
        },
      ],
    };
    const translated = translateBackendPatch({
      speedScale: 0.5,
      holds: { maple_foliage: { speedScale: 0.5 } },
    });
    assert.ok(translated && translated.ops.length === 2);
    const slowOverrides = {
      ...machine.getState().stage.overridesByProject['story:0'],
      activeBranchId: 'v1',
      branches: {
        v1: {
          id: 'v1',
          label: 'v1',
          sourceImageUrl: null,
          baseKind: 'auto-image' as const,
          look: 'oil painting',
          knobs: { density: 1, fat: 1, soft: 1, glow: 1, vivid: 1, flow: 1 },
          history: [
            {
              id: 'slow-1',
              at: '',
              by: 'ai' as const,
              label: 'Slow down scene',
              ops: translated!.ops,
            },
          ],
          cursor: 1,
        },
      },
    };
    const slowed = projectBook(richBook, 0, slowOverrides, null);
    const skyBp = slowed.backplates?.find((b) => b.id === 'sky');
    assert.equal(skyBp?.parallaxDuration, 30);
    assert.deepEqual(skyBp?.drift, [0.002, -0.0002]);
    const foliageForm = (slowed.entities.maple_foliage as { forms: { living: { flows: Array<{ duration: number }>; swing: { duration: number } } } }).forms.living;
    // Both scene-wide 0.5 and per-entity 0.5 applied => 4x slower (duration 4.0 -> 16.0, swing 8.0 -> 32.0)
    assert.equal(foliageForm.flows[0].duration, 16);
    assert.equal(foliageForm.swing.duration, 32);
    const foliageHold = slowed.scenes[0].holds?.maple_foliage as { effects: Array<{ duration: number }> };
    assert.equal(foliageHold.effects[0].duration, 60);

    machine.dispose();
  });
});
