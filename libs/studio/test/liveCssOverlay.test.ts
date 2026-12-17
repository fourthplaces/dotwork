import test from 'node:test';
import assert from 'node:assert/strict';
import {
  createLiveCssOverlayController,
  type LiveCssEnvelope,
} from '../src/session/pcSelfHostHmr.ts';

class MockStyleEl {
  tagName = 'STYLE';
  attrs = new Map<string, string>();
  textContent = '';
  disabled = false;
  removed = false;
  parent: MockHead | null = null;
  setAttribute(k: string, v: string) {
    this.attrs.set(k, v);
  }
  getAttribute(k: string) {
    return this.attrs.get(k) ?? null;
  }
  remove() {
    this.removed = true;
    if (this.parent) {
      this.parent.children = this.parent.children.filter((c) => c !== this);
    }
  }
}

class MockHead {
  children: MockStyleEl[] = [];
  appendChild(el: MockStyleEl) {
    el.parent = this;
    this.children.push(el);
    return el;
  }
}

class MockDoc {
  head = new MockHead();
  body = null;
  viteStyles: MockStyleEl[] = [];
  listeners = new Map<string, Array<(e: unknown) => void>>();

  createElement(_tag: string) {
    return new MockStyleEl();
  }
  querySelectorAll(sel: string) {
    if (sel === 'style[data-vite-dev-id]') return this.viteStyles;
    return [];
  }
  addEventListener(type: string, fn: (e: unknown) => void) {
    const arr = this.listeners.get(type) ?? [];
    arr.push(fn);
    this.listeners.set(type, arr);
  }
  removeEventListener(type: string, fn: (e: unknown) => void) {
    const arr = this.listeners.get(type) ?? [];
    this.listeners.set(
      type,
      arr.filter((f) => f !== fn),
    );
  }
  fireKey(ev: Record<string, unknown>) {
    for (const fn of this.listeners.get('keydown') ?? []) fn(ev);
  }
}

function makeEnv(partial: Partial<LiveCssEnvelope>): LiveCssEnvelope {
  return {
    protocolVersion: 1,
    target: 'html',
    file: 'tokens.pc',
    baseRev: 0,
    rev: 1,
    tier: 'styleOnly',
    structuralFingerprint: 'fp-1',
    styleHash: 'sh-1',
    stylePayload: ':root { --surface: #ffffff; }',
    ok: true,
    ...partial,
  };
}

test('LiveCssOverlayController replaces per-file sheets, disables Vite style, handles deletions, drift, errors, handoff & Safe Mode', () => {
  const doc = new MockDoc();
  const viteStyle = new MockStyleEl();
  viteStyle.setAttribute('data-vite-dev-id', '/repo/libs/ui/src/studio-ui.dotproj/pc/tokens.pc.css');
  doc.viteStyles.push(viteStyle);

  const ctrl = createLiveCssOverlayController({
    doc: doc as unknown as Document,
    showSafeModePill: false,
  });

  // 1. Apply initial rev 1 -> disables Vite sheet and mounts atomic whole-sheet overlay
  const r1 = ctrl.applyEnvelope(makeEnv({ rev: 1, baseRev: 0, styleHash: 'h1', stylePayload: ':root { --a: 1; --b: 2; }' }));
  assert.equal(r1.applied, true);
  assert.equal(viteStyle.disabled, true);
  assert.equal(doc.head.children.length, 1);
  assert.equal(doc.head.children[0]!.textContent, ':root { --a: 1; --b: 2; }');

  // 2. Apply rev 2 removing `--b` -> whole-sheet replaceSync deletes `--b` cleanly
  const r2 = ctrl.applyEnvelope(makeEnv({ rev: 2, baseRev: 1, styleHash: 'h2', stylePayload: ':root { --a: 1; }' }));
  assert.equal(r2.applied, true);
  assert.equal(doc.head.children[0]!.textContent, ':root { --a: 1; }');

  // 3. Mismatched baseRev triggers resync without mutating sheet
  const rDrift = ctrl.applyEnvelope(makeEnv({ rev: 4, baseRev: 3, styleHash: 'h4', stylePayload: ':root { --a: 9; }' }));
  assert.equal(rDrift.applied, false);
  assert.equal(rDrift.needsResync, true);
  assert.equal(doc.head.children[0]!.textContent, ':root { --a: 1; }');

  // 4. Parse/compile error preserves last-known-good sheet
  const rErr = ctrl.applyEnvelope(makeEnv({ ok: false, error: 'syntax error', rev: 2, baseRev: 2 }));
  assert.equal(rErr.applied, false);
  assert.equal(rErr.reason, 'compile_error');
  assert.equal(doc.head.children[0]!.textContent, ':root { --a: 1; }');

  // 5. Vite confirms matching styleHash -> drops overlay and re-enables Vite stylesheet!
  assert.equal(ctrl.confirmBundlerHash('tokens.pc', 'wrong-hash'), false);
  assert.equal(ctrl.confirmBundlerHash('tokens.pc', 'h2'), true);
  assert.equal(viteStyle.disabled, false);
  assert.equal(doc.head.children.length, 0);

  // 6. Safe mode via capture-phase keyboard chord (Cmd+Shift+.) immediately clears overlays & blocks future ones
  ctrl.applyEnvelope(makeEnv({ rev: 3, baseRev: 0, styleHash: 'h3', stylePayload: ':root { --broken: 1; }' }));
  assert.equal(ctrl.activeFileCount(), 1);
  doc.fireKey({ metaKey: true, shiftKey: true, key: '.', preventDefault() {}, stopPropagation() {} });
  assert.equal(ctrl.isSafeMode(), true);
  assert.equal(ctrl.activeFileCount(), 0);
  assert.equal(viteStyle.disabled, false);

  const rBlocked = ctrl.applyEnvelope(makeEnv({ rev: 4, baseRev: 0, styleHash: 'h4' }));
  assert.equal(rBlocked.applied, false);
  assert.equal(rBlocked.reason, 'safe_mode');

  ctrl.dispose();
});

