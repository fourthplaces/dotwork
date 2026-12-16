import type { EngineCreator } from '@fourthplaces/machine';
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
import type { DropActionSpec, RenderEnginePlugin } from '@dotwork/stage-protocol';
import { dispatchStudioDeepLink, type DotworkStudioHandle } from '@dotwork/studio';
import { parseDotworkDeepLink } from './deepLink';
import type { DesktopEvent } from './events';
import {
  buildRegistryForSession,
  defaultEntryForTarget,
  inferDropSourceKind,
  resolveTargetId,
  uint8ToBase64,
} from './registry';
import { selectActiveTab, type DesktopState } from './state';
import type {
  CreatedFromMediaReply,
  DesktopInfo,
  GalleryProjectCard,
  OpenedTab,
  StartedExportReply,
} from './types';

export interface DesktopEngineDeps {
  isTauri: () => boolean;
  invoke?: typeof tauriInvoke;
  fetchImpl?: typeof globalThis.fetch;
  getStudioHandle: (sessionId: string) => DotworkStudioHandle | null;
  clearStudioHandle: (sessionId: string) => void;
}

export const tauriDesktopEngine: EngineCreator<DesktopState, DesktopEvent, DesktopEngineDeps> = (
  { dispatch, getState },
  deps,
) => {
  const invoke = deps.invoke ?? tauriInvoke;
  const doFetch = deps.fetchImpl ?? globalThis.fetch;

  let didAutoOpen = false;
  let didInitialDeepLink = false;
  let exportClearTimer: ReturnType<typeof setTimeout> | null = null;
  const noticeTimers = new Set<ReturnType<typeof setTimeout>>();
  const cleanups: Array<() => void> = [];
  let lastCustomEngineKey = '';

  const reportError = (err: unknown) => {
    dispatch({ type: 'ui/errorReported', text: err instanceof Error ? err.message : String(err) });
  };

  const flashNotice = (text: string) => {
    dispatch({ type: 'ui/noticeReported', text });
  };

  const handleDeepLinkUrl = async (rawUrl: string) => {
    const parsed = parseDotworkDeepLink(rawUrl);
    if (!parsed) return;
    const state = getState();
    const existingTab =
      state.tabs.find((t) => t.sessionId === parsed.sessionId) ??
      (parsed.sessionId === 'active' ? selectActiveTab(state) : null);
    if (existingTab) {
      dispatch({ type: 'ui/tabSelected', tabId: existingTab.sessionId });
      if (parsed.hasTargetParams) {
        dispatchStudioDeepLink(parsed.url, existingTab.sessionId);
      }
      return;
    }
    try {
      dispatch({ type: 'desktop/errorCleared' });
      const attached = await invoke<OpenedTab>('gallery_attach_session', {
        sessionId: parsed.sessionId,
      });
      dispatch({ type: 'desktop/tabOpened', tab: attached });
      if (parsed.hasTargetParams) {
        const timer = setTimeout(() => {
          noticeTimers.delete(timer);
          dispatchStudioDeepLink(parsed.url, attached.sessionId);
        }, 120);
        noticeTimers.add(timer);
      }
    } catch (err) {
      reportError(err);
    }
  };

  const refreshGallery = async () => {
    if (!deps.isTauri()) return;
    try {
      const [meta, list] = await Promise.all([
        invoke<DesktopInfo>('desktop_info'),
        invoke<GalleryProjectCard[]>('gallery_list'),
      ]);
      dispatch({ type: 'desktop/galleryLoaded', info: meta, projects: list });
      if (!didAutoOpen && meta.initialOpenPath) {
        didAutoOpen = true;
        void openProjectPath(meta.initialOpenPath);
      }
      if (!didInitialDeepLink && meta.initialDeepLink) {
        didInitialDeepLink = true;
        void handleDeepLinkUrl(meta.initialDeepLink);
      }
    } catch (err) {
      reportError(err);
    }
  };

  const openProjectPath = async (path: string) => {
    const already = getState().tabs.find((t) => t.path === path);
    if (already) {
      dispatch({ type: 'ui/tabSelected', tabId: already.sessionId });
      return;
    }
    try {
      dispatch({ type: 'desktop/errorCleared' });
      const opened = await invoke<OpenedTab>('gallery_open', { path });
      dispatch({ type: 'desktop/tabOpened', tab: opened });
      void refreshGallery();
    } catch (err) {
      reportError(err);
    }
  };

  const closeTab = async (sessionId: string) => {
    await invoke('gallery_close', { sessionId }).catch(() => {});
    deps.clearStudioHandle(sessionId);
    dispatch({ type: 'desktop/tabClosed', sessionId });
    void refreshGallery();
  };

  const saveTab = async (tab: OpenedTab) => {
    try {
      const preview = deps.getStudioHandle(tab.sessionId)?.capturePreviewPng() ?? null;
      await invoke('gallery_save', {
        sessionId: tab.sessionId,
        path: tab.path,
        previewPngBase64: preview,
        explicit: true,
      });
      dispatch({ type: 'desktop/tabSaved', sessionId: tab.sessionId });
      flashNotice(`Saved ${tab.path.split('/').pop()}`);
      void refreshGallery();
    } catch (err) {
      reportError(err);
    }
  };

  const executeDropAction = async (tab: OpenedTab, action: DropActionSpec) => {
    dispatch({ type: 'desktop/pendingDropActionChanged', pending: null });
    const stages = action.pipelineStages ?? [];
    let stageTimer: ReturnType<typeof setInterval> | null = null;
    if (stages.length > 0) {
      dispatch({
        type: 'desktop/pipelineRunChanged',
        run: { sessionId: tab.sessionId, label: action.label, stages, activeIdx: 0 },
      });
      let idx = 0;
      stageTimer = setInterval(() => {
        idx = Math.min(idx + 1, stages.length - 1);
        const cur = getState().pipelineRun;
        if (cur && cur.sessionId === tab.sessionId) {
          dispatch({ type: 'desktop/pipelineRunChanged', run: { ...cur, activeIdx: idx } });
        }
      }, 700);
    }
    try {
      if (action.styleId) {
        const res = await doFetch(`${tab.endpoint}/synthesize`, {
          method: 'POST',
          headers: { 'Content-Type': 'application/json' },
          body: JSON.stringify({ styleId: action.styleId, author: 'designer' }),
        }).then((r) => r.json());
        if (!res.ok) {
          reportError(res.error ?? `Failed to run ${action.label}`);
          return;
        }
        if (tab.path.endsWith('.dotproj')) {
          await invoke('gallery_save', {
            sessionId: tab.sessionId,
            path: tab.path,
            previewPngBase64: null,
          }).catch(() => {});
        }
        dispatch({
          type: 'desktop/tabUpdated',
          sessionId: tab.sessionId,
          patch: { isBlank: false },
          bumpReload: true,
        });
        dispatch({ type: 'desktop/drawerRefreshed' });
        flashNotice(`${action.label} complete`);
        void refreshGallery();
      } else {
        dispatch({ type: 'desktop/drawerRefreshed' });
        flashNotice(`${action.label} applied`);
      }
    } catch (err) {
      reportError(err);
    } finally {
      if (stageTimer) clearInterval(stageTimer);
      if (getState().pipelineRun?.sessionId === tab.sessionId) {
        dispatch({ type: 'desktop/pipelineRunChanged', run: null });
      }
    }
  };

  const routePostDropForTab = (
    tab: OpenedTab,
    firstFilename: string,
    snapshot: { sources?: unknown[]; styleSuggestions?: unknown } | undefined,
  ) => {
    if (tab.isBlank && snapshot?.styleSuggestions) {
      dispatch({
        type: 'desktop/pendingMediaChanged',
        pending: {
          opened: { ...tab, isBlank: false },
          sources: (snapshot.sources ?? []) as CreatedFromMediaReply['sources'],
          styleSuggestions: snapshot.styleSuggestions as CreatedFromMediaReply['styleSuggestions'],
        },
      });
      return;
    }
    const reg = buildRegistryForSession(getState().customPluginsBySession, tab.sessionId);
    const plugin = reg.get(resolveTargetId(tab, reg));
    const kind = inferDropSourceKind(firstFilename);
    const actions = plugin?.dropActions?.(kind) ?? [];
    if (actions.length === 1) {
      void executeDropAction(tab, actions[0]!);
    } else if (actions.length >= 2) {
      dispatch({
        type: 'desktop/pendingDropActionChanged',
        pending: { sessionId: tab.sessionId, filename: firstFilename, kind, actions },
      });
    }
  };

  const loadCustomEnginesForActiveTab = async () => {
    const s = getState();
    const activeTab = selectActiveTab(s);
    if (!activeTab) return;
    const key = `${activeTab.sessionId}:${s.drawerRefreshToken}`;
    if (key === lastCustomEngineKey) return;
    lastCustomEngineKey = key;
    try {
      const res = await doFetch(`${activeTab.endpoint}/engines`);
      if (!res.ok) return;
      const body = await res.json();
      if (!body?.ok) return;
      const customList = (body.engines?.customEngines ?? []) as Array<{
        targetId: string;
        entryPath?: string | null;
      }>;
      const loaded: RenderEnginePlugin[] = [];
      const isSafeRelativeEnginePath = (raw: string): boolean => {
        const clean = raw.trim().replace(/^\/+/, '');
        if (!clean || clean.includes('..') || clean.includes('\\') || /[\0\r\n]/.test(clean)) return false;
        return /^[A-Za-z0-9._/-]+$/.test(clean);
      };
      for (const item of customList) {
        if (!item.entryPath || !isSafeRelativeEnginePath(item.entryPath)) continue;
        try {
          const esmUrl = `${activeTab.endpoint}/engines-esm/${encodeURI(item.entryPath)}`;
          const plugin = await loadCustomEnginePlugin(esmUrl, {
            cacheBust: s.drawerRefreshToken,
            onError: (err) => reportError(`Custom engine ${err.moduleName}: ${err.message}`),
          });
          loaded.push(plugin);
        } catch (err) {
          reportError(err);
        }
      }
      // Also attach any server-advertised stream surface runner (SwiftUI, Compose, external runners)
      // declaratively so Desktop streams live native previews without any target hardcoding.
      try {
        const snapRes = await doFetch(activeTab.endpoint);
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
          const pcPath = snap?.activePcPath ?? activeTab.activePcPath ?? null;
          const isSkinOrBrushwork =
            snap?.targetId === 'dotwork/skin' || snap?.targetId === 'dotwork/brushwork';
          if (snap?.surfaceRunner && pcPath) {
            const streamPlugin = createStreamSurfacePluginFromDescriptor(
              snap.surfaceRunner,
              activeTab.endpoint,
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
                  sessionId: activeTab.sessionId,
                  bridgeToken,
                  sandbox: stageSandbox,
                  surfaceUrl: buildExternalStageUrl({
                    stageUrl,
                    sessionId: activeTab.sessionId,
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
        /* stream runner discovery is optional */
      }
      dispatch({ type: 'desktop/customPluginsLoaded', sessionId: activeTab.sessionId, plugins: loaded });
    } catch {
      /* custom engine discovery is optional */
    }
  };

  const wireNativeListeners = () => {
    if (typeof window !== 'undefined') {
      const onFocus = () => {
        void refreshGallery();
      };
      window.addEventListener('focus', onFocus);
      cleanups.push(() => window.removeEventListener('focus', onFocus));
    }

    if (!deps.isTauri()) return;

    let disposed = false;
    void tauriListen<string>('menu-action', (event) => {
      if (disposed) return;
      const action = event.payload;
      const s = getState();
      const activeTab = selectActiveTab(s);
      if (action === 'file.new') {
        dispatch({
          type: 'ui/projectCreateRequested',
          title: `Untitled ${s.projects.length + 1}`,
          starter: 'blank',
        });
      } else if (action === 'file.new_from_media') {
        dispatch({ type: 'ui/createFromMediaDialogRequested' });
      } else if (action === 'file.open') {
        dispatch({ type: 'ui/openFromDiskRequested' });
      } else if (action === 'file.import_dotwork') {
        dispatch({ type: 'ui/importDotworkRequested' });
      } else if (action === 'file.save' && activeTab) {
        dispatch({ type: 'ui/tabSaveRequested', tab: activeTab });
      } else if (action === 'file.export' && activeTab) {
        dispatch({ type: 'ui/exportPopoverToggled' });
      } else if (action === 'view.home') {
        dispatch({ type: 'ui/tabSelected', tabId: 'home' });
      } else if (action === 'file.close_tab' && activeTab) {
        dispatch({ type: 'ui/tabCloseRequested', sessionId: activeTab.sessionId });
      } else if (activeTab) {
        deps.getStudioHandle(activeTab.sessionId)?.executeCommand(action);
      }
    }).then((unlisten) => {
      if (disposed) unlisten();
      else cleanups.push(unlisten);
    });

    void tauriListen<string>('dotwork://open-url', (event) => {
      if (disposed) return;
      if (typeof event.payload === 'string') {
        void handleDeepLinkUrl(event.payload);
      }
    }).then((unlisten) => {
      if (disposed) unlisten();
      else cleanups.push(unlisten);
    });

    void tauriListen<string>('dotwork://open-file', (event) => {
      if (disposed) return;
      if (typeof event.payload === 'string') {
        void openProjectPath(event.payload);
      }
    }).then((unlisten) => {
      if (disposed) unlisten();
      else cleanups.push(unlisten);
    });

    void getCurrentWebview()
      .onDragDropEvent((event) => {
        if (disposed) return;
        const s = getState();
        if (s.pendingMedia || s.mediaBusy) return;
        const activeTab = selectActiveTab(s);
        const payload = event.payload;
        if (payload.type === 'enter' || payload.type === 'over') {
          if (s.activeTabId === 'home') {
            dispatch({ type: 'ui/dragStateChanged', target: 'gallery', dragging: true });
          } else if (activeTab?.isBlank) {
            dispatch({ type: 'ui/dragStateChanged', target: 'blank', dragging: true });
          }
        } else if (payload.type === 'leave') {
          dispatch({ type: 'ui/dragStateChanged', target: 'gallery', dragging: false });
          dispatch({ type: 'ui/dragStateChanged', target: 'blank', dragging: false });
        } else if (payload.type === 'drop') {
          dispatch({ type: 'ui/dragStateChanged', target: 'gallery', dragging: false });
          dispatch({ type: 'ui/dragStateChanged', target: 'blank', dragging: false });
          const paths = payload.paths ?? [];
          if (paths.length === 0) return;

          if (
            s.activeTabId === 'home' &&
            paths.length === 1 &&
            (paths[0]!.toLowerCase().endsWith('.dotproj') ||
              paths[0]!.toLowerCase().endsWith('.pc'))
          ) {
            void openProjectPath(paths[0]!);
            return;
          }

          if (activeTab) {
            const attachments = paths.map((p) => ({
              filename: p.split('/').pop() ?? 'attachment.bin',
              path: p,
            }));
            dispatch({
              type: 'desktop/ingestingChanged',
              ingesting: {
                label:
                  attachments.length === 1
                    ? attachments[0]!.filename
                    : `${attachments.length} files`,
              },
            });
            void doFetch(`${activeTab.endpoint}/sources`, {
              method: 'POST',
              headers: { 'Content-Type': 'application/json' },
              body: JSON.stringify({
                attachments,
                replace: Boolean(activeTab.isBlank),
                author: 'designer',
              }),
            })
              .then((r) => r.json())
              .then(async (res) => {
                if (!res.ok) {
                  reportError(res.error ?? 'Failed to attach dropped files');
                  return;
                }
                if (activeTab.path.endsWith('.dotproj')) {
                  await invoke('gallery_save', {
                    sessionId: activeTab.sessionId,
                    path: activeTab.path,
                    previewPngBase64: null,
                  }).catch(() => {});
                }
                dispatch({ type: 'desktop/drawerRefreshed' });
                routePostDropForTab(
                  activeTab,
                  attachments[0]?.filename ?? 'media.png',
                  res.snapshot,
                );
                void refreshGallery();
              })
              .catch(reportError)
              .finally(() => dispatch({ type: 'desktop/ingestingChanged', ingesting: null }));
          } else {
            const files = paths.map((p) => ({
              filename: p.split('/').pop() ?? 'attachment.bin',
              path: p,
            }));
            dispatch({ type: 'desktop/mediaBusyChanged', busy: true });
            dispatch({
              type: 'desktop/ingestingChanged',
              ingesting: {
                label: files.length === 1 ? files[0]!.filename : `${files.length} files`,
              },
            });
            void invoke<CreatedFromMediaReply>('gallery_create_from_attachments', {
              title: null,
              files,
            })
              .then((reply) => {
                dispatch({ type: 'desktop/pendingMediaChanged', pending: reply });
                void refreshGallery();
              })
              .catch(reportError)
              .finally(() => {
                dispatch({ type: 'desktop/ingestingChanged', ingesting: null });
                dispatch({ type: 'desktop/mediaBusyChanged', busy: false });
              });
          }
        }
      })
      .then((unlisten) => {
        if (disposed) unlisten();
        else cleanups.push(unlisten);
      })
      .catch(() => {});

    cleanups.push(() => {
      disposed = true;
    });
  };

  return {
    handleEvent(event) {
      switch (event.type) {
        case 'ui/booted':
          wireNativeListeners();
          void refreshGallery();
          return;

        case 'ui/galleryRefreshRequested':
          void refreshGallery();
          return;

        case 'desktop/tabOpened':
        case 'ui/tabSelected':
        case 'desktop/drawerRefreshed':
          void loadCustomEnginesForActiveTab();
          return;

        case 'ui/projectOpenRequested':
          void openProjectPath(event.path);
          return;

        case 'ui/tabCloseRequested':
          void closeTab(event.sessionId);
          return;

        case 'ui/tabSaveRequested':
          void saveTab(event.tab);
          return;

        case 'ui/openFromDiskRequested':
          void (async () => {
            try {
              dispatch({ type: 'desktop/errorCleared' });
              const picked = await invoke<OpenedTab | null>('pick_open_dotproj');
              if (picked) {
                const already = getState().tabs.find((t) => t.path === picked.path);
                if (already) {
                  await invoke('gallery_close', { sessionId: picked.sessionId }).catch(() => {});
                  dispatch({ type: 'ui/tabSelected', tabId: already.sessionId });
                } else {
                  dispatch({ type: 'desktop/tabOpened', tab: picked });
                }
                void refreshGallery();
              }
            } catch (err) {
              reportError(err);
            }
          })();
          return;

        case 'ui/importDotworkRequested':
          void (async () => {
            try {
              dispatch({ type: 'desktop/errorCleared' });
              const picked = await invoke<OpenedTab | null>('pick_import_dotwork');
              if (picked) {
                dispatch({ type: 'desktop/tabOpened', tab: picked });
                void refreshGallery();
              }
            } catch (err) {
              reportError(err);
            }
          })();
          return;

        case 'ui/projectCreateRequested':
          void (async () => {
            try {
              dispatch({ type: 'desktop/errorCleared' });
              const opened = await invoke<OpenedTab>('gallery_create', {
                title: event.title,
                starter: event.starter,
              });
              dispatch({
                type: 'desktop/tabOpened',
                tab: event.starter === 'blank' ? { ...opened, isBlank: true } : opened,
              });
              void refreshGallery();
            } catch (err) {
              reportError(err);
            }
          })();
          return;

        case 'ui/createFromMediaDialogRequested':
          void (async () => {
            try {
              dispatch({ type: 'desktop/errorCleared' });
              const reply = await invoke<CreatedFromMediaReply | null>('pick_create_from_media');
              if (reply) {
                dispatch({ type: 'desktop/pendingMediaChanged', pending: reply });
                void refreshGallery();
              }
            } catch (err) {
              reportError(err);
            }
          })();
          return;

        case 'ui/droppedDotworkReceived':
          void (async () => {
            try {
              dispatch({ type: 'desktop/errorCleared' });
              const buf = await event.file.arrayBuffer();
              const b64 = uint8ToBase64(new Uint8Array(buf));
              const opened = await invoke<OpenedTab>('gallery_create_from_dotwork', {
                filename: event.file.name,
                dotworkBase64: b64,
              });
              dispatch({ type: 'desktop/tabOpened', tab: opened });
              void refreshGallery();
              flashNotice(`Created project from ${event.file.name}`);
            } catch (err) {
              reportError(err);
            }
          })();
          return;

        case 'ui/droppedMediaReceived':
          void (async () => {
            const { files } = event;
            if (files.length === 0) return;
            if (files.length === 1 && files[0]!.name.toLowerCase().endsWith('.dotwork')) {
              dispatch({ type: 'ui/droppedDotworkReceived', file: files[0]! });
              return;
            }
            try {
              dispatch({ type: 'desktop/errorCleared' });
              dispatch({ type: 'desktop/mediaBusyChanged', busy: true });
              dispatch({
                type: 'desktop/ingestingChanged',
                ingesting: {
                  label: files.length === 1 ? files[0]!.name : `${files.length} files`,
                },
              });
              const payloads = await Promise.all(
                files.map(async (f) => ({
                  filename: f.name,
                  dataBase64: uint8ToBase64(new Uint8Array(await f.arrayBuffer())),
                  mediaType: f.type || null,
                })),
              );
              const reply = await invoke<CreatedFromMediaReply>(
                'gallery_create_from_attachments',
                { title: null, files: payloads },
              );
              dispatch({ type: 'desktop/pendingMediaChanged', pending: reply });
              void refreshGallery();
            } catch (err) {
              reportError(err);
            } finally {
              dispatch({ type: 'desktop/ingestingChanged', ingesting: null });
              dispatch({ type: 'desktop/mediaBusyChanged', busy: false });
            }
          })();
          return;

        case 'ui/tabFilesDropped':
          void (async () => {
            const nonDotwork = event.files.filter(
              (f) => !f.name.toLowerCase().endsWith('.dotwork'),
            );
            if (nonDotwork.length === 0) return;
            try {
              dispatch({ type: 'desktop/errorCleared' });
              dispatch({
                type: 'desktop/ingestingChanged',
                ingesting: {
                  label:
                    nonDotwork.length === 1 ? nonDotwork[0]!.name : `${nonDotwork.length} files`,
                },
              });
              const attachments = await Promise.all(
                nonDotwork.map(async (f) => ({
                  filename: f.name,
                  dataBase64: uint8ToBase64(new Uint8Array(await f.arrayBuffer())),
                  mediaType: f.type || null,
                })),
              );
              const res = await doFetch(`${event.tab.endpoint}/sources`, {
                method: 'POST',
                headers: { 'Content-Type': 'application/json' },
                body: JSON.stringify({
                  attachments,
                  replace: Boolean(event.tab.isBlank),
                  author: 'designer',
                }),
              }).then((r) => r.json());
              if (!res.ok) {
                reportError(res.error ?? 'Failed to attach media');
                return;
              }
              if (event.tab.path.endsWith('.dotproj')) {
                await invoke('gallery_save', {
                  sessionId: event.tab.sessionId,
                  path: event.tab.path,
                  previewPngBase64: null,
                }).catch(() => {});
              }
              dispatch({ type: 'desktop/drawerRefreshed' });
              routePostDropForTab(event.tab, nonDotwork[0]!.name, res.snapshot);
              void refreshGallery();
            } catch (err) {
              reportError(err);
            } finally {
              dispatch({ type: 'desktop/ingestingChanged', ingesting: null });
            }
          })();
          return;

        case 'ui/tabMediaPickRequested':
          void (async () => {
            try {
              dispatch({ type: 'desktop/errorCleared' });
              dispatch({ type: 'desktop/ingestingChanged', ingesting: { label: 'media' } });
              const res = await invoke<Record<string, unknown> | null>(
                'pick_add_media_to_session',
                { sessionId: event.tab.sessionId, path: event.tab.path },
              );
              if (!res) return;
              const srcRes = await doFetch(`${event.tab.endpoint}/sources`).then((r) => r.json());
              if (srcRes.ok && srcRes.styleSuggestions) {
                dispatch({
                  type: 'desktop/pendingMediaChanged',
                  pending: {
                    opened: { ...event.tab, isBlank: false },
                    sources: srcRes.sources ?? [],
                    styleSuggestions: srcRes.styleSuggestions,
                  },
                });
                dispatch({ type: 'desktop/drawerRefreshed' });
                void refreshGallery();
              }
            } catch (err) {
              reportError(err);
            } finally {
              dispatch({ type: 'desktop/ingestingChanged', ingesting: null });
            }
          })();
          return;

        case 'ui/pendingStyleApplyRequested':
          void (async () => {
            const pending = getState().pendingMedia;
            if (!pending) return;
            const opt = pending.styleSuggestions.options.find((o) => o.id === event.styleId);
            const styleLabel = opt?.label ?? event.styleId;
            const expectedTarget = opt?.target;

            dispatch({ type: 'desktop/mediaBusyChanged', busy: true });
            dispatch({ type: 'desktop/errorCleared' });
            dispatch({
              type: 'desktop/synthesisProgressChanged',
              progress: {
                styleId: event.styleId,
                styleLabel,
                stages: ['Starting engine pipeline…'],
                activeIdx: 0,
                progress: 0.08,
                detail: 'Waiting for engine progress',
              },
            });

            let es: EventSource | null = null;
            try {
              es = new EventSource(`${pending.opened.endpoint}/events`);
              es.onmessage = (ev) => {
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
                    dispatch({
                      type: 'desktop/synthesisProgressChanged',
                      progress: {
                        styleId: p.styleId ?? event.styleId,
                        styleLabel: p.styleLabel ?? styleLabel,
                        stages: p.steps && p.steps.length > 0 ? p.steps : ['Synthesizing…'],
                        activeIdx: typeof p.stepIndex === 'number' ? p.stepIndex : 0,
                        progress: typeof p.fraction === 'number' ? p.fraction : 0.5,
                        detail: p.detail ?? null,
                        previewDataUrl: p.previewDataUrl ?? null,
                      },
                    });
                  }
                } catch {
                  /* ignore non-JSON keepalives */
                }
              };
            } catch {
              /* SSE optional fallback */
            }

            try {
              const updated = await invoke<OpenedTab>('project_apply_style_and_save', {
                sessionId: pending.opened.sessionId,
                path: pending.opened.path,
                styleId: event.styleId,
                artDirection: event.artDirection ?? null,
              });
              const reg = buildRegistryForSession(
                getState().customPluginsBySession,
                updated.sessionId,
              );
              const targetId = expectedTarget ?? resolveTargetId(updated, reg);
              const activePcPath = updated.activePcPath ?? defaultEntryForTarget(targetId, reg);

              dispatch({
                type: 'ui/tabRightTabChanged',
                sessionId: updated.sessionId,
                tab: 'chat',
              });
              dispatch({
                type: 'desktop/tabOpened',
                tab: { ...updated, isBlank: false, targetId, activePcPath },
              });
              dispatch({ type: 'desktop/drawerRefreshed' });
              void refreshGallery();

              await new Promise((resolve) => setTimeout(resolve, 260));
              dispatch({ type: 'desktop/synthesisProgressChanged', progress: null });
              dispatch({ type: 'desktop/pendingMediaChanged', pending: null });
              flashNotice(`Synthesized "${updated.title}"`);
            } catch (err) {
              dispatch({ type: 'desktop/synthesisProgressChanged', progress: null });
              reportError(err);
            } finally {
              es?.close();
              dispatch({ type: 'desktop/mediaBusyChanged', busy: false });
            }
          })();
          return;

        case 'ui/pendingMediaClosed': {
          const s = getState();
          if (!s.pendingMedia || s.mediaBusy) return;
          const closedTab = s.pendingMedia.opened;
          const isExistingTab = s.tabs.some((t) => t.sessionId === closedTab.sessionId);
          dispatch({ type: 'desktop/pendingMediaChanged', pending: null });
          if (closedTab.endpoint) {
            void doFetch(`${closedTab.endpoint}/sources`, {
              method: 'POST',
              headers: { 'Content-Type': 'application/json' },
              body: JSON.stringify({ attachments: [], replace: true, author: 'designer' }),
            }).catch(() => {});
          }
          if (!isExistingTab) {
            dispatch({ type: 'desktop/tabOpened', tab: { ...closedTab, isBlank: true } });
            void refreshGallery();
          }
          return;
        }

        case 'ui/dropActionExecuted':
          void executeDropAction(event.tab, event.action);
          return;

        case 'ui/tabTargetSwitchRequested':
          void (async () => {
            const { tab, targetId } = event;
            try {
              dispatch({ type: 'desktop/errorCleared' });
              const pcRes = await doFetch(`${tab.endpoint}/pc`).then((r) => r.json());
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
                }).then((r) => r.json());
                if (!created.ok) {
                  reportError(created.error ?? `Failed to create ${targetId} canvas`);
                  return;
                }
                canvasPath = typeof created.path === 'string' ? created.path : undefined;
                if (tab.path.endsWith('.dotproj')) {
                  await invoke('gallery_save', {
                    sessionId: tab.sessionId,
                    path: tab.path,
                    previewPngBase64: null,
                  }).catch(() => {});
                }
              }
              const reg = buildRegistryForSession(getState().customPluginsBySession, tab.sessionId);
              const cap = reg.get(targetId)?.capabilities;
              const surfaceKind = cap?.surfaceKind ?? 'dom';
              const inferredEngine =
                surfaceKind === 'dom'
                  ? 'html'
                  : cap?.clockModel === 'scrubbable'
                    ? 'render-module'
                    : 'particle';
              dispatch({
                type: 'desktop/tabUpdated',
                sessionId: tab.sessionId,
                patch: {
                  isBlank: false,
                  targetId,
                  engine: inferredEngine,
                  renderModuleId:
                    inferredEngine === 'render-module'
                      ? (tab.renderModuleId ?? 'currents-wgsl')
                      : null,
                  activePcPath: canvasPath ?? defaultEntryForTarget(targetId, reg),
                },
                bumpReload: true,
              });
              dispatch({ type: 'desktop/drawerRefreshed' });
            } catch (err) {
              reportError(err);
            }
          })();
          return;

        case 'ui/sessionMutated':
          void (async () => {
            const { tab, snapshot, reason } = event;
            const nextEngine = snapshot.engine ?? tab.engine;
            const nextRenderModuleId =
              snapshot.renderModuleId !== undefined ? snapshot.renderModuleId : tab.renderModuleId;
            const reg = buildRegistryForSession(getState().customPluginsBySession, tab.sessionId);
            const nextTargetId = resolveTargetId(
              {
                targetId: tab.targetId,
                engine: nextEngine,
                renderModuleId: nextRenderModuleId,
              },
              reg,
            );
            const nextPcPath = tab.activePcPath ?? defaultEntryForTarget(nextTargetId, reg);

            if (reason === 'resynthesized' || reason === 'restored') {
              dispatch({
                type: 'desktop/tabUpdated',
                sessionId: tab.sessionId,
                patch: {
                  engine: nextEngine,
                  renderModuleId: nextRenderModuleId,
                  targetId: nextTargetId,
                  activePcPath: nextPcPath,
                  isBlank: false,
                },
                bumpReload: true,
              });
            }

            if (tab.path.endsWith('.dotproj')) {
              const preview =
                reason === 'resynthesized' || reason === 'restored'
                  ? null
                  : (deps.getStudioHandle(tab.sessionId)?.capturePreviewPng() ?? null);
              await invoke('gallery_save', {
                sessionId: tab.sessionId,
                path: tab.path,
                previewPngBase64: preview,
              })
                .then(() => {
                  dispatch({ type: 'desktop/tabSaved', sessionId: tab.sessionId });
                })
                .catch(() => {});
            }
            dispatch({ type: 'desktop/drawerRefreshed' });
            void refreshGallery();
          })();
          return;

        case 'ui/tabStyleApplied':
          void refreshGallery();
          return;

        case 'ui/dotworkBundleExported':
          void (async () => {
            try {
              const savedPath = await invoke<string | null>('save_exported_dotwork', {
                filename: event.result.filename,
                dotworkBase64: uint8ToBase64(event.result.bytes),
              });
              if (savedPath) {
                flashNotice(`Exported ${savedPath.split('/').pop()}`);
              }
            } catch (err) {
              reportError(err);
            }
          })();
          return;

        case 'ui/exportRunRequested':
          void (async () => {
            const s = getState();
            const activeTab = selectActiveTab(s);
            if (!activeTab) return;
            const form = s.exportForm;
            dispatch({ type: 'desktop/errorCleared' });
            try {
              const loopMode = !form.loopEnabled
                ? { mode: 'none' }
                : form.loopKind === 'crossfade'
                  ? { mode: 'crossfade', overlap_ratio: 0.2 }
                  : { mode: form.loopKind };
              const started = await invoke<StartedExportReply | null>('export_session_artifact', {
                sessionId: activeTab.sessionId,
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
              if (started) {
                dispatch({ type: 'ui/exportPopoverToggled', open: false });
                dispatch({
                  type: 'ui/exportProgressReported',
                  progress: {
                    exportId: started.exportId,
                    sessionId: activeTab.sessionId,
                    format: form.format,
                    phase: 'preparing',
                    progress: 0.04,
                    filename: started.filename,
                    path: started.path,
                    message: `Preparing ${started.filename}…`,
                  },
                });
              }
            } catch (err) {
              reportError(err);
            }
          })();
          return;

        case 'ui/exportProgressReported':
          if (exportClearTimer) {
            clearTimeout(exportClearTimer);
            exportClearTimer = null;
          }
          if (event.progress.phase === 'done') {
            const expId = event.progress.exportId;
            exportClearTimer = setTimeout(() => {
              dispatch({ type: 'desktop/exportJobExpired', exportId: expId });
            }, 7000);
          }
          return;

        case 'ui/archiveProjectRequested':
          void (async () => {
            try {
              const openTab = getState().tabs.find((t) => t.path === event.project.path);
              if (openTab) await closeTab(openTab.sessionId);
              await invoke('gallery_archive', { path: event.project.path });
              await refreshGallery();
              flashNotice(`Archived "${event.project.title}"`);
            } catch (err) {
              reportError(err);
            }
          })();
          return;

        case 'ui/restoreProjectRequested':
          void (async () => {
            try {
              await invoke('gallery_restore', { path: event.project.path });
              await refreshGallery();
              flashNotice(`Restored "${event.project.title}"`);
            } catch (err) {
              reportError(err);
            }
          })();
          return;

        case 'ui/deleteProjectPermanentRequested':
          void (async () => {
            try {
              const openTab = getState().tabs.find((t) => t.path === event.project.path);
              if (openTab) await closeTab(openTab.sessionId);
              await invoke('gallery_delete_permanent', { path: event.project.path });
              await refreshGallery();
              flashNotice(`Deleted "${event.project.title}" permanently`);
            } catch (err) {
              reportError(err);
            }
          })();
          return;

        case 'ui/emptyArchiveRequested':
          void (async () => {
            const archived = getState().projects.filter((p) => p.isArchived);
            if (archived.length === 0) return;
            try {
              dispatch({ type: 'desktop/errorCleared' });
              for (const proj of archived) {
                const openTab = getState().tabs.find((t) => t.path === proj.path);
                if (openTab) await closeTab(openTab.sessionId);
                await invoke('gallery_delete_permanent', { path: proj.path });
              }
              await refreshGallery();
              flashNotice(
                `Permanently deleted ${archived.length} archived project${archived.length === 1 ? '' : 's'}`,
              );
            } catch (err) {
              reportError(err);
            }
          })();
          return;

        case 'ui/revealInFinderRequested':
          void invoke('reveal_in_finder', { path: event.path }).catch(() => {});
          return;

        case 'ui/noticeReported': {
          const text = event.text;
          const t = setTimeout(() => {
            noticeTimers.delete(t);
            dispatch({ type: 'desktop/noticeCleared', text });
          }, 2800);
          noticeTimers.add(t);
          return;
        }

        default:
          return;
      }
    },
    dispose() {
      if (exportClearTimer) clearTimeout(exportClearTimer);
      for (const t of noticeTimers) clearTimeout(t);
      noticeTimers.clear();
      for (const fn of cleanups) fn();
      cleanups.length = 0;
    },
  };
};
