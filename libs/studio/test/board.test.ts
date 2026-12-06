// Tests for the board domain: wire normalizers, reducer, engine event wiring, and artwork module helpers.

import assert from 'node:assert/strict';
import { describe, it } from 'node:test';
import { createMachine } from '@fourthplaces/machine';
import { initialState, type DotworkState } from '../src/app/state.ts';
import type { DotworkEvent } from '../src/app/events.ts';
import { rootReducer } from '../src/app/reducer.ts';
import type { BoardCanvas, GalleryCard, BoardPrefs } from '../src/domains/board/state.ts';
import type { BoardContent } from '../src/domains/board/events.ts';
import {
  lookModuleFor,
  normalizeGallery,
  normalizeBoardContent,
  lookContent,
  readDials,
  readGraph,
  readActivity,
  readLogs,
  fallbackGraph,
  graphColumns,
  coerceDial,
  normalizeDialSpec,
  fileStem,
  guessKind,
  sizeFor,
  pageBounds,
  fitTransform,
  viewportTransform,
  clampBoardZoom,
  defaultsOf,
  emptyContent,
  type Insets,
} from '../src/domains/board/wire.ts';
import {
  dialSections,
  graphModel,
  activityRows,
  logRows,
  workspaceCards,
} from '../src/domains/board/view.ts';
import { boardEngine, type BoardEngineDeps, type BoardEventSource } from '../src/domains/board/engine.ts';
import { paramValues, wantedCanvases, type ArtworkModule } from '../src/domains/artwork/engine.ts';

// ── Helpers ──

function stamp<T extends { type: string }>(event: T) {
  return { ...event, id: 'test', at: new Date().toISOString() };
}

function makeMachine(deps?: Partial<BoardEngineDeps>) {
  return createMachine<DotworkState, DotworkEvent, BoardEngineDeps>({
    reducer: rootReducer,
    engines: [boardEngine],
    initialState,
    deps: { boardDebounceMs: 0, ...deps },
  });
}

const INSETS_ZERO: Insets = { left: 0, right: 0, top: 0, bottom: 0 };

// ── wire.ts ──

describe('lookModuleFor', () => {
  it('maps known look names to modules', () => {
    assert.equal(lookModuleFor('pop'), 'pop');
    assert.equal(lookModuleFor('specks'), 'specks-wgsl');
    assert.equal(lookModuleFor('tide'), 'tide-wgsl');
    assert.equal(lookModuleFor('screen'), 'screen-wgsl');
    assert.equal(lookModuleFor('poster'), 'poster');
  });

  it('recognises starter module IDs directly', () => {
    assert.equal(lookModuleFor('currents-wgsl'), 'currents-wgsl');
    assert.equal(lookModuleFor('riso-print'), 'riso-print');
    assert.equal(lookModuleFor('omono-icon-wgsl'), 'omono-icon-wgsl');
  });

  it('extracts look name from paths', () => {
    assert.equal(lookModuleFor('/looks/pop/look.json'), 'pop');
    assert.equal(lookModuleFor('examples/specks/'), 'specks-wgsl');
    assert.equal(lookModuleFor('C:\\art\\tide'), 'tide-wgsl');
  });

  it('returns null for unknown or empty', () => {
    assert.equal(lookModuleFor(null), null);
    assert.equal(lookModuleFor(undefined), null);
    assert.equal(lookModuleFor(''), null);
    assert.equal(lookModuleFor('no-such-look'), null);
  });
});

describe('normalizeGallery', () => {
  it('extracts cards from workspace.list result', () => {
    const result = {
      projects: [
        { id: 'a', path: '/a.dotwork-board', title: 'Board A', kind: 'board', tags: ['v1'] },
        { id: 'b', path: '/b', title: 'Look B', kind: 'look' },
      ],
    };
    const cards = normalizeGallery(result);
    assert.equal(cards.length, 2);
    assert.equal(cards[0].title, 'Board A');
    assert.equal(cards[0].kind, 'board');
    assert.deepEqual(cards[0].tags, ['v1']);
    assert.equal(cards[1].kind, 'look');
  });

  it('deduplicates by path', () => {
    const result = [
      { path: '/x', kind: 'look', title: 'X' },
      { path: '/x', kind: 'look', title: 'X dup' },
    ];
    assert.equal(normalizeGallery(result).length, 1);
  });

  it('skips items missing path or kind', () => {
    const result = [
      { path: '/ok', kind: 'look', title: 'OK' },
      { kind: 'look', title: 'No path' },
      { path: '/no-kind' },
    ];
    assert.equal(normalizeGallery(result).length, 1);
  });
});

