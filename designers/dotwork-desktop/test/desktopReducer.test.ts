import assert from 'node:assert/strict';
import { describe, it } from 'node:test';
import { createMachineGroup } from '@dotwork/studio/machine-runtime';
import { autoVerifyContext, createFakeClock } from '@dotwork/studio/machine-testing';
import {
  createDesktopMachine,
  noopDesktopHostPort,
  type DesktopCombinedHostPort,
} from '../src/machine/desktopRuntime.ts';
import {
  selectActiveProjects,
  selectActiveTab,
  selectArchivedProjects,
  selectExportRunning,
  selectFilteredProjects,
} from '../src/machine/state.ts';
import type { DesktopInfo, GalleryProjectCard, OpenedTab } from '../src/machine/types.ts';
import { DesktopSpec } from '../src/machines/contexts/desktop.gen.ts';
import { desktopPure } from '../src/machines/contexts/desktop.pure.ts';
import { DesktopMediaSpec } from '../src/machines/contexts/desktopMedia.gen.ts';
import { desktopMediaPure } from '../src/machines/contexts/desktopMedia.pure.ts';
import {
  createEmbedSessionContext,
  EmbedSessionSpec,
} from '../src/machines/contexts/embedSession.gen.ts';
import { embedSessionIo } from '../src/machines/contexts/embedSession.io.ts';
import { embedSessionPure } from '../src/machines/contexts/embedSession.pure.ts';
import {
  createProjectDrawerContext,
  ProjectDrawerSpec,
} from '../src/machines/contexts/projectDrawer.gen.ts';
import { projectDrawerIo } from '../src/machines/contexts/projectDrawer.io.ts';
import { projectDrawerPure } from '../src/machines/contexts/projectDrawer.pure.ts';

function sampleInfo(overrides: Partial<DesktopInfo> = {}): DesktopInfo {
  return {
    httpBase: 'http://127.0.0.1:41234',
    wsUrl: 'ws://127.0.0.1:41234/ws',
    mcpUrl: 'http://127.0.0.1:41234/mcp',
    projectsDir: '/tmp',
    capabilities: {
      server: 'dotwork-server',
      version: '1',
      grpc: false,
      mcp: true,
      vision: { provider: 'coreml', ready: true, coremlAvailable: true, qwenAvailable: false, ops: [] },
      designer: { provider: 'claude-cli', ready: true, model: 'sonnet', hasGemini: false, hasAnthropic: true },
    },
    ...overrides,
  };
}

function sampleCard(overrides: Partial<GalleryProjectCard> = {}): GalleryProjectCard {
  return {
    id: 'p1',
    title: 'Finding Light',
    path: '/Users/craig/Documents/Dotwork Projects/finding-light.dotproj',
    displayDir: '~/Documents/Dotwork Projects',
    designCount: 1,
    sourceCount: 1,
    pcCount: 1,
    isRecent: true,
    isLocal: true,
    isArchived: false,
    engineBadge: 'Brushwork',
    renderModuleId: null,
    previewDataUrl: null,
    ...overrides,
  };
}

function sampleTab(overrides: Partial<OpenedTab> = {}): OpenedTab {
  return {
    sessionId: 'sess-1',
    title: 'Finding Light',
    path: '/Users/craig/Documents/Dotwork Projects/finding-light.dotproj',
    endpoint: 'http://127.0.0.1:41234/api/dotwork/sessions/sess-1',
    engine: 'particle',
    renderModuleId: null,
    ...overrides,
  };
}

const tick = () => new Promise<void>((r) => setTimeout(r, 0));

