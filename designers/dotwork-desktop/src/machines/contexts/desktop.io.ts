import type { RenderEnginePlugin } from '@dotwork/stage-protocol';
import type {
  ExportDotworkResult,
  StudioExportProgress,
  StudioSessionSnapshot,
} from '@dotwork/studio';
import type {
  DesktopInfo,
  ExportFormState,
  GalleryProjectCard,
  OpenedTab,
} from '../../machine/types.ts';
import {
  defineDesktopIo,
  type DesktopPorts,
  type GalleryActionRequest,
  type OpenProjectRequest,
} from './desktop.gen.ts';

function isShellMenuAction(action: string): boolean {
  return (
    action === 'file.new' ||
    action === 'file.new_from_media' ||
    action === 'file.open' ||
    action === 'file.import_dotwork' ||
    action === 'file.save' ||
    action === 'file.export' ||
    action === 'view.home' ||
    action === 'file.close_tab'
  );
}

export interface DesktopNativeEventCallbacks {
  readonly onWindowFocused: () => void;
  readonly onMenuAction: (action: string) => void;
  readonly onDeepLinkReceived: (url: string) => void;
  readonly onOpenFileReceived: (path: string) => void;
  readonly onNativeDragHover: (active: boolean) => void;
  readonly onNativeFilesDropped: (paths: readonly string[]) => void;
}

export interface DesktopHostPort {
  loadGallery(signal: AbortSignal): Promise<{
    readonly info: DesktopInfo;
    readonly projects: readonly GalleryProjectCard[];
    readonly initialOpenPath: string | null;
    readonly initialDeepLink: string | null;
  }>;
  launchInitial(
    input: { readonly openPath: string | null; readonly deepLink: string | null },
    signal: AbortSignal,
  ): Promise<{
    readonly opened: OpenedTab | null;
    readonly sessionId: string | null;
    readonly deepLinkUrl: string | null;
    readonly deepLinkSessionId: string | null;
  }>;
  runGalleryAction(
    action: GalleryActionRequest,
    openTabs: readonly OpenedTab[],
    signal: AbortSignal,
  ): Promise<{ readonly closedPaths: readonly string[]; readonly notice: string | null }>;
  openProject(
    request: OpenProjectRequest,
    openTabs: readonly OpenedTab[],
    signal: AbortSignal,
  ): Promise<{
    readonly opened: OpenedTab | null;
    readonly sessionId: string | null;
    readonly notice: string | null;
    readonly deepLinkUrl: string | null;
  }>;
  closeTab(sessionId: string, signal: AbortSignal): Promise<void>;
  saveTab(
    tab: OpenedTab,
    signal: AbortSignal,
  ): Promise<{ readonly saved: boolean; readonly filename: string | null }>;
  loadCustomPlugins(
    tab: OpenedTab,
    cacheBust: number,
    signal: AbortSignal,
  ): Promise<readonly RenderEnginePlugin[]>;
  switchTabTarget(
    tab: OpenedTab,
    targetId: string,
    customPlugins: Readonly<Record<string, readonly RenderEnginePlugin[]>>,
    signal: AbortSignal,
  ): Promise<OpenedTab>;
  syncSessionMutation(
    input: {
      readonly tab: OpenedTab;
      readonly snapshot: StudioSessionSnapshot;
      readonly reason: 'resynthesized' | 'restored' | 'turn';
      readonly customPlugins: Readonly<Record<string, readonly RenderEnginePlugin[]>>;
    },
    signal: AbortSignal,
  ): Promise<{
    readonly updated: OpenedTab | null;
    readonly saved: boolean;
    readonly bumpReload: boolean;
  }>;
  executeStudioCommand(sessionId: string, action: string): void;
  dispatchDeepLink(url: string, sessionId: string): void;
  startExport(
    tab: OpenedTab,
    form: ExportFormState,
    signal: AbortSignal,
  ): Promise<{
    readonly started: boolean;
    readonly exportId: string | null;
    readonly progress: StudioExportProgress | null;
  }>;
  saveDotworkBundle(
    result: ExportDotworkResult,
    signal: AbortSignal,
  ): Promise<{ readonly notice: string | null }>;
  subscribeNativeEvents(callbacks: DesktopNativeEventCallbacks, signal: AbortSignal): () => void;
}