describe('normalizeBoardContent', () => {
  it('builds canvases from render-project/v2', () => {
    const project = {
      canvases: [
        {
          id: 'c1',
          title: 'Pop One',
          position: [100, 200],
          size: [1080, 1080],
          document: { nodes: [{ id: 'main', module: 'pop' }] },
          page: 'p1',
        },
      ],
      pages: [{ id: 'p1', name: 'Main' }],
    };
    const content = normalizeBoardContent({ project });
    assert.equal(content.canvases.length, 1);
    assert.equal(content.canvases[0].title, 'Pop One');
    assert.equal(content.canvases[0].moduleId, 'pop');
    assert.equal(content.canvases[0].x, 100);
    assert.equal(content.canvases[0].y, 200);
    assert.equal(content.pages.length, 1);
    assert.equal(content.activePageId, 'p1');
  });

  it('merges live canvases from session over project canvases', () => {
    const project = {
      canvases: [{ id: 'c1', title: 'Old', position: [0, 0], size: [1080, 1080] }],
    };
    const canvases = [{ id: 'c1', title: 'Live Title', position: [50, 60], status: 'ready' }];
    const content = normalizeBoardContent({ project, canvases });
    assert.equal(content.canvases[0].title, 'Live Title');
    assert.equal(content.canvases[0].x, 50);
  });

  it('creates a default page when none exist', () => {
    const project = { canvases: [{ id: 'c1', title: 'A' }] };
    const content = normalizeBoardContent({ project });
    assert.equal(content.pages.length, 1);
    assert.equal(content.pages[0].name, 'Page 1');
  });

  it('extracts viewport from project', () => {
    const project = {
      canvases: [{ id: 'c1', title: 'A' }],
      viewport: { center: [500, 300], zoom: 0.5 },
    };
    const content = normalizeBoardContent({ project });
    assert.deepEqual(content.viewport, { cx: 500, cy: 300, zoom: 0.5 });
  });
});

describe('lookContent', () => {
  it('builds a one-canvas look view', () => {
    const look = { name: 'Pop', dials: [{ id: 'hue', type: 'number', default: 0.5 }], inputs: [] };
    const content = lookContent({ title: 'Pop', path: '/looks/pop', look, graph: null });
    assert.equal(content.canvases.length, 1);
    assert.equal(content.canvases[0].moduleId, 'pop');
    assert.equal(content.canvases[0].dials.length, 1);
    assert.equal(content.canvases[0].values.hue, 0.5);
  });

  it('builds a fallback graph from dials', () => {
    const look = {
      name: 'Pop',
      dials: [
        { id: 'a', type: 'number', default: 1, group: 'Color' },
        { id: 'b', type: 'number', default: 2, group: 'Shape' },
      ],
    };
    const content = lookContent({ title: 'Pop', path: '/looks/pop', look, graph: null });
    assert.ok(content.canvases[0].graph);
    assert.equal(content.canvases[0].graph!.source, 'fallback');
  });
});

describe('readDials', () => {
  it('reads dials.get response', () => {
    const raw = {
      dials: [{ id: 'x', type: 'number', default: 0 }],
      values: { x: 0.5 },
      locked: ['x'],
      driven: ['y'],
    };
    const result = readDials(raw);
    assert.ok(result);
    assert.equal(result.dials.length, 1);
    assert.equal(result.values.x, 0.5);
    assert.deepEqual(result.locked, ['x']);
    assert.deepEqual(result.driven, ['y']);
  });

  it('reads a plain array of dial specs', () => {
    const raw = [{ id: 'a', type: 'bool', default: true }];
    const result = readDials(raw);
    assert.ok(result);
    assert.equal(result.dials.length, 1);
    assert.equal(result.values.a, true);
  });
});