describe('Dotwork Desktop pure `.machine` contexts (zero escape hatches)', () => {
  it('mounts nativeEvents only after ui/booted, cleans up on dispose, and manages tabs without session-map leaks', async () => {
    const clock = createFakeClock(1000);
    let nativeMounted = 0;
    let nativeDisposed = 0;
    const openedByPath: Record<string, OpenedTab> = {
      '/a.dotproj': sampleTab({ sessionId: 's1', path: '/a.dotproj', title: 'Alpha' }),
      '/b.dotproj': sampleTab({ sessionId: 's2', path: '/b.dotproj', title: 'Lantern' }),
    };

    const host: DesktopCombinedHostPort = {
      ...noopDesktopHostPort,
      subscribeNativeEvents() {
        nativeMounted += 1;
        return () => {
          nativeDisposed += 1;
        };
      },
      async loadGallery() {
        return {
          info: sampleInfo(),
          projects: [
            sampleCard({ id: '1', title: 'Soul & Center', path: '/soul.dotproj', isRecent: true, isLocal: true, isArchived: false }),
            sampleCard({ id: '2', title: 'Dusk Waves', path: '/waves.dotproj', isRecent: false, isLocal: true, isArchived: false }),
            sampleCard({ id: '3', title: 'Old Draft', path: '/old.dotproj', isRecent: false, isLocal: false, isArchived: true }),
          ],
          initialOpenPath: null,
          initialDeepLink: null,
        };
      },
      async openProject(req) {
        if (req.kind === 'openPath') {
          const tab = openedByPath[req.path]!;
          return { opened: tab, sessionId: tab.sessionId, notice: null, deepLinkUrl: null };
        }
        return { opened: null, sessionId: null, notice: null, deepLinkUrl: null };
      },
      async saveTab(tab) {
        return { saved: true, filename: tab.path.split('/').pop() ?? tab.title };
      },
      async loadCustomPlugins() {
        return [{ targetId: 'custom/demo' } as never];
      },
    };

    const m = createDesktopMachine({ host, clock, enforceProperties: true });
    // Pure render: zero native subscriptions before ui/booted!
    assert.equal(nativeMounted, 0);
    assert.equal(m.getState().activeTabId, 'home');

    m.desktop.in.booted();
    assert.equal(nativeMounted, 1);
    await tick();

    assert.equal(selectActiveProjects(m.getState()).length, 2);
    assert.equal(selectArchivedProjects(m.getState()).length, 1);
    m.desktop.in.navFilterSelected({ filter: 'recents' });
    assert.deepEqual(selectFilteredProjects(m.getState()).map((p) => p.id), ['1']);
    m.desktop.in.navFilterSelected({ filter: 'archive' });
    assert.deepEqual(selectFilteredProjects(m.getState()).map((p) => p.id), ['3']);
    m.desktop.in.navFilterSelected({ filter: 'all' });
    m.desktop.in.searchChanged({ query: 'waves' });
    assert.deepEqual(selectFilteredProjects(m.getState()).map((p) => p.id), ['2']);

    // Open two tabs
    m.desktop.in.projectOpenRequested({ path: '/a.dotproj' });
    await tick();
    m.desktop.in.projectOpenRequested({ path: '/b.dotproj' });
    await tick();
    await tick();
    assert.equal(m.getState().tabs.length, 2);
    assert.equal(m.getState().activeTabId, 's2');
    assert.equal(selectActiveTab(m.getState())?.title, 'Lantern');
    assert.equal(m.getState().customPluginsBySession['s2']?.length, 1);

    // Dirty, rightTab, and save lifecycle
    m.desktop.in.tabDirtyMarked({ sessionId: 's2' });
    m.desktop.in.tabRightTabChanged({ sessionId: 's2', tab: 'chat' });
    assert.equal(m.getState().dirtyByTab['s2'], true);
    const activeForSave = selectActiveTab(m.getState())!;
    m.desktop.in.tabSaveRequested({ tab: activeForSave, sessionId: activeForSave.sessionId });
    await tick();
    assert.equal(m.getState().dirtyByTab['s2'], undefined);
    assert.equal(m.getState().notice, 'Saved b.dotproj');

    // Closing tab s2 cleans up dirtyByTab, rightTabByTab, AND customPluginsBySession
    m.desktop.in.tabCloseRequested({ sessionId: 's2' });
    await tick();
    assert.equal(m.getState().activeTabId, 's1');
    assert.equal('s2' in m.getState().dirtyByTab, false);
    assert.equal('s2' in m.getState().rightTabByTab, false);
    assert.equal('s2' in m.getState().customPluginsBySession, false);

    m.dispose();
    assert.equal(nativeDisposed, 1);
  });

  it('enforces mutually exclusive overlays, non-leaking export jobs, and state-scoped timers', () => {
    const clock = createFakeClock(1000);
    const m = createDesktopMachine({ clock, enforceProperties: true });

    m.desktop.in.projectDrawerToggled({ open: true });
    assert.equal(m.getState().projectDrawerOpen, true);
    assert.equal(m.getState().exportOpen, false);

    m.desktop.in.exportPopoverToggled({ open: true });
    assert.equal(m.getState().exportOpen, true);
    assert.equal(m.getState().projectDrawerOpen, false);

    // State-scoped 2800ms notice timer
    m.desktop.in.noticeReported({ text: 'Saved project' });
    assert.equal(m.getState().notice, 'Saved project');
    clock.advance(2799);
    assert.equal(m.getState().notice, 'Saved project');
    clock.advance(1);
    assert.equal(m.getState().notice, null);

    // Export #1 -> done, then Export #2 must NOT inherit Export #1's filename/path
    m.desktop.in.exportProgressReported({
      exportId: 'exp-1',
      phase: 'encoding',
      progress: {
        exportId: 'exp-1',
        sessionId: 'sess-1',
        format: 'gif',
        phase: 'encoding',
        progress: 0.6,
        filename: 'soul.gif',
        path: '/tmp/soul.gif',
        message: 'Encoding frames…',
      },
    });
    assert.equal(selectExportRunning(m.getState()), true);
    assert.equal(m.desktop.views.exportRunning(), true);

    m.desktop.in.exportProgressReported({
      exportId: 'exp-1',
      phase: 'done',
      progress: {
        exportId: 'exp-1',
        sessionId: 'sess-1',
        format: 'gif',
        phase: 'done',
        progress: 1,
        message: 'Saved soul.gif',
      },
    });
    assert.equal(m.getState().exportJob?.filename, 'soul.gif');
    assert.equal(m.getState().exportJob?.path, '/tmp/soul.gif');

    // Distinct exportId within 7s window must NOT inherit exp-1's filename/path!
    m.desktop.in.exportProgressReported({
      exportId: 'exp-2',
      phase: 'preparing',
      progress: {
        exportId: 'exp-2',
        sessionId: 'sess-1',
        format: 'mp4',
        phase: 'preparing',
        progress: 0.1,
        message: 'Starting export 2',
      },
    });
    assert.equal(m.getState().exportJob?.exportId, 'exp-2');
    assert.equal(m.getState().exportJob?.filename, undefined);
    assert.equal(m.getState().exportJob?.path, undefined);

    m.desktop.in.exportProgressReported({
      exportId: 'exp-2',
      phase: 'done',
      progress: {
        exportId: 'exp-2',
        sessionId: 'sess-1',
        format: 'mp4',
        phase: 'done',
        progress: 1,
        message: 'Done',
      },
    });
    clock.advance(7000);
    assert.equal(m.getState().exportJob, null);
    m.dispose();
  });

  it('wires desktopMedia -> desktop over ContextBus with scoped synthesisStream and 700ms pipeline stepping', async () => {
    const clock = createFakeClock(2000);
    let sseMounted = 0;
    let sseClosed = 0;
    const streamSink: {
      push:
        | ((p: {
            styleId: string;
            styleLabel: string;
            stages: string[];
            activeIdx: number;
            progress: number;
          }) => void)
        | null;
    } = { push: null };
    let resolveApply!: (v: { updated: OpenedTab; sessionId: string; notice: string }) => void;
    let resolveDrop!: (v: { sessionId: string; synthesized: boolean; notice: string }) => void;

    const pendingTab = sampleTab({ sessionId: 'media-1', path: '/media.dotproj', title: 'Poster' });
    const host: DesktopCombinedHostPort = {
      ...noopDesktopHostPort,
      async loadGallery() {
        return { info: sampleInfo(), projects: [], initialOpenPath: null, initialDeepLink: null };
      },
      async ingestMedia() {
        return {
          outcome: 'stylePicker',
          pendingMedia: {
            opened: pendingTab,
            sources: [],
            styleSuggestions: {
              options: [{ id: 'ink', label: 'Ink Wash', description: '', target: 'dotwork/brushwork' }],
            } as never,
          },
        };
      },
      subscribeSynthesisStream(target, onProgress) {
        sseMounted += 1;
        assert.equal(target.endpoint, pendingTab.endpoint);
        assert.equal(target.styleId, 'ink');
        streamSink.push = onProgress;
        return () => {
          sseClosed += 1;
        };
      },
      applyStyle() {
        return new Promise((r) => {
          resolveApply = r;
        });
      },
      executeDropAction() {
        return new Promise((r) => {
          resolveDrop = r;
        });
      },
    };

    const m = createDesktopMachine({ host, clock, enforceProperties: true });
    m.media.in.createFromMediaDialogRequested();
    await tick();
    assert.equal(m.getState().pendingMedia?.opened.sessionId, 'media-1');
    assert.equal(m.getState().mediaBusy, false);

    m.media.in.pendingStyleApplyRequested({ styleId: 'ink', artDirection: null });
    assert.equal(sseMounted, 1);
    assert.equal(m.getState().mediaBusy, true);
    streamSink.push?.({
      styleId: 'ink',
      styleLabel: 'Ink Wash',
      stages: ['Analyzing', 'Painting'],
      activeIdx: 1,
      progress: 0.75,
    });
    assert.equal(m.getState().synthesisProgress?.progress, 0.75);

    resolveApply({
      updated: { ...pendingTab, isBlank: false },
      sessionId: 'media-1',
      notice: 'Synthesized "Poster"',
    });
    await tick();
    // Synthesis stream closes immediately on exit from synthesizing!
    assert.equal(sseClosed, 1);
    assert.equal(m.getState().activeTabId, 'media-1');
    assert.equal(m.getState().rightTabByTab['media-1'], 'chat');

    // 260ms settling timer clears pendingMedia & emits notice
    clock.advance(260);
    assert.equal(m.getState().pendingMedia, null);
    assert.equal(m.getState().notice, 'Synthesized "Poster"');

    // Composite runningPipeline.stepping ticks every 700ms without cancelling executeDropAction
    m.media.in.dropActionExecuted({
      tab: pendingTab,
      sessionId: pendingTab.sessionId,
      action: {
        id: 'synth',
        label: 'Restyle',
        styleId: 'ink',
        pipelineStages: ['Scan', 'Compose', 'Render'],
      },
      label: 'Restyle',
      stages: ['Scan', 'Compose', 'Render'],
    });
    assert.equal(m.getState().pipelineRun?.activeIdx, 0);
    clock.advance(700);
    assert.equal(m.getState().pipelineRun?.activeIdx, 1);
    clock.advance(700);
    assert.equal(m.getState().pipelineRun?.activeIdx, 2);

    resolveDrop({ sessionId: 'media-1', synthesized: true, notice: 'Restyle complete' });
    await tick();
    assert.equal(m.getState().pipelineRun, null);
    assert.equal(m.getState().notice, 'Restyle complete');
    m.dispose();
  });

  it('projectDrawer fixes +HTML blank preview, stale pcDraft after undo, and clicks/typing during loading', async () => {
    const clock = createFakeClock(3000);
    const group = createMachineGroup({ clock });
    const mountedStages: string[] = [];
    const syncedVariants: Array<Record<string, boolean>> = [];
    let loadCount = 0;

    const ctx = createProjectDrawerContext({
      pure: projectDrawerPure,
      io: projectDrawerIo,
      group,
      enforceProperties: true,
      ports: {
        drawerHost: {
          async loadAll() {
            loadCount += 1;
            if (loadCount === 1) {
              return {
                sources: [],
                suggestions: null,
                pcEntries: [{ path: 'main.pc', target: 'dotwork/brushwork' } as never],
                pcFiles: { 'main.pc': 'component Main {}' } as Record<string, string>,
                pcIndex: null,
                messages: [],
                history: null,
                activePcTarget: 'dotwork/brushwork',
                activePcIsDom: false,
              };
            }
            return {
              sources: [],
              suggestions: null,
              pcEntries: [
                { path: 'main.pc', target: 'dotwork/brushwork' } as never,
                { path: 'web.pc', target: 'html' } as never,
              ],
              pcFiles: {
                'main.pc': 'component Main {}',
                'web.pc': 'component Web { text "undone" }',
              } as Record<string, string>,
              pcIndex: null,
              messages: [],
              history: null,
              activePcTarget: 'html',
              activePcIsDom: true,
            };
          },
          async savePc() {
            return { diagnostics: [], patchesApplied: 1 };
          },
          async runMutation(mutation) {
            if (mutation.kind === 'createCanvas') {
              return {
                clearedNote: false,
                createdPath: 'web.pc',
                createdContent: 'component Web { text "v1" }',
                createdDiagnostics: [],
              };
            }
            return {
              clearedNote: false,
              createdPath: null,
              createdContent: null,
              createdDiagnostics: null,
            };
          },
          syncHtmlVariants(variants) {
            syncedVariants.push({ ...variants });
          },
          mountHtmlStage(stageKey, _signal, cbs) {
            mountedStages.push(stageKey);
            cbs.onCompiled(['dark'], null);
            return () => {};
          },
        },
      },
    });

    // Starts in idle (zero render-phase fetches!)
    assert.equal(loadCount, 0);
    ctx.in.sectionSelected({ section: 'pc' });
    ctx.in.htmlSurfaceChanged({ mounted: true });
    ctx.in.booted();
    await tick();
    assert.equal(loadCount, 1);

    // Create +HTML canvas: does NOT mount broken 'any' resource before loadAll.ok populates pcEntries!
    ctx.in.mutationRequested({ mutation: { kind: 'createCanvas', target: 'html' } });
    await tick(); // runMutation.ok -> enters loading (activePcTarget is still 'any')
    await tick(); // loadAll.ok populates pcEntries with target: 'html' -> mounts htmlStage!
    assert.equal(mountedStages.length, 1);
    assert.ok(mountedStages[0]!.startsWith('web.pc::html::'));
    // loadAll.ok synced pcDraft to updated server content when !pcDirty (undo/AI edit safe!)
    assert.equal(ctx.views.state().pcDraft, 'component Web { text "undone" }');

    // htmlVariantToggled syncs via effect
    ctx.in.htmlVariantToggled({ name: 'dark' });
    await tick();
    assert.equal(syncedVariants[syncedVariants.length - 1]?.dark, true);

    // Clicking save while loading is NOT dropped
    ctx.in.refreshRequested();
    assert.equal(ctx.getSnapshot().drawer.state, 'loading');
    ctx.in.pcSaveRequested();
    assert.equal(ctx.getSnapshot().drawer.state, 'saving');
    ctx.in.pcDraftEdited({ draft: 'component Web { text "typing while saving" }' });
    assert.equal(ctx.views.state().pcDraft, 'component Web { text "typing while saving" }');

    group.dispose();
  });

  it('embedSession handles 404 1s polling backoff, plugin loading, and 50ms host handoff deterministically', async () => {
    const clock = createFakeClock(5000);
    const group = createMachineGroup({ clock });
    let fetchAttempt = 0;
    const flushed: Array<{ sessionId: string; focusUri: string | null; followPrincipalId: string | null; hasFollow: boolean }> = [];

    const ctx = createEmbedSessionContext({
      pure: embedSessionPure,
      io: embedSessionIo,
      group,
      enforceProperties: true,
      ports: {
        embedHost: {
          async listSessions() {
            return [];
          },
          async openSession() {
            throw new Error('unused');
          },
          async fetchSession({ sessionId }) {
            fetchAttempt += 1;
            if (fetchAttempt === 1) {
              return { found: false, sessionId, snapshot: null };
            }
            return {
              found: true,
              sessionId,
              snapshot: { title: 'Demo' } as never,
            };
          },
          async loadPlugins() {
            return [];
          },
          flushHostHandoff(input) {
            flushed.push(input);
          },
        },
      },
    });

    ctx.in.hostFocusReceived({ uri: 'dotwork://session/s9?select=n1' });
    ctx.in.started({
      server: 'http://127.0.0.1:8651',
      openPath: null,
      sessionId: 's9',
      surface: 'inline',
    });
    await tick();
    assert.equal(ctx.getSnapshot().session.state, 'polling.backoff');
    assert.match(ctx.views.ui().waitingMessage ?? '', /Waiting for session/);

    clock.advance(1000);
    await tick(); // fetchSession attempt 2 -> loadingPlugins
    await tick(); // loadPlugins -> ready.settling (because focusUri was queued!)
    assert.equal(ctx.getSnapshot().session.state, 'ready.settling');
    assert.equal(flushed.length, 0);

    clock.advance(50);
    await tick();
    assert.equal(ctx.getSnapshot().session.state, 'ready.active');
    assert.equal(flushed.length, 1);
    assert.equal(flushed[0]?.focusUri, 'dotwork://session/s9?select=n1');

    group.dispose();
  });

  it('passes non-vacuous autoVerifyContext chaos fuzzing with strict requiredStates across all 4 Desktop contexts', async () => {
    const DESKTOP_OPAQUE_SAMPLES: Record<string, readonly unknown[]> = {
      BrowserFile: [{ name: 'ref.png', size: 128, type: 'image/png' }],
      ContextMenuState: [{ x: 10, y: 20, projectId: 'p1' }],
      DesktopInfo: [{ version: '0.1.0', platform: 'macos', serverUrl: 'http://127.0.0.1:8651' }],
      ExportDotworkResult: [{ ok: true, path: '/tmp/out.dotwork', bytes: 1024 }],
      ExportFormState: [{ format: 'dotwork', includeAssets: true }],
      GalleryProjectCard: [{ id: 'p1', name: 'Demo', kind: 'pc', sessionId: 's1', updatedAtMs: 1 }],
      OpenedTab: [{ sessionId: 's1', projectId: 'p1', title: 'Demo', kind: 'pc' }],
      RenderEnginePlugin: [{ id: 'html', name: 'HTML', version: '1.0.0' }],
      StudioExportProgress: [{ phase: 'running', percent: 50 }],
      StudioSessionSnapshot: [{ sessionId: 's1', rev: 1 }],
      CreatedFromMediaReply: [{ sessionId: 's2', projectId: 'p2', title: 'Imported' }],
      DropActionSpec: [{ kind: 'import', label: 'Import' }],
      PendingDropAction: [{ files: [], x: 0, y: 0 }],
      SynthesisProgressState: [{ phase: 'running', step: 1, total: 3 }],
      ConversationMessage: [{ id: 'm1', role: 'user', text: 'Hi', atMs: 1 }],
      HistoryCheckpointItem: [{ id: 'h1', label: 'Checkpoint', atMs: 1 }],
      NodeRect: [{ id: 'n1', x: 0, y: 0, width: 100, height: 50 }],
      PcDiagnostic: [{ severity: 'warning', message: 'ok', file: 'app.pc', line: 1 }],
      PcEntrypoint: [{ path: 'app.pc', active: true }],
      PcIndexSummary: [{ components: [], tokens: [] }],
      ProjectSourceItem: [{ id: 'src1', name: 'ref.png', url: '/ref.png' }],
      StyleSuggestionSet: [{ items: [] }],
      EmbedResolvedSession: [{ sessionId: 's1', serverBase: 'http://127.0.0.1:8651' }],
      EmbedSessionListItem: [{ sessionId: 's1', title: 'Demo' }],
    };

    const desktopReport = await autoVerifyContext(DesktopSpec, desktopPure, {
      steps: 1000,
      seed: 101,
      valueSamples: DESKTOP_OPAQUE_SAMPLES,
      requiredStates: [
        'lifecycle.active',
        'gallery.loading',
        'gallery.ready',
        'tabs.home',
        'tabs.viewingTab',
        'overlays.none',
        'overlays.drawer',
        'overlays.exportPopover',
        'overlays.contextMenu',
        'notice.showing',
        'exportJob.running',
        'exportJob.finished',
      ],
    });
    assert.ok(
      desktopReport.propertyMutationCatches[
        'viewingTab sessionId always exists in tabs and closed tabs leak no session maps'
      ] >= 1,
    );
    assert.ok(
      desktopReport.propertyMutationCatches[
        'contextMenuClosed always returns contextMenu to none and archive actions close contextMenu'
      ] >= 1,
    );
    assert.ok(
      desktopReport.propertyMutationCatches[
        'exportJobDismissed always returns exportJob to idle'
      ] >= 1,
    );

    const mediaReport = await autoVerifyContext(DesktopMediaSpec, desktopMediaPure, {
      steps: 2000,
      seed: 202,
      valueSamples: DESKTOP_OPAQUE_SAMPLES,
      requiredStates: [
        'pipeline.idle.ready',
        'pipeline.ingesting',
        'pipeline.confirmingStyle',
        'pipeline.synthesizing',
        'pipeline.settling',
        'pipeline.confirmingDropAction',
        'pipeline.runningPipeline.stepping',
      ],
    });
    assert.ok(
      mediaReport.propertyMutationCatches[
        'mediaBusy is true only in ingesting, synthesizing, or settling and dropActionDismissed exits confirmingDropAction'
      ] >= 1,
    );

    const drawerReport = await autoVerifyContext(ProjectDrawerSpec, projectDrawerPure, {
      steps: 600,
      seed: 303,
      valueSamples: DESKTOP_OPAQUE_SAMPLES,
      requiredStates: [
        'drawer.idle',
        'drawer.loading',
        'drawer.ready',
        'drawer.saving',
        'drawer.mutating',
      ],
    });
    assert.ok(
      drawerReport.propertyMutationCatches[
        'save clears pcDirty and htmlCompiled resets htmlPatchCount'
      ] >= 1,
    );

    const embedReport = await autoVerifyContext(EmbedSessionSpec, embedSessionPure, {
      steps: 800,
      seed: 404,
      valueSamples: DESKTOP_OPAQUE_SAMPLES,
      requiredStates: [
        'session.idle',
        'session.launcher',
        'session.opening',
        'session.polling.fetching',
        'session.polling.backoff',
        'session.loadingPlugins',
        'session.ready.active',
        'session.failed',
      ],
    });
    assert.ok(
      embedReport.propertyMutationCatches[
        'ready always holds a resolved session and error phase always carries an error message'
      ] >= 1,
    );
  });

  it('Adversarial P1 #7: windowFocused gallery refresh launches loadGallery exactly once without self-aborting', async () => {
    let loadGalleryCalls = 0;
    let abortedCalls = 0;
    let onWindowFocused: (() => void) | null = null;
    const host: DesktopCombinedHostPort = {
      ...noopDesktopHostPort,
      subscribeNativeEvents(cbs) {
        onWindowFocused = cbs.onWindowFocused;
        return () => {
          onWindowFocused = null;
        };
      },
      async loadGallery(signal) {
        loadGalleryCalls += 1;
        signal.addEventListener('abort', () => {
          abortedCalls += 1;
        });
        await new Promise((r) => setTimeout(r, 15));
        return noopDesktopHostPort.loadGallery(signal);
      },
    };
    const m = createDesktopMachine({ host });
    m.desktop.in.booted();
    await new Promise((r) => setTimeout(r, 30));
    assert.equal(loadGalleryCalls, 1);
    assert.equal(abortedCalls, 0);

    (onWindowFocused as (() => void) | null)?.();
    await new Promise((r) => setTimeout(r, 30));
    assert.equal(loadGalleryCalls, 2, 'single refresh must launch loadGallery exactly once');
    assert.equal(abortedCalls, 0, 'single refresh must never self-abort');
    m.dispose();
  });

  it('P0 menuAction isolation: Cmd+Z / Cmd+S keep drawer open and never trigger closeTab, gallery reload, or plugin refetch', async () => {
    let menuCb: ((action: string) => void) | null = null;
    let loadGalleryCalls = 0;
    let loadPluginsCalls = 0;
    let closeTabCalls = 0;
    let saveTabCalls = 0;
    const studioCommands: string[] = [];

    const tab: OpenedTab = {
      sessionId: 'sess-menu',
      endpoint: 'http://127.0.0.1:8651/api/dotwork/sessions/sess-menu',
      title: 'Demo',
      path: '/tmp/demo.dotproj',
      engine: 'brushwork',
      targetId: 'dotwork/brushwork',
      renderModuleId: null,
    };

    const host: DesktopCombinedHostPort = {
      ...noopDesktopHostPort,
      async loadGallery() {
        loadGalleryCalls += 1;
        return {
          info: { version: '1.0.0', projectsDir: '/tmp', port: 8651 } as never,
          projects: [],
          initialOpenPath: null,
          initialDeepLink: null,
        };
      },
      async openProject() {
        return { opened: tab, sessionId: tab.sessionId, notice: null, deepLinkUrl: null };
      },
      async loadCustomPlugins() {
        loadPluginsCalls += 1;
        return [];
      },
      async closeTab() {
        closeTabCalls += 1;
      },
      async saveTab() {
        saveTabCalls += 1;
        return { saved: true, filename: 'demo.dotproj' };
      },
      executeStudioCommand(_sid, action) {
        studioCommands.push(action);
      },
      subscribeNativeEvents(cbs) {
        menuCb = cbs.onMenuAction;
        return () => {
          menuCb = null;
        };
      },
    };

    const m = createDesktopMachine({ host, enforceProperties: true });
    m.desktop.in.booted();
    await tick();
    m.desktop.in.projectOpenRequested({ path: '/tmp/demo.dotproj' });
    await tick();
    await tick();
    m.desktop.in.projectDrawerToggled({ open: true });
    assert.equal(m.getState().projectDrawerOpen, true);

    const galleryBefore = loadGalleryCalls;
    const pluginsBefore = loadPluginsCalls;

    // Cmd+Z (edit.undo) must only invoke executeStudioCommand
    (menuCb as ((action: string) => void) | null)?.('edit.undo');
    await tick();
    await tick();
    assert.deepEqual(studioCommands, ['edit.undo']);
    assert.equal(closeTabCalls, 0, 'Cmd+Z must never invoke closeTab');
    assert.equal(m.getState().projectDrawerOpen, true, 'Cmd+Z must keep project drawer open');
    assert.equal(loadGalleryCalls, galleryBefore, 'Cmd+Z must not reload gallery');
    assert.equal(loadPluginsCalls, pluginsBefore, 'Cmd+Z must not refetch custom plugins');

    // Cmd+S (file.save) must save without closing drawer or refetching plugins
    (menuCb as ((action: string) => void) | null)?.('file.save');
    await tick();
    await tick();
    assert.equal(saveTabCalls, 1);
    assert.equal(closeTabCalls, 0);
    assert.equal(m.getState().projectDrawerOpen, true, 'Cmd+S must keep project drawer open');
    assert.equal(loadPluginsCalls, pluginsBefore, 'Cmd+S must not refetch custom plugins');

    m.dispose();
  });

  it('P1 revision-based dirty tracking & gallery action FIFO queue preserve concurrent edits and actions', async () => {
    const tab: OpenedTab = {
      sessionId: 'sess-rev',
      endpoint: 'http://127.0.0.1:8651/api/dotwork/sessions/sess-rev',
      title: 'Rev',
      path: '/tmp/rev.dotproj',
      engine: 'brushwork',
      targetId: 'dotwork/brushwork',
      renderModuleId: null,
    };
    const saveResolvers: Array<() => void> = [];
    const galleryActions: string[] = [];
    const galleryResolvers: Array<() => void> = [];

    const host: DesktopCombinedHostPort = {
      ...noopDesktopHostPort,
      async loadGallery() {
        return {
          info: { version: '1.0.0', projectsDir: '/tmp', port: 8651 } as never,
          projects: [],
          initialOpenPath: null,
          initialDeepLink: null,
        };
      },
      async openProject() {
        return { opened: tab, sessionId: tab.sessionId, notice: null, deepLinkUrl: null };
      },
      saveTab() {
        return new Promise((resolve) => {
          saveResolvers.push(() => resolve({ saved: true, filename: 'rev.dotproj' }));
        });
      },
      runGalleryAction(action) {
        galleryActions.push(`${action.kind}:${'path' in action ? action.path : ''}`);
        return new Promise((resolve) => {
          galleryResolvers.push(() => resolve({ closedPaths: [], notice: null }));
        });
      },
    };

    const m = createDesktopMachine({ host, enforceProperties: true });
    m.desktop.in.booted();
    await tick();
    m.desktop.in.projectOpenRequested({ path: '/tmp/rev.dotproj' });
    await tick();

    // Edit #1 -> start save #1 -> Edit #2 arrives while save #1 is in flight!
    m.desktop.in.tabDirtyMarked({ sessionId: tab.sessionId });
    m.desktop.in.tabSaveRequested({ tab, sessionId: tab.sessionId });
    assert.equal(saveResolvers.length, 1);
    m.desktop.in.tabDirtyMarked({ sessionId: tab.sessionId });

    // Resolve save #1 -> tab MUST remain dirty because Edit #2 occurred after save #1 launched!
    saveResolvers.shift()!();
    await tick();
    assert.equal(
      m.getState().dirtyByTab[tab.sessionId],
      true,
      'tab must stay dirty when edits occurred during in-flight save',
    );

    // Save #2 persists Edit #2 -> clears dirty cleanly.
    m.desktop.in.tabSaveRequested({ tab, sessionId: tab.sessionId });
    saveResolvers.shift()!();
    await tick();
    assert.equal(m.getState().dirtyByTab[tab.sessionId], undefined);

    // Rapid gallery actions serialize FIFO without dropping the second action!
    const p1 = { path: '/tmp/a.dotproj', title: 'A', isArchived: false } as never;
    const p2 = { path: '/tmp/b.dotproj', title: 'B', isArchived: true } as never;
    m.desktop.in.archiveProjectRequested({
      queueKey: 'gallery',
      kind: 'archive',
      project: p1,
      path: '/tmp/a.dotproj',
      title: 'A',
    });
    m.desktop.in.deleteProjectPermanentRequested({
      queueKey: 'gallery',
      kind: 'deletePermanent',
      project: p2,
      path: '/tmp/b.dotproj',
      title: 'B',
    });
    assert.deepEqual(galleryActions, ['archive:/tmp/a.dotproj']);
    galleryResolvers.shift()!();
    await tick();
    await tick();
    assert.deepEqual(galleryActions, ['archive:/tmp/a.dotproj', 'deletePermanent:/tmp/b.dotproj']);
    galleryResolvers.shift()!();
    await tick();

    m.dispose();
  });

  it('P1 ProjectDrawer preserves pcDirty when user types during an in-flight savePc', async () => {
    const group = createMachineGroup({ clock: createFakeClock() });
    let diskContent = 'v1';
    let resolveSave: (() => void) | null = null;
    const ctx = createProjectDrawerContext({
      pure: projectDrawerPure,
      io: projectDrawerIo,
      group,
      enforceProperties: true,
      ports: {
        drawerHost: {
          async loadAll() {
            return {
              sources: [],
              suggestions: null,
              pcEntries: [{ path: 'main.pc', target: 'html', isDom: true } as never],
              pcFiles: { 'main.pc': diskContent },
              pcIndex: null,
              messages: [],
              history: null,
              activePcTarget: 'html',
              activePcIsDom: true,
            };
          },
          savePc(_path, draft) {
            return new Promise((resolve) => {
              resolveSave = () => {
                diskContent = draft;
                resolve({ diagnostics: [], patchesApplied: 0 });
              };
            });
          },
          async runMutation() {
            return { clearedNote: false, createdPath: null, createdContent: null, createdDiagnostics: null };
          },
          syncHtmlVariants() {},
          mountHtmlStage() {
            return () => {};
          },
        },
      },
    });

    ctx.in.booted();
    await tick();
    ctx.in.pcDraftEdited({ draft: 'v2' });
    assert.equal(ctx.views.state().pcDirty, true);

    ctx.in.pcSaveRequested();
    // User keeps typing v3 while v2 is being saved!
    ctx.in.pcDraftEdited({ draft: 'v3' });
    (resolveSave as (() => void) | null)?.();
    await tick();

    assert.equal(ctx.views.state().pcFiles['main.pc'], 'v2');
    assert.equal(ctx.views.state().pcDraft, 'v3');
    assert.equal(ctx.views.state().pcDirty, true, 'newer v3 draft must stay dirty after v2 finishes saving');

    group.dispose();
  });
});