export interface TypedDesktopPorts extends DesktopPorts {
  readonly desktopHost: DesktopHostPort;
}

function findActiveTab(
  tabs: readonly OpenedTab[],
  activeSessionId: string | null,
): OpenedTab | null {
  if (!activeSessionId) return null;
  return tabs.find((t) => t.sessionId === activeSessionId) ?? null;
}

export const desktopIo = defineDesktopIo<TypedDesktopPorts>({
  effects: {
    async loadGallery(_input, ctx) {
      try {
        const res = await ctx.desktopHost.loadGallery(ctx.signal);
        return ctx.ok(res.info, res.projects, res.initialOpenPath, res.initialDeepLink);
      } catch (err) {
        return ctx.fail(err instanceof Error ? err.message : String(err));
      }
    },

    async launchInitial(_input, ctx) {
      try {
        const openPath = ctx.data.gallery.pendingBootOpenPath;
        const deepLink = ctx.data.gallery.pendingBootDeepLink;
        if (!openPath && !deepLink) {
          return ctx.ok(null, null, null, null);
        }
        const res = await ctx.desktopHost.launchInitial({ openPath, deepLink }, ctx.signal);
        return ctx.ok(res.opened, res.sessionId, res.deepLinkUrl, res.deepLinkSessionId);
      } catch (err) {
        return ctx.fail(err instanceof Error ? err.message : String(err));
      }
    },

    async runGalleryAction(input, ctx) {
      try {
        let action: GalleryActionRequest | null = null;
        if (input.kind === 'archive') {
          action = { kind: 'archive', path: input.path, title: input.title };
        } else if (input.kind === 'restore') {
          action = { kind: 'restore', path: input.path, title: input.title };
        } else if (input.kind === 'deletePermanent') {
          action = { kind: 'deletePermanent', path: input.path, title: input.title };
        } else if (input.kind === 'revealInFinder') {
          action = { kind: 'revealInFinder', path: input.path };
        } else if (input.kind === 'emptyArchive') {
          const archivedPaths = ctx.data.gallery.projects
            .filter((p) => p.isArchived)
            .map((p) => p.path);
          action =
            archivedPaths.length > 0 ? { kind: 'emptyArchive', paths: archivedPaths } : null;
        }
        if (!action) return ctx.ok([], null);
        const res = await ctx.desktopHost.runGalleryAction(
          action,
          ctx.data.tabs.tabs,
          ctx.signal,
        );
        return ctx.ok(res.closedPaths, res.notice);
      } catch (err) {
        return ctx.fail(err instanceof Error ? err.message : String(err));
      }
    },

    async openProject(_input, ctx) {
      try {
        const request = ctx.data.tabs.pendingOpen;
        if (!request) return ctx.ok(null, null, null, null);
        const res = await ctx.desktopHost.openProject(request, ctx.data.tabs.tabs, ctx.signal);
        return ctx.ok(res.opened, res.sessionId, res.notice, res.deepLinkUrl);
      } catch (err) {
        return ctx.fail(err instanceof Error ? err.message : String(err));
      }
    },

    async closeTab(input, ctx) {
      try {
        const sessionId = input.sessionId;
        if (!sessionId) return ctx.ok('');
        await ctx.desktopHost.closeTab(sessionId, ctx.signal);
        return ctx.ok(sessionId);
      } catch (err) {
        return ctx.fail(err instanceof Error ? err.message : String(err));
      }
    },

    async saveTab(input, ctx) {
      try {
        const tab = input.tab;
        if (!tab) return ctx.ok(false, '', null, 0);
        const savedRev = ctx.data.tabs.editRevByTab[tab.sessionId] ?? 0;
        const res = await ctx.desktopHost.saveTab(tab, ctx.signal);
        return ctx.ok(res.saved, tab.sessionId, res.filename, savedRev);
      } catch (err) {
        return ctx.fail(err instanceof Error ? err.message : String(err));
      }
    },

    async loadCustomPlugins(_input, ctx) {
      try {
        const tab = findActiveTab(ctx.data.tabs, ctx.data.activeSessionId);
        if (!tab) return ctx.ok('', []);
        const plugins = await ctx.desktopHost.loadCustomPlugins(
          tab,
          ctx.data.drawerRefreshToken,
          ctx.signal,
        );
        return ctx.ok(tab.sessionId, plugins);
      } catch (err) {
        return ctx.fail(err instanceof Error ? err.message : String(err));
      }
    },

    async switchTabTarget(input, ctx) {
      try {
        const updated = await ctx.desktopHost.switchTabTarget(
          input.tab,
          input.targetId,
          ctx.data.tabs.customPluginsBySession,
          ctx.signal,
        );
        return ctx.ok(input.sessionId, updated);
      } catch (err) {
        return ctx.fail(err instanceof Error ? err.message : String(err));
      }
    },

    async syncSessionMutation(input, ctx) {
      try {
        const savedRev = ctx.data.tabs.editRevByTab[input.sessionId] ?? 0;
        const res = await ctx.desktopHost.syncSessionMutation(
          {
            tab: input.tab,
            snapshot: input.snapshot,
            reason: input.reason,
            customPlugins: ctx.data.tabs.customPluginsBySession,
          },
          ctx.signal,
        );
        return ctx.ok(input.sessionId, res.updated, res.saved, res.bumpReload, savedRev);
      } catch (err) {
        return ctx.fail(err instanceof Error ? err.message : String(err));
      }
    },

    async executeStudioCommand(input, ctx) {
      try {
        if (!isShellMenuAction(input.action) && ctx.data.tabs.activeSessionId) {
          ctx.desktopHost.executeStudioCommand(ctx.data.tabs.activeSessionId, input.action);
        }
        return ctx.ok();
      } catch (err) {
        return ctx.fail(err instanceof Error ? err.message : String(err));
      }
    },

    async dispatchDeepLink(input, ctx) {
      try {
        ctx.desktopHost.dispatchDeepLink(input.url, input.sessionId);
        return ctx.ok();
      } catch (err) {
        return ctx.fail(err instanceof Error ? err.message : String(err));
      }
    },

    async startExport(_input, ctx) {
      try {
        const tab = findActiveTab(ctx.data.tabs.tabs, ctx.data.tabs.activeSessionId);
        if (!tab) return ctx.ok(false, null, null);
        const form = ctx.data.overlays.exportForm ?? {
          format: 'portable-html',
          duration: 3,
          fps: 24,
          loopEnabled: true,
          loopKind: 'crossfade',
          includeControls: true,
          glyphThreshold: 0.45,
        };
        const res = await ctx.desktopHost.startExport(tab, form, ctx.signal);
        return ctx.ok(res.started, res.exportId, res.progress);
      } catch (err) {
        return ctx.fail(err instanceof Error ? err.message : String(err));
      }
    },

    async saveDotworkBundle(input, ctx) {
      try {
        const res = await ctx.desktopHost.saveDotworkBundle(input.result, ctx.signal);
        return ctx.ok(res.notice);
      } catch (err) {
        return ctx.fail(err instanceof Error ? err.message : String(err));
      }
    },
  },

  resources: {
    nativeEvents(_item, ctx) {
      return ctx.desktopHost.subscribeNativeEvents(
        {
          onWindowFocused: () => ctx.emit.windowFocused(),
          onMenuAction: (action) => ctx.emit.menuAction(action),
          onDeepLinkReceived: (url) => ctx.emit.deepLinkReceived(url),
          onOpenFileReceived: (path) => ctx.emit.openFileReceived(path),
          onNativeDragHover: (active) => ctx.emit.nativeDragHover(active),
          onNativeFilesDropped: (paths) => ctx.emit.nativeFilesDropped(paths),
        },
        ctx.signal,
      );
    },
  },
});