test('StudioMachineGroup notes context always persists main Chat messages to Room threadId "main" (solo, agent, or human peer)', async () => {
  const { createStudioRuntime } = await import('../src/studio/studioRuntime.ts');

  const posted: Array<{ threadId: string; text: string; messageId: string }> = [];
  const m = createStudioRuntime({
    autoStartHostEffects: false,
    onRoomPostMessage: async (req) => {
      posted.push(req);
    },
  });

  // Unified Room Persistence: even solo messages persist to Room `main` so late-connecting MCP agents see full history.
  m.actions.submitMessage({
    projectId: 'p1',
    text: 'Hello built-in LLM',
    isRule: false,
    entityId: null,
    pinId: null,
    attachments: [],
  });
  await new Promise((r) => setTimeout(r, 10));
  assert.equal(posted.length, 1);
  assert.equal(posted[0]!.threadId, 'main');
  assert.equal(posted[0]!.text, 'Hello built-in LLM');

  // With a live external MCP agent connected, plain main Chat routes straight to threadId "main"
  m.contexts.session.in.collaboratorsUpdated({
    collaborators: [{ id: 'mcp:antigravity', kind: 'agent', name: 'Antigravity' }],
  });
  m.actions.submitMessage({
    projectId: 'p1',
    text: 'Make the inspector tighter',
    isRule: false,
    entityId: null,
    pinId: null,
    attachments: [],
  });
  await new Promise((r) => setTimeout(r, 10));
  assert.equal(posted.length, 2);
  assert.equal(posted[1]!.threadId, 'main');
  assert.equal(posted[1]!.text, 'Make the inspector tighter');

  // Participant-neutral: a live human peer ALSO routes main Chat straight to threadId "main"
  m.contexts.session.in.collaboratorsUpdated({
    collaborators: [{ id: 'sess-human-2', kind: 'human', name: 'Alice' }],
  });
  m.actions.submitMessage({
    projectId: 'p1',
    text: 'Hey Alice, check the card spacing',
    isRule: false,
    entityId: null,
    pinId: null,
    attachments: [],
  });
  await new Promise((r) => setTimeout(r, 10));
  assert.equal(posted.length, 3);
  assert.equal(posted[2]!.threadId, 'main');
  assert.equal(posted[2]!.text, 'Hey Alice, check the card spacing');
  m.dispose();
});

test('canvas/targetFocused resolves direct artboards AND imported componentUsages and glides camera + selection', async () => {
  const { createStudioRuntime } = await import('../src/studio/studioRuntime.ts');
  const { parsePcSourceAttr } = await import('../src/session/pcSelfHostHmr.ts');

  assert.deepEqual(parsePcSourceAttr('chat-room.pc:DiagnosticsBadge:abc-0'), {
    file: 'chat-room.pc',
    component: 'DiagnosticsBadge',
    sourceId: 'abc-0',
  });
  assert.equal(parsePcSourceAttr('../etc/passwd:Evil:0'), null);

  const m = createStudioRuntime({
    autoStartHostEffects: false,
    sessionClient: {
      getPcInterface: async () => ({
        entry: 'studio-showcase.pc',
        target: 'html',
        components: [
          { name: 'LeftSidebarCanvas', file: 'studio-showcase.pc', isPublic: true, props: [], variants: [], slots: [] },
          { name: 'RightPanelCanvas', file: 'studio-showcase.pc', isPublic: true, props: [], variants: [], slots: [] },
          { name: 'StageChromeCanvas', file: 'studio-showcase.pc', isPublic: true, props: [], variants: [], slots: [] },
        ],
        componentUsages: {
          DiagnosticsBadge: [
            { file: 'studio-showcase.pc', inComponent: 'StageChromeCanvas', elementId: 'diag-1', line: 10 },
          ],
        },
        tokens: [],
        docVariants: [],
      }),
    } as never,
    seed: {
      openProjectId: 'studio-ui',
      projects: [
        {
          id: 'studio-ui',
          title: 'Studio UI',
          engine: 'html' as const,
          surfaceKind: 'dom' as const,
        } as never,
      ],
    },
  });
  m.actions.resizeCanvas({ size: { width: 1200, height: 800 } });
  m.actions.captureRects({
    'frame:0': { x: 32, y: 32, width: 276, height: 396 },
    'frame:2': { x: 680, y: 32, width: 580, height: 220 },
  });
  m.contexts.stage.in.pcInterfaceRequested({ entry: 'studio-showcase.pc', rev: 1 });
  await new Promise((r) => setTimeout(r, 0));
  m.actions.setTransform({ x: 0, y: 0, z: 1 });
  const beforeTransform = m.getState().canvas.transform;

  // Focusing imported component "DiagnosticsBadge" resolves its host artboard StageChromeCanvas (frame:2)
  m.actions.focusTarget({
    targetId: 'DiagnosticsBadge',
    select: true,
  });
  assert.equal(m.getState().selection.entityId, 'frame:2');
  assert.notDeepEqual(m.getState().canvas.transform, beforeTransform, 'camera must glide to frame:2');
  m.dispose();
});