describe('coerceDial', () => {
  const num = normalizeDialSpec({ id: 'x', type: 'number', min: 0, max: 1, step: 0.1 })!;
  const color = normalizeDialSpec({ id: 'c', type: 'color' })!;
  const choice = normalizeDialSpec({ id: 'ch', type: 'choice', options: ['a', 'b'] })!;
  const bool = normalizeDialSpec({ id: 'b', type: 'bool' })!;

  it('clamps numbers to range', () => {
    assert.equal(coerceDial(num, 2), 1);
    assert.equal(coerceDial(num, -1), 0);
    assert.equal(coerceDial(num, 0.5), 0.5);
  });

  it('validates hex colors', () => {
    assert.equal(coerceDial(color, '#ff0000'), '#ff0000');
    assert.equal(coerceDial(color, 'not-hex'), null);
  });

  it('validates choice values', () => {
    assert.equal(coerceDial(choice, 'a'), 'a');
    assert.equal(coerceDial(choice, 'c'), null);
  });

  it('coerces booleans', () => {
    assert.equal(coerceDial(bool, true), true);
    assert.equal(coerceDial(bool, 'true'), true);
    assert.equal(coerceDial(bool, 'false'), false);
    assert.equal(coerceDial(bool, 42), null);
  });
});

describe('readGraph', () => {
  it('parses graph.get response', () => {
    const raw = {
      source: 'graph.json',
      nodes: [
        { id: 'n1', title: 'Input', dials: ['x', 'y'] },
        { id: 'n2', title: 'Output', dials: [] },
      ],
      wires: [{ from: 'n1', to: 'n2' }],
    };
    const graph = readGraph(raw);
    assert.ok(graph);
    assert.equal(graph.nodes.length, 2);
    assert.equal(graph.wires.length, 1);
    assert.equal(graph.source, 'graph.json');
  });
});

describe('fallbackGraph + graphColumns', () => {
  it('groups dials by group and adds a canvas node', () => {
    const dials = [
      normalizeDialSpec({ id: 'a', type: 'number', default: 0, group: 'Color' })!,
      normalizeDialSpec({ id: 'b', type: 'number', default: 0, group: 'Shape' })!,
    ];
    const graph = fallbackGraph(dials);
    assert.equal(graph.source, 'fallback');
    assert.equal(graph.nodes.length, 3); // Color, Shape, Canvas
    assert.equal(graph.wires.length, 2); // each group -> canvas
  });

  it('computes columns by wire depth', () => {
    const graph = {
      source: 'graph.json' as const,
      nodes: [
        { id: 'a', title: 'A', note: null, x: null, y: null, dialIds: [] },
        { id: 'b', title: 'B', note: null, x: null, y: null, dialIds: [] },
        { id: 'c', title: 'C', note: null, x: null, y: null, dialIds: [] },
      ],
      wires: [
        { from: 'a', to: 'b', label: null },
        { from: 'b', to: 'c', label: null },
      ],
    };
    const cols = graphColumns(graph);
    assert.equal(cols.length, 3);
    assert.deepEqual(cols[0], ['a']);
    assert.deepEqual(cols[1], ['b']);
    assert.deepEqual(cols[2], ['c']);
  });
});

describe('readActivity + readLogs', () => {
  it('reads activity entries', () => {
    const raw = {
      entries: [
        { id: '1', time: '12:00', canvas: 'c1', kind: 'dials', summary: 'Changed hue', who: 'designer' },
        { id: '2', kind: 'spawn', summary: 'New canvas', who: 'claude' },
      ],
    };
    const entries = readActivity(raw);
    assert.equal(entries.length, 2);
    assert.equal(entries[0].who, 'designer');
    assert.equal(entries[0].canRevert, true); // 'dials' is revertible
    assert.equal(entries[1].who, 'claude');
  });

  it('reads log lines', () => {
    const raw = [
      'Plain text line',
      { text: 'Info message', level: 'info', time: '12:00' },
      { text: 'Error message', level: 'error' },
    ];
    const lines = readLogs(raw);
    assert.equal(lines.length, 3);
    assert.equal(lines[0].text, 'Plain text line');
    assert.equal(lines[1].level, 'info');
    assert.equal(lines[2].level, 'error');
  });
});

