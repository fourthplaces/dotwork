import assert from 'node:assert/strict';
import { describe, it } from 'node:test';
import { createDesktopMachine } from '../src/machine/desktopRuntime.ts';
import {
  selectActiveProjects,
  selectActiveTab,
  selectArchivedProjects,
  selectExportRunning,
  selectFilteredProjects,
} from '../src/machine/state.ts';
import type { GalleryProjectCard, OpenedTab } from '../src/machine/types.ts';
import { DesktopSpec } from '../src/machines/contexts/desktop.gen.ts';
import { desktopPure } from '../src/machines/contexts/desktop.pure.ts';
import { ProjectDrawerSpec } from '../src/machines/contexts/projectDrawer.gen.ts';
import { projectDrawerPure } from '../src/machines/contexts/projectDrawer.pure.ts';
import { autoVerifyContext, createFakeClock } from '@dotwork/studio/machine-runtime';

function makeMachine(clock = createFakeClock(1000)) {
  return createDesktopMachine({ clock, enforceProperties: true });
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

describe('Dotwork Desktop pure state machine (.machine)', () => {
  it('manages tab open, upsert reloadNonce, dirty tracking, save, and fallback on close', () => {
    const m = makeMachine();
    assert.equal(m.getState().activeTabId, 'home');
    assert.equal(selectActiveTab(m.getState()), null);

    m.dispatch({ type: 'desktop/tabOpened', tab: sampleTab({ sessionId: 's1', path: '/a.dotproj' }) });
    m.dispatch({ type: 'desktop/tabOpened', tab: sampleTab({ sessionId: 's2', path: '/b.dotproj', title: 'Lantern' }) });
    assert.equal(m.getState().tabs.length, 2);
    assert.equal(m.getState().activeTabId, 's2');
    assert.equal(selectActiveTab(m.getState())?.title, 'Lantern');

    // Re-opening same path merges and bumps reloadNonce
    m.dispatch({ type: 'desktop/tabOpened', tab: sampleTab({ sessionId: 's2', path: '/b.dotproj', title: 'Lantern v2' }) });
    assert.equal(m.getState().tabs.length, 2);
    assert.equal(selectActiveTab(m.getState())?.title, 'Lantern v2');
    assert.equal(selectActiveTab(m.getState())?.reloadNonce, 1);

    // Dirty & save lifecycle
    m.dispatch({ type: 'ui/tabDirtyMarked', sessionId: 's2' });
    assert.equal(m.getState().dirtyByTab['s2'], true);
    m.dispatch({ type: 'desktop/tabSaved', sessionId: 's2' });
    assert.equal(m.getState().dirtyByTab['s2'], false);

    // Closing active tab falls back to previous tab, then to home
    m.dispatch({ type: 'desktop/tabClosed', sessionId: 's2' });
    assert.equal(m.getState().activeTabId, 's1');
    m.dispatch({ type: 'desktop/tabClosed', sessionId: 's1' });
    assert.equal(m.getState().activeTabId, 'home');
    m.dispose();
  });

  it('filters gallery projects purely across all, recents, local, archive, and search', () => {
    const m = makeMachine();
    m.dispatch({
      type: 'desktop/galleryLoaded',
      info: {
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
      },
      projects: [
        sampleCard({ id: '1', title: 'Soul & Center', path: '/soul.dotproj', isRecent: true, isLocal: true, isArchived: false }),
        sampleCard({ id: '2', title: 'Dusk Waves', path: '/waves.dotproj', isRecent: false, isLocal: true, isArchived: false }),
        sampleCard({ id: '3', title: 'Old Draft', path: '/old.dotproj', isRecent: false, isLocal: false, isArchived: true }),
      ],
    });

    assert.equal(selectActiveProjects(m.getState()).length, 2);
    assert.equal(selectArchivedProjects(m.getState()).length, 1);

    m.dispatch({ type: 'ui/navFilterSelected', filter: 'recents' });
    assert.deepEqual(selectFilteredProjects(m.getState()).map((p) => p.id), ['1']);

    m.dispatch({ type: 'ui/navFilterSelected', filter: 'archive' });
    assert.deepEqual(selectFilteredProjects(m.getState()).map((p) => p.id), ['3']);

    m.dispatch({ type: 'ui/navFilterSelected', filter: 'all' });
    m.dispatch({ type: 'ui/searchChanged', query: 'waves' });
    assert.deepEqual(selectFilteredProjects(m.getState()).map((p) => p.id), ['2']);
    m.dispose();
  });

  it('keeps Project drawer & Export popover mutually exclusive and runs state-scoped timers for notices & exports', () => {
    const clock = createFakeClock(1000);
    const m = makeMachine(clock);
    m.dispatch({ type: 'ui/projectDrawerToggled', open: true });
    assert.equal(m.getState().projectDrawerOpen, true);
    assert.equal(m.getState().exportOpen, false);

    m.dispatch({ type: 'ui/exportPopoverToggled', open: true });
    assert.equal(m.getState().exportOpen, true);
    assert.equal(m.getState().projectDrawerOpen, false);

    m.dispatch({ type: 'ui/exportFormUpdated', patch: { format: 'gif', fps: 30, duration: 4 } });
    assert.equal(m.getState().exportForm.format, 'gif');
    assert.equal(m.getState().exportForm.fps, 30);

    // State-scoped 2800ms notice timer
    m.dispatch({ type: 'ui/noticeReported', text: 'Saved project' });
    assert.equal(m.getState().notice, 'Saved project');
    clock.advance(2799);
    assert.equal(m.getState().notice, 'Saved project');
    clock.advance(1);
    assert.equal(m.getState().notice, null);

    // State-scoped 7s exportJob auto-dismiss timer
    m.dispatch({
      type: 'ui/exportProgressReported',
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
    assert.equal(m.context.views.exportRunning(), true);

    m.dispatch({
      type: 'ui/exportProgressReported',
      progress: {
        exportId: 'exp-1',
        sessionId: 'sess-1',
        format: 'gif',
        phase: 'done',
        progress: 1,
        message: 'Saved soul.gif',
      },
    });
    assert.equal(selectExportRunning(m.getState()), false);
    assert.equal(m.getState().exportJob?.filename, 'soul.gif');
    clock.advance(7000);
    assert.equal(m.getState().exportJob, null);
    m.dispose();
  });

  it('passes autoVerifyContext chaos fuzzing & anti-vacuity on desktop and projectDrawer', async () => {
    const desktopReport = await autoVerifyContext(DesktopSpec, desktopPure, {
      steps: 600,
      seed: 101,
    });
    assert.ok(
      desktopReport.propertyMutationCatches['projectDrawerOpen and exportOpen are never both true'] >= 1,
    );
    assert.ok(
      desktopReport.propertyMutationCatches['activeTabId is home or an open tab sessionId'] >= 1,
    );

    const drawerReport = await autoVerifyContext(ProjectDrawerSpec, projectDrawerPure, {
      steps: 400,
      seed: 202,
    });
    assert.ok(
      drawerReport.propertyMutationCatches[
        'save clears pcDirty and htmlCompiled resets htmlPatchCount'
      ] >= 1,
    );
  });
});
