import { describe, it } from 'node:test';
import assert from 'node:assert/strict';
import { createMachine } from '../src/app/machineTypes.ts';
import { initialState, type DotworkState } from '../src/app/state.ts';
import type { DotworkEvent } from '../src/app/events.ts';
import { rootReducer } from '../src/app/reducer.ts';
import { workspaceEngine, type WorkspaceEngineDeps } from '../src/domains/workspace/engine.ts';
import { DEFAULT_WORKSPACE_AI_STANDARDS } from '../src/domains/workspace/state.ts';
import { createStudioCommandRegistry, isWhenContextActive } from '../src/commands/registry.ts';

function fakeKeyEvent(init: {
  key: string;
  code?: string;
  metaKey?: boolean;
  ctrlKey?: boolean;
  shiftKey?: boolean;
  altKey?: boolean;
}): KeyboardEvent {
  return {
    key: init.key,
    code: init.code ?? '',
    metaKey: Boolean(init.metaKey),
    ctrlKey: Boolean(init.ctrlKey),
    shiftKey: Boolean(init.shiftKey),
    altKey: Boolean(init.altKey),
  } as unknown as KeyboardEvent;
}

function withFakeDocument(initialAttr: string | null, fn: (getAttr: () => string | null) => Promise<void> | void) {
  let attr = initialAttr;
  const prevDoc = (globalThis as Record<string, unknown>).document;
  (globalThis as Record<string, unknown>).document = {
    documentElement: {
      getAttribute: (name: string) => (name === 'data-pc-variant' ? attr : null),
      setAttribute: (name: string, val: string) => {
        if (name === 'data-pc-variant') attr = val;
      },
      removeAttribute: (name: string) => {
        if (name === 'data-pc-variant') attr = null;
      },
    },
  };
  const restore = () => {
    if (prevDoc === undefined) {
      delete (globalThis as Record<string, unknown>).document;
    } else {
      (globalThis as Record<string, unknown>).document = prevDoc;
    }
  };
  try {
    const res = fn(() => attr);
    if (res && typeof (res as Promise<void>).then === 'function') {
      return (res as Promise<void>).finally(restore);
    }
    restore();
  } catch (err) {
    restore();
    throw err;
  }
}