describe('guessKind', () => {
  it('guesses board from .dotwork-board and .zip', () => {
    assert.equal(guessKind('/a/my.dotwork-board'), 'board');
    assert.equal(guessKind('/a/archive.zip'), 'board');
  });
  it('guesses dotwork from .dotwork and .dotwork.json', () => {
    assert.equal(guessKind('/a/bundle.dotwork'), 'dotwork');
    assert.equal(guessKind('/a/bundle.dotwork.json'), 'dotwork');
  });
  it('falls back to look for folders', () => {
    assert.equal(guessKind('/a/my-look'), 'look');
  });
});

describe('fileStem', () => {
  it('strips known extensions', () => {
    assert.equal(fileStem('/projects/my-board.dotwork-board'), 'my-board');
    assert.equal(fileStem('/projects/bundle.dotwork'), 'bundle');
  });
  it('handles trailing slashes', () => {
    assert.equal(fileStem('/looks/pop/'), 'pop');
  });
});

describe('sizeFor', () => {
  it('parses aspect ratios', () => {
    assert.deepEqual(sizeFor('1:1'), [1080, 1080]);
    assert.deepEqual(sizeFor('4:5'), [1080, 1350]);
  });
  it('parses A-series sizes', () => {
    const [w, h] = sizeFor('a4');
    assert.equal(w, 1080);
    assert.ok(h > 1500);
  });
  it('falls back to square', () => {
    assert.deepEqual(sizeFor(null), [1080, 1080]);
    assert.deepEqual(sizeFor('unknown'), [1080, 1080]);
  });
});

describe('pageBounds', () => {
  it('computes bounding box of canvases on a page', () => {
    const canvases = [
      { id: 'c1', page: 'p1', x: 0, y: 0, width: 100, height: 100 },
      { id: 'c2', page: 'p1', x: 200, y: 300, width: 50, height: 50 },
      { id: 'c3', page: 'p2', x: 999, y: 999, width: 1, height: 1 },
    ] as DotworkState['board']['canvases'];
    const b = pageBounds(canvases, 'p1');
    assert.ok(b);
    assert.equal(b.minX, 0);
    assert.equal(b.minY, 0);
    assert.equal(b.maxX, 250);
    assert.equal(b.maxY, 350);
  });

  it('returns null for empty page', () => {
    assert.equal(pageBounds([], 'p1'), null);
  });
});

describe('fitTransform + viewportTransform', () => {
  it('fits bounds into stage with padding', () => {
    const bounds = { minX: 0, minY: 0, maxX: 1000, maxY: 1000 };
    const size = { width: 1200, height: 1200 };
    const t = fitTransform(bounds, size, INSETS_ZERO);
    assert.ok(t.z > 0 && t.z <= 1);
  });

  it('clamps zoom within bounds', () => {
    assert.equal(clampBoardZoom(0.001), 0.02);
    assert.equal(clampBoardZoom(10), 4);
    assert.equal(clampBoardZoom(1), 1);
  });

  it('builds transform from viewport center+zoom', () => {
    const t = viewportTransform({ cx: 500, cy: 500, zoom: 1 }, { width: 1000, height: 1000 });
    assert.equal(t.x, 0); // 1000/2 - 500*1
    assert.equal(t.y, 0);
    assert.equal(t.z, 1);
  });
});

// ── view.ts ──

describe('workspaceCards', () => {
  it('maps gallery cards to view model', () => {
    const gallery: GalleryCard[] = [
      { id: '1', title: 'My Board', kind: 'board', path: '/a.dotwork-board', updatedAt: null, thumbnailPath: null, tags: ['demo'] },
    ];
    const cards = workspaceCards(gallery);
    assert.equal(cards.length, 1);
    assert.equal(cards[0].title, 'My Board');
    assert.equal(cards[0].kind, 'board');
  });
});

describe('dialSections', () => {
  it('groups dials by their group field', () => {
    const dials = [
      normalizeDialSpec({ id: 'a', type: 'number', default: 0, group: 'Color' })!,
      normalizeDialSpec({ id: 'b', type: 'number', default: 0, group: 'Shape' })!,
      normalizeDialSpec({ id: 'c', type: 'number', default: 0, group: 'Color' })!,
    ];
    const canvas: BoardCanvas = {
      id: 'c1',
      title: 'Test',
      page: 'p1',
      x: 0,
      y: 0,
      width: 1080,
      height: 1080,
      look: null,
      moduleId: null,
      output: null,
      url: null,
      status: 'ready',
      error: null,
      isNew: false,
      warnings: [],
      dials,
      values: { a: 0.5, b: 1, c: 0.3 },
      locked: [],
      driven: [],
      graph: null,
      logs: [],
      triggers: [],
      artwork: 'idle',
      artworkError: null,
    };
    const sections = dialSections(canvas);
    assert.ok(sections.length >= 2);
    const colorSection = sections.find((s) => s.title === 'Color');
    assert.ok(colorSection);
    assert.equal(colorSection!.controls.length, 2);
  });
});