test('Wave 5: 120Hz pan and hover trigger zero observer/host/inspect work, and PcTreeIndex preserves precedence', async () => {
  const { createStudioRuntime } = await import('../src/studio/studioRuntime.ts');
  const { resolvePcNodeByRuntimeId, projectPcPreviewCanvases } = await import(
    '../src/session/pcLayerTree.ts'
  );

  let inspectCalls = 0;
  let selectionContextCalls = 0;
  let hostCmds = 0;
  const fakeHost = {
    send: () => {
      hostCmds += 1;
    },
    subscribe: () => () => {},
  };

  const m = createStudioRuntime({
    autoStartHostEffects: false,
    getStageHost: () => fakeHost as never,
    onSelectionContext: () => {
      selectionContextCalls += 1;
    },
    sessionClient: {
      inspectPcNode: async () => {
        inspectCalls += 1;
        return null;
      },
      getPcInterface: async () => null,
    } as never,
    seed: {
      openProjectId: 'p1',
      projects: [{ id: 'p1', title: 'P1', engine: 'html', surfaceKind: 'dom' } as never],
    },
  });

  // Prime viewport + host attachment
  m.actions.resizeCanvas({ size: { width: 1200, height: 800 } });
  m.actions.setTransform({ x: 0, y: 0, z: 1 });
  const baselineHostCmds = hostCmds;
  const baselineInspect = inspectCalls;
  const baselineSelCtx = selectionContextCalls;

  // 120Hz camera pan (x/y only) and 120Hz hover (hoveredEntityId only) must be completely silent
  for (let i = 1; i <= 60; i++) {
    m.actions.setTransform({ x: i * 4, y: -i * 2, z: 1 });
    m.contexts.selection.in.entityHovered({ entityId: i % 2 === 0 ? 'frame:0' : 'frame:1' });
  }

  assert.equal(hostCmds, baselineHostCmds, 'pure pan/hover must emit 0 StageHost commands');
  assert.equal(inspectCalls, baselineInspect, 'pure pan/hover must trigger 0 inspectPcNode calls');
  assert.equal(
    selectionContextCalls,
    baselineSelCtx,
    'pure pan/hover must emit 0 onSelectionContext callbacks',
  );
  m.dispose();

  // Verify WeakMap PcTreeIndex lookup precedence (1: virtId, 2: frame:N, 3: stripped sourceId, 4a: instance > element)
  const tree = {
    entry: 'book.pc',
    target: 'dotwork/brushwork',
    revision: 7,
    nodes: [
      {
        virtId: 'doc-root',
        sourceId: 'src-root',
        kind: 'component' as const,
        label: 'Book',
        isPublic: true,
        isDocumentRoot: true,
        children: [
          {
            virtId: 'sc-0',
            sourceId: 'src-sc-0',
            kind: 'scene' as const,
            label: 'Dawn',
            sceneIndex: 0,
            children: [
              { virtId: 'el-boat', sourceId: 'src-el', kind: 'element' as const, label: 'Boat' },
              { virtId: 'inst-boat', sourceId: 'src-inst', kind: 'instance' as const, label: 'Boat' },
            ],
          },
        ],
      },
    ],
  };
  assert.equal(resolvePcNodeByRuntimeId(tree, 'inst-boat', 0)?.virtId, 'inst-boat');
  assert.equal(resolvePcNodeByRuntimeId(tree, 'frame:0', 0)?.virtId, 'doc-root');
  assert.equal(resolvePcNodeByRuntimeId(tree, 'Dawn::outer/src-el@2', 0)?.virtId, 'el-boat');
  assert.equal(
    resolvePcNodeByRuntimeId(tree, 'boat', 0)?.virtId,
    'inst-boat',
    'scene name lookup must prefer instance over element',
  );
  assert.deepEqual(projectPcPreviewCanvases(tree), [{ id: 'sc-0', label: 'Dawn', sceneIndex: 0 }]);
});
