import assert from 'node:assert/strict';
import { describe, it } from 'node:test';
import { createStudioRuntime, type StudioRuntime } from '../src/studio/studioRuntime.ts';
import { particleInspectorAdapter } from '@dotwork/particle-host';
import { DEFAULT_STYLE_KNOBS, type BookDocument, type RenderedEntity } from '@dotwork/particle-host/protocol';
import { registerInspectorAdapter } from '../src/app/inspector.ts';
import type { DotworkState } from '../src/app/state.ts';

registerInspectorAdapter('dotwork/brushwork', particleInspectorAdapter, { isDefault: true });
import {
  selectActiveBranch,
  selectActiveScope,
  selectEntityRows,
  selectHighlightedBox,
  selectInspectorSections,
  selectProjectedBook,
  selectRenderStyle,
  selectSelectedBox,
} from '../src/app/selectors.ts';
import type { ProjectSummary } from '../src/domains/workspace/state.ts';

const SAMPLE_PROJECT: ProjectSummary = {
  id: 'yang-yin',
  title: 'Pure Yang & Yin',
  collectionTitle: 'Foundations',
  bookId: 'reflections',
  sceneIndex: 0,
  defaultLook: 'brushed',
  pipeline: { canvas: true, illustration: null, sketch: null },
};

const SAMPLE_BOOK: BookDocument = {
  name: 'Pure Yang & Yin',
  entities: {
    sky: { shape: 'field' },
    sun: { shape: 'orb' },
    halo: { shape: 'ring' },
    moon: { shape: 'orb' },
  },
  scenes: [
    {
      name: 'main',
      holds: {
        sky: { at: [0.5, 0.5], size: 1.0 },
        sun: { at: [0.3, 0.4], size: 0.25 },
        halo: { at: [0.3, 0.4], size: 0.3, on: 'sun' },
        moon: { at: [0.7, 0.6], size: 0.2 },
      },
    },
  ],
};

const SAMPLE_ENTITIES: RenderedEntity[] = [
  {
    id: 'sky',
    name: 'Sky',
    color: '#12151f',
    dots: 12000,
    indent: 0,
    bodyShape: null,
    at: [0.5, 0.5],
    size: 1.0,
    isBackdrop: true,
    normRect: { x: 0, y: 0, width: 1, height: 1 },
  },
  {
    id: 'sun',
    name: 'Sun',
    color: '#f5d796',
    dots: 8000,
    indent: 0,
    bodyShape: 'orb',
    at: [0.3, 0.4],
    size: 0.25,
    isBackdrop: false,
    normRect: { x: 0.2, y: 0.25, width: 0.2, height: 0.3 },
  },
  {
    id: 'moon',
    name: 'Moon',
    color: '#9db4d8',
    dots: 6000,
    indent: 0,
    bodyShape: 'orb',
    at: [0.7, 0.6],
    size: 0.2,
    isBackdrop: false,
    normRect: { x: 0.6, y: 0.5, width: 0.2, height: 0.2 },
  },
];

const SAMPLE_RECTS = Object.fromEntries(SAMPLE_ENTITIES.map((e) => [e.id, e.normRect]));

type ReplayStep = (rt: StudioRuntime) => void;

function makeTestMachine() {
  let seq = 0;
  const log: ReplayStep[] = [];
  const machine = createStudioRuntime({
    autoStartHostEffects: false,
    ids: () => `t-${++seq}`,
    nowIso: () => `2026-12-02T17:00:${String(seq).padStart(2, '0')}.000Z`,
  });
  const run = (step: ReplayStep) => {
    log.push(step);
    step(machine);
  };
  return { machine, log, run };
}

function replayLog(log: ReadonlyArray<ReplayStep>): DotworkState {
  let seq = 0;
  const replay = createStudioRuntime({
    autoStartHostEffects: false,
    ids: () => `t-${++seq}`,
    nowIso: () => `2026-12-02T17:00:${String(seq).padStart(2, '0')}.000Z`,
  });
  for (const step of log) {
    step(replay);
  }
  const final = replay.getState();
  replay.dispose();
  return final;
}

function loadBookIntoStage(
  rt: StudioRuntime,
  projectId: string,
  book: BookDocument,
  sceneIndex = 0,
) {
  const st = rt.getState();
  const project = st.workspace.projects.find((p) => p.id === projectId) ?? null;
  rt.contexts.stage.in.bookLoaded({
    projectId,
    openProjectId: st.workspace.openProjectId,
    project,
    branchId: null,
    book,
    sceneIndex,
  });
}

function openLoadedProject(run: (step: ReplayStep) => void) {
  run((rt) => rt.actions.appOpened({ projectId: 'yang-yin', projects: [SAMPLE_PROJECT] }));
  run((rt) => rt.actions.resizeCanvas({ size: { width: 1000, height: 500 } }));
  run((rt) => loadBookIntoStage(rt, 'yang-yin', SAMPLE_BOOK, 0));
  run((rt) =>
    rt.contexts.stage.in.stageLoaded({
      sceneIndex: 0,
      entities: SAMPLE_ENTITIES,
      rects: SAMPLE_RECTS,
      palette: [{ hex: '#f5d796', entities: ['sun'] }],
      dotCount: 26000,
    }),
  );
}