// ── reducer ──

describe('board reducer', () => {
  function dispatch(state: DotworkState, event: DotworkEvent): DotworkState {
    const m = createMachine<DotworkState, DotworkEvent, object>({
      reducer: rootReducer,
      engines: [],
      initialState: state,
      deps: {},
    });
    m.dispatch(event);
    return m.getState();
  }

  function withBoardOpen(): DotworkState {
    const content: BoardContent = {
      pages: [{ id: 'p1', name: 'Main' }, { id: 'p2', name: 'Extra' }],
      activePageId: 'p1',
      canvases: [
        {
          id: 'c1', title: 'Pop', page: 'p1', x: 0, y: 0, width: 1080, height: 1080,
          look: 'pop', moduleId: 'pop', output: null, url: null,
          status: 'ready', error: null, isNew: false, warnings: [],
          dials: [{ id: 'hue', label: 'Hue', type: 'number', min: 0, max: 1, step: 0.01, options: [], sweet: [], group: null, help: null, hidden: false, default: 0.5 }],
          values: { hue: 0.5 }, locked: [], driven: [], graph: null, logs: [], triggers: [],
          artwork: 'idle', artworkError: null,
        },
      ],
      activity: [],
      viewport: null,
    };
    let s = dispatch(initialState, { type: 'ui/appOpened', projects: [], boardPath: '/test.dotwork-board' });
    s = dispatch(s, {
      type: 'board/opened',
      doc: { path: '/test.dotwork-board', kind: 'board', title: 'Test Board', rev: '1', live: true, summary: null, problems: [] },
      content,
      prefs: null,
    });
    return s;
  }

  it('opens to home by default', () => {
    const s = dispatch(initialState, { type: 'ui/appOpened', projects: [] });
    assert.equal(s.workspace.screen, 'home');
  });

  it('opens to board screen when boardPath is provided', () => {
    const s = dispatch(initialState, { type: 'ui/appOpened', projects: [], boardPath: '/test.dotwork-board' });
    assert.equal(s.workspace.screen, 'board');
  });

  it('sets gallery from board/serviceChecked', () => {
    const cards: GalleryCard[] = [
      { id: '1', title: 'B', kind: 'board', path: '/b', updatedAt: null, thumbnailPath: null, tags: [] },
    ];
    const s = dispatch(initialState, { type: 'board/serviceChecked', available: true, gallery: cards });
    assert.equal(s.board.service, 'ready');
    assert.equal(s.board.gallery.length, 1);
  });

  it('opens board with content and sets canvases', () => {
    const s = withBoardOpen();
    assert.ok(s.board.open);
    assert.equal(s.board.open!.title, 'Test Board');
    assert.equal(s.board.canvases.length, 1);
    assert.equal(s.board.canvases[0].id, 'c1');
    assert.equal(s.board.pages.length, 2);
  });

  it('selects canvas and stores selection', () => {
    let s = withBoardOpen();
    s = dispatch(s, { type: 'ui/boardCanvasSelected', canvasId: 'c1' });
    assert.equal(s.board.selectedCanvasId, 'c1');
  });

  it('changes dial value with coercion', () => {
    let s = withBoardOpen();
    s = dispatch(s, { type: 'ui/boardDialChanged', canvasId: 'c1', dialId: 'hue', value: 0.75 });
    assert.equal(s.board.canvases[0].values.hue, 0.75);
  });

  it('clamps dial value to spec range', () => {
    let s = withBoardOpen();
    s = dispatch(s, { type: 'ui/boardDialChanged', canvasId: 'c1', dialId: 'hue', value: 5 });
    assert.equal(s.board.canvases[0].values.hue, 1); // clamped to max
  });

  it('toggles between board and graph view', () => {
    let s = withBoardOpen();
    assert.equal(s.board.view, 'board');
    s = dispatch(s, { type: 'ui/boardViewToggled' });
    assert.equal(s.board.view, 'graph');
    s = dispatch(s, { type: 'ui/boardViewToggled' });
    assert.equal(s.board.view, 'board');
  });

  it('toggles drawer open/close', () => {
    let s = withBoardOpen();
    assert.equal(s.board.drawer.open, false);
    s = dispatch(s, { type: 'ui/boardDrawerToggled' });
    assert.equal(s.board.drawer.open, true);
    s = dispatch(s, { type: 'ui/boardDrawerToggled' });
    assert.equal(s.board.drawer.open, false);
  });

  it('selects drawer tab', () => {
    let s = withBoardOpen();
    s = dispatch(s, { type: 'ui/boardDrawerTabSelected', tab: 'log' });
    assert.equal(s.board.drawer.tab, 'log');
    assert.equal(s.board.drawer.open, true);
  });

  it('applies dials from server', () => {
    let s = withBoardOpen();
    s = dispatch(s, { type: 'board/dialsApplied', canvasId: 'c1', values: { hue: 0.9 } });
    assert.equal(s.board.canvases[0].values.hue, 0.9);
  });

  it('marks saving on save pressed and clears on saved', () => {
    let s = withBoardOpen();
    s = dispatch(s, { type: 'ui/boardDialChanged', canvasId: 'c1', dialId: 'hue', value: 0.8 });
    assert.equal(s.board.dirty, true);
    s = dispatch(s, { type: 'ui/boardSavePressed' });
    assert.equal(s.board.saving, true);
    s = dispatch(s, { type: 'board/saved', path: '/test.dotwork-board', rev: '2' });
    assert.equal(s.board.saving, false);
    assert.equal(s.board.dirty, false);
  });

  it('switches pages and stores per-page transform', () => {
    let s = withBoardOpen();
    const t1 = s.board.transform;
    s = dispatch(s, { type: 'ui/boardPageSelected', pageId: 'p2' });
    assert.equal(s.board.activePageId, 'p2');
    // Previous page's transform should be stored
    assert.ok(s.board.transforms.p1);
  });

  it('records drag pan', () => {
    let s = withBoardOpen();
    const t0 = s.board.transform;
    s = dispatch(s, { type: 'ui/boardDragPanned', dx: 10, dy: 20 });
    assert.equal(s.board.transform.x, t0.x + 10);
    assert.equal(s.board.transform.y, t0.y + 20);
  });

  it('artwork/canvasDrawn marks canvas as ready', () => {
    let s = withBoardOpen();
    s = dispatch(s, { type: 'artwork/canvasDrawn', canvasIds: ['c1'] });
    assert.equal(s.board.canvases[0].artwork, 'ready');
  });

  it('artwork/canvasFailed marks canvas as failed', () => {
    let s = withBoardOpen();
    s = dispatch(s, { type: 'artwork/canvasFailed', canvasIds: ['c1'], said: 'GPU error' });
    assert.equal(s.board.canvases[0].artwork, 'failed');
    assert.equal(s.board.canvases[0].artworkError, 'GPU error');
  });

  it('artwork/thumbnailCaptured stores thumbnail', () => {
    let s = withBoardOpen();
    s = dispatch(s, { type: 'artwork/thumbnailCaptured', canvasId: 'c1', url: 'data:image/png;base64,abc' });
    assert.equal(s.board.thumbnails.c1, 'data:image/png;base64,abc');
  });

  it('board/openFailed returns to home', () => {
    let s = dispatch(initialState, { type: 'ui/appOpened', projects: [], boardPath: '/bad.dotwork-board' });
    assert.equal(s.workspace.screen, 'board');
    s = dispatch(s, { type: 'board/openFailed', path: '/bad.dotwork-board', said: 'Not found' });
    assert.equal(s.workspace.screen, 'home');
    assert.ok(s.board.notice);
    assert.equal(s.board.notice!.kind, 'error');
  });

  it('board/callFailed sets notice', () => {
    let s = withBoardOpen();
    s = dispatch(s, { type: 'board/callFailed', command: 'dials.set', said: 'Server error' });
    assert.ok(s.board.notice);
    assert.equal(s.board.notice!.text, 'Server error');
  });

  it('ui/galleryCardOpened transitions to board screen', () => {
    const s = dispatch(initialState, { type: 'ui/galleryCardOpened', path: '/b', kind: 'board', title: 'B' });
    assert.equal(s.workspace.screen, 'board');
    assert.equal(s.board.opening?.path, '/b');
  });
});

