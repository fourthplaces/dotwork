// Stateless Tauri + HTTP + EventSource port adapter for Desktop `.machine` contexts.
// Zero mutable flags, zero timers, zero `dispatch`, zero `getState`, and every
// native listener / EventSource is strictly scoped to its `.machine` resource cleanup.

import { invoke as tauriInvoke } from '@tauri-apps/api/core';
import { listen as tauriListen } from '@tauri-apps/api/event';
import { getCurrentWebview } from '@tauri-apps/api/webview';
import {
  buildExternalStageUrl,
  createStreamSurfacePluginFromDescriptor,
  defineWebSurfacePlugin,
  generateBridgeToken,
  loadCustomEnginePlugin,
  type SurfaceRunnerDescriptor,
} from '@dotwork/code-runtime';
import {
  isSafeRelativeEnginePath,
  type RenderEnginePlugin,
} from '@dotwork/stage-protocol';
import {
  dispatchStudioDeepLink,
  type DotworkStudioHandle,
} from '@dotwork/studio/metal';
import { parseDotworkDeepLink } from './deepLink';
import {
  buildRegistryForSession,
  defaultEntryForTarget,
  inferDropSourceKind,
  resolveTargetId,
  uint8ToBase64,
} from './registry';
import type {
  CreatedFromMediaReply,
  DesktopInfo,
  GalleryProjectCard,
  OpenedTab,
  StartedExportReply,
} from './types';
import type { DesktopHostPort, DesktopNativeEventCallbacks } from '../machines/contexts/desktop.io.ts';
import type {
  DesktopMediaHostPort,
  DesktopMediaIngestResult,
} from '../machines/contexts/desktopMedia.io.ts';

export type CombinedDesktopHostPort = DesktopHostPort & DesktopMediaHostPort;

export interface CreateDesktopHostDeps {
  readonly isTauri: () => boolean;
  readonly invoke?: typeof tauriInvoke;
  readonly fetchImpl?: typeof globalThis.fetch;
  readonly getStudioHandle: (sessionId: string) => DotworkStudioHandle | null;
  readonly clearStudioHandle: (sessionId: string) => void;
  readonly getCustomPluginsBySession: () => Readonly<Record<string, readonly RenderEnginePlugin[]>>;
  readonly isViewingHome?: () => boolean;
}

function classifyPostDrop(
  tab: OpenedTab,
  firstFilename: string,
  snapshot: { sources?: unknown[]; styleSuggestions?: unknown } | undefined,
  customPluginsBySession: Readonly<Record<string, readonly RenderEnginePlugin[]>>,
): DesktopMediaIngestResult {
  if (tab.isBlank && snapshot?.styleSuggestions) {
    return {
      outcome: 'stylePicker',
      pendingMedia: {
        opened: { ...tab, isBlank: false },
        sources: (snapshot.sources ?? []) as CreatedFromMediaReply['sources'],
        styleSuggestions: snapshot.styleSuggestions as CreatedFromMediaReply['styleSuggestions'],
      },
    };
  }
  const reg = buildRegistryForSession(customPluginsBySession, tab.sessionId);
  const plugin = reg.get(resolveTargetId(tab, reg));
  const kind = inferDropSourceKind(firstFilename);
  const actions = plugin?.dropActions?.(kind) ?? [];
  if (actions.length === 1) {
    const act = actions[0]!;
    return {
      outcome: 'autoPipeline',
      autoTab: tab,
      autoSessionId: tab.sessionId,
      autoAction: act,
      autoLabel: act.label,
      autoStages: act.pipelineStages ?? [],
    };
  }
  if (actions.length >= 2) {
    return {
      outcome: 'dropPrompt',
      pendingDrop: { sessionId: tab.sessionId, filename: firstFilename, kind, actions },
    };
  }
  return { outcome: 'attachedOnly' };
}

