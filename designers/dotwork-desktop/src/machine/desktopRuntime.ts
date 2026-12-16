import { createDesktopContext, type DesktopContextHandle } from '../machines/contexts/desktop.gen.ts';
import { desktopIo, type DesktopHostPort } from '../machines/contexts/desktop.io.ts';
import { desktopPure } from '../machines/contexts/desktop.pure.ts';
import { createMachineGroup, type ClockPort, type MachineGroup } from '@dotwork/studio/machine-runtime';
import type { DesktopEvent } from './events.ts';
import type { DesktopState } from './state.ts';

export interface DesktopHostAdapter {
  handleEvent: (event: DesktopEvent) => void;
  dispose: () => void;
}

export type DesktopHostFactory = (ctx: {
  dispatch: (event: DesktopEvent) => void;
  getState: () => DesktopState;
}) => DesktopHostAdapter;

export interface DesktopMachineHandle {
  readonly context: DesktopContextHandle;
  readonly group: MachineGroup;
  readonly getState: () => DesktopState;
  readonly subscribe: (listener: () => void) => () => void;
  readonly dispatch: (event: DesktopEvent) => void;
  readonly dispose: () => void;
}

export function dispatchDesktopEvent(ctx: DesktopContextHandle, event: DesktopEvent): void {
  switch (event.type) {
    case 'ui/tabSelected':
      ctx.in.tabSelected({ tabId: event.tabId });
      break;
    case 'ui/navFilterSelected':
      ctx.in.navFilterSelected({ filter: event.filter });
      break;
    case 'ui/searchChanged':
      ctx.in.searchChanged({ query: event.query });
      break;
    case 'ui/contextMenuOpened':
      ctx.in.contextMenuOpened({ menu: event.menu });
      break;
    case 'ui/contextMenuClosed':
      ctx.in.contextMenuClosed();
      break;
    case 'ui/projectDrawerToggled':
      ctx.in.projectDrawerToggled({ open: event.open ?? null });
      break;
    case 'ui/exportPopoverToggled':
      ctx.in.exportPopoverToggled({ open: event.open ?? null });
      break;
    case 'ui/exportFormUpdated': {
      const current = ctx.views.state().exportForm;
      ctx.in.exportFormUpdated({ patch: { ...current, ...event.patch } });
      break;
    }
    case 'ui/exportJobDismissed':
      ctx.in.exportJobDismissed();
      break;
    case 'ui/dragStateChanged':
      ctx.in.dragStateChanged({ target: event.target, dragging: event.dragging });
      break;
    case 'ui/dropActionDismissed':
      ctx.in.dropActionDismissed();
      break;
    case 'ui/tabDirtyMarked':
      ctx.in.tabDirtyMarked({ sessionId: event.sessionId });
      break;
    case 'ui/tabRightTabChanged':
      ctx.in.tabRightTabChanged({ sessionId: event.sessionId, tab: event.tab });
      break;
    case 'ui/tabStyleApplied':
      ctx.in.tabStyleApplied({ updated: event.updated });
      break;
    case 'ui/tabReloadRequested':
      ctx.in.tabReloadRequested({ sessionId: event.sessionId });
      break;
    case 'ui/exportProgressReported':
      ctx.in.exportProgressReported({ progress: event.progress });
      break;
    case 'ui/noticeReported':
      ctx.in.noticeReported({ text: event.text });
      break;
    case 'ui/errorReported':
      ctx.in.errorReported({ text: event.text });
      break;
    case 'ui/archiveProjectRequested':
    case 'ui/restoreProjectRequested':
    case 'ui/deleteProjectPermanentRequested':
      ctx.in.archiveContextCleared();
      break;
    case 'desktop/galleryLoaded':
      ctx.in.galleryLoaded({ info: event.info, projects: event.projects });
      break;
    case 'desktop/tabOpened':
      ctx.in.tabOpened({ tab: event.tab });
      break;
    case 'desktop/tabUpdated': {
      const existing = ctx.views.state().tabs.find((t) => t.sessionId === event.sessionId);
      if (existing) {
        ctx.in.tabUpdated({
          sessionId: event.sessionId,
          patch: { ...existing, ...event.patch },
          bumpReload: Boolean(event.bumpReload),
        });
      }
      break;
    }
    case 'desktop/tabClosed':
      ctx.in.tabClosed({ sessionId: event.sessionId });
      break;
    case 'desktop/tabSaved':
      ctx.in.tabSaved({ sessionId: event.sessionId });
      break;
    case 'desktop/customPluginsLoaded':
      ctx.in.customPluginsLoaded({ sessionId: event.sessionId, plugins: event.plugins });
      break;
    case 'desktop/drawerRefreshed':
      ctx.in.drawerRefreshed();
      break;
    case 'desktop/ingestingChanged':
      ctx.in.ingestingChanged({ ingesting: event.ingesting });
      break;
    case 'desktop/pendingMediaChanged':
      ctx.in.pendingMediaChanged({ pending: event.pending });
      break;
    case 'desktop/synthesisProgressChanged':
      ctx.in.synthesisProgressChanged({ progress: event.progress });
      break;
    case 'desktop/mediaBusyChanged':
      ctx.in.mediaBusyChanged({ busy: event.busy });
      break;
    case 'desktop/pendingDropActionChanged':
      ctx.in.pendingDropActionChanged({ pending: event.pending });
      break;
    case 'desktop/pipelineRunChanged':
      ctx.in.pipelineRunChanged({ run: event.run });
      break;
    case 'desktop/exportJobExpired':
      ctx.in.exportJobExpired({ exportId: event.exportId });
      break;
    case 'desktop/noticeCleared':
      ctx.in.noticeCleared({ text: event.text });
      break;
    case 'desktop/errorCleared':
      ctx.in.errorCleared();
      break;
    default:
      break;
  }

  // Forward to host I/O effect for Tauri/HTTP side effects
  if (
    event.type !== 'desktop/exportJobExpired' &&
    event.type !== 'desktop/noticeCleared' &&
    event.type !== 'ui/noticeReported' &&
    event.type !== 'ui/exportProgressReported'
  ) {
    ctx.in.command({ event });
  }
}

export function createDesktopMachine(opts: {
  hostFactory?: DesktopHostFactory;
  clock?: ClockPort;
  enforceProperties?: boolean;
} = {}): DesktopMachineHandle {
  const group = createMachineGroup({ clock: opts.clock });
  let ctxRef: DesktopContextHandle | null = null;
  let hostAdapter: DesktopHostAdapter | null = null;

  const desktopHost: DesktopHostPort = {
    mount(_emitFact) {
      if (!opts.hostFactory) return () => {};
      const adapter = opts.hostFactory({
        dispatch: (ev) => {
          if (ctxRef) dispatchDesktopEvent(ctxRef, ev);
        },
        getState: () => ctxRef!.views.state(),
      });
      hostAdapter = adapter;
      return () => {
        adapter.dispose();
        if (hostAdapter === adapter) hostAdapter = null;
      };
    },
    handleEvent(event) {
      hostAdapter?.handleEvent(event);
    },
  };

  const context = createDesktopContext({
    pure: desktopPure,
    io: desktopIo,
    ports: { desktopHost },
    group,
    clock: opts.clock,
    enforceProperties: opts.enforceProperties ?? false,
  });
  ctxRef = context;

  return {
    context,
    group,
    getState: () => context.views.state(),
    subscribe: (listener) => context.subscribeView('state', listener),
    dispatch: (event) => dispatchDesktopEvent(context, event),
    dispose: () => group.dispose(),
  };
}