describe('Stage P1 — Designer purity (modals, workspaceEngine, Escape ordering)', () => {
  it('models QuickFind in domains/modals, routes Mod+K / Mod+/ / Mod+, via CommandRegistry, and unwinds 1 layer per Escape', () => {
    const m = createMachine<DotworkState, DotworkEvent, Record<string, never>>({
      reducer: rootReducer,
      engines: [],
      initialState: {
        ...initialState,
        workspace: { ...initialState.workspace, screen: 'workspace' },
      },
      deps: {},
    });

    const reg = createStudioCommandRegistry();
    const cmdK = reg.matchKeyEvent(fakeKeyEvent({ key: 'k', code: 'KeyK', metaKey: true }), m.getState(), false);
    assert.equal(cmdK?.id, 'panel.search_pages');
    cmdK?.run({ state: m.getState(), dispatch: (e) => m.dispatch(e) });
    assert.equal(m.getState().modals.quickFind, true);
    assert.equal(m.getState().modals.quickFindInitialQuery, '');

    // While QuickFind is open, canvas shortcuts are suppressed while workspace Escape stays active.
    assert.equal(isWhenContextActive('canvas', m.getState()), false);
    assert.equal(isWhenContextActive('workspace', m.getState()), true);

    // Mod+, switches QuickFind onto AI Standards, and pressing Mod+, again toggles it closed.
    const cmdComma = reg.matchKeyEvent(
      fakeKeyEvent({ key: ',', code: 'Comma', metaKey: true }),
      m.getState(),
      false,
    );
    assert.equal(cmdComma?.id, 'view.settings');
    cmdComma?.run({ state: m.getState(), dispatch: (e) => m.dispatch(e) });
    assert.equal(m.getState().modals.quickFind, true);
    assert.equal(m.getState().modals.quickFindInitialQuery, 'AI Standards');

    cmdComma?.run({ state: m.getState(), dispatch: (e) => m.dispatch(e) });
    assert.equal(m.getState().modals.quickFind, false);
    assert.equal(m.getState().modals.quickFindInitialQuery, '');

    // Mod+/ also toggles QuickFind open.
    const cmdSlash = reg.matchKeyEvent(
      fakeKeyEvent({ key: '/', code: 'Slash', metaKey: true }),
      m.getState(),
      false,
    );
    assert.equal(cmdSlash?.id, 'panel.search_pages');
    cmdSlash?.run({ state: m.getState(), dispatch: (e) => m.dispatch(e) });
    assert.equal(m.getState().modals.quickFind, true);

    // Stack an active spatial beacon + QuickFind: Esc 1 closes QuickFind ONLY; Esc 2 clears beacon!
    m.dispatch({
      type: 'session/attentionBeaconSet',
      beacon: {
        id: 'b-1',
        authorId: 'agent-1',
        authorName: 'Agent',
        authorColor: '#38bdf8',
        label: 'Inspect hero',
        stopIndex: 0,
        stops: [{ target: { kind: 'node', id: 'hero' }, caption: 'Inspect hero' }],
        stop: { target: { kind: 'node', id: 'hero' }, caption: 'Inspect hero' },
        box: { x: 10, y: 10, width: 100, height: 80 },
        point: null,
        hiddenGhost: false,
        instanceIndex: 0,
        instanceCount: 1,
        visibilityPhase: 'visible',
        seenAtMs: 1000,
        ttlMs: 30000,
        document: null,
      },
    });
    assert.ok(m.getState().session.activeBeacon);

    m.dispatch({ type: 'ui/escapePressed' });
    assert.equal(m.getState().modals.quickFind, false);
    assert.ok(m.getState().session.activeBeacon, 'Escape 1 must not double-dismiss activeBeacon while closing QuickFind');

    m.dispatch({ type: 'ui/escapePressed' });
    assert.equal(m.getState().session.activeBeacon, null, 'Escape 2 dismisses activeBeacon cleanly');
  });

  it('single-writer workspaceEngine hydrates & composes theme, density, and self-host HMR variants cleanly', () => {
    withFakeDocument('light compact host-ext', (getAttr) => {
      const m = createMachine<DotworkState, DotworkEvent, WorkspaceEngineDeps>({
        reducer: rootReducer,
        engines: [workspaceEngine],
        initialState,
        deps: {
          enableSelfHostHmr: true,
          standardsEndpoint: null,
        },
      });

      // Hydrated initial DOM appearance via workspace/appearanceHydrated while keeping host-ext.
      assert.equal(m.getState().workspace.studioTheme, 'light');
      assert.equal(m.getState().workspace.studioDensity, 'compact');
      assert.equal(getAttr(), 'host-ext light compact');

      // Switching theme + activating self-host doc variant composes without clobbering.
      m.dispatch({ type: 'ui/studioThemeSelected', theme: 'atelier' });
      assert.equal(getAttr(), 'host-ext atelier compact');

      m.dispatch({ type: 'ui/docVariantToggled', name: 'highContrast' });
      assert.equal(getAttr(), 'host-ext highContrast atelier compact');

      m.dispatch({ type: 'ui/studioDensitySelected', density: 'default' });
      assert.equal(getAttr(), 'host-ext highContrast atelier');

      // Dispose strips self-host doc variants while preserving Studio theme/density + external token.
      m.dispose();
      assert.equal(getAttr(), 'host-ext atelier');
    });
  });

  it('workspaceEngine performs zero redundant DOM writes on 120Hz events when !enableSelfHostHmr', () => {
    let writeCount = 0;
    const prevDoc = (globalThis as Record<string, unknown>).document;
    (globalThis as Record<string, unknown>).document = {
      documentElement: {
        getAttribute: () => null,
        setAttribute: () => {
          writeCount += 1;
        },
        removeAttribute: () => {
          writeCount += 1;
        },
      },
    };
    try {
      const m = createMachine<DotworkState, DotworkEvent, WorkspaceEngineDeps>({
        reducer: rootReducer,
        engines: [workspaceEngine],
        initialState,
        deps: {
          enableSelfHostHmr: false,
          standardsEndpoint: null,
        },
      });
      const baselineWrites = writeCount;
      for (let i = 0; i < 20; i += 1) {
        m.dispatch({ type: 'ui/entityHovered', entityId: i % 2 === 0 ? 'a' : 'b' });
      }
      assert.equal(writeCount, baselineWrites, '120Hz non-appearance events must not thrash documentElement');
      m.dispose();
    } finally {
      if (prevDoc === undefined) delete (globalThis as Record<string, unknown>).document;
      else (globalThis as Record<string, unknown>).document = prevDoc;
    }
  });

  it('workspaceEngine syncs AI Standards over HTTP, guards against stale GET races, and owns clipboard copy', async () => {
    const calls: Array<{ url: string; method: string; body?: string }> = [];
    const copied: string[] = [];
    let resolveInitialGet!: (value: Response) => void;

    const fakeFetch = ((input: RequestInfo | URL, init?: RequestInit) => {
      const url = String(input);
      const method = init?.method ?? 'GET';
      calls.push({ url, method, body: typeof init?.body === 'string' ? init.body : undefined });
      if (method === 'GET' && calls.length === 1) {
        return new Promise<Response>((resolve) => {
          resolveInitialGet = resolve;
        });
      }
      if (method === 'POST') {
        return Promise.resolve({
          ok: true,
          json: async () => ({
            ok: true,
            tomlSnippet: '[paperclip.lint]\npreset = "strict"',
          }),
        } as unknown as Response);
      }
      return Promise.resolve({
        ok: true,
        json: async () => ({
          ok: true,
          standards: { ...DEFAULT_WORKSPACE_AI_STANDARDS, opticalCraft: true },
          tomlSnippet: '[paperclip.lint]\n# refreshed',
        }),
      } as unknown as Response);
    }) as typeof globalThis.fetch;

    const m = createMachine<DotworkState, DotworkEvent, WorkspaceEngineDeps>({
      reducer: rootReducer,
      engines: [workspaceEngine],
      initialState,
      deps: {
        standardsEndpoint: 'http://127.0.0.1:4190/api/dotwork/standards',
        fetchImpl: fakeFetch,
        writeClipboardText: (text) => {
          copied.push(text);
        },
      },
    });

    assert.equal(calls.length, 1);
    assert.equal(calls[0]?.method, 'GET');

    // User edits standards BEFORE initial GET resolves: POST fires and invalidates the stale GET!
    const nextCfg = { ...DEFAULT_WORKSPACE_AI_STANDARDS, posture: 'strict' as const };
    m.dispatch({ type: 'ui/aiStandardsChanged', standards: nextCfg });
    assert.equal(m.getState().workspace.aiStandards.config.posture, 'strict');
    assert.equal(m.getState().workspace.aiStandards.saving, true);

    // Now resolve the stale initial GET with an older posture: it must NOT clobber 'strict'!
    resolveInitialGet({
      ok: true,
      json: async () => ({
        ok: true,
        standards: { ...DEFAULT_WORKSPACE_AI_STANDARDS, posture: 'freeform' },
        tomlSnippet: '[paperclip.lint]\npreset = "relaxed"',
      }),
    } as unknown as Response);

    await new Promise((r) => setTimeout(r, 20));
    assert.equal(m.getState().workspace.aiStandards.config.posture, 'strict');
    assert.equal(m.getState().workspace.aiStandards.saving, false);
    assert.equal(m.getState().workspace.aiStandards.syncedToDisk, true);
    assert.equal(m.getState().workspace.aiStandards.tomlSnippet, '[paperclip.lint]\npreset = "strict"');

    // Opening QuickFind triggers a fresh GET refresh.
    m.dispatch({ type: 'ui/quickFindOpened' });
    await new Promise((r) => setTimeout(r, 20));
    assert.equal(m.getState().workspace.aiStandards.config.opticalCraft, true);
    assert.equal(m.getState().workspace.aiStandards.tomlSnippet, '[paperclip.lint]\n# refreshed');

    // Clipboard copy fact routes cleanly through workspaceEngine.
    m.dispatch({ type: 'ui/textCopied', text: '$brandAccent' });
    assert.deepEqual(copied, ['$brandAccent']);

    m.dispose();
  });

  it('Stage P2: shortcuts modal, focus nonces, and preview Mod+Arrow stepping live purely in Studio machine & CommandRegistry', () => {
    const reg = createStudioCommandRegistry();
    const m = createMachine<DotworkState, DotworkEvent>({
      reducer: rootReducer,
      engines: [],
      initialState: {
        ...initialState,
        workspace: { ...initialState.workspace, screen: 'workspace' },
        stage: {
          ...initialState.stage,
          sceneIndex: 0,
          playtest: {
            scenes: [],
            activeSceneIndex: 0,
            cues: [],
            drivers: [],
            calm: false,
            supportsCutout: false,
            supportsExportBundle: false,
            candidates: [],
            previewCandidateId: null,
            variants: [
              { id: 'v0', label: 'Intro', active: true, lifecycle: 'builtIn' },
              { id: 'v1', label: 'Harbor', active: false, lifecycle: 'builtIn' },
              { id: 'v2', label: 'Storm', active: false, lifecycle: 'builtIn' },
            ],
          },
        },
      },
    });

    // `?` command toggles modals.shortcuts purely via ui/shortcutsToggled; Escape unwinds it cleanly via designerCore.
    assert.equal(m.getState().modals.shortcuts, false);
    assert.equal(reg.execute('view.shortcuts', { state: m.getState(), dispatch: m.dispatch }), true);
    assert.equal(m.getState().modals.shortcuts, true);
    m.dispatch({ type: 'ui/escapePressed' });
    assert.equal(m.getState().modals.shortcuts, false);

    // Mod+J increments workspace.directPromptFocusNonce purely via ui/focusDirectPromptRequested.
    assert.equal(m.getState().workspace.directPromptFocusNonce, 0);
    assert.equal(reg.execute('ai.direct_selection', { state: m.getState(), dispatch: m.dispatch }), true);
    assert.equal(m.getState().workspace.directPromptFocusNonce, 1);

    // Preview Mod+ArrowLeft / Mod+ArrowRight no-op outside preview mode and wrap cleanly inside preview mode.
    const tappedScenes: number[] = [];
    const dispatchAndTrack = (ev: DotworkEvent) => {
      if (ev.type === 'ui/sceneTapped') {
        tappedScenes.push(ev.sceneIndex);
        m.dispatch(ev);
        const curPlaytest = m.getState().stage.playtest;
        if (curPlaytest) {
          m.dispatch({
            type: 'stage/playtestSynced',
            playtest: { ...curPlaytest, activeSceneIndex: ev.sceneIndex },
          });
        }
        return;
      }
      m.dispatch(ev);
    };
    assert.equal(reg.execute('preview.next_canvas', { state: m.getState(), dispatch: dispatchAndTrack }), false);
    m.dispatch({ type: 'ui/previewToggled', active: true });
    assert.equal(reg.execute('preview.next_canvas', { state: m.getState(), dispatch: dispatchAndTrack }), true);
    assert.equal(reg.execute('preview.prev_canvas', { state: m.getState(), dispatch: dispatchAndTrack }), true);
    assert.equal(reg.execute('preview.prev_canvas', { state: m.getState(), dispatch: dispatchAndTrack }), true);
    assert.deepEqual(tappedScenes, [1, 0, 2]);

    m.dispose();
  });
});