export function createTauriDesktopHostPort(deps: CreateDesktopHostDeps): CombinedDesktopHostPort {
  const invoke = deps.invoke ?? tauriInvoke;
  const doFetch = deps.fetchImpl ?? globalThis.fetch;

  const saveDotprojBestEffort = async (tab: OpenedTab) => {
    if (!tab.path.endsWith('.dotproj')) return;
    await invoke('gallery_save', {
      sessionId: tab.sessionId,
      path: tab.path,
      previewPngBase64: null,
    }).catch(() => {});
  };

  return {
    async loadGallery() {
      if (!deps.isTauri()) {
        throw new Error('Desktop host unavailable outside Tauri');
      }
      const [info, projects] = await Promise.all([
        invoke<DesktopInfo>('desktop_info'),
        invoke<GalleryProjectCard[]>('gallery_list'),
      ]);
      return {
        info,
        projects,
        initialOpenPath: info.initialOpenPath ?? null,
        initialDeepLink: info.initialDeepLink ?? null,
      };
    },

    async launchInitial({ openPath, deepLink }) {
      let opened: OpenedTab | null = null;
      let sessionId: string | null = null;
      let deepLinkUrl: string | null = null;
      let deepLinkSessionId: string | null = null;
      if (openPath) {
        opened = await invoke<OpenedTab>('gallery_open', { path: openPath });
        sessionId = opened.sessionId;
      }
      if (deepLink) {
        const parsed = parseDotworkDeepLink(deepLink);
        if (parsed) {
          if (opened && (opened.sessionId === parsed.sessionId || parsed.sessionId === 'active')) {
            if (parsed.hasTargetParams) {
              deepLinkUrl = parsed.url;
              deepLinkSessionId = opened.sessionId;
            }
          } else {
            const attached = await invoke<OpenedTab>('gallery_attach_session', {
              sessionId: parsed.sessionId,
            });
            opened = attached;
            sessionId = attached.sessionId;
            if (parsed.hasTargetParams) {
              deepLinkUrl = parsed.url;
              deepLinkSessionId = attached.sessionId;
            }
          }
        }
      }
      return { opened, sessionId, deepLinkUrl, deepLinkSessionId };
    },

    async runGalleryAction(action, openTabs) {
      const closeIfOpen = async (path: string) => {
        const openTab = openTabs.find((t) => t.path === path);
        if (!openTab) return;
        await invoke('gallery_close', { sessionId: openTab.sessionId }).catch(() => {});
        deps.clearStudioHandle(openTab.sessionId);
      };

      switch (action.kind) {
        case 'archive': {
          await closeIfOpen(action.path);
          await invoke('gallery_archive', { path: action.path });
          return { closedPaths: [action.path], notice: `Archived "${action.title}"` };
        }
        case 'restore': {
          await invoke('gallery_restore', { path: action.path });
          return { closedPaths: [], notice: `Restored "${action.title}"` };
        }
        case 'deletePermanent': {
          await closeIfOpen(action.path);
          await invoke('gallery_delete_permanent', { path: action.path });
          return {
            closedPaths: [action.path],
            notice: `Deleted "${action.title}" permanently`,
          };
        }
        case 'emptyArchive': {
          for (const p of action.paths) {
            await closeIfOpen(p);
            await invoke('gallery_delete_permanent', { path: p });
          }
          return {
            closedPaths: action.paths,
            notice: `Permanently deleted ${action.paths.length} archived project${action.paths.length === 1 ? '' : 's'}`,
          };
        }
        case 'revealInFinder': {
          await invoke('reveal_in_finder', { path: action.path }).catch(() => {});
          return { closedPaths: [], notice: null };
        }
      }
    },

    async openProject(request, openTabs, signal) {
      const cleanupIfAborted = async (
        opened: OpenedTab | null,
      ): Promise<{
        readonly opened: OpenedTab | null;
        readonly sessionId: string | null;
        readonly notice: string | null;
        readonly deepLinkUrl: string | null;
      } | null> => {
        if (!signal.aborted) return null;
        if (opened && !openTabs.some((t) => t.sessionId === opened.sessionId)) {
          await invoke('gallery_close', { sessionId: opened.sessionId }).catch(() => {});
        }
        return { opened: null, sessionId: null, notice: null, deepLinkUrl: null };
      };
      switch (request.kind) {
        case 'openPath': {
          const opened = await invoke<OpenedTab>('gallery_open', { path: request.path });
          const aborted = await cleanupIfAborted(opened);
          if (aborted) return aborted;
          return { opened, sessionId: opened.sessionId, notice: null, deepLinkUrl: null };
        }
        case 'openFromDisk': {
          const picked = await invoke<OpenedTab | null>('pick_open_dotproj');
          if (!picked) return { opened: null, sessionId: null, notice: null, deepLinkUrl: null };
          const aborted = await cleanupIfAborted(picked);
          if (aborted) return aborted;
          const already = openTabs.find((t) => t.path === picked.path);
          if (already) {
            await invoke('gallery_close', { sessionId: picked.sessionId }).catch(() => {});
            return { opened: already, sessionId: already.sessionId, notice: null, deepLinkUrl: null };
          }
          return { opened: picked, sessionId: picked.sessionId, notice: null, deepLinkUrl: null };
        }
        case 'importDotwork': {
          const picked = await invoke<OpenedTab | null>('pick_import_dotwork');
          if (!picked) return { opened: null, sessionId: null, notice: null, deepLinkUrl: null };
          const aborted = await cleanupIfAborted(picked);
          if (aborted) return aborted;
          return { opened: picked, sessionId: picked.sessionId, notice: null, deepLinkUrl: null };
        }
        case 'create': {
          const raw = await invoke<OpenedTab>('gallery_create', {
            title: request.title,
            starter: request.starter,
          });
          const aborted = await cleanupIfAborted(raw);
          if (aborted) return aborted;
          const opened = request.starter === 'blank' ? { ...raw, isBlank: true } : raw;
          return { opened, sessionId: opened.sessionId, notice: null, deepLinkUrl: null };
        }
        case 'fromDotworkFile': {
          const buf = await request.file.arrayBuffer();
          if (signal.aborted) {
            return { opened: null, sessionId: null, notice: null, deepLinkUrl: null };
          }
          const b64 = uint8ToBase64(new Uint8Array(buf));
          const opened = await invoke<OpenedTab>('gallery_create_from_dotwork', {
            filename: request.file.name,
            dotworkBase64: b64,
          });
          const aborted = await cleanupIfAborted(opened);
          if (aborted) return aborted;
          return {
            opened,
            sessionId: opened.sessionId,
            notice: `Created project from ${request.file.name}`,
            deepLinkUrl: null,
          };
        }
        case 'deepLink': {
          const parsed = parseDotworkDeepLink(request.rawUrl);
          if (!parsed) return { opened: null, sessionId: null, notice: null, deepLinkUrl: null };
          const attached = await invoke<OpenedTab>('gallery_attach_session', {
            sessionId: parsed.sessionId,
          });
          const aborted = await cleanupIfAborted(attached);
          if (aborted) return aborted;
          return {
            opened: attached,
            sessionId: attached.sessionId,
            notice: null,
            deepLinkUrl: parsed.hasTargetParams ? parsed.url : null,
          };
        }
      }
    },

    async closeTab(sessionId) {
      await invoke('gallery_close', { sessionId }).catch(() => {});
      deps.clearStudioHandle(sessionId);
    },

    async saveTab(tab) {
      const preview = deps.getStudioHandle(tab.sessionId)?.capturePreviewPng() ?? null;
      await invoke('gallery_save', {
        sessionId: tab.sessionId,
        path: tab.path,
        previewPngBase64: preview,
        explicit: true,
      });
      return { saved: true, filename: tab.path.split('/').pop() ?? tab.title };
    },

    async loadCustomPlugins(tab, cacheBust, signal) {
      const res = await doFetch(`${tab.endpoint}/engines`, { signal });
      if (!res.ok) return [];
      const body = await res.json();
      if (!body?.ok) return [];
      const customList = (body.engines?.customEngines ?? []) as Array<{
        targetId: string;
        entryPath?: string | null;
      }>;
      const loaded: RenderEnginePlugin[] = [];
      for (const item of customList) {
        if (signal.aborted) return [];
        if (!item.entryPath || !isSafeRelativeEnginePath(item.entryPath)) continue;
        try {
          const esmUrl = `${tab.endpoint}/engines-esm/${encodeURI(item.entryPath)}`;
          const plugin = await loadCustomEnginePlugin(esmUrl, { cacheBust });
          loaded.push(plugin);
        } catch {
          // Individual custom engine load failures stay isolated.
        }
      }
      try {
        const snapRes = await doFetch(tab.endpoint, { signal });
        if (snapRes.ok) {
          const snapBody = (await snapRes.json()) as {
            snapshot?: {
              activePcPath?: string | null;
              targetId?: string | null;
              surfaceRunner?: SurfaceRunnerDescriptor | null;
              surfaceWeb?: { stageUrl?: string | null; sandbox?: string | null } | null;
            };
            activePcPath?: string | null;
            targetId?: string | null;
            surfaceRunner?: SurfaceRunnerDescriptor | null;
            surfaceWeb?: { stageUrl?: string | null; sandbox?: string | null } | null;
          };
          const snap = snapBody.snapshot ?? snapBody;
          const pcPath = snap?.activePcPath ?? tab.activePcPath ?? null;
          const isSkinOrBrushwork =
            snap?.targetId === 'dotwork/skin' || snap?.targetId === 'dotwork/brushwork';
          if (snap?.surfaceRunner && pcPath) {
            const streamPlugin = createStreamSurfacePluginFromDescriptor(
              snap.surfaceRunner,
              tab.endpoint,
              pcPath,
            );
            const idx = loaded.findIndex((p) => p.targetId === snap.surfaceRunner!.targetId);
            if (idx >= 0) loaded[idx] = streamPlugin;
            else loaded.push(streamPlugin);
          } else if (snap?.surfaceWeb?.stageUrl && pcPath && !isSkinOrBrushwork) {
            const stageTargetId =
              snap.targetId && snap.targetId !== 'any' ? snap.targetId : 'html';
            const stageUrl = snap.surfaceWeb.stageUrl;
            const stageSandbox = snap.surfaceWeb.sandbox ?? undefined;
            const hostStagePlugin = defineWebSurfacePlugin({
              targetId: stageTargetId,
              label: 'Host Web Stage',
              resolveSurface: () => {
                const bridgeToken = generateBridgeToken();
                return {
                  sessionId: tab.sessionId,
                  bridgeToken,
                  sandbox: stageSandbox,
                  surfaceUrl: buildExternalStageUrl({
                    stageUrl,
                    sessionId: tab.sessionId,
                    entryPath: pcPath,
                    mode: 'design',
                    parentOrigin:
                      typeof window !== 'undefined' ? window.location.origin : undefined,
                    bridgeToken,
                  }),
                };
              },
            });
            const idx = loaded.findIndex((p) => p.targetId === stageTargetId);
            if (idx >= 0) loaded[idx] = hostStagePlugin;
            else loaded.push(hostStagePlugin);
          }
        }
      } catch {
        // Optional surface discovery.
      }
      return loaded;
    },

    async switchTabTarget(tab, targetId, customPlugins, signal) {
      const pcRes = await doFetch(`${tab.endpoint}/pc`, { signal }).then((r) => r.json());
      const existingCanvases = (pcRes?.index?.canvases ?? []) as Array<{
        path: string;
        target: string;
      }>;
      let canvasPath = existingCanvases.find((c) => c.target === targetId)?.path;
      if (!canvasPath) {
        const created = await doFetch(`${tab.endpoint}/pc/canvas`, {
          method: 'POST',
          headers: { 'Content-Type': 'application/json' },
          body: JSON.stringify({ target: targetId, author: 'designer' }),
          signal,
        }).then((r) => r.json());
        if (!created.ok) {
          throw new Error(created.error ?? `Failed to create ${targetId} canvas`);
        }
        canvasPath = typeof created.path === 'string' ? created.path : undefined;
        await saveDotprojBestEffort(tab);
      }
      const reg = buildRegistryForSession(customPlugins, tab.sessionId);
      const cap = reg.get(targetId)?.capabilities;
      const surfaceKind = cap?.surfaceKind ?? 'dom';
      const inferredEngine =
        surfaceKind === 'dom'
          ? 'html'
          : cap?.clockModel === 'scrubbable'
            ? 'render-module'
            : 'particle';
      return {
        ...tab,
        isBlank: false,
        targetId,
        engine: inferredEngine,
        renderModuleId:
          inferredEngine === 'render-module' ? (tab.renderModuleId ?? 'currents-wgsl') : null,
        activePcPath: canvasPath ?? defaultEntryForTarget(targetId, reg),
      };
    },

    async syncSessionMutation({ tab, snapshot, reason, customPlugins }) {
      const nextEngine = snapshot.engine ?? tab.engine;
      const nextRenderModuleId =
        snapshot.renderModuleId !== undefined ? snapshot.renderModuleId : tab.renderModuleId;
      const reg = buildRegistryForSession(customPlugins, tab.sessionId);
      const nextTargetId = resolveTargetId(
        { targetId: tab.targetId, engine: nextEngine, renderModuleId: nextRenderModuleId },
        reg,
      );
      const nextPcPath = tab.activePcPath ?? defaultEntryForTarget(nextTargetId, reg);
      const bumpReload = reason === 'resynthesized' || reason === 'restored';
      const updated: OpenedTab | null = bumpReload
        ? {
            ...tab,
            engine: nextEngine,
            renderModuleId: nextRenderModuleId,
            targetId: nextTargetId,
            activePcPath: nextPcPath,
            isBlank: false,
          }
        : null;
      let saved = false;
      if (tab.path.endsWith('.dotproj')) {
        const preview = bumpReload
          ? null
          : (deps.getStudioHandle(tab.sessionId)?.capturePreviewPng() ?? null);
        saved = await invoke('gallery_save', {
          sessionId: tab.sessionId,
          path: tab.path,
          previewPngBase64: preview,
        })
          .then(() => true)
          .catch(() => false);
      }
      return { updated, saved, bumpReload };
    },

    executeStudioCommand(sessionId, action) {
      deps.getStudioHandle(sessionId)?.executeCommand(action);
    },

    dispatchDeepLink(url, sessionId) {
      dispatchStudioDeepLink(url, sessionId);
    },

    async startExport(tab, form) {
      const loopMode = !form.loopEnabled
        ? { mode: 'none' }
        : form.loopKind === 'crossfade'
          ? { mode: 'crossfade', overlap_ratio: 0.2 }
          : { mode: form.loopKind };
      const started = await invoke<StartedExportReply | null>('export_session_artifact', {
        sessionId: tab.sessionId,
        request: {
          format: form.format,
          timeline: {
            durationSecs: form.duration,
            fps: form.fps,
            warmupSecs: 0.5,
            loopMode,
          },
          includeControls: form.includeControls,
          glyphThreshold: form.glyphThreshold,
        },
      });
      if (!started) {
        return { started: false, exportId: null, progress: null };
      }
      return {
        started: true,
        exportId: started.exportId,
        progress: {
          exportId: started.exportId,
          sessionId: tab.sessionId,
          format: form.format,
          phase: 'preparing',
          progress: 0.04,
          filename: started.filename,
          path: started.path,
          message: `Preparing ${started.filename}…`,
        },
      };
    },

    async saveDotworkBundle(result) {
      const savedPath = await invoke<string | null>('save_exported_dotwork', {
        filename: result.filename,
        dotworkBase64: uint8ToBase64(result.bytes),
      });
      return { notice: savedPath ? `Exported ${savedPath.split('/').pop()}` : null };
    },

    subscribeNativeEvents(callbacks: DesktopNativeEventCallbacks, signal: AbortSignal) {
      let disposed = signal.aborted; // @wall-allow: subscription-cleanup
      const cleanups: Array<() => void> = [];

      const registerAsyncCleanup = (promise: Promise<() => void>) => {
        void promise
          .then((unlisten) => {
            if (disposed || signal.aborted) unlisten();
            else cleanups.push(unlisten);
          })
          .catch(() => {});
      };

      if (typeof window !== 'undefined') {
        const onFocus = () => {
          if (disposed) return;
          if (deps.isViewingHome && !deps.isViewingHome()) return;
          callbacks.onWindowFocused();
        };
        window.addEventListener('focus', onFocus);
        cleanups.push(() => window.removeEventListener('focus', onFocus));
      }

      if (deps.isTauri()) {
        registerAsyncCleanup(
          tauriListen<string>('menu-action', (event) => {
            if (!disposed && typeof event.payload === 'string') {
              callbacks.onMenuAction(event.payload);
            }
          }),
        );
        registerAsyncCleanup(
          tauriListen<string>('dotwork://open-url', (event) => {
            if (!disposed && typeof event.payload === 'string') {
              callbacks.onDeepLinkReceived(event.payload);
            }
          }),
        );
        registerAsyncCleanup(
          tauriListen<string>('dotwork://open-file', (event) => {
            if (!disposed && typeof event.payload === 'string') {
              callbacks.onOpenFileReceived(event.payload);
            }
          }),
        );
        registerAsyncCleanup(
          getCurrentWebview().onDragDropEvent((event) => {
            if (disposed) return;
            const payload = event.payload;
            if (payload.type === 'enter' || payload.type === 'over') {
              callbacks.onNativeDragHover(true);
            } else if (payload.type === 'leave') {
              callbacks.onNativeDragHover(false);
            } else if (payload.type === 'drop') {
              callbacks.onNativeDragHover(false);
              const paths = payload.paths ?? [];
              if (paths.length > 0) {
                callbacks.onNativeFilesDropped(paths);
              }
            }
          }),
        );
      }

      return () => {
        disposed = true;
        for (const fn of cleanups) fn();
        cleanups.length = 0;
      };
    },

    // ---- DesktopMediaHostPort ----
    async ingestMedia(request, signal) {
      switch (request.kind) {
        case 'fromMediaDialog': {
          const reply = await invoke<CreatedFromMediaReply | null>('pick_create_from_media');
          return reply ? { outcome: 'stylePicker', pendingMedia: reply } : { outcome: 'cancelled' };
        }
        case 'droppedGalleryFiles': {
          const { files } = request;
          if (files.length === 1 && files[0]!.name.toLowerCase().endsWith('.dotwork')) {
            const file = files[0]!;
            const buf = await file.arrayBuffer();
            const opened = await invoke<OpenedTab>('gallery_create_from_dotwork', {
              filename: file.name,
              dotworkBase64: uint8ToBase64(new Uint8Array(buf)),
            });
            return { outcome: 'openedTab', openedTab: opened, openedSessionId: opened.sessionId };
          }
          const payloads = await Promise.all(
            files.map(async (f) => ({
              filename: f.name,
              dataBase64: uint8ToBase64(new Uint8Array(await f.arrayBuffer())),
              mediaType: f.type || null,
            })),
          );
          const reply = await invoke<CreatedFromMediaReply>('gallery_create_from_attachments', {
            title: null,
            files: payloads,
          });
          return { outcome: 'stylePicker', pendingMedia: reply };
        }
        case 'droppedTabFiles': {
          const attachments = await Promise.all(
            request.files.map(async (f) => ({
              filename: f.name,
              dataBase64: uint8ToBase64(new Uint8Array(await f.arrayBuffer())),
              mediaType: f.type || null,
            })),
          );
          const res = await doFetch(`${request.tab.endpoint}/sources`, {
            method: 'POST',
            headers: { 'Content-Type': 'application/json' },
            body: JSON.stringify({
              attachments,
              replace: Boolean(request.tab.isBlank),
              author: 'designer',
            }),
            signal,
          }).then((r) => r.json());
          if (!res.ok) throw new Error(res.error ?? 'Failed to attach media');
          await saveDotprojBestEffort(request.tab);
          return classifyPostDrop(
            request.tab,
            request.files[0]!.name,
            res.snapshot,
            deps.getCustomPluginsBySession(),
          );
        }
        case 'pickTabMedia': {
          const picked = await invoke<Record<string, unknown> | null>('pick_add_media_to_session', {
            sessionId: request.tab.sessionId,
            path: request.tab.path,
          });
          if (!picked) return { outcome: 'cancelled' };
          const srcRes = await doFetch(`${request.tab.endpoint}/sources`, { signal }).then((r) =>
            r.json(),
          );
          if (srcRes.ok && srcRes.styleSuggestions) {
            return {
              outcome: 'stylePicker',
              pendingMedia: {
                opened: { ...request.tab, isBlank: false },
                sources: srcRes.sources ?? [],
                styleSuggestions: srcRes.styleSuggestions,
              },
            };
          }
          return { outcome: 'attachedOnly' };
        }
        case 'nativeDroppedPaths': {
          const attachments = request.paths.map((p) => ({
            filename: p.split('/').pop() ?? 'attachment.bin',
            path: p,
          }));
          if (request.activeTab) {
            const res = await doFetch(`${request.activeTab.endpoint}/sources`, {
              method: 'POST',
              headers: { 'Content-Type': 'application/json' },
              body: JSON.stringify({
                attachments,
                replace: Boolean(request.activeTab.isBlank),
                author: 'designer',
              }),
              signal,
            }).then((r) => r.json());
            if (!res.ok) throw new Error(res.error ?? 'Failed to attach dropped files');
            await saveDotprojBestEffort(request.activeTab);
            return classifyPostDrop(
              request.activeTab,
              attachments[0]?.filename ?? 'media.png',
              res.snapshot,
              deps.getCustomPluginsBySession(),
            );
          }
          const reply = await invoke<CreatedFromMediaReply>('gallery_create_from_attachments', {
            title: null,
            files: attachments,
          });
          return { outcome: 'stylePicker', pendingMedia: reply };
        }
      }
    },

    async applyStyle({ pending, styleId, artDirection, expectedTarget }) {
      const updated = await invoke<OpenedTab>('project_apply_style_and_save', {
        sessionId: pending.opened.sessionId,
        path: pending.opened.path,
        styleId,
        artDirection,
      });
      const reg = buildRegistryForSession(deps.getCustomPluginsBySession(), updated.sessionId);
      const targetId = expectedTarget ?? resolveTargetId(updated, reg);
      const activePcPath = updated.activePcPath ?? defaultEntryForTarget(targetId, reg);
      return {
        updated: { ...updated, isBlank: false, targetId, activePcPath },
        sessionId: updated.sessionId,
        notice: `Synthesized "${updated.title}"`,
      };
    },

    async clearPendingSources(endpoint, signal) {
      await doFetch(`${endpoint}/sources`, {
        method: 'POST',
        headers: { 'Content-Type': 'application/json' },
        body: JSON.stringify({ attachments: [], replace: true, author: 'designer' }),
        signal,
      }).catch(() => {});
    },

    async executeDropAction({ tab, action }, signal) {
      if (action.styleId) {
        const res = await doFetch(`${tab.endpoint}/synthesize`, {
          method: 'POST',
          headers: { 'Content-Type': 'application/json' },
          body: JSON.stringify({ styleId: action.styleId, author: 'designer' }),
          signal,
        }).then((r) => r.json());
        if (!res.ok) {
          throw new Error(res.error ?? `Failed to run ${action.label}`);
        }
        await saveDotprojBestEffort(tab);
        return { sessionId: tab.sessionId, synthesized: true, notice: `${action.label} complete` };
      }
      return { sessionId: tab.sessionId, synthesized: false, notice: `${action.label} applied` };
    },

    subscribeSynthesisStream(target, onProgress, signal) {
      if (typeof EventSource === 'undefined' || !target.endpoint || signal.aborted) {
        return () => {};
      }
      let es: EventSource | null = null; // @wall-allow: io-handle
      try {
        es = new EventSource(`${target.endpoint}/events`);
        es.onmessage = (ev) => {
          if (signal.aborted) return;
          try {
            const msg = JSON.parse(ev.data) as {
              type?: string;
              eventType?: string;
              payload?: {
                styleId?: string;
                styleLabel?: string;
                steps?: string[];
                stepIndex?: number;
                fraction?: number;
                detail?: string | null;
                previewDataUrl?: string | null;
              };
            };
            const evType = msg.eventType ?? msg.type;
            if (evType === 'synthesis_progress' && msg.payload) {
              const p = msg.payload;
              onProgress({
                styleId: p.styleId ?? target.styleId,
                styleLabel: p.styleLabel ?? target.styleLabel,
                stages: p.steps && p.steps.length > 0 ? p.steps : ['Synthesizing…'],
                activeIdx: typeof p.stepIndex === 'number' ? p.stepIndex : 0,
                progress: typeof p.fraction === 'number' ? p.fraction : 0.5,
                detail: p.detail ?? null,
                previewDataUrl: p.previewDataUrl ?? null,
              });
            }
          } catch {
            // Ignore non-JSON keepalives.
          }
        };
      } catch {
        // SSE optional fallback.
      }
      return () => {
        es?.close();
        es = null;
      };
    },
  };
}