describe('Dotwork domains & reducers', () => {
  it('selects an entity cleanly from the left panel without hover clobbering selection', () => {
    const { machine, run } = makeTestMachine();
    openLoadedProject(run);

    // Hover Sun, click Sun, then hover Moon, then leave hover
    machine.contexts.selection.in.entityHovered({ entityId: 'sun' });
    machine.actions.selectEntity('sun');
    machine.contexts.selection.in.entityHovered({ entityId: 'moon' });

    const s = machine.getState();
    assert.equal(s.selection.entityId, 'sun');
    assert.equal(s.selection.hoveredEntityId, 'moon');

    const selBox = selectSelectedBox(s);
    const hoverBox = selectHighlightedBox(s);
    assert.equal(selBox?.entity.id, 'sun');
    assert.deepEqual(selBox?.box, { x: 200, y: 125, width: 200, height: 150 });
    assert.equal(hoverBox?.entity.id, 'moon');

    const scope = selectActiveScope(s);
    assert.equal(scope?.kind, 'selectedEntity');

    // Leaving hover keeps selection intact
    machine.contexts.selection.in.entityHovered({ entityId: null });
    assert.equal(machine.getState().selection.entityId, 'sun');
    assert.equal(selectHighlightedBox(machine.getState()), null);
  });

  it('hit-tests entities synchronously on canvas click and clears on empty backdrop click', () => {
    const { machine, run } = makeTestMachine();
    openLoadedProject(run);

    // Click inside Moon's pixel rect (x: 600..800, y: 250..350)
    machine.actions.clickCanvas({ point: { x: 700, y: 300 } });
    assert.equal(machine.getState().selection.entityId, 'moon');

    // Click bare sky (x: 50, y: 50) -> clears selection back to Whole Project
    machine.actions.clickCanvas({ point: { x: 50, y: 50 } });
    assert.equal(machine.getState().selection.entityId, null);
    assert.equal(selectActiveScope(machine.getState())?.kind, 'project');
  });

  it('unwinds strictly one layer per Escape press without cross-slice corruption', () => {
    const { machine, run } = makeTestMachine();
    openLoadedProject(run);

    // Stack up: selected + focused + draftPin + placingComment + modal
    machine.contexts.selection.in.entityFocusToggled({ entityId: 'sun', preserveSelection: false });
    machine.actions.toggleCommentMode();
    machine.actions.clickCanvas({ point: { x: 300, y: 200 } }); // creates draftPin while staying in placingComment
    assert.equal(machine.getState().canvas.placingComment, true);
    machine.contexts.studioShell.in.modalOpened({ modal: 'newProject' });

    // Esc 1: closes modal only
    machine.actions.escapePressed();
    assert.equal(machine.getState().modals.newProject, false);
    assert.equal(machine.getState().canvas.placingComment, true);
    assert.notEqual(machine.getState().selection.draftPin, null);

    // Esc 2: cancels placingComment only
    machine.actions.escapePressed();
    assert.equal(machine.getState().canvas.placingComment, false);
    assert.notEqual(machine.getState().selection.draftPin, null);

    // Esc 3: clears draftPin only
    machine.actions.escapePressed();
    assert.equal(machine.getState().selection.draftPin, null);
    assert.equal(machine.getState().selection.focusedEntityId, 'sun');

    // Esc 4: exits focusedEntityId only (keeps entityId selected)
    machine.actions.escapePressed();
    assert.equal(machine.getState().selection.focusedEntityId, null);
    assert.equal(machine.getState().selection.entityId, 'sun');

    // Esc 5: clears entityId
    machine.actions.escapePressed();
    assert.equal(machine.getState().selection.entityId, null);
  });

  it('stays in comment mode across placing and submitting multiple comments until explicitly exited', () => {
    const { machine, run } = makeTestMachine();
    openLoadedProject(run);

    machine.actions.toggleCommentMode();
    assert.equal(machine.getState().canvas.placingComment, true);

    // Drop & submit first comment
    machine.actions.clickCanvas({ point: { x: 300, y: 200 } });
    assert.equal(machine.getState().canvas.placingComment, true);
    assert.notEqual(machine.getState().selection.draftPin, null);

    machine.actions.submitPin({
      projectId: 'yang-yin',
      entityId: machine.getState().selection.draftPin?.entityId ?? null,
      text: 'Warm up the sun glow',
      isRule: false,
      x: 0.3,
      y: 0.25,
    });
    assert.equal(machine.getState().selection.draftPin, null);
    assert.equal(machine.getState().canvas.placingComment, true);

    // Immediately drop & submit a second comment without re-toggling comment mode
    machine.actions.clickCanvas({ point: { x: 700, y: 300 } });
    assert.equal(machine.getState().canvas.placingComment, true);
    assert.equal(machine.getState().selection.draftPin?.entityId, 'moon');

    machine.actions.submitPin({
      projectId: 'yang-yin',
      entityId: 'moon',
      text: 'Add subtle crater texture',
      isRule: false,
      x: 0.7,
      y: 0.375,
    });
    assert.equal(machine.getState().selection.draftPin, null);
    assert.equal(machine.getState().canvas.placingComment, true);
    assert.equal(machine.getState().notes.items.filter((n) => Boolean(n.pin)).length, 2);

    // Toggling comment mode off exits cleanly and dismisses any open draft pin
    machine.actions.clickCanvas({ point: { x: 300, y: 200 } });
    assert.notEqual(machine.getState().selection.draftPin, null);
    machine.actions.toggleCommentMode();
    assert.equal(machine.getState().canvas.placingComment, false);
    assert.equal(machine.getState().selection.draftPin, null);
  });

  it('projects focus isolation, visibility, and AI designer patches into a clean production BookDocument', () => {
    const { machine, run } = makeTestMachine();
    openLoadedProject(run);

    // Hide moon, apply AI designer color & transform patch to sun
    machine.actions.toggleEntityVisibility('moon');
    machine.actions.proposePatch({
      projectId: 'yang-yin',
      patch: {
        ops: [
          {
            op: 'update_hold',
            entityId: 'sun',
            hold: {
              at: [0.42, 0.38],
              size: 0.4,
              palette: ['#3b2406', '#9e6214', '#ffaa33', '#ffd580', '#fff7df'],
            },
          },
        ],
      },
    });

    const book1 = selectProjectedBook(machine.getState())!;
    assert.equal('moon' in (book1.scenes[0].holds ?? {}), false);
    assert.deepEqual(book1.scenes[0].holds?.sun?.at, [0.42, 0.38]);
    assert.equal(book1.scenes[0].holds?.sun?.size, 0.4);
    assert.equal(Array.isArray(book1.scenes[0].holds?.sun?.palette), true);
    assert.equal((book1.scenes[0].holds?.sun?.palette as string[])[2], '#ffaa33');
    // Base entity definition never polluted with palette
    assert.equal('palette' in book1.entities.sun, false);

    // Double-click focus on sun keeps sun + its child halo only in projected book,
    // while selectEntityRows STILL keeps all 4 layers (including hidden moon) so the user can un-hide!
    machine.contexts.selection.in.entityFocusToggled({ entityId: 'sun', preserveSelection: false });
    const book2 = selectProjectedBook(machine.getState())!;
    assert.deepEqual(Object.keys(book2.scenes[0].holds ?? {}).sort(), ['halo', 'sun']);

    // Simulate renderer reporting only the 2 focused entities -> hidden moon MUST remain in Left Rail!
    machine.contexts.stage.in.stageLoaded({
      sceneIndex: 0,
      entities: SAMPLE_ENTITIES.filter((e) => e.id === 'sun'),
      rects: { sun: SAMPLE_RECTS.sun },
      palette: [],
      dotCount: 8000,
    });
    const rows = selectEntityRows(machine.getState());
    assert.equal(rows.length, 4);
    assert.equal(rows.find((e) => e.id === 'moon')?.hidden, true);
  });

  it('tracks async pending calls, surfaces visible refusals, observes phaseChanged natively, and replays identically', async () => {
    const { machine, log, run } = makeTestMachine();
    openLoadedProject(run);

    run((rt) => rt.actions.selectEntity('sun'));
    run((rt) =>
      rt.actions.submitMessage({
        projectId: 'yang-yin',
        text: 'Make the sun warmer',
        isRule: false,
        entityId: 'sun',
        pinId: null,
        attachments: [],
      }),
    );

    const callId = machine.getState().designer.turn!.callId;
    assert.equal(machine.getState().designer.turn?.phase, 'drafting');
    assert.ok(callId in machine.getState().store.pending);

    run((rt) => rt.actions.failTurn({ callId, said: 'Designer backend unavailable.' }));
    assert.equal(machine.getState().designer.turn, null);
    assert.equal(callId in machine.getState().store.pending, false);
    assert.deepEqual(machine.getState().store.notice, {
      kind: 'error',
      text: 'Designer backend unavailable.',
    });

    // Rule 16: replaying the entire recorded log from initialState reproduces exact state
    const replayed = replayLog(log);
    assert.deepEqual(replayed, machine.getState());

    // Live executeTurn.phaseChanged updates turn.phase natively when a patch is proposed
    const seenPhases: Array<string | null> = [];
    const liveRt = createStudioRuntime({
      autoStartHostEffects: false,
      sessionTurn: async () => ({
        reply: 'Warmed sun.',
        patch: { setParams: { glow: 1.4 } },
      }),
      listener: (st) => {
        const ph = st.designer.turn?.phase ?? null;
        if (seenPhases[seenPhases.length - 1] !== ph) seenPhases.push(ph);
      },
    });
    liveRt.actions.appOpened({ projectId: 'yang-yin', projects: [SAMPLE_PROJECT] });
    liveRt.actions.submitMessage({
      projectId: 'yang-yin',
      text: 'Make the sun warmer',
      isRule: false,
      entityId: 'sun',
      pinId: null,
      attachments: [],
    });
    await new Promise((r) => setTimeout(r, 20));
    assert.ok(seenPhases.includes('drafting'));
    assert.ok(seenPhases.includes('refining'));
    assert.equal(liveRt.getState().designer.turn, null);
    liveRt.dispose();
  });

  it('supports Paperclip-style pan, cursor-centered zoom, step zoom, and reset', () => {
    const { machine, log, run } = makeTestMachine();
    openLoadedProject(run);
    run((rt) => rt.actions.resizeCanvas({ size: { width: 1000, height: 800 } }));

    // Two-finger pan shifts x/y without changing z
    run((rt) =>
      rt.actions.panCanvas({
        delta: { x: 40, y: -25 },
        mousePosition: { x: 500, y: 400 },
        metaKey: false,
        ctrlKey: false,
      }),
    );
    assert.deepEqual(machine.getState().canvas.transform, { x: -40, y: 25, z: 1 });

    // Ctrl+wheel zoom keeps cursor point stationary in stage coordinates
    run((rt) => rt.actions.resetZoom());
    assert.deepEqual(machine.getState().canvas.transform, { x: 0, y: 0, z: 1 });

    run((rt) =>
      rt.actions.panCanvas({
        delta: { x: 0, y: -50 },
        mousePosition: { x: 250, y: 200 },
        metaKey: false,
        ctrlKey: true,
      }),
    );
    const zoomed = machine.getState().canvas.transform;
    const expectedZ = Math.exp(0.5);
    assert.ok(Math.abs(zoomed.z - expectedZ) < 1e-9);
    // Point (250, 200) at z=1 stays stationary under the cursor after exponential zoom
    assert.ok(Math.abs(250 * zoomed.z + zoomed.x - 250) < 1e-6);
    assert.ok(Math.abs(200 * zoomed.z + zoomed.y - 200) < 1e-6);

    // Native WebKit trackpad pinch (`zoomFactor`) scales multiplicatively around cursor
    run((rt) => rt.actions.resetZoom());
    run((rt) =>
      rt.actions.panCanvas({
        delta: { x: 0, y: 0 },
        mousePosition: { x: 250, y: 200 },
        metaKey: false,
        ctrlKey: true,
        zoomFactor: 1.5,
      }),
    );
    const pinched = machine.getState().canvas.transform;
    assert.equal(pinched.z, 1.5);
    assert.equal(Math.round(pinched.x), -125);
    assert.equal(Math.round(pinched.y), -100);

    // Step zoom in/out & reset
    run((rt) => rt.actions.stepZoom('in'));
    assert.ok(machine.getState().canvas.transform.z > 1.5);
    run((rt) => rt.actions.stepZoom('out'));
    run((rt) => rt.actions.resetZoom());
    assert.deepEqual(machine.getState().canvas.transform, { x: 0, y: 0, z: 1 });

    // Replay check
    assert.deepEqual(replayLog(log), machine.getState());
  });

  it('toggles left/right panels independently on desktop and collapses cleanly on narrow viewports', () => {
    const { machine, run } = makeTestMachine();
    openLoadedProject(run);

    // Desktop: both start open, toggle independently
    assert.equal(machine.getState().workspace.leftPanelOpen, true);
    assert.equal(machine.getState().workspace.rightPanelOpen, true);

    machine.contexts.studioShell.in.panelToggled({ side: 'right' });
    assert.equal(machine.getState().workspace.leftPanelOpen, true);
    assert.equal(machine.getState().workspace.rightPanelOpen, false);

    machine.contexts.studioShell.in.panelsAllToggled();
    assert.equal(machine.getState().workspace.leftPanelOpen, false);
    assert.equal(machine.getState().workspace.rightPanelOpen, false);

    machine.contexts.studioShell.in.panelsAllToggled();
    assert.equal(machine.getState().workspace.leftPanelOpen, true);
    assert.equal(machine.getState().workspace.rightPanelOpen, true);

    // Framed inner stage shrinking below 900px inside a wide desktop viewport (>=900px)
    // must keep BOTH docked sidebars open simultaneously.
    machine.actions.resizeCanvas({
      size: { width: 728, height: 840 },
      viewportWidth: 1280,
    });
    assert.equal(machine.getState().workspace.leftPanelOpen, true);
    assert.equal(machine.getState().workspace.rightPanelOpen, true);
    machine.contexts.studioShell.in.panelToggled({ side: 'left' });
    assert.equal(machine.getState().workspace.leftPanelOpen, false);
    assert.equal(machine.getState().workspace.rightPanelOpen, true);
    machine.contexts.studioShell.in.panelToggled({ side: 'left' });
    assert.equal(machine.getState().workspace.leftPanelOpen, true);
    assert.equal(machine.getState().workspace.rightPanelOpen, true);

    // Splitscreen (560..899px): tucks Entities to corner icon, keeps Chat visible
    machine.actions.resizeCanvas({ size: { width: 720, height: 840 } });
    assert.equal(machine.getState().workspace.leftPanelOpen, false);
    assert.equal(machine.getState().workspace.rightPanelOpen, true);

    // On narrow viewport, opening one panel keeps the opposite closed so they never collide
    machine.contexts.studioShell.in.panelToggled({ side: 'left' });
    assert.equal(machine.getState().workspace.leftPanelOpen, true);
    assert.equal(machine.getState().workspace.rightPanelOpen, false);

    machine.contexts.studioShell.in.panelToggled({ side: 'right' });
    assert.equal(machine.getState().workspace.leftPanelOpen, false);
    assert.equal(machine.getState().workspace.rightPanelOpen, true);

    // Ultra-narrow (<560px) hides both panels
    machine.actions.resizeCanvas({ size: { width: 480, height: 840 } });
    assert.equal(machine.getState().workspace.leftPanelOpen, false);
    assert.equal(machine.getState().workspace.rightPanelOpen, false);
  });

  it('seeds sketch and multiple-choice illustration variations in chat and handles attachments', () => {
    const { machine } = makeTestMachine();
    machine.actions.appOpened({
      projectId: 'sketches:0',
      projects: [
        {
          id: 'sketches:0',
          title: 'Pure Yang & Yin',
          collectionTitle: 'Living Sketchbook',
          bookId: 'sketches',
          sceneIndex: 0,
          defaultLook: 'brushed',
          pipeline: {
            sketch: '/references/pipeline/sketches/09-pure-yang-and-pure-yin-earth.png',
            illustration: '/references/pipeline/illustrations/earth-in-the-meeting.jpg',
            illustrations: [
              { label: 'v1 · Ghibli Gouache', url: '/references/pipeline/illustrations/earth-in-the-meeting.jpg' },
              { label: 'v2 · Watercolor & Gold Leaf', url: '/references/pipeline/illustrations/earth-in-the-meeting-v2.jpg' },
            ],
            canvas: true,
          },
        },
      ],
    });

    const seed = machine.getState().notes.items.find((n) => n.id === 'seed-sketches:0');
    assert.ok(seed);
    assert.equal(seed.attachments?.[0]?.url, '/references/pipeline/sketches/09-pure-yang-and-pure-yin-earth.png');
    assert.equal(seed.replies[0]?.choices?.length, 2);
    assert.equal(seed.replies[0]?.selectedChoiceId, null);

    // User picks variation B in chat -> switches active branch to v2 with its illustration URL
    machine.actions.pickVariation({
      noteId: seed.id,
      replyId: seed.replies[0].id,
      choiceId: 'v2',
      choiceLabel: 'Watercolor & Gold Leaf',
      choiceUrl: '/references/pipeline/illustrations/earth-in-the-meeting-v2.jpg',
    });
    const updated = machine.getState().notes.items.find((n) => n.id === 'seed-sketches:0');
    assert.equal(updated?.replies[0]?.selectedChoiceId, 'v2');
    assert.equal(machine.getState().stage.overridesByProject['sketches:0']?.activeBranchId, 'v2');
    assert.equal(
      machine.getState().stage.overridesByProject['sketches:0']?.branches?.v2?.sourceImageUrl,
      '/references/pipeline/illustrations/earth-in-the-meeting-v2.jpg',
    );

    // User attaches and removes a file in chat composer
    machine.contexts.notes.in.attachmentAdded({
      id: 'att-1',
      name: 'note.png',
      url: 'data:image/png;base64,AA==',
      kind: 'image',
    });
    assert.equal(machine.getState().notes.attachments.length, 1);
    const attId = machine.getState().notes.attachments[0].id;
    machine.contexts.notes.in.attachmentRemoved({ attachmentId: attId });
    assert.equal(machine.getState().notes.attachments.length, 0);
  });

  it('supports arbitrary-depth nesting via both hold.children and hold.on', () => {
    const { machine } = makeTestMachine();
    const nestedBook: BookDocument = {
      name: 'Nested Study',
      entities: {
        sky: { forms: { main: { painting: { shape: 'field', colours: ['#0b0d14', '#22304a'] } } } },
        planet: { forms: { main: { painting: { shape: 'sphere', colours: ['#1c5d99', '#6fb7ff'] } } } },
        continents: { forms: { main: { painting: { shape: 'field', colours: ['#1b6e3a', '#8ee072'] } } } },
        clouds: { forms: { main: { painting: { shape: 'field', colours: ['#dff2ff', '#ffffff'] } } } },
        aurora: { forms: { main: { painting: { shape: 'ring', colours: ['#68d4a2', '#e0fff2'] } } } },
      },
      scenes: [
        {
          name: 'Nested Study',
          holds: {
            sky: { as: 'main', at: [0, 0], size: 1 },
            planet: {
              as: 'main',
              at: [0, 0],
              size: 0.5,
              children: {
                continents: {
                  as: 'main',
                  at: [0, 0],
                  size: 0.9,
                  children: {
                    clouds: { as: 'main', at: [0.05, -0.05], size: 0.8 },
                  },
                },
              },
            },
            aurora: { as: 'main', on: 'planet', at: [0, -0.2], size: 0.3 },
          },
        },
      ],
    };

    machine.actions.appOpened({ projectId: 'nested', projects: [{ ...SAMPLE_PROJECT, id: 'nested' }] });
    loadBookIntoStage(machine, 'nested', nestedBook, 0);

    const rows = selectEntityRows(machine.getState());
    assert.deepEqual(
      rows.map((r) => ({ id: r.id, indent: r.indent, parentId: r.parentId, hasChildren: r.hasChildren })),
      [
        { id: 'sky', indent: 0, parentId: null, hasChildren: false },
        { id: 'planet', indent: 0, parentId: null, hasChildren: true },
        { id: 'continents', indent: 1, parentId: 'planet', hasChildren: true },
        { id: 'clouds', indent: 2, parentId: 'continents', hasChildren: false },
        { id: 'aurora', indent: 1, parentId: 'planet', hasChildren: false },
      ],
    );

    // Designer patch updates a deeply nested child cleanly
    machine.actions.proposePatch({
      projectId: 'nested',
      patch: { ops: [{ op: 'update_hold', entityId: 'clouds', hold: { size: 0.95 } }] },
    });
    const projected1 = selectProjectedBook(machine.getState())!;
    assert.equal(projected1.scenes[0].holds?.planet?.children?.continents?.children?.clouds?.size, 0.95);

    // Focusing parent keeps its entire nested subtree (both children and on-attached)
    machine.contexts.selection.in.entityFocusToggled({ entityId: 'planet', preserveSelection: false });
    const projectedFocused = selectProjectedBook(machine.getState())!;
    assert.deepEqual(Object.keys(projectedFocused.scenes[0].holds ?? {}).sort(), ['aurora', 'planet']);
    assert.ok(projectedFocused.scenes[0].holds?.planet?.children?.continents?.children?.clouds);

    // Hiding a parent hides its subtree from the projected book while keeping all rows in Entities list
    machine.contexts.selection.in.entityFocusExited();
    machine.actions.toggleEntityVisibility('planet');
    const projectedHidden = selectProjectedBook(machine.getState())!;
    assert.deepEqual(Object.keys(projectedHidden.scenes[0].holds ?? {}), ['sky']);
    assert.equal(selectEntityRows(machine.getState()).length, 5);

    // Deleting an entity removes it (and any attached children), clears selection, and updates Entities list
    machine.actions.selectEntity('planet');
    machine.actions.deleteEntity('planet');
    assert.equal(machine.getState().selection.entityId, null);
    assert.deepEqual(
      selectEntityRows(machine.getState()).map((r) => r.id),
      ['sky'],
    );
  });

  it('keeps independent saved edits per variation branch (A/B/C) and supports op-log undo, redo, and scrubbing', () => {
    const { machine, log, run } = makeTestMachine();
    openLoadedProject(run);

    // Switch to variation A (v1) and apply two edits
    run((rt) =>
      rt.actions.pickVariation({
        noteId: 'seed-yang-yin',
        replyId: 'r1',
        choiceId: 'v1',
        choiceLabel: 'Ghibli Gouache',
        choiceUrl: '/references/pipeline/illustrations/earth-in-the-meeting.jpg',
      }),
    );
    run((rt) =>
      rt.actions.proposePatch({
        projectId: 'yang-yin',
        patch: { summary: 'Smaller Sun', ops: [{ op: 'update_hold', entityId: 'sun', hold: { size: 0.22 } }] },
      }),
    );
    run((rt) => rt.actions.deleteEntity('moon'));

    const ovA = machine.getState().stage.overridesByProject['yang-yin'];
    assert.equal(ovA.activeBranchId, 'v1');
    assert.equal(ovA.branches?.v1?.history.length, 2);
    assert.equal(ovA.branches?.v1?.cursor, 2);
    assert.equal('moon' in (selectProjectedBook(machine.getState())!.scenes[0].holds ?? {}), false);

    // Undo step 2 (delete moon) -> moon returns, sun stays 0.22
    run((rt) => rt.actions.undo());
    assert.equal(machine.getState().stage.overridesByProject['yang-yin'].branches?.v1?.cursor, 1);
    const afterUndo1 = selectProjectedBook(machine.getState())!;
    assert.equal('moon' in (afterUndo1.scenes[0].holds ?? {}), true);
    assert.equal(afterUndo1.scenes[0].holds?.sun?.size, 0.22);

    // Scrub back to 0 (Original) -> sun returns to original size (0.25)
    run((rt) => rt.actions.scrubHistory(0));
    assert.equal(selectProjectedBook(machine.getState())!.scenes[0].holds?.sun?.size, 0.25);

    // Redo to step 1, then switch to variation B (v2)
    run((rt) => rt.actions.redo());
    assert.equal(selectProjectedBook(machine.getState())!.scenes[0].holds?.sun?.size, 0.22);

    run((rt) =>
      rt.actions.pickVariation({
        noteId: 'seed-yang-yin',
        replyId: 'r1',
        choiceId: 'v2',
        choiceLabel: 'Watercolor',
        choiceUrl: '/references/pipeline/illustrations/earth-in-the-meeting-v2.jpg',
      }),
    );
    // Variation B starts clean with its own independent history
    assert.equal(machine.getState().stage.overridesByProject['yang-yin'].branches?.v2?.history.length, 0);
    assert.equal(selectProjectedBook(machine.getState())!.scenes[0].holds?.sun?.size, 0.25);

    // Edit variation B independently
    run((rt) =>
      rt.actions.proposePatch({
        projectId: 'yang-yin',
        patch: { summary: 'Bigger Sun', look: 'sumi-e', ops: [{ op: 'update_hold', entityId: 'sun', hold: { size: 0.6 } }] },
      }),
    );
    assert.equal(selectProjectedBook(machine.getState())!.scenes[0].holds?.sun?.size, 0.6);

    // Switch back to variation A -> A still remembers its exact cursor (1 -> sun.size = 0.22)!
    run((rt) =>
      rt.actions.pickVariation({
        noteId: 'seed-yang-yin',
        replyId: 'r1',
        choiceId: 'v1',
      }),
    );
    assert.equal(selectProjectedBook(machine.getState())!.scenes[0].holds?.sun?.size, 0.22);

    // Full log replay reproduces identical multi-branch state
    assert.deepEqual(replayLog(log), machine.getState());
  });

  it('drives schema-based Design inspector controls through the op-log with gesture coalescing and undo', () => {
    const { machine, log, run } = makeTestMachine();
    run((rt) => rt.actions.appOpened({ projectId: 'yang-yin', projects: [SAMPLE_PROJECT] }));
    run((rt) => loadBookIntoStage(rt, 'yang-yin', SAMPLE_BOOK, 0));

    // Switch to Design tab
    run((rt) => rt.contexts.studioShell.in.rightTabSelected({ tab: 'design' }));
    assert.equal(machine.getState().workspace.rightPanelTab, 'design');

    // No entity selected -> scene inspector sections
    const sceneSections = selectInspectorSections(machine.getState());
    assert.ok(sceneSections.some((s) => s.id === 'scene-look'));
    assert.ok(sceneSections.some((s) => s.id === 'scene-brush'));

    // Continuous slider drag with shared coalesceKey collapses into ONE undoable history entry
    run((rt) =>
      rt.actions.changeInspectorControl({
        targetId: null,
        controlId: 'style.glow',
        value: 0.4,
        coalesceKey: 'scene:style.glow:1',
      }),
    );
    run((rt) =>
      rt.actions.changeInspectorControl({
        targetId: null,
        controlId: 'style.glow',
        value: 1.2,
        coalesceKey: 'scene:style.glow:1',
      }),
    );
    const branch1 = machine.getState().stage.overridesByProject['yang-yin'].branches?.crafted;
    assert.equal(branch1?.history.length, 1);
    assert.equal(selectRenderStyle(machine.getState()).overrides?.glow, 1.2);

    // Select 'sun' -> inspector switches dynamically to entity controls (dots, brush, color, placement)
    run((rt) => rt.actions.selectEntity('sun'));
    const entitySections = selectInspectorSections(machine.getState());
    assert.ok(entitySections.some((s) => s.id === 'entity-particles'));

    // Increase sun dot count -> recorded in op-log and reflected in projected book
    run((rt) =>
      rt.actions.changeInspectorControl({
        targetId: 'sun',
        controlId: 'entity.dots',
        value: 8000,
      }),
    );
    assert.equal(selectProjectedBook(machine.getState())?.scenes[0].holds?.sun?.dots, 8000);
    assert.equal(
      machine.getState().stage.overridesByProject['yang-yin'].branches?.crafted?.history.length,
      2,
    );

    // Undo removes the dot-count op cleanly while preserving glow
    run((rt) => rt.actions.undo());
    assert.equal(selectProjectedBook(machine.getState())?.scenes[0].holds?.sun?.dots, undefined);
    assert.equal(selectRenderStyle(machine.getState()).overrides?.glow, 1.2);

    // Second undo restores original glow
    run((rt) => rt.actions.undo());
    assert.equal(selectRenderStyle(machine.getState()).overrides?.glow, undefined);

    assert.deepEqual(replayLog(log), machine.getState());
  });

  it('clones States as real scenes and isolates child form, placement, and visibility edits per State', () => {
    const { machine, log, run } = makeTestMachine();
    const storybook: BookDocument = {
      name: 'Storybook',
      entities: {
        her: {
          label: 'Her',
          forms: {
            gliding: { body: { shape: 'ball', r: 0.2 }, palette: ['#fff'] },
            skimming: { body: { shape: 'ball', r: 0.25 }, palette: ['#eef'] },
          },
        },
        boat: {
          label: 'Boat',
          forms: { main: { body: { shape: 'ball', r: 0.3 }, palette: ['#89a'] } },
        },
      },
      scenes: [
        {
          name: 'Scene 1',
          holds: {
            her: { of: 'her', as: 'gliding', at: [0, 0], size: 1 },
            boat: { of: 'boat', as: 'main', at: [0.2, 0.3], size: 1 },
          },
        },
      ],
    };
    run((rt) => rt.actions.appOpened({ projectId: 'yang-yin', projects: [SAMPLE_PROJECT] }));
    run((rt) => loadBookIntoStage(rt, 'yang-yin', storybook, 0));

    // 1. Add a cloned State ("State 2") from Scene 1
    run((rt) => rt.actions.saveVariant('State 2'));
    assert.equal(machine.getState().stage.sceneIndex, 1);
    const afterAdd = selectProjectedBook(machine.getState())!;
    assert.equal(afterAdd.scenes.length, 2);
    assert.equal(afterAdd.scenes[1].name, 'State 2');
    assert.equal((afterAdd.scenes[1] as { custom?: boolean }).custom, true);
    assert.equal(afterAdd.scenes[1].holds?.her?.as, 'gliding');

    // 2. Edit child `her` form -> `skimming` AND hide `boat` ONLY inside State 2
    run((rt) => rt.actions.selectEntity('her'));
    run((rt) =>
      rt.actions.changeInspectorControl({
        targetId: 'her',
        controlId: 'entity.form',
        value: 'skimming',
      }),
    );
    run((rt) => rt.actions.toggleEntityVisibility('boat'));

    const afterState2Edits = selectProjectedBook(machine.getState())!;
    // State 2 has Her skimming and Boat hidden
    assert.equal(afterState2Edits.scenes[1].holds?.her?.as, 'skimming');
    assert.equal(afterState2Edits.scenes[1].holds?.boat, undefined);
    // Scene 1 MUST remain completely untouched (Her gliding, Boat still present!)
    assert.equal(afterState2Edits.scenes[0].holds?.her?.as, 'gliding');
    assert.ok(afterState2Edits.scenes[0].holds?.boat);

    // 3. Rename State 2 cleanly and verify Escape closes designPopover before deselecting entity
    const customId = (afterState2Edits.scenes[1] as { id?: string }).id!;
    assert.ok(customId);
    run((rt) => rt.actions.renameVariant(customId, 'Skimming Dawn'));
    assert.equal(selectProjectedBook(machine.getState())!.scenes[1].name, 'Skimming Dawn');

    run((rt) => rt.contexts.studioShell.in.designPopoverToggled({ popover: 'explore' }));
    assert.equal(machine.getState().workspace.designPopover, 'explore');
    assert.equal(machine.getState().selection.entityId, 'her');
    // First Escape closes popover while keeping `her` selected!
    run((rt) => rt.actions.escapePressed());
    assert.equal(machine.getState().workspace.designPopover, null);
    assert.equal(machine.getState().selection.entityId, 'her');
    // Second Escape clears entity selection!
    run((rt) => rt.actions.escapePressed());
    assert.equal(machine.getState().selection.entityId, null);

    // 4. Remove State 2 -> back to 1 scene; Undo brings State 2 back with its edits intact!
    run((rt) => rt.actions.removeVariant(customId));
    assert.equal(selectProjectedBook(machine.getState())!.scenes.length, 1);
    assert.equal(machine.getState().stage.sceneIndex, 0);

    run((rt) => rt.actions.undo());
    const afterUndo = selectProjectedBook(machine.getState())!;
    assert.equal(afterUndo.scenes.length, 2);
    assert.equal(afterUndo.scenes[1].name, 'Skimming Dawn');
    assert.equal(afterUndo.scenes[1].holds?.her?.as, 'skimming');
    assert.equal(afterUndo.scenes[0].holds?.her?.as, 'gliding');

    assert.deepEqual(replayLog(log), machine.getState());
  });

  it('persists per-entity transition overrides through op-log, cascades to children, and undoes cleanly', () => {
    const { machine, log, run } = makeTestMachine();
    const treeBook: BookDocument = {
      name: 'Tree Book',
      entities: {
        trunk: { label: 'Maple Trunk', forms: { main: { body: { shape: 'ball', r: 0.2 }, palette: ['#864'] } } },
        branch: { label: 'Maple Left', forms: { main: { body: { shape: 'ball', r: 0.15 }, palette: ['#c44'] } } },
      },
      scenes: [
        {
          name: 'Scene 1',
          holds: {
            trunk: {
              at: [0, 0],
              size: 0.6,
              children: { branch: { at: [-0.2, -0.1], size: 0.5 } },
            },
          },
        },
        { name: 'Scene 2', holds: {} },
      ],
    };

    run((rt) => rt.actions.appOpened({ projectId: 'tree', projects: [{ ...SAMPLE_PROJECT, id: 'tree' }] }));
    run((rt) => loadBookIntoStage(rt, 'tree', treeBook, 0));
    run((rt) =>
      rt.contexts.stage.in.inspectorUpdated({
        sections: [
          { id: 'particle-transition', title: 'Transition', scope: 'scene', role: 'transition', summary: 'Starry Wind · 4.8s', controls: [] },
        ],
      }),
    );

    // Initially child `branch` inherits Canvas (`Inherit · Starry Wind`)
    run((rt) => rt.actions.selectEntity('branch'));
    let branchTrans = selectInspectorSections(machine.getState()).find((s) => s.role === 'transition');
    assert.equal(branchTrans?.summary, 'Inherit · Starry Wind');

    // Override parent `trunk` to Custom (defaults to Fade in Place)
    run((rt) => rt.actions.selectEntity('trunk'));
    run((rt) =>
      rt.actions.changeInspectorControl({
        targetId: 'trunk',
        controlId: 'entity.transition.mode',
        value: 'custom',
      }),
    );
    const trunkTrans = selectInspectorSections(machine.getState()).find((s) => s.role === 'transition');
    assert.equal(trunkTrans?.summary, 'Fade in Place');

    // Selecting child `branch` now automatically inherits from `Maple Trunk`!
    run((rt) => rt.actions.selectEntity('branch'));
    branchTrans = selectInspectorSections(machine.getState()).find((s) => s.role === 'transition');
    assert.equal(branchTrans?.summary, 'Inherit · Maple Trunk');

    // Preview action does NOT create an op-log entry
    const histBeforePreview = machine.getState().stage.overridesByProject.tree?.branches?.crafted?.history.length;
    run((rt) =>
      rt.actions.changeInspectorControl({
        targetId: 'trunk',
        controlId: 'entity.transition.previewIn',
        value: true,
      }),
    );
    assert.equal(
      machine.getState().stage.overridesByProject.tree?.branches?.crafted?.history.length,
      histBeforePreview,
    );

    // Undo reverts `trunk` back to Inherit, and child `branch` immediately reverts to `Inherit · Starry Wind`
    run((rt) => rt.actions.undo());
    branchTrans = selectInspectorSections(machine.getState()).find((s) => s.role === 'transition');
    assert.equal(branchTrans?.summary, 'Inherit · Starry Wind');

    assert.deepEqual(replayLog(log), machine.getState());
  });

  it('auto-centers and zooms out all Paperclip frames on initial load and file switch without yanking on later edits', () => {
    const htmlProject: ProjectSummary = {
      id: 'studio-ui',
      title: 'Dotwork Studio UI',
      collectionTitle: 'Studio',
      bookId: 'studio-ui',
      sceneIndex: 0,
      defaultLook: 'brushed',
      targetId: 'html',
      surfaceKind: 'dom',
      pcPath: 'studio-showcase.pc',
      pipeline: { canvas: true, illustration: null, sketch: null },
    };
    const machine = createStudioRuntime({
      autoStartHostEffects: false,
      seed: { projects: [htmlProject], openProjectId: null },
    });
    machine.actions.openProject('studio-ui');

    // Wide multi-artboard file (4540 x 2160) arrives BEFORE canvasResized
    const wideRects = {
      'frame:0': { x: 60, y: 40, width: 1200, height: 800 },
      'frame:1': { x: 1400, y: 40, width: 3200, height: 2160 },
    };
    machine.actions.captureRects(wideRects);
    // Even before resize, it already zoomed out below 0.2 to fit all frames!
    assert.ok(machine.getState().canvas.transform.z < 0.2);
    assert.ok(machine.getState().canvas.transform.z >= 0.05);

    // First real viewport measurement re-fits cleanly to exact screen dimensions (1440 x 900)
    machine.actions.resizeCanvas({
      size: { width: 1440, height: 900 },
      viewportWidth: 1440,
    });
    const fitted = machine.getState().canvas.transform;
    assert.equal(machine.getState().canvas.pendingFit, null);
    assert.ok(fitted.z < 0.2 && fitted.z > 0.1, `expected wide showcase zoom ~0.169, got ${fitted.z}`);
    // Verify union left/right edges sit comfortably between equal left (304) and right (1440-304=1136) sidebars!
    const leftScreen = 60 * fitted.z + fitted.x;
    const rightScreen = 4600 * fitted.z + fitted.x;
    assert.ok(leftScreen >= 304, `left edge ${leftScreen} should clear left sidebar`);
    assert.ok(rightScreen <= 1136, `right edge ${rightScreen} should clear right sidebar`);

    // User pans manually; subsequent live edit rects must NOT yank the camera back
    machine.actions.panCanvas({
      delta: { x: 50, y: 30 },
      mousePosition: { x: 700, y: 450 },
      metaKey: false,
      ctrlKey: false,
    });
    const panned = { ...machine.getState().canvas.transform };
    machine.actions.captureRects(wideRects);
    assert.deepEqual(machine.getState().canvas.transform, panned);

    // Switching to a smaller file re-arms auto-fit and centers it equidistantly at 720 (midpoint of 1440)!
    machine.actions.requestAutoFit({ kind: 'all' });
    machine.actions.captureRects({ 'frame:0': { x: 40, y: 40, width: 320, height: 220 } });
    const smallFit = machine.getState().canvas.transform;
    assert.equal(smallFit.z, 1);
    assert.equal(machine.getState().canvas.pendingFit, null);
    const smallCenterX = (40 + 160) * smallFit.z + smallFit.x;
    assert.ok(Math.abs(smallCenterX - 720) <= 2, `expected centered around 720, got ${smallCenterX}`);
  });

  it('defaults left & right sidebars to equal width and clamps panelResized dynamically', () => {
    const { machine, run } = makeTestMachine();
    openLoadedProject(run);
    machine.actions.resizeCanvas({
      size: { width: 1440, height: 900 },
      viewportWidth: 1440,
    });

    assert.equal(machine.getState().workspace.leftPanelWidth, 280);
    assert.equal(machine.getState().workspace.rightPanelWidth, 280);

    // Resize left wider & right narrower
    machine.contexts.studioShell.in.panelResized({ side: 'left', width: 360 });
    machine.contexts.studioShell.in.panelResized({ side: 'right', width: 240 });
    assert.equal(machine.getState().workspace.leftPanelWidth, 360);
    assert.equal(machine.getState().workspace.rightPanelWidth, 240);

    // Lower & upper clamps
    machine.contexts.studioShell.in.panelResized({ side: 'left', width: 80 });
    assert.equal(machine.getState().workspace.leftPanelWidth, 220);
    machine.contexts.studioShell.in.panelResized({ side: 'right', width: 900 });
    assert.equal(machine.getState().workspace.rightPanelWidth, 480);

    // Centering a box uses live resized widths: leftInset = 220+24=244, rightInset = 480+24=504 -> midpoint = 590
    machine.actions.centerBox({ x: 0, y: 0, width: 200, height: 100 }, true);
    const tf = machine.getState().canvas.transform;
    const screenCenterX = 100 * tf.z + tf.x;
    assert.ok(Math.abs(screenCenterX - 590) <= 2, `expected centered at 590, got ${screenCenterX}`);
  });

  it('clears entity-scoped inspector sections and inspected node state on empty-stage deselect while keeping scene sections', () => {
    const { machine } = makeTestMachine();
    machine.actions.appOpened({
      projectId: 'html-proj',
      projects: [
        {
          ...SAMPLE_PROJECT,
          id: 'html-proj',
          targetId: 'html',
          surfaceKind: 'dom',
        },
      ],
    });

    machine.actions.selectEntity('r1', {
      ref: {
        targetId: 'html',
        surfaceId: 'main',
        mountPath: [],
        runtimeId: 'r1',
        virtId: 'r1',
        sourceId: 'r1',
      },
    });
    machine.contexts.stage.in.inspectorUpdated({
      sections: [
        {
          id: 'html-computed',
          title: 'Computed (div)',
          scope: 'entity',
          role: 'dials',
          targetId: 'r1',
          controls: [{ kind: 'text', id: 'computed:display', label: 'display', value: 'flex' }],
        },
        {
          id: 'scene-transition',
          title: 'Transition',
          scope: 'scene',
          role: 'transition',
          summary: 'Fade',
          controls: [],
        },
      ],
    });
    machine.contexts.stage.in.computedSynced({
      byNodeId: {
        r1: {
          nodeId: 'r1',
          sourceId: 'r1',
          kind: 'element',
          properties: { display: 'flex' },
          activeVariants: [],
          resolvedTokens: {},
        },
      },
      selectionRev: 1,
    });

    assert.equal(machine.getState().selection.entityId, 'r1');
    assert.ok(selectInspectorSections(machine.getState()).some((s) => s.id === 'html-computed'));

    // Clicking empty stage background selects null entity & null ref
    machine.actions.selectEntity(null, { ref: null, mode: 'replace' });
    const after = machine.getState();
    assert.equal(after.selection.entityId, null);
    assert.deepEqual(after.selection.entityIds, []);
    assert.equal(after.selection.selectedRef, null);
    assert.equal(after.stage.pcInspectedNode, null);
    assert.deepEqual(after.stage.computedByVirtId, {});
    const remainingIds = selectInspectorSections(after).map((s) => s.id);
    assert.deepEqual(remainingIds, ['scene-transition']);
  });

  it('clamps canvas panning dynamically to screen content bounds and expands as screens are added', () => {
    const mobileProject: ProjectSummary = {
      id: 'mobile-screens',
      title: 'Mobile Studio',
      collectionTitle: 'Mobile',
      bookId: 'mobile-screens',
      sceneIndex: 0,
      defaultLook: 'brushed',
      targetId: 'swiftui',
      surfaceKind: 'dom',
      pcPath: 'ios.pc',
      pipeline: { canvas: true, illustration: null, sketch: null },
    };
    const machine = createStudioRuntime({
      autoStartHostEffects: false,
      seed: { projects: [mobileProject], openProjectId: null },
    });
    machine.actions.openProject('mobile-screens');
    machine.actions.resizeCanvas({ size: { width: 1200, height: 800 } });
    machine.actions.captureRects({
      'frame:0': { x: 0, y: 0, width: 393, height: 852 },
      'frame:1': { x: 440, y: 0, width: 393, height: 852 },
    });

    // Try panning far off-screen to the right and bottom — must clamp so content stays visible!
    machine.actions.panCanvas({
      delta: { x: 50000, y: 50000 },
      mousePosition: { x: 600, y: 400 },
      metaKey: false,
      ctrlKey: false,
    });
    const clampedTwoScreens = machine.getState().canvas.transform;
    assert.ok(
      clampedTwoScreens.x > -2000,
      `pan x should clamp near two-screen bounds, got ${clampedTwoScreens.x}`,
    );
    assert.ok(
      clampedTwoScreens.y > -2000,
      `pan y should clamp near two-screen bounds, got ${clampedTwoScreens.y}`,
    );

    // Adding a third screen further right automatically expands the pannable boundary!
    machine.actions.captureRects({
      'frame:0': { x: 0, y: 0, width: 393, height: 852 },
      'frame:1': { x: 440, y: 0, width: 393, height: 852 },
      'frame:2': { x: 2000, y: 0, width: 393, height: 852 },
    });
    machine.actions.panCanvas({
      delta: { x: 50000, y: 0 },
      mousePosition: { x: 600, y: 400 },
      metaKey: false,
      ctrlKey: false,
    });
    const clampedThreeScreens = machine.getState().canvas.transform;
    assert.ok(
      clampedThreeScreens.x < clampedTwoScreens.x - 800,
      `adding a screen at x=2000 must expand left pan limit (${clampedThreeScreens.x} < ${clampedTwoScreens.x})`,
    );

    // Pixel-level zoom reaches 256x (25600%) cleanly via step zoom and clamps at MAX_ZOOM
    for (let i = 0; i < 20; i++) {
      machine.actions.stepZoom('in');
    }
    assert.equal(machine.getState().canvas.transform.z, 256);
  });

  it('never moves VariationBranch.cursor on session-backed .pc docs even when sessionCanUndo/sessionCanRedo are false', () => {
    const machine = createStudioRuntime({
      autoStartHostEffects: false,
    });
    machine.actions.appOpened({
      projectId: 'p-sess',
      projects: [
        {
          id: 'p-sess',
          title: 'Session Undo Guard',
          collectionTitle: 'Test',
          bookId: null,
          sceneIndex: 0,
          defaultLook: 'brushed',
          engine: 'particle',
          pipeline: { canvas: true, illustration: null, sketch: null },
        },
      ],
    });
    loadBookIntoStage(machine, 'p-sess', SAMPLE_BOOK, 0);
    // Create a local branch entry before switching into a session-routed `.pc` doc.
    machine.actions.toggleEntityVisibility('sky');
    const cursorBefore = machine.getState().stage.overridesByProject['p-sess']?.branches?.crafted?.cursor;
    assert.equal(cursorBefore, 1);

    // Activate `.pc` session routing: Stage C purges stale local `VariationBranch.history` immediately
    // and blocks any future shadow branch mutations on `.pc`-backed session documents!
    machine.contexts.stage.in.holdTransformRouteSynced({
      route: { projectId: 'p-sess', path: 'brushwork.pc' },
    });
    assert.equal(
      machine.getState().stage.overridesByProject['p-sess']?.branches,
      undefined,
      'attaching a .pc session route must purge stale VariationBranch map completely',
    );
    assert.equal(selectActiveBranch(machine.getState()).history.length, 0);
    assert.equal(selectActiveBranch(machine.getState()).cursor, 0);
    machine.actions.undo();
    machine.actions.redo();
    // Unhandled/fallback edits and late `hydrateStore` MUST NOT resurrect VariationBranch.history on `.pc` sessions
    machine.actions.toggleEntityVisibility('missing-id');
    machine.actions.deleteEntity('missing-id');
    machine.actions.adjustLayerDepth('p-sess', 'missing-id', 0.2);
    machine.actions.proposePatch({
      projectId: 'p-sess',
      patch: { summary: 'Shadow AI edit', ops: [{ op: 'remove_entity', entityId: 'sky' }] },
    });
    machine.actions.hydrateStore({
      customProjects: [],
      overridesByProject: {
        'p-sess': {
          look: 'brushed',
          knobs: { ...DEFAULT_STYLE_KNOBS },
          hiddenEntityIds: ['sky'],
          entityTints: {},
          entityTransforms: {},
          designerPatches: [],
          canvasSource: 'crafted',
          autoImageUrl: null,
          autoImageLabel: null,
          activeBranchId: 'crafted',
          branches: {
            crafted: {
              id: 'crafted',
              label: 'Crafted',
              sourceImageUrl: null,
              baseKind: 'crafted',
              look: 'brushed',
              knobs: { ...DEFAULT_STYLE_KNOBS },
              history: [{ id: 'stale-1', at: '2026-01-01T00:00:00Z', by: 'user', label: 'Stale', ops: [{ op: 'remove_entity', entityId: 'sky' }] }],
              cursor: 1,
            },
          },
        },
      },
    });
    const ovAfter = machine.getState().stage.overridesByProject['p-sess'];
    assert.equal(ovAfter?.branches, undefined, '.pc session must never accumulate or hydrate VariationBranch state');
    assert.equal(selectActiveBranch(machine.getState()).history.length, 0);
    assert.equal(selectActiveBranch(machine.getState()).cursor, 0);
    assert.deepEqual(ovAfter?.hiddenEntityIds ?? [], []);
  });

  it('purges stale branch history, tints, transforms, designerPatches, and non-default knobs on loadPcPages and blocks catalogEngine auto-image branch hijacking across pickVariation and project switches', () => {
    const secondProject: ProjectSummary = {
      ...SAMPLE_PROJECT,
      id: 'p-sess-2',
      title: 'Second Session Project',
    };
    const loadedBooks: Array<{ projectId: string; branchId?: string; baseKind?: string; sourceImageUrl?: string | null }> = [];
    const machine = createStudioRuntime({
      autoStartHostEffects: false,
      seed: {
        projects: [SAMPLE_PROJECT, secondProject],
        openProjectId: SAMPLE_PROJECT.id,
      },
      loadBook: async (proj, branch) => {
        loadedBooks.push({
          projectId: proj.id,
          branchId: branch?.id,
          baseKind: branch?.baseKind,
          sourceImageUrl: branch?.sourceImageUrl,
        });
        return { book: SAMPLE_BOOK, sceneIndex: 0 };
      },
    });
    loadBookIntoStage(machine, SAMPLE_PROJECT.id, SAMPLE_BOOK, 0);

    // Hydrate stale history + tints + transforms + designerPatches + non-default look/knobs BEFORE `.pc` activates!
    machine.actions.hydrateStore({
      customProjects: [],
      overridesByProject: {
        [SAMPLE_PROJECT.id]: {
          look: 'impasto',
          knobs: { ...DEFAULT_STYLE_KNOBS, vivid: 1.9, fat: 1.8 },
          hiddenEntityIds: ['sun'],
          entityTints: { sun: '#ff0000' },
          entityTransforms: { sun: { at: [0.9, 0.9], size: 2.0 } },
          designerPatches: [{ id: 'dp-1', summary: 'Legacy AI', ops: [{ op: 'remove_entity', entityId: 'moon' }] }],
          canvasSource: 'auto',
          autoImageUrl: '/stale-auto.png',
          autoImageLabel: 'Stale Auto',
          activeBranchId: 'crafted',
          branches: {
            crafted: {
              id: 'crafted',
              label: 'Crafted',
              sourceImageUrl: '/stale-auto.png',
              baseKind: 'auto-image',
              look: 'impasto',
              knobs: { ...DEFAULT_STYLE_KNOBS, vivid: 1.9, fat: 1.8 },
              styleOverrides: { grain: 0.99 },
              history: [
                {
                  id: 'stale-hide',
                  at: '2026-01-01T00:00:00Z',
                  by: 'user',
                  label: 'Hide Sun',
                  ops: [{ op: 'remove_entity', entityId: 'sun' }],
                },
              ],
              cursor: 1,
            },
          },
        },
        [secondProject.id]: {
          look: 'watercolor',
          knobs: { ...DEFAULT_STYLE_KNOBS, vivid: 1.7 },
          hiddenEntityIds: ['moon'],
          entityTints: { moon: '#00ff00' },
          entityTransforms: { moon: { at: [0.1, 0.1], size: 0.5 } },
          designerPatches: [{ id: 'dp-2', summary: 'Legacy AI 2', ops: [{ op: 'remove_entity', entityId: 'sky' }] }],
          canvasSource: 'auto',
          autoImageUrl: '/stale-2.png',
          autoImageLabel: 'Stale 2',
          activeBranchId: 'v1',
          branches: {
            v1: {
              id: 'v1',
              label: 'V1',
              sourceImageUrl: '/stale-2.png',
              baseKind: 'auto-image',
              look: 'watercolor',
              knobs: { ...DEFAULT_STYLE_KNOBS, vivid: 1.7 },
              history: [
                {
                  id: 'stale-2',
                  at: '2026-01-01T00:00:00Z',
                  by: 'user',
                  label: 'Stale 2',
                  ops: [{ op: 'remove_entity', entityId: 'moon' }],
                },
              ],
              cursor: 1,
            },
          },
        },
      },
    });

    // Before `.pc` activation, standalone non-session projection still sees the hydrated state:
    assert.equal(selectRenderStyle(machine.getState()).knobs.vivid, 1.9);
    assert.equal(selectProjectedBook(machine.getState())?.scenes[0]?.holds?.sun, undefined);
    loadedBooks.length = 0;

    // First `.pc` activation arrives strictly via `loadPcPages`!
    machine.actions.loadPcPages(
      [{ id: 'voyage', path: 'voyage.pc', target: 'dotwork/brushwork', label: 'Voyage', active: true }],
      null,
    );

    const afterPages = machine.getState();
    assert.equal(afterPages.session.activePcPath, 'voyage.pc');
    // Verify reducer purged EVERY override field (tints, transforms, designerPatches, branches, canvasSource)!
    const purgedOv = afterPages.stage.overridesByProject[SAMPLE_PROJECT.id];
    assert.deepEqual(purgedOv?.hiddenEntityIds ?? [], []);
    assert.deepEqual(purgedOv?.entityTints ?? {}, {});
    assert.deepEqual(purgedOv?.entityTransforms ?? {}, {});
    assert.deepEqual(purgedOv?.designerPatches ?? [], []);
    assert.equal(purgedOv?.branches, undefined);
    assert.equal(purgedOv?.activeBranchId, 'crafted');
    assert.equal(purgedOv?.canvasSource, 'crafted');
    // Both `selectProjectedBook`, `selectRenderStyle`, and `selectActiveBranch` are clean crafted `.pc`!
    const projected = selectProjectedBook(afterPages);
    assert.ok(projected?.scenes[0]?.holds?.sun, 'selectProjectedBook must never replay stale branch removal on a .pc session');
    const style = selectRenderStyle(afterPages);
    assert.equal(style.look, 'brushed');
    assert.deepEqual(style.knobs, DEFAULT_STYLE_KNOBS);
    assert.equal(style.overrides, undefined);
    const activeBranch = selectActiveBranch(afterPages);
    assert.equal(activeBranch.id, 'crafted');
    assert.equal(activeBranch.baseKind, 'crafted');
    assert.equal(activeBranch.sourceImageUrl, null);

    // `pickVariation` on a `.pc` session MUST NOT create/select an auto-image branch or trigger analyzeImage!
    machine.actions.pickVariation({
      noteId: 'n1',
      replyId: 'r1',
      choiceId: 'study-a',
      choiceLabel: 'Study A',
      choiceUrl: '/study-a.png',
    });
    const afterPick = machine.getState();
    const branchAfterPick = selectActiveBranch(afterPick);
    assert.equal(branchAfterPick.id, 'crafted', 'variationPicked must not switch activeBranchId on a .pc session');
    assert.equal(branchAfterPick.baseKind, 'crafted', 'variationPicked must not switch baseKind to auto-image on a .pc session');
    assert.equal(branchAfterPick.sourceImageUrl, null);
    assert.equal(
      loadedBooks.filter((b) => b.baseKind === 'auto-image' || b.branchId === 'study-a').length,
      0,
      'catalogEngine must never reload an auto-image or study branch for variationPicked on a .pc session',
    );
    assert.deepEqual(selectRenderStyle(afterPick).knobs, DEFAULT_STYLE_KNOBS);

    // Switching projects while a `.pc` session is active purges EVERY hydrated field on the opened project too!
    machine.actions.openProject(secondProject.id);
    const afterSwitch = machine.getState();
    const secondOv = afterSwitch.stage.overridesByProject[secondProject.id];
    assert.deepEqual(secondOv?.entityTints ?? {}, {});
    assert.deepEqual(secondOv?.entityTransforms ?? {}, {});
    assert.deepEqual(secondOv?.designerPatches ?? [], []);
    assert.equal(secondOv?.branches, undefined);
    assert.equal(selectActiveBranch(afterSwitch).baseKind, 'crafted');
    assert.deepEqual(selectRenderStyle(afterSwitch).knobs, DEFAULT_STYLE_KNOBS);
  });
});