// ── artwork engine helpers ──

describe('paramValues', () => {
  const mod: ArtworkModule = {
    moduleId: 'test',
    params: [
      { id: 'x', type: 'number' },
      { id: 'c', type: 'color' },
      { id: 'on', type: 'bool' },
      { id: 's', type: 'seed' },
    ],
    supportsCutout: false,
    slotTexts: {},
    studioDocJson: () => '{}',
  };

  it('coerces values to param kinds', () => {
    const result = paramValues(mod, { x: '3.5', c: '#ff0', on: 'true', s: 42 });
    assert.equal(result.x, 3.5);
    assert.equal(result.c, '#ff0');
    assert.equal(result.on, true);
    assert.equal(result.s, '42');
  });

  it('skips values not in params', () => {
    const result = paramValues(mod, { x: 1, unknown: 'nope' });
    assert.ok(!('unknown' in result));
    assert.equal(result.x, 1);
  });
});

describe('wantedCanvases', () => {
  function stateWith(view: 'board' | 'graph', canvases: DotworkState['board']['canvases']): DotworkState {
    return {
      ...initialState,
      workspace: { ...initialState.workspace, screen: 'board' },
      board: {
        ...initialState.board,
        open: { path: '/test', kind: 'board', title: 'T', rev: null, live: true, summary: null, problems: [] },
        view,
        activePageId: 'p1',
        selectedCanvasId: canvases[0]?.id ?? null,
        canvases,
      },
    };
  }

  it('returns page canvases with moduleId in board view', () => {
    const canvases = [
      { id: 'c1', page: 'p1', moduleId: 'specks-wgsl' },
      { id: 'c2', page: 'p1', moduleId: null },
      { id: 'c3', page: 'p2', moduleId: 'tide-wgsl' },
    ] as DotworkState['board']['canvases'];
    const wanted = wantedCanvases(stateWith('board', canvases));
    assert.equal(wanted.length, 1); // only c1 (p1 + has moduleId)
    assert.equal(wanted[0].id, 'c1');
  });

  it('returns only selected canvas in graph view', () => {
    const canvases = [
      { id: 'c1', page: 'p1', moduleId: 'specks-wgsl' },
      { id: 'c2', page: 'p1', moduleId: 'tide-wgsl' },
    ] as DotworkState['board']['canvases'];
    const wanted = wantedCanvases(stateWith('graph', canvases));
    assert.equal(wanted.length, 1);
    assert.equal(wanted[0].id, 'c1'); // selectedCanvasId is c1
  });

  it('returns empty when not on board screen', () => {
    const s = { ...initialState };
    assert.deepEqual(wantedCanvases(s), []);
  });
});

// ── board engine ──

describe('boardEngine', () => {
  it('probes gallery on appOpened', async () => {
    let called = false;
    const m = makeMachine({
      boardFetch: async (input: RequestInfo | URL) => {
        called = true;
        return new Response(JSON.stringify({ ok: false }), { status: 404 });
      },
    });
    m.dispatch({ type: 'ui/appOpened', projects: [] });
    await new Promise((r) => setTimeout(r, 50));
    assert.ok(called, 'boardFetch was called for gallery probe');
    assert.equal(m.getState().board.service, 'unavailable');
  });

  it('BoardEventSource interface accepts write-only test double', () => {
    // Verifies the setter-only interface works for test doubles without type errors.
    let storedHandler: ((e: { data: string }) => void) | null = null;
    const src: BoardEventSource = {
      set onmessage(h: ((e: { data: string }) => void) | null) { storedHandler = h; },
      set onerror(_h: ((e: unknown) => void) | null) { /* noop */ },
      close() {},
    };
    src.onmessage = (e) => { void e.data; };
    assert.ok(storedHandler, 'setter stored the handler');
    src.onmessage = null;
    assert.equal(storedHandler, null, 'setter stored null');
  });
});
