import { describe, it } from 'node:test';
import assert from 'node:assert/strict';
import { createMachine } from '../src/app/machineTypes.ts';
import {
  buildHtmlPinAnchor,
  readThreadAnchorTarget,
  resolveHtmlPinWorldPosition,
} from '../src/session/roomAnchors.ts';
import { selectVisiblePins } from '../src/app/selectors.ts';
import { initialState, type DotworkState } from '../src/app/state.ts';
import type { DotworkEvent } from '../src/app/events.ts';
import { rootReducer } from '../src/app/reducer.ts';
import type { PcGraphInterface } from '../src/session/types.ts';

const MOCK_IFACE: PcGraphInterface = {
  entry: 'studio-showcase.pc',
  target: 'html',
  tokens: [],
  components: [
    {
      name: 'LeftSidebarCanvas',
      file: 'studio-showcase.pc',
      isPublic: true,
      rootTag: 'div',
      rootSourceId: 'comp-left',
      props: [],
      variants: [],
      slots: [],
    },
    {
      name: 'HomeGalleryCanvas',
      file: 'studio-showcase.pc',
      isPublic: true,
      rootTag: 'div',
      rootSourceId: 'comp-home',
      props: [],
      variants: [],
      slots: [],
    },
  ],
};

describe('Room HTML pin anchoring & thread projection', () => {
  it('glues HTML pins to artboards across drags and marks deleted anchors orphaned', () => {
    const initialRects = {
      'frame:0': { x: 32, y: 32, width: 276, height: 245 },
      'frame:1': { x: 32, y: 400, width: 580, height: 320 },
    };

    const anchor = buildHtmlPinAnchor({
      worldX: 322,
      worldY: 560,
      entityId: null,
      rects: initialRects,
      pcInterface: MOCK_IFACE,
    });
    assert.equal(anchor.component, 'HomeGalleryCanvas');
    assert.equal(anchor.file, 'studio-showcase.pc');
    assert.deepEqual(anchor.localUv, [0.5, 0.5]);

    const movedRects = {
      'frame:0': { x: 32, y: 32, width: 276, height: 245 },
      'frame:1': { x: 232, y: 500, width: 580, height: 320 },
    };
    const moved = resolveHtmlPinWorldPosition({
      anchor,
      rects: movedRects,
      pcInterface: MOCK_IFACE,
    });
    assert.equal(moved.worldX, 522);
    assert.equal(moved.worldY, 660);
    assert.equal(moved.orphaned, false);

    const orphaned = resolveHtmlPinWorldPosition({
      anchor: { ...anchor, orphaned: true },
      rects: movedRects,
      pcInterface: MOCK_IFACE,
    });
    assert.equal(orphaned.worldX, 322);
    assert.equal(orphaned.worldY, 560);
    assert.equal(orphaned.orphaned, true);
  });

  it('projects Room threads + messages live and never auto-resolves pins on reply', () => {
    const m = createMachine<DotworkState, DotworkEvent>({
      reducer: rootReducer,
      engines: [],
      initialState,
      deps: {},
    });

    m.dispatch({
      type: 'notes/roomSynced',
      projectId: 'studio-ui',
      threads: [
        {
          id: 'pin-1',
          anchor: {
            surface: 'html',
            file: 'studio-showcase.pc',
            component: 'HomeGalleryCanvas',
            localUv: [0.5, 0.5],
            worldFallback: [322, 560],
            orphaned: false,
          },
          status: 'open',
          version: 1,
          createdBy: { id: 'human:craig', kind: 'human', name: 'Craig' },
          createdAtMs: 1000,
          updatedAtMs: 1000,
          activeClaim: {
            holder: 'mcp:antigravity',
            leaseId: 'lease-1',
            leaseToken: 3,
            expiresAtMs: 9999999999999,
          },
        },
      ],
      messages: [
        {
          id: 'm-1',
          threadId: 'pin-1',
          actor: { id: 'human:craig', kind: 'human', name: 'Craig' },
          text: 'Make this header tighter',
          atMs: 1000,
        },
        {
          id: 'm-2',
          threadId: 'pin-1',
          actor: { id: 'mcp:antigravity', kind: 'agent', name: 'Antigravity' },
          text: 'Tightened gap to spaceMd — how does this feel?',
          atMs: 2000,
        },
      ],
    });

    const pin = m.getState().notes.items.find((n) => n.id === 'pin-1');
    assert.ok(pin);
    assert.equal(pin.resolved, false);
    assert.equal(pin.activeClaim?.holder, 'mcp:antigravity');
    assert.equal(pin.replies.length, 1);
    assert.ok(pin.replies[0]?.text.includes('Antigravity'));

    m.dispatch({
      type: 'designer/turnFinished',
      callId: 'c-1',
      noteId: 'pin-1',
      reply: {
        id: 'r-2',
        author: 'designer',
        text: 'Clarifying question?',
        at: '2026-12-06T00:00:00.000Z',
      },
    });
    assert.equal(m.getState().notes.items.find((n) => n.id === 'pin-1')?.resolved, false);

    m.dispatch({
      type: 'ui/pinResolved',
      threadId: 'pin-1',
      resolved: true,
    });
    assert.equal(m.getState().notes.items.find((n) => n.id === 'pin-1')?.resolved, true);
  });

  it('reconciles optimistic Chat messages with Room main thread in both orderings without duplicates', () => {
    const m = createMachine<DotworkState, DotworkEvent>({
      reducer: rootReducer,
      engines: [],
      initialState,
      deps: {},
    });

    const promptText = 'Shift the scene to warm Golden Dawn washes';
    const replyText = 'Shifted the scene to Golden Dawn and verified the live render.';
    const steps = [{ step: 1, action: 'project_write_pc', label: 'project write pc', ok: true }];

    // Ordering A: ui/messageSubmitted -> notes/roomSynced -> designer/turnFinished -> repeated notes/roomSynced
    m.dispatch({
      type: 'ui/messageSubmitted',
      projectId: 'watercolor-1',
      text: promptText,
      isRule: false,
      entityId: null,
      pinId: null,
      attachments: [],
    });
    assert.equal(m.getState().notes.items.length, 1);
    const local1Id = m.getState().notes.items[0]!.id;

    const mainThread = {
      id: 'main',
      anchor: null,
      status: 'open' as const,
      version: 2,
      createdBy: { id: 'human:designer', kind: 'human' as const, name: 'Designer' },
      createdAtMs: 1000,
      updatedAtMs: 2000,
    };
    const roomMsgs = [
      {
        id: 'msg-100',
        threadId: 'main',
        actor: { id: 'human:designer', kind: 'human' as const, name: 'Designer' },
        text: promptText,
        atMs: 1000,
      },
      {
        id: 'msg-101',
        threadId: 'main',
        actor: { id: 'agent:chat', kind: 'agent' as const, name: 'Chat Designer' },
        text: replyText,
        atMs: 2000,
      },
    ];

    m.dispatch({
      type: 'notes/roomSynced',
      projectId: 'watercolor-1',
      threads: [mainThread],
      messages: roomMsgs,
    });

    assert.equal(m.getState().notes.items.length, 1, 'local optimistic note must merge into Room item');
    assert.equal(m.getState().notes.items[0]?.id, 'msg-100');
    assert.equal(m.getState().notes.items[0]?.clientNoteId, local1Id);
    assert.equal(m.getState().notes.items[0]?.replies.length, 1);

    m.dispatch({
      type: 'designer/turnFinished',
      callId: 'c-1',
      noteId: local1Id,
      reply: {
        id: 'reply-c-1',
        author: 'designer',
        text: replyText,
        at: '2026-12-08T18:00:02.500Z',
        agentSteps: steps,
      },
    });
    assert.equal(m.getState().notes.items.length, 1);
    assert.equal(m.getState().notes.items[0]?.replies.length, 1, 'turnFinished must enrich existing Room reply, not duplicate it');
    assert.deepEqual(m.getState().notes.items[0]?.replies[0]?.agentSteps, steps);

    // Subsequent roomSynced must preserve agentSteps and never re-duplicate
    m.dispatch({
      type: 'notes/roomSynced',
      projectId: 'watercolor-1',
      threads: [mainThread],
      messages: roomMsgs,
    });
    assert.equal(m.getState().notes.items.length, 1);
    assert.equal(m.getState().notes.items[0]?.replies.length, 1);
    assert.deepEqual(m.getState().notes.items[0]?.replies[0]?.agentSteps, steps);

    // Ordering B: ui/messageSubmitted -> designer/turnFinished -> notes/roomSynced
    const prompt2 = 'Push the wetness slightly higher';
    const reply2 = 'Increased wetness to 0.84.';
    m.dispatch({
      type: 'ui/messageSubmitted',
      projectId: 'watercolor-1',
      text: prompt2,
      isRule: false,
      entityId: null,
      pinId: null,
      attachments: [],
    });
    const local2Id = m.getState().notes.items[1]!.id;
    m.dispatch({
      type: 'designer/turnFinished',
      callId: 'c-2',
      noteId: local2Id,
      reply: {
        id: 'reply-c-2',
        author: 'designer',
        text: reply2,
        at: '2026-12-08T18:01:02.000Z',
        agentSteps: steps,
      },
    });
    m.dispatch({
      type: 'notes/roomSynced',
      projectId: 'watercolor-1',
      threads: [mainThread],
      messages: [
        ...roomMsgs,
        {
          id: 'msg-102',
          threadId: 'main',
          actor: { id: 'human:designer', kind: 'human' as const, name: 'Designer' },
          text: prompt2,
          atMs: 3000,
        },
        {
          id: 'msg-103',
          threadId: 'main',
          actor: { id: 'agent:chat', kind: 'agent' as const, name: 'Chat Designer' },
          text: reply2,
          atMs: 4000,
        },
      ],
    });
    assert.equal(m.getState().notes.items.length, 2);
    assert.equal(m.getState().notes.items[1]?.id, 'msg-102');
    assert.equal(m.getState().notes.items[1]?.replies.length, 1);
    assert.deepEqual(m.getState().notes.items[1]?.replies[0]?.agentSteps, steps);

    // Ordering C (threads-before-messages race):
    // ui/messageSubmitted -> roomSynced (user msg only) -> turnFinished -> roomSynced (still user msg only) -> roomSynced (with agent msg)
    const prompt3 = 'Add subtle warm rim glow';
    const reply3 = 'Added a warm rim glow and verified the render.';
    m.dispatch({
      type: 'ui/messageSubmitted',
      projectId: 'watercolor-1',
      text: prompt3,
      isRule: false,
      entityId: null,
      pinId: null,
      attachments: [],
    });
    const local3Id = m.getState().notes.items[2]!.id;
    const msgsWithUser3 = [
      ...roomMsgs,
      {
        id: 'msg-102',
        threadId: 'main',
        actor: { id: 'human:designer', kind: 'human' as const, name: 'Designer' },
        text: prompt2,
        atMs: 3000,
      },
      {
        id: 'msg-103',
        threadId: 'main',
        actor: { id: 'agent:chat', kind: 'agent' as const, name: 'Chat Designer' },
        text: reply2,
        atMs: 4000,
      },
      {
        id: 'msg-104',
        threadId: 'main',
        actor: { id: 'human:designer', kind: 'human' as const, name: 'Designer' },
        text: prompt3,
        atMs: 5000,
      },
    ];
    m.dispatch({
      type: 'notes/roomSynced',
      projectId: 'watercolor-1',
      threads: [mainThread],
      messages: msgsWithUser3,
    });
    m.dispatch({
      type: 'designer/turnFinished',
      callId: 'c-3',
      noteId: local3Id,
      reply: {
        id: 'reply-c-3',
        author: 'designer',
        text: reply3,
        at: '2026-12-08T18:02:02.000Z',
        agentSteps: steps,
      },
    });
    // Intermediate threads sync before msg-105 arrives must NOT drop reply-c-3's agentSteps
    m.dispatch({
      type: 'notes/roomSynced',
      projectId: 'watercolor-1',
      threads: [mainThread],
      messages: msgsWithUser3,
    });
    assert.deepEqual(m.getState().notes.items[2]?.replies[0]?.agentSteps, steps);
    // Final roomMessages sync with msg-105 carries agentSteps onto msg-105 cleanly
    m.dispatch({
      type: 'notes/roomSynced',
      projectId: 'watercolor-1',
      threads: [mainThread],
      messages: [
        ...msgsWithUser3,
        {
          id: 'msg-105',
          threadId: 'main',
          actor: { id: 'agent:chat', kind: 'agent' as const, name: 'Chat Designer' },
          text: reply3,
          atMs: 6000,
        },
      ],
    });
    assert.equal(m.getState().notes.items.length, 3);
    assert.equal(m.getState().notes.items[2]?.replies.length, 1);
    assert.equal(m.getState().notes.items[2]?.replies[0]?.id, 'msg-105');
    assert.deepEqual(m.getState().notes.items[2]?.replies[0]?.agentSteps, steps);
  });

  it('attaches comment pins to hit-tested elements, tracks element movement, and exposes full element context to AI', async () => {
    // 1. Element-level anchor tracks the exact element box (not just outer frame)
    const pcInterface = {
      entry: 'site.pc',
      target: 'html',
      components: [
        { name: 'VoyageSite', file: 'site.pc', rootSourceId: 'site-root', public: true, props: [], variants: [] },
      ],
    } as any;
    const pcTree = [
      {
        virtId: 'frame:0',
        sourceId: 'site-root',
        sourceFile: 'site.pc',
        kind: 'component',
        label: 'VoyageSite',
        children: [
          {
            virtId: 'el-heading',
            sourceId: 'src-heading',
            sourceFile: 'site.pc',
            kind: 'element',
            label: 'h2.heading',
            children: [],
          },
        ],
      },
    ] as any;
    const anchor = buildHtmlPinAnchor({
      worldX: 250,
      worldY: 160,
      entityId: 'el-heading',
      rects: {
        'frame:0': { x: 0, y: 0, width: 1200, height: 900 },
        'el-heading': { x: 200, y: 120, width: 200, height: 80 },
      },
      pcInterface,
      sourceId: 'src-heading',
      sourceFile: 'site.pc',
      elementLabel: 'h2.heading',
      targetBox: { x: 200, y: 120, width: 200, height: 80 },
      pcTree,
    });
    assert.equal(anchor.instancePath, 'el-heading');
    assert.equal(anchor.sourceIdHint, 'src-heading');
    assert.equal(anchor.component, 'VoyageSite');
    assert.equal(anchor.elementLabel, 'h2.heading');
    assert.deepEqual(anchor.localUv, [0.25, 0.5]);

    // When `el-heading` shifts down to y=300, the pin follows `el-heading` (not stale frame coords)
    const moved = resolveHtmlPinWorldPosition({
      anchor,
      rects: {
        'frame:0': { x: 0, y: 0, width: 1200, height: 900 },
        'el-heading': { x: 200, y: 300, width: 200, height: 80 },
      },
      pcInterface,
    });
    assert.equal(moved.worldX, 250);
    assert.equal(moved.worldY, 340);

    // 2. Clicking in comment mode attaches to the hit-tested element (ignoring stale prior selection)
    //    and immediately exposes rich element metadata in `buildStudioFocus().pin`
    const { buildStudioFocus } = await import('../src/session/focusAndPatch.ts');
    const { designerEngine } = await import('../src/domains/designer/engine.ts');
    const capturedPrompts: string[] = [];
    const m = createMachine<
      DotworkState,
      DotworkEvent,
      import('../src/domains/designer/engine.ts').DesignerEngineDeps
    >({
      reducer: rootReducer,
      engines: [designerEngine],
      initialState,
      deps: {
        getStageHost: () => null,
        sessionTurn: async (prompt: string) => {
          capturedPrompts.push(prompt);
          return { reply: 'Updated heading.', provider: 'test', model: 'test' };
        },
      },
    });
    m.dispatch({ type: 'ui/entitySelected', entityId: 'stale-old-element' });
    m.dispatch({ type: 'ui/commentModeToggled' });
    m.dispatch({
      type: 'ui/canvasClicked',
      point: { x: 250, y: 160 },
      altKey: false,
      hitTarget: {
        ref: {
          targetId: 'html',
          surfaceId: 'main',
          mountPath: [],
          runtimeId: 'el-heading',
          virtId: 'el-heading',
          sourceId: 'src-heading',
          sourceFile: 'site.pc',
        },
        label: 'h2.heading',
        box: { x: 200, y: 120, width: 200, height: 80 },
      },
    });

    const stAfterClick = m.getState();
    assert.equal(stAfterClick.selection.draftPin?.entityId, 'el-heading');
    assert.equal(stAfterClick.selection.draftPin?.entityName, 'h2.heading');
    assert.equal(stAfterClick.selection.draftPin?.sourceId, 'src-heading');
    assert.equal(stAfterClick.selection.entityId, 'el-heading');

    const focus = buildStudioFocus(stAfterClick) as any;
    assert.equal(focus.pin?.entityId, 'el-heading');
    assert.equal(focus.pin?.entityName, 'h2.heading');
    assert.equal(focus.pin?.sourceId, 'src-heading');
    assert.equal(focus.pin?.sourceFile, 'site.pc');

    // 3. Submitting the pin sends the exact element context to the AI designer turn
    m.dispatch({
      type: 'ui/pinSubmitted',
      projectId: 'p1',
      text: 'Make this heading warmer gold',
      isRule: false,
      x: 0.25,
      y: 0.5,
      worldX: 250,
      worldY: 160,
      anchor,
      entityId: 'el-heading',
    });
    await new Promise((r) => setTimeout(r, 20));
    assert.equal(capturedPrompts.length, 1);
    assert.ok(
      capturedPrompts[0]!.includes('element: "h2.heading"') &&
        capturedPrompts[0]!.includes('id: "el-heading"') &&
        capturedPrompts[0]!.includes('sourceId: "src-heading"') &&
        capturedPrompts[0]!.includes('component: "VoyageSite"') &&
        capturedPrompts[0]!.includes('Make this heading warmer gold'),
      `expected structured element context in AI prompt, got: ${capturedPrompts[0]}`,
    );

    // 4. Room sync & re-selecting the saved pin keep selection locked on `el-heading` (not `VoyageSite`)
    m.dispatch({
      type: 'notes/roomSynced',
      projectId: 'p1',
      threads: [
        {
          id: 'pin-synced-1',
          version: 1,
          status: 'open',
          anchor,
          createdBy: { id: 'human:craig', kind: 'human', name: 'Craig' },
          createdAtMs: 1000,
          updatedAtMs: 1000,
        },
      ],
      messages: [
        {
          id: 'm-synced-1',
          threadId: 'pin-synced-1',
          actor: { id: 'human:craig', kind: 'human', name: 'Craig' },
          text: 'Make this heading warmer gold',
          atMs: 1000,
        },
      ],
    });
    const syncedPin = m.getState().notes.items.find((n) => n.id === 'pin-synced-1');
    assert.equal(syncedPin?.entityId, 'el-heading');
    m.dispatch({ type: 'ui/entitySelected', entityId: null });
    m.dispatch({ type: 'ui/pinSelected', pinId: 'pin-synced-1' });
    assert.equal(m.getState().selection.entityId, 'el-heading');

    // 5. Preview mode commenting uses identity transform (1:1 viewport px) & Esc cancels commenting without exiting Preview
    m.dispatch({ type: 'ui/previewToggled', active: true });
    m.dispatch({ type: 'ui/commentModeToggled' });
    assert.equal(m.getState().workspace.previewMode, true);
    assert.equal(m.getState().canvas.placingComment, true);
    m.dispatch({ type: 'ui/escapePressed' });
    assert.equal(m.getState().canvas.placingComment, false);
    assert.equal(m.getState().workspace.previewMode, true, 'first Esc cancels Comment Mode without exiting Preview');

    m.dispatch({ type: 'ui/commentModeToggled' });
    m.dispatch({
      type: 'ui/canvasClicked',
      point: { x: 320, y: 180 },
      altKey: false,
      hitTarget: {
        ref: {
          targetId: 'html',
          surfaceId: 'main',
          mountPath: [],
          runtimeId: 'el-heading',
          virtId: 'el-heading',
          sourceId: 'src-heading',
          sourceFile: 'site.pc',
        },
        label: 'h2.heading',
        box: { x: 200, y: 120, width: 240, height: 80 },
      },
    });
    assert.equal(m.getState().selection.draftPin?.worldX, 320);
    assert.equal(m.getState().selection.draftPin?.worldY, 180);
    assert.equal(m.getState().selection.draftPin?.entityId, 'el-heading');
  });

  it('keeps pins dropped on nested imported component instances visible on the active canvas while preserving defining sourceFile', () => {
    const boardIface: PcGraphInterface = {
      entry: 'previews/board.pc',
      target: 'html',
      tokens: [],
      components: [
        {
          name: 'BoardCanvas',
          file: 'previews/board.pc',
          isPublic: true,
          rootTag: 'div',
          rootSourceId: 'board-root',
          props: [],
          variants: [],
          slots: [],
        },
      ],
    };
    const rects = {
      'frame:0': { x: 0, y: 0, width: 1200, height: 800 },
      'inst-1.child-2.row-span': { x: 100, y: 200, width: 160, height: 24 },
    };

    const anchor = buildHtmlPinAnchor({
      worldX: 180,
      worldY: 212,
      entityId: 'inst-1.child-2.row-span',
      entryFile: 'previews/board.pc',
      sourceId: 'row-span',
      sourceFile: 'previews/parts.pc',
      elementLabel: 'r1 <span>',
      targetBox: rects['inst-1.child-2.row-span'],
      rects,
      pcInterface: boardIface,
      pcTree: null,
    });

    assert.equal(anchor.file, 'previews/board.pc');
    assert.equal(anchor.sourceFile, 'previews/parts.pc');
    assert.equal(anchor.component, 'BoardCanvas');
    assert.equal(anchor.instancePath, 'inst-1.child-2.row-span');
    assert.equal(anchor.sourceIdHint, 'row-span');
    assert.deepEqual(anchor.localUv, [0.5, 0.5]);

    const target = readThreadAnchorTarget(anchor);
    assert.equal(target?.sourceFile, 'previews/parts.pc');
    assert.equal(target?.entityId, 'inst-1.child-2.row-span');

    const resolved = resolveHtmlPinWorldPosition({
      anchor,
      rects,
      pcInterface: boardIface,
    });
    assert.equal(resolved.worldX, 180);
    assert.equal(resolved.worldY, 212);
    assert.equal(resolved.orphaned, false);

    // Verify `selectVisiblePins` renders the pin on `previews/board.pc` and scopes it away from other pages.
    const state = structuredClone(initialState);
    state.workspace.openProjectId = 'p1';
    state.workspace.projects = [
      {
        id: 'p1',
        title: 'Board',
        targetId: 'html',
        pcPath: 'previews/board.pc',
        branches: [],
        activeBranchId: 'v1',
      } as unknown as DotworkState['workspace']['projects'][number],
    ];
    state.session.activePcPath = 'previews/board.pc';
    state.stage.pcInterface = boardIface;
    state.notes.items = [
      {
        id: 'pin-nested-1',
        projectId: 'p1',
        text: 'Tighten row padding',
        entityId: 'inst-1.child-2.row-span',
        pin: { x: 0.2, y: 0.3 },
        anchor,
        resolved: false,
        replies: [],
      } as unknown as DotworkState['notes']['items'][number],
    ];

    assert.equal(selectVisiblePins(state).map((p) => p.id).join(','), 'pin-nested-1');

    state.session.activePcPath = 'previews/other.pc';
    assert.deepEqual(selectVisiblePins(state), []);
  });
});
