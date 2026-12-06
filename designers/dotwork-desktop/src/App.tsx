import React, { useCallback, useEffect, useMemo, useRef, useState } from 'react';
import { invoke } from '@tauri-apps/api/core';
import { listen } from '@tauri-apps/api/event';
import { getCurrentWebview } from '@tauri-apps/api/webview';
import {
  RenderEngineRegistry,
  type DropActionSpec,
  type DropSourceKind,
  type RenderEnginePlugin,
} from '@dotwork/stage-protocol';
import { loadCustomEnginePlugin } from '@dotwork/code-runtime';
import { htmlEnginePlugin } from '@dotwork/html-host';
import { brushworkEnginePlugin } from '@dotwork/particle-host';
import { skinEnginePlugin } from '@dotwork/render-host';
import {
  DotworkStudio,
  createTargetProject,
  type DotworkStudioHandle,
  type ExportDotworkResult,
  type StudioCapabilities,
  type StudioExportProgress,
  type StudioProject,
  type StudioSessionSnapshot,
} from '@dotwork/studio';
import {
  MediaStylePickerModal,
  ProjectContextDrawer,
  type CreatedFromMediaReply,
  type OpenedTabInfo,
  type SynthesisProgressState,
} from './ProjectMediaPanels';

interface GalleryProjectCard {
  id: string;
  title: string;
  path: string;
  displayDir: string;
  designCount: number;
  sourceCount: number;
  pcCount: number;
  isRecent: boolean;
  isLocal: boolean;
  isArchived: boolean;
  engineBadge: string;
  renderModuleId: string | null;
  previewDataUrl: string | null;
}

interface DesktopInfo {
  httpBase: string;
  grpcAddr: string;
  mcpUrl: string;
  projectsDir: string;
  capabilities: StudioCapabilities;
  initialOpenPath?: string | null;
}

type OpenedTab = OpenedTabInfo;

type ExportFormatId =
  | 'dotwork'
  | 'portable-html'
  | 'pc'
  | 'mov'
  | 'mp4'
  | 'gif'
  | 'sprite-sheet'
  | 'png'
  | 'svg-glyph';

type ExportLoopKind = 'crossfade' | 'ping-pong' | 'native';

interface StartedExportReply {
  exportId: string;
  path: string;
  filename: string;
}

const EXPORT_FORMATS: Array<{
  id: ExportFormatId;
  label: string;
  group: 'Portable' | 'Motion' | 'Still';
  hint: string;
}> = [
  { id: 'dotwork', label: '.dotwork', group: 'Portable', hint: 'Pure-data bundle for Studio & players' },
  { id: 'portable-html', label: 'HTML Page', group: 'Portable', hint: 'Offline single-file WebGL2 page' },
  { id: 'pc', label: '.pc Source', group: 'Portable', hint: 'Paperclip multi-target source file' },
  { id: 'mov', label: 'MOV Video', group: 'Motion', hint: 'QuickTime H.264 fixed-duration clip' },
  { id: 'mp4', label: 'MP4 Video', group: 'Motion', hint: 'Universal web & social video' },
  { id: 'gif', label: 'GIF', group: 'Motion', hint: 'Pure-Rust animated loop' },
  { id: 'sprite-sheet', label: 'Sprite Sheet', group: 'Motion', hint: 'Frame strip PNG for engines & CSS' },
  { id: 'png', label: 'PNG Still', group: 'Still', hint: 'Crisp high-DPI keyframe' },
  { id: 'svg-glyph', label: 'SVG Glyph', group: 'Still', hint: 'Monochrome vector silhouette' },
];

function uint8ToBase64(bytes: Uint8Array): string {
  let binary = '';
  const chunk = 0x8000;
  for (let i = 0; i < bytes.length; i += chunk) {
    binary += String.fromCharCode(...bytes.subarray(i, i + chunk));
  }
  return btoa(binary);
}

const isTauri = (): boolean => typeof window !== 'undefined' && '__TAURI_INTERNALS__' in window;

function inferDropSourceKind(filename: string): DropSourceKind {
  const ext = filename.split('.').pop()?.toLowerCase() ?? '';
  if (ext === 'pdf') return 'pdf';
  if (ext === 'svg') return 'svg';
  if (['png', 'jpg', 'jpeg', 'webp', 'gif', 'avif', 'heic'].includes(ext)) return 'image';
  if (['mov', 'mp4', 'm4v', 'webm'].includes(ext)) return 'video';
  if (['mp3', 'wav', 'm4a', 'ogg', 'flac'].includes(ext)) return 'audio';
  if (ext === 'pc') return 'pc';
  if (['md', 'txt', 'json'].includes(ext)) return 'text';
  if (['glb', 'gltf', 'obj', 'usdz'].includes(ext)) return 'model3d';
  return 'unknown';
}

function resolveTargetId(
  tab: { targetId?: string | null; engine?: string | null; renderModuleId?: string | null },
  registry: RenderEngineRegistry,
): string {
  if (tab.targetId) return tab.targetId;
  const caps = registry.capabilities();
  if (tab.engine === 'html') {
    return caps.find((c) => c.surfaceKind === 'dom')?.targetId ?? 'html';
  }
  if (tab.renderModuleId || tab.engine === 'render-module') {
    return (
      caps.find((c) => c.clockModel === 'scrubbable' && c.surfaceKind === 'canvas')?.targetId ??
      skinEnginePlugin.targetId
    );
  }
  return (
    caps.find((c) => c.clockModel === 'simulation' && c.surfaceKind === 'canvas')?.targetId ??
    brushworkEnginePlugin.targetId
  );
}

function defaultEntryForTarget(targetId: string, registry: RenderEngineRegistry): string {
  const cap = registry.get(targetId)?.capabilities;
  if (cap?.defaultEntryFile) return cap.defaultEntryFile;
  const stem = (targetId.split('/').pop() ?? 'main').replace(/[^a-z0-9_-]/gi, '') || 'main';
  return `${stem}.pc`;
}

function toStudioProject(tab: OpenedTab, registry: RenderEngineRegistry): StudioProject {
  const collectionTitle = tab.path.split('/').pop() ?? 'Project';
  const tid = resolveTargetId(tab, registry);
  const cap = registry.get(tid)?.capabilities;
  const surfaceKind = cap?.surfaceKind ?? (tab.engine === 'html' ? 'dom' : 'canvas');
  return createTargetProject({
    id: `desktop-${tab.sessionId}`,
    title: tab.title,
    targetId: tid,
    surfaceKind,
    pcPath: tab.activePcPath ?? defaultEntryForTarget(tid, registry),
    renderModuleId: tab.renderModuleId ?? null,
    collectionTitle,
    badge: cap?.categoryLabel ?? tid,
  });
}

export function App(): React.ReactElement {
  const [info, setInfo] = useState<DesktopInfo | null>(null);
  const [projects, setProjects] = useState<GalleryProjectCard[]>([]);
  const [tabs, setTabs] = useState<OpenedTab[]>([]);
  const [activeTabId, setActiveTabId] = useState<string>('home');
  const [navFilter, setNavFilter] = useState<'all' | 'recents' | 'local' | 'archive'>('all');
  const [contextMenu, setContextMenu] = useState<{
    project: GalleryProjectCard;
    x: number;
    y: number;
  } | null>(null);
  const [search, setSearch] = useState('');
  const [dirtyByTab, setDirtyByTab] = useState<Record<string, boolean>>({});
  const [exportOpen, setExportOpen] = useState(false);
  const [exportFormat, setExportFormat] = useState<ExportFormatId>('portable-html');
  const [exportDuration, setExportDuration] = useState<number>(3);
  const [exportFps, setExportFps] = useState<number>(24);
  const [exportLoopEnabled, setExportLoopEnabled] = useState<boolean>(true);
  const [exportLoopKind, setExportLoopKind] = useState<ExportLoopKind>('crossfade');
  const [exportIncludeControls, setExportIncludeControls] = useState<boolean>(true);
  const [exportGlyphThreshold, setExportGlyphThreshold] = useState<number>(0.45);
  const [exportJob, setExportJob] = useState<StudioExportProgress | null>(null);
  const [notice, setNotice] = useState<string | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [draggingOverGallery, setDraggingOverGallery] = useState(false);
  const [draggingOverBlank, setDraggingOverBlank] = useState(false);
  const [ingestingMedia, setIngestingMedia] = useState<{ label: string } | null>(null);
  const [pendingMedia, setPendingMedia] = useState<CreatedFromMediaReply | null>(null);
  const [synthesisProgress, setSynthesisProgress] = useState<SynthesisProgressState | null>(null);
  const [mediaBusy, setMediaBusy] = useState(false);
  const [projectDrawerOpen, setProjectDrawerOpen] = useState(false);
  const [drawerRefreshToken, setDrawerRefreshToken] = useState(0);
  const [customPluginsBySession, setCustomPluginsBySession] = useState<
    Record<string, RenderEnginePlugin[]>
  >({});
  const [rightTabByTab, setRightTabByTab] = useState<Record<string, 'chat' | 'design'>>({});
  const [pendingDropAction, setPendingDropAction] = useState<{
    sessionId: string;
    filename: string;
    kind: DropSourceKind;
    actions: DropActionSpec[];
  } | null>(null);
  const [pipelineRun, setPipelineRun] = useState<{
    sessionId: string;
    label: string;
    stages: string[];
    activeIdx: number;
  } | null>(null);

  const studioRefs = useRef<Record<string, DotworkStudioHandle | null>>({});
  const exportClearTimerRef = useRef<ReturnType<typeof setTimeout> | null>(null);

  const buildRegistryForSession = useCallback(
    (sessionId?: string | null) => {
      const reg = new RenderEngineRegistry();
      reg.register(brushworkEnginePlugin);
      reg.register(skinEnginePlugin);
      reg.register(htmlEnginePlugin);
      if (sessionId) {
        for (const extra of customPluginsBySession[sessionId] ?? []) {
          reg.register(extra);
        }
      }
      return reg;
    },
    [customPluginsBySession],
  );

  const exportRunning = Boolean(
    exportJob && exportJob.phase !== 'done' && exportJob.phase !== 'error',
  );

  const handleExportProgress = useCallback((prog: StudioExportProgress) => {
    if (exportClearTimerRef.current) {
      clearTimeout(exportClearTimerRef.current);
      exportClearTimerRef.current = null;
    }
    setExportJob((prev) => ({
      ...prog,
      filename: prog.filename ?? prev?.filename ?? null,
      path: prog.path ?? prev?.path ?? null,
    }));
    if (prog.phase === 'done') {
      exportClearTimerRef.current = setTimeout(() => {
        setExportJob((cur) => (cur?.exportId === prog.exportId ? null : cur));
      }, 7000);
    }
  }, []);

  const flashNotice = useCallback((msg: string) => {
    setNotice(msg);
    setTimeout(() => setNotice((cur) => (cur === msg ? null : cur)), 2800);
  }, []);

  const refreshGallery = useCallback(async () => {
    if (!isTauri()) return;
    try {
      const [meta, list] = await Promise.all([
        invoke<DesktopInfo>('desktop_info'),
        invoke<GalleryProjectCard[]>('gallery_list'),
      ]);
      setInfo(meta);
      setProjects(list);
    } catch (err) {
      setError(err instanceof Error ? err.message : String(err));
    }
  }, []);

  const didAutoOpenRef = useRef(false);

  useEffect(() => {
    void refreshGallery();
    const onFocus = () => {
      void refreshGallery();
    };
    window.addEventListener('focus', onFocus);
    return () => window.removeEventListener('focus', onFocus);
  }, [refreshGallery]);

  const activateOrAddTab = useCallback((opened: OpenedTab) => {
    setTabs((prev) => {
      const existingIdx = prev.findIndex(
        (t) => t.sessionId === opened.sessionId || t.path === opened.path,
      );
      if (existingIdx >= 0) {
        const existing = prev[existingIdx];
        const merged: OpenedTab = {
          ...existing,
          ...opened,
          isBlank: opened.isBlank ?? false,
          reloadNonce: opened.reloadNonce ?? (existing.reloadNonce ?? 0) + 1,
        };
        const next = [...prev];
        next[existingIdx] = merged;
        return next;
      }
      return [...prev, opened];
    });
    setActiveTabId(opened.sessionId);
  }, []);

  const openProjectPath = useCallback(
    async (path: string) => {
      const already = tabs.find((t) => t.path === path);
      if (already) {
        setActiveTabId(already.sessionId);
        return;
      }
      try {
        setError(null);
        const opened = await invoke<OpenedTab>('gallery_open', { path });
        activateOrAddTab(opened);
        void refreshGallery();
      } catch (err) {
        setError(err instanceof Error ? err.message : String(err));
      }
    },
    [tabs, activateOrAddTab, refreshGallery],
  );

  useEffect(() => {
    if (didAutoOpenRef.current || !info?.initialOpenPath) return;
    didAutoOpenRef.current = true;
    void openProjectPath(info.initialOpenPath);
  }, [info?.initialOpenPath, openProjectPath]);

  const openFromDiskDialog = useCallback(async () => {
    try {
      setError(null);
      const picked = await invoke<OpenedTab | null>('pick_open_dotproj');
      if (picked) {
        const already = tabs.find((t) => t.path === picked.path);
        if (already) {
          await invoke('gallery_close', { sessionId: picked.sessionId }).catch(() => {});
          setActiveTabId(already.sessionId);
        } else {
          activateOrAddTab(picked);
        }
        void refreshGallery();
      }
    } catch (err) {
      setError(err instanceof Error ? err.message : String(err));
    }
  }, [tabs, activateOrAddTab, refreshGallery]);

  const importDotworkDialog = useCallback(async () => {
    try {
      setError(null);
      const picked = await invoke<OpenedTab | null>('pick_import_dotwork');
      if (picked) {
        activateOrAddTab(picked);
        void refreshGallery();
      }
    } catch (err) {
      setError(err instanceof Error ? err.message : String(err));
    }
  }, [activateOrAddTab, refreshGallery]);

  const createProject = useCallback(
    async (title: string, starter: 'blank' | 'currents' | 'tide' | 'specks' | 'omono' | 'brushwork') => {
      try {
        setError(null);
        const opened = await invoke<OpenedTab>('gallery_create', { title, starter });
        activateOrAddTab(starter === 'blank' ? { ...opened, isBlank: true } : opened);
        void refreshGallery();
      } catch (err) {
        setError(err instanceof Error ? err.message : String(err));
      }
    },
    [activateOrAddTab, refreshGallery],
  );

  const createFromDroppedDotwork = useCallback(
    async (file: File) => {
      try {
        setError(null);
        const buf = await file.arrayBuffer();
        const b64 = uint8ToBase64(new Uint8Array(buf));
        const opened = await invoke<OpenedTab>('gallery_create_from_dotwork', {
          filename: file.name,
          dotworkBase64: b64,
        });
        activateOrAddTab(opened);
        void refreshGallery();
        flashNotice(`Created project from ${file.name}`);
      } catch (err) {
        setError(err instanceof Error ? err.message : String(err));
      }
    },
    [activateOrAddTab, refreshGallery, flashNotice],
  );

  const createFromDroppedMedia = useCallback(
    async (files: File[]) => {
      if (files.length === 0) return;
      // Fast path if a single .dotwork bundle was dropped
      if (files.length === 1 && files[0].name.toLowerCase().endsWith('.dotwork')) {
        await createFromDroppedDotwork(files[0]);
        return;
      }
      try {
        setError(null);
        setMediaBusy(true);
        setIngestingMedia({ label: files.length === 1 ? files[0].name : `${files.length} files` });
        const payloads = await Promise.all(
          files.map(async (f) => {
            const buf = await f.arrayBuffer();
            return {
              filename: f.name,
              dataBase64: uint8ToBase64(new Uint8Array(buf)),
              mediaType: f.type || null,
            };
          }),
        );
        const reply = await invoke<CreatedFromMediaReply>('gallery_create_from_attachments', {
          title: null,
          files: payloads,
        });
        setPendingMedia(reply);
        void refreshGallery();
      } catch (err) {
        setError(err instanceof Error ? err.message : String(err));
      } finally {
        setIngestingMedia(null);
        setMediaBusy(false);
      }
    },
    [createFromDroppedDotwork, refreshGallery],
  );

  const createFromMediaDialog = useCallback(async () => {
    try {
      setError(null);
      const reply = await invoke<CreatedFromMediaReply | null>('pick_create_from_media');
      if (reply) {
        setPendingMedia(reply);
        void refreshGallery();
      }
    } catch (err) {
      setError(err instanceof Error ? err.message : String(err));
    }
  }, [refreshGallery]);

  const handlePendingApplyStyle = useCallback(
    async (styleId: string, artDirection?: string) => {
      if (!pendingMedia) return;
      const opt = pendingMedia.styleSuggestions.options.find((o) => o.id === styleId);
      const styleLabel = opt?.label ?? styleId;
      const expectedTarget = opt?.target;

      setMediaBusy(true);
      setError(null);
      setSynthesisProgress({
        styleId,
        styleLabel,
        stages: ['Starting engine pipeline…'],
        activeIdx: 0,
        progress: 0.08,
        detail: 'Waiting for engine progress',
      });

      // Subscribe directly to real engine-emitted `synthesis_progress` events over SSE —
      // Desktop UI knows nothing about any engine's internal steps!
      let es: EventSource | null = null;
      try {
        es = new EventSource(`${pendingMedia.opened.endpoint}/events`);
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
              setSynthesisProgress({
                styleId: p.styleId ?? styleId,
                styleLabel: p.styleLabel ?? styleLabel,
                stages: p.steps && p.steps.length > 0 ? p.steps : ['Synthesizing…'],
                activeIdx: typeof p.stepIndex === 'number' ? p.stepIndex : 0,
                progress: typeof p.fraction === 'number' ? p.fraction : 0.5,
                detail: p.detail ?? null,
                previewDataUrl: p.previewDataUrl ?? null,
              });
            }
          } catch {
            // ignore non-JSON keepalive events
          }
        };
      } catch {
        // SSE optional fallback
      }

      try {
        const updated = await invoke<OpenedTab>('project_apply_style_and_save', {
          sessionId: pendingMedia.opened.sessionId,
          path: pendingMedia.opened.path,
          styleId,
          artDirection: artDirection ?? null,
        });

        const reg = buildRegistryForSession(updated.sessionId);
        const targetId = expectedTarget ?? resolveTargetId(updated, reg);
        const activePcPath = updated.activePcPath ?? defaultEntryForTarget(targetId, reg);

        setRightTabByTab((prev) => ({ ...prev, [updated.sessionId]: 'chat' }));
        activateOrAddTab({
          ...updated,
          isBlank: false,
          targetId,
          activePcPath,
        });
        setDrawerRefreshToken((n) => n + 1);
        void refreshGallery();

        // Hold the 100% engine-reported state briefly while the newly mounted Designer paints
        await new Promise((resolve) => setTimeout(resolve, 260));
        setSynthesisProgress(null);
        setPendingMedia(null);
        flashNotice(`Synthesized "${updated.title}"`);
      } catch (err) {
        setSynthesisProgress(null);
        setError(err instanceof Error ? err.message : String(err));
      } finally {
        es?.close();
        setMediaBusy(false);
      }
    },
    [pendingMedia, activateOrAddTab, refreshGallery, flashNotice],
  );

  const handleClosePendingMedia = useCallback(() => {
    if (!pendingMedia || mediaBusy) return;
    const closedTab = pendingMedia.opened;
    const isExistingTab = tabs.some((t) => t.sessionId === closedTab.sessionId);
    setPendingMedia(null);
    // Clear uncommitted sources from the blank tab so the next drop never inherits stale files
    if (closedTab.endpoint) {
      void fetch(`${closedTab.endpoint}/sources`, {
        method: 'POST',
        headers: { 'Content-Type': 'application/json' },
        body: JSON.stringify({ attachments: [], replace: true, author: 'designer' }),
      }).catch(() => {});
    }
    if (!isExistingTab) {
      activateOrAddTab({ ...closedTab, isBlank: true });
      void refreshGallery();
    }
  }, [pendingMedia, mediaBusy, tabs, activateOrAddTab, refreshGallery]);

  const handleTabStyleApplied = useCallback(
    (updated: OpenedTab) => {
      setRightTabByTab((prev) => ({ ...prev, [updated.sessionId]: 'chat' }));
      setTabs((prev) =>
        prev.map((t) =>
          t.sessionId === updated.sessionId
            ? {
                ...updated,
                isBlank: false,
                reloadNonce: (t.reloadNonce ?? 0) + 1,
              }
            : t,
        ),
      );
      setDrawerRefreshToken((n) => n + 1);
      void refreshGallery();
    },
    [refreshGallery],
  );

  const handleSessionMutated = useCallback(
    async (
      tab: OpenedTab,
      snapshot: StudioSessionSnapshot,
      reason: 'resynthesized' | 'restored' | 'turn',
    ) => {
      const nextEngine = snapshot.engine ?? tab.engine;
      const nextRenderModuleId =
        snapshot.renderModuleId !== undefined ? snapshot.renderModuleId : tab.renderModuleId;
      const reg = buildRegistryForSession(tab.sessionId);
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
        setTabs((prev) =>
          prev.map((t) =>
            t.sessionId === tab.sessionId
              ? {
                  ...t,
                  engine: nextEngine,
                  renderModuleId: nextRenderModuleId,
                  targetId: nextTargetId,
                  activePcPath: nextPcPath,
                  isBlank: false,
                  reloadNonce: (t.reloadNonce ?? 0) + 1,
                }
              : t,
          ),
        );
      }

      if (tab.path.endsWith('.dotproj')) {
        // On resynthesis/restore, keep the server's freshly generated preview.png instead of
        // capturing the pre-remount canvas (which still shows the previous artwork).
        const preview =
          reason === 'resynthesized' || reason === 'restored'
            ? null
            : (studioRefs.current[tab.sessionId]?.capturePreviewPng() ?? null);
        await invoke('gallery_save', {
          sessionId: tab.sessionId,
          path: tab.path,
          previewPngBase64: preview,
        })
          .then(() => {
            setDirtyByTab((prev) => ({ ...prev, [tab.sessionId]: false }));
          })
          .catch(() => {});
      }
      setDrawerRefreshToken((n) => n + 1);
      void refreshGallery();
    },
    [refreshGallery],
  );

  const executeDropAction = useCallback(
    async (tab: OpenedTab, action: DropActionSpec) => {
      setPendingDropAction(null);
      const stages = action.pipelineStages ?? [];
      let stageTimer: ReturnType<typeof setInterval> | null = null;
      if (stages.length > 0) {
        setPipelineRun({ sessionId: tab.sessionId, label: action.label, stages, activeIdx: 0 });
        let idx = 0;
        stageTimer = setInterval(() => {
          idx = Math.min(idx + 1, stages.length - 1);
          setPipelineRun((cur) =>
            cur && cur.sessionId === tab.sessionId ? { ...cur, activeIdx: idx } : cur,
          );
        }, 700);
      }

      try {
        if (action.styleId) {
          const res = await fetch(`${tab.endpoint}/synthesize`, {
            method: 'POST',
            headers: { 'Content-Type': 'application/json' },
            body: JSON.stringify({ styleId: action.styleId, author: 'designer' }),
          }).then((r) => r.json());
          if (!res.ok) {
            setError(res.error ?? `Failed to run ${action.label}`);
            return;
          }
          if (tab.path.endsWith('.dotproj')) {
            await invoke('gallery_save', {
              sessionId: tab.sessionId,
              path: tab.path,
              previewPngBase64: null,
            }).catch(() => {});
          }
          setTabs((prev) =>
            prev.map((t) =>
              t.sessionId === tab.sessionId
                ? {
                    ...t,
                    isBlank: false,
                    reloadNonce: (t.reloadNonce ?? 0) + 1,
                  }
                : t,
            ),
          );
          setDrawerRefreshToken((n) => n + 1);
          flashNotice(`${action.label} complete`);
          void refreshGallery();
        } else {
          setDrawerRefreshToken((n) => n + 1);
          flashNotice(`${action.label} applied`);
        }
      } catch (err) {
        setError(err instanceof Error ? err.message : String(err));
      } finally {
        if (stageTimer) clearInterval(stageTimer);
        setPipelineRun((cur) => (cur?.sessionId === tab.sessionId ? null : cur));
      }
    },
    [flashNotice, refreshGallery],
  );

  const routePostDropForTab = useCallback(
    (
      tab: OpenedTab,
      firstFilename: string,
      snapshot: { sources?: unknown[]; styleSuggestions?: unknown } | undefined,
    ) => {
      if (tab.isBlank && snapshot?.styleSuggestions) {
        setPendingMedia({
          opened: { ...tab, isBlank: false },
          sources: (snapshot.sources ?? []) as CreatedFromMediaReply['sources'],
          styleSuggestions: snapshot.styleSuggestions as CreatedFromMediaReply['styleSuggestions'],
        });
        return;
      }

      const reg = buildRegistryForSession(tab.sessionId);
      const plugin = reg.get(resolveTargetId(tab, reg));
      const kind = inferDropSourceKind(firstFilename);
      const actions = plugin?.dropActions?.(kind) ?? [];
      if (actions.length === 1) {
        void executeDropAction(tab, actions[0]);
      } else if (actions.length >= 2) {
        setPendingDropAction({
          sessionId: tab.sessionId,
          filename: firstFilename,
          kind,
          actions,
        });
      }
    },
    [buildRegistryForSession, executeDropAction],
  );

  const switchTabTarget = useCallback(
    async (tab: OpenedTab, targetId: string) => {
      try {
        setError(null);
        const pcRes = await fetch(`${tab.endpoint}/pc`).then((r) => r.json());
        const existingCanvases = (pcRes?.index?.canvases ?? []) as Array<{
          path: string;
          target: string;
        }>;
        let canvasPath = existingCanvases.find((c) => c.target === targetId)?.path;
        if (!canvasPath) {
          const created = await fetch(`${tab.endpoint}/pc/canvas`, {
            method: 'POST',
            headers: { 'Content-Type': 'application/json' },
            body: JSON.stringify({ target: targetId, author: 'designer' }),
          }).then((r) => r.json());
          if (!created.ok) {
            setError(created.error ?? `Failed to create ${targetId} canvas`);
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
        const reg = buildRegistryForSession(tab.sessionId);
        const cap = reg.get(targetId)?.capabilities;
        const surfaceKind = cap?.surfaceKind ?? 'dom';
        const inferredEngine =
          surfaceKind === 'dom'
            ? 'html'
            : cap?.clockModel === 'scrubbable'
              ? 'render-module'
              : 'particle';
        setTabs((prev) =>
          prev.map((t) =>
            t.sessionId === tab.sessionId
              ? {
                  ...t,
                  isBlank: false,
                  targetId,
                  engine: inferredEngine,
                  renderModuleId:
                    inferredEngine === 'render-module'
                      ? (t.renderModuleId ?? 'currents-wgsl')
                      : null,
                  activePcPath: canvasPath ?? defaultEntryForTarget(targetId, reg),
                  reloadNonce: (t.reloadNonce ?? 0) + 1,
                }
              : t,
          ),
        );
        setDrawerRefreshToken((n) => n + 1);
      } catch (err) {
        setError(err instanceof Error ? err.message : String(err));
      }
    },
    [],
  );

  const attachDroppedFilesToTab = useCallback(
    async (tab: OpenedTab, files: File[]) => {
      const nonDotwork = files.filter((f) => !f.name.toLowerCase().endsWith('.dotwork'));
      if (nonDotwork.length === 0) return;
      try {
        setError(null);
        setIngestingMedia({
          label: nonDotwork.length === 1 ? nonDotwork[0].name : `${nonDotwork.length} files`,
        });
        const attachments = await Promise.all(
          nonDotwork.map(async (f) => ({
            filename: f.name,
            dataBase64: uint8ToBase64(new Uint8Array(await f.arrayBuffer())),
            mediaType: f.type || null,
          })),
        );
        const res = await fetch(`${tab.endpoint}/sources`, {
          method: 'POST',
          headers: { 'Content-Type': 'application/json' },
          body: JSON.stringify({
            attachments,
            replace: Boolean(tab.isBlank),
            author: 'designer',
          }),
        }).then((r) => r.json());
        if (!res.ok) {
          setError(res.error ?? 'Failed to attach media');
          return;
        }
        if (tab.path.endsWith('.dotproj')) {
          await invoke('gallery_save', {
            sessionId: tab.sessionId,
            path: tab.path,
            previewPngBase64: null,
          }).catch(() => {});
        }
        setDrawerRefreshToken((n) => n + 1);
        routePostDropForTab(tab, nonDotwork[0].name, res.snapshot);
        void refreshGallery();
      } catch (err) {
        setError(err instanceof Error ? err.message : String(err));
      } finally {
        setIngestingMedia(null);
      }
    },
    [refreshGallery, routePostDropForTab],
  );

  const pickMediaForTab = useCallback(
    async (tab: OpenedTab) => {
      try {
        setError(null);
        setIngestingMedia({ label: 'media' });
        const res = await invoke<Record<string, unknown> | null>(
          'pick_add_media_to_session',
          { sessionId: tab.sessionId, path: tab.path },
        );
        if (!res) return;
        const srcRes = await fetch(`${tab.endpoint}/sources`).then((r) => r.json());
        if (srcRes.ok && srcRes.styleSuggestions) {
          setPendingMedia({
            opened: { ...tab, isBlank: false },
            sources: srcRes.sources ?? [],
            styleSuggestions: srcRes.styleSuggestions,
          });
          setDrawerRefreshToken((n) => n + 1);
          void refreshGallery();
        }
      } catch (err) {
        setError(err instanceof Error ? err.message : String(err));
      } finally {
        setIngestingMedia(null);
      }
    },
    [refreshGallery],
  );

  const closeTab = useCallback(
    async (sessionId: string) => {
      await invoke('gallery_close', { sessionId }).catch(() => {});
      delete studioRefs.current[sessionId];
      setTabs((prev) => {
        const next = prev.filter((t) => t.sessionId !== sessionId);
        setActiveTabId((cur) => {
          if (cur !== sessionId) return cur;
          return next.length > 0 ? next[next.length - 1].sessionId : 'home';
        });
        return next;
      });
      void refreshGallery();
    },
    [refreshGallery],
  );

  const activeTab = useMemo(
    () => tabs.find((t) => t.sessionId === activeTabId) ?? null,
    [tabs, activeTabId],
  );

  const handleSaveTab = useCallback(
    async (tab: OpenedTab) => {
      try {
        const preview = studioRefs.current[tab.sessionId]?.capturePreviewPng() ?? null;
        await invoke('gallery_save', {
          sessionId: tab.sessionId,
          path: tab.path,
          previewPngBase64: preview,
        });
        setDirtyByTab((prev) => ({ ...prev, [tab.sessionId]: false }));
        flashNotice(`Saved ${tab.path.split('/').pop()}`);
        void refreshGallery();
      } catch (err) {
        setError(err instanceof Error ? err.message : String(err));
      }
    },
    [flashNotice, refreshGallery],
  );

  const handleExportDotwork = useCallback(
    async (result: ExportDotworkResult) => {
      try {
        const savedPath = await invoke<string | null>('save_exported_dotwork', {
          filename: result.filename,
          dotworkBase64: uint8ToBase64(result.bytes),
        });
        if (savedPath) {
          flashNotice(`Exported ${savedPath.split('/').pop()}`);
        }
      } catch (err) {
        setError(err instanceof Error ? err.message : String(err));
      }
    },
    [flashNotice],
  );

  const handleRunExport = useCallback(async () => {
    if (!activeTab) return;
    setError(null);
    try {
      const loopMode = !exportLoopEnabled
        ? { mode: 'none' }
        : exportLoopKind === 'crossfade'
          ? { mode: 'crossfade', overlap_ratio: 0.2 }
          : { mode: exportLoopKind };
      const started = await invoke<StartedExportReply | null>('export_session_artifact', {
        sessionId: activeTab.sessionId,
        request: {
          format: exportFormat,
          timeline: {
            durationSecs: exportDuration,
            fps: exportFps,
            warmupSecs: 0.5,
            loopMode,
          },
          includeControls: exportIncludeControls,
          glyphThreshold: exportGlyphThreshold,
        },
      });
      if (started) {
        setExportOpen(false);
        handleExportProgress({
          exportId: started.exportId,
          sessionId: activeTab.sessionId,
          format: exportFormat,
          phase: 'preparing',
          progress: 0.04,
          filename: started.filename,
          path: started.path,
          message: `Preparing ${started.filename}…`,
        });
      }
    } catch (err) {
      setError(err instanceof Error ? err.message : String(err));
    }
  }, [
    activeTab,
    exportFormat,
    exportDuration,
    exportFps,
    exportLoopEnabled,
    exportLoopKind,
    exportIncludeControls,
    exportGlyphThreshold,
    handleExportProgress,
  ]);

  // Native Tauri v2 Finder drag-and-drop (zero-copy disk paths for huge .mov/.mp4 videos & multi-image drops)
  useEffect(() => {
    if (!isTauri()) return;
    let disposed = false;
    let unlisten: (() => void) | null = null;
    void getCurrentWebview()
      .onDragDropEvent((event) => {
        if (disposed || pendingMedia || mediaBusy) return;
        const payload = event.payload;
        if (payload.type === 'enter' || payload.type === 'over') {
          if (activeTabId === 'home') {
            setDraggingOverGallery(true);
          } else if (activeTab?.isBlank) {
            setDraggingOverBlank(true);
          }
        } else if (payload.type === 'leave') {
          setDraggingOverGallery(false);
          setDraggingOverBlank(false);
        } else if (payload.type === 'drop') {
          setDraggingOverGallery(false);
          setDraggingOverBlank(false);
          const paths = payload.paths ?? [];
          if (paths.length === 0) return;

          // Single .dotproj or .pc dropped on Home opens it directly
          if (
            activeTabId === 'home' &&
            paths.length === 1 &&
            (paths[0].toLowerCase().endsWith('.dotproj') || paths[0].toLowerCase().endsWith('.pc'))
          ) {
            void openProjectPath(paths[0]);
            return;
          }

          if (activeTab) {
            // Append native disk paths onto the open Studio tab's sources/
            const attachments = paths.map((p) => ({
              filename: p.split('/').pop() ?? 'attachment.bin',
              path: p,
            }));
            setIngestingMedia({
              label:
                attachments.length === 1
                  ? attachments[0].filename
                  : `${attachments.length} files`,
            });
            void fetch(`${activeTab.endpoint}/sources`, {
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
                  setError(res.error ?? 'Failed to attach dropped files');
                  return;
                }
                if (activeTab.path.endsWith('.dotproj')) {
                  await invoke('gallery_save', {
                    sessionId: activeTab.sessionId,
                    path: activeTab.path,
                    previewPngBase64: null,
                  }).catch(() => {});
                }
                setDrawerRefreshToken((n) => n + 1);
                routePostDropForTab(activeTab, attachments[0]?.filename ?? 'media.png', res.snapshot);
                void refreshGallery();
              })
              .catch((err) => setError(err instanceof Error ? err.message : String(err)))
              .finally(() => setIngestingMedia(null));
          } else {
            // Dropped on Home Gallery -> zero-copy create from native disk paths!
            const files = paths.map((p) => ({
              filename: p.split('/').pop() ?? 'attachment.bin',
              path: p,
            }));
            setMediaBusy(true);
            setIngestingMedia({
              label: files.length === 1 ? files[0].filename : `${files.length} files`,
            });
            void invoke<CreatedFromMediaReply>('gallery_create_from_attachments', {
              title: null,
              files,
            })
              .then((reply) => {
                setPendingMedia(reply);
                void refreshGallery();
              })
              .catch((err) => setError(err instanceof Error ? err.message : String(err)))
              .finally(() => {
                setIngestingMedia(null);
                setMediaBusy(false);
              });
          }
        }
      })
      .then((fn) => {
        if (disposed) {
          fn();
        } else {
          unlisten = fn;
        }
      })
      .catch(() => {});
    return () => {
      disposed = true;
      unlisten?.();
    };
  }, [activeTabId, activeTab, pendingMedia, mediaBusy, openProjectPath, flashNotice, refreshGallery, routePostDropForTab]);

  // Dynamically discover & load any custom vibe-coded engines stored under `.dotproj/engines/*`
  useEffect(() => {
    if (!activeTab) return;
    let cancelled = false;
    void fetch(`${activeTab.endpoint}/engines`)
      .then((r) => (r.ok ? r.json() : null))
      .then(async (body) => {
        if (cancelled || !body?.ok) return;
        const customList = (body.engines?.customEngines ?? []) as Array<{
          targetId: string;
          entryPath?: string | null;
        }>;
        const loaded: RenderEnginePlugin[] = [];
        for (const item of customList) {
          if (!item.entryPath) continue;
          try {
            const esmUrl = `${activeTab.endpoint}/engines-esm/${encodeURI(item.entryPath)}`;
            const plugin = await loadCustomEnginePlugin(esmUrl, {
              cacheBust: drawerRefreshToken,
              onError: (err) => setError(`Custom engine ${err.moduleName}: ${err.message}`),
            });
            loaded.push(plugin);
          } catch (err) {
            setError(err instanceof Error ? err.message : String(err));
          }
        }
        if (!cancelled) {
          setCustomPluginsBySession((prev) => ({ ...prev, [activeTab.sessionId]: loaded }));
        }
      })
      .catch(() => {});
    return () => {
      cancelled = true;
    };
  }, [activeTab, drawerRefreshToken]);

  // Wire native macOS File menu actions (`⌘N`, `⌘O`, `⌘I`, `⌘S`, `⌘1`, `⌘W`).
  useEffect(() => {
    if (!isTauri()) return;
    let disposed = false;
    let unlisten: (() => void) | null = null;
    void listen<string>('menu-action', (event) => {
      if (disposed) return;
      const action = event.payload;
      if (action === 'file.new') {
        void createProject(`Untitled ${projects.length + 1}`, 'blank');
      } else if (action === 'file.new_from_media') {
        void createFromMediaDialog();
      } else if (action === 'file.open') {
        void openFromDiskDialog();
      } else if (action === 'file.import_dotwork') {
        void importDotworkDialog();
      } else if (action === 'file.save' && activeTab) {
        void handleSaveTab(activeTab);
      } else if (action === 'view.home') {
        setActiveTabId('home');
      } else if (action === 'file.close_tab' && activeTab) {
        void closeTab(activeTab.sessionId);
      } else if (activeTab) {
        studioRefs.current[activeTab.sessionId]?.executeCommand(action);
      }
    }).then((fn) => {
      if (disposed) {
        fn();
      } else {
        unlisten = fn;
      }
    });
    return () => {
      disposed = true;
      unlisten?.();
    };
  }, [
    projects.length,
    activeTab,
    createProject,
    createFromMediaDialog,
    openFromDiskDialog,
    importDotworkDialog,
    handleSaveTab,
    closeTab,
  ]);

  useEffect(() => {
    if (!contextMenu) return;
    const dismiss = () => setContextMenu(null);
    const onKey = (e: KeyboardEvent) => {
      if (e.key === 'Escape') setContextMenu(null);
    };
    window.addEventListener('click', dismiss);
    window.addEventListener('keydown', onKey);
    window.addEventListener('blur', dismiss);
    return () => {
      window.removeEventListener('click', dismiss);
      window.removeEventListener('keydown', onKey);
      window.removeEventListener('blur', dismiss);
    };
  }, [contextMenu]);

  const handleArchiveProject = useCallback(
    async (proj: GalleryProjectCard) => {
      setContextMenu(null);
      try {
        setError(null);
        const openTab = tabs.find((t) => t.path === proj.path);
        if (openTab) {
          await closeTab(openTab.sessionId);
        }
        await invoke('gallery_archive', { path: proj.path });
        await refreshGallery();
        flashNotice(`Archived "${proj.title}"`);
      } catch (err) {
        setError(err instanceof Error ? err.message : String(err));
      }
    },
    [tabs, closeTab, refreshGallery, flashNotice],
  );

  const handleRestoreProject = useCallback(
    async (proj: GalleryProjectCard) => {
      setContextMenu(null);
      try {
        setError(null);
        await invoke('gallery_restore', { path: proj.path });
        await refreshGallery();
        flashNotice(`Restored "${proj.title}"`);
      } catch (err) {
        setError(err instanceof Error ? err.message : String(err));
      }
    },
    [refreshGallery, flashNotice],
  );

  const handleDeleteProjectPermanent = useCallback(
    async (proj: GalleryProjectCard) => {
      setContextMenu(null);
      try {
        setError(null);
        const openTab = tabs.find((t) => t.path === proj.path);
        if (openTab) {
          await closeTab(openTab.sessionId);
        }
        await invoke('gallery_delete_permanent', { path: proj.path });
        await refreshGallery();
        flashNotice(`Deleted "${proj.title}" permanently`);
      } catch (err) {
        setError(err instanceof Error ? err.message : String(err));
      }
    },
    [tabs, closeTab, refreshGallery, flashNotice],
  );

  const handleEmptyArchive = useCallback(async () => {
    const archived = projects.filter((p) => p.isArchived);
    if (archived.length === 0) return;
    try {
      setError(null);
      for (const proj of archived) {
        const openTab = tabs.find((t) => t.path === proj.path);
        if (openTab) {
          await closeTab(openTab.sessionId);
        }
        await invoke('gallery_delete_permanent', { path: proj.path });
      }
      await refreshGallery();
      flashNotice(`Permanently deleted ${archived.length} archived project${archived.length === 1 ? '' : 's'}`);
    } catch (err) {
      setError(err instanceof Error ? err.message : String(err));
    }
  }, [projects, tabs, closeTab, refreshGallery, flashNotice]);

  const activeProjects = useMemo(() => projects.filter((p) => !p.isArchived), [projects]);
  const archivedProjects = useMemo(() => projects.filter((p) => p.isArchived), [projects]);

  const filteredProjects = useMemo(() => {
    const q = search.trim().toLowerCase();
    const pool = navFilter === 'archive' ? archivedProjects : activeProjects;
    return pool.filter((p) => {
      if (navFilter === 'recents' && !p.isRecent) return false;
      if (navFilter === 'local' && !p.isLocal) return false;
      if (!q) return true;
      return p.title.toLowerCase().includes(q) || p.path.toLowerCase().includes(q);
    });
  }, [activeProjects, archivedProjects, navFilter, search]);

  if (!isTauri()) {
    return (
      <div className="desk-browser-fallback">
        <h1>Dotwork Desktop</h1>
        <p>
          Launch with <code>pnpm dev:desktop</code> to open the native macOS Tauri app with embedded{' '}
          <code>dotwork-server</code> and the real <code>@dotwork/studio</code> + <code>@dotwork/ui</code>.
        </p>
      </div>
    );
  }

  return (
    <div className="desk-root">
      {/* Unified macOS Overlay Titlebar + Flush Figma-Style Tab Strip */}
      <header className="desk-tabbar" data-tauri-drag-region>
        <button
          type="button"
          className={`desk-tab desk-tab-home ${activeTabId === 'home' ? 'active' : ''}`}
          title="Home (⌘1)"
          aria-label="Home"
          onClick={() => setActiveTabId('home')}
        >
          <svg
            width="14"
            height="14"
            viewBox="0 0 16 16"
            fill="none"
            stroke="currentColor"
            strokeWidth="1.5"
            strokeLinecap="round"
            strokeLinejoin="round"
            aria-hidden="true"
          >
            <path d="M2.5 7.2 8 2.5l5.5 4.7" />
            <path d="M4 6.2v6.8h8V6.2" />
          </svg>
        </button>

        <div className="desk-tabs-scroll" data-tauri-drag-region>
          {tabs.map((tab) => {
            const isDirty = Boolean(dirtyByTab[tab.sessionId]);
            return (
              <div
                key={tab.sessionId}
                role="tab"
                aria-selected={activeTabId === tab.sessionId}
                className={`desk-tab desk-tab-doc ${activeTabId === tab.sessionId ? 'active' : ''} ${isDirty ? 'dirty' : ''}`}
                onClick={() => setActiveTabId(tab.sessionId)}
              >
                <span className="desk-tab-label">{tab.title}</span>
                <button
                  type="button"
                  className="desk-tab-close"
                  title={isDirty ? 'Unsaved changes (⌘S to save) · Click to close (⌘W)' : 'Close Tab (⌘W)'}
                  aria-label={`Close ${tab.title}`}
                  onClick={(e) => {
                    e.stopPropagation();
                    void closeTab(tab.sessionId);
                  }}
                >
                  {isDirty ? <span className="desk-tab-dirty-dot" aria-hidden="true" /> : null}
                  <svg className="desk-tab-close-x" width="10" height="10" viewBox="0 0 10 10" fill="none" stroke="currentColor" strokeWidth="1.4" strokeLinecap="round">
                    <path d="M2 2l6 6M8 2 2 8" />
                  </svg>
                </button>
              </div>
            );
          })}

          <button
            type="button"
            className="desk-tab-add"
            title="New Project (⌘N)"
            aria-label="New Project"
            onClick={() => void createProject(`Untitled ${projects.length + 1}`, 'blank')}
          >
            <svg width="12" height="12" viewBox="0 0 12 12" fill="none" stroke="currentColor" strokeWidth="1.5" strokeLinecap="round">
              <path d="M6 2v8M2 6h8" />
            </svg>
          </button>

          <div className="desk-drag-spacer" data-tauri-drag-region />
        </div>

        {activeTab ? (
          <div className="desk-tabbar-right">
            <button
              type="button"
              className={`desk-chrome-action ${projectDrawerOpen ? 'active' : ''}`}
              onClick={() => {
                setExportOpen(false);
                setProjectDrawerOpen((v) => !v);
              }}
              title="Inspect project Sources, Paperclip (.pc) files, and Conversation Log"
              aria-expanded={projectDrawerOpen}
            >
              <svg width="13" height="13" viewBox="0 0 16 16" fill="none" stroke="currentColor" strokeWidth="1.45" strokeLinecap="round" strokeLinejoin="round">
                <rect x="2.2" y="2.5" width="11.6" height="11" rx="2" />
                <path d="M5.5 6h5M5.5 8.5h5M5.5 11h3" />
              </svg>
              <span>Project</span>
            </button>
            <button
              type="button"
              className={`desk-chrome-action ${exportOpen ? 'active' : ''}`}
              onClick={() => {
                setProjectDrawerOpen(false);
                setExportOpen((v) => !v);
              }}
              title="Export .dotwork, Portable HTML, MOV, GIF, PNG, or SVG Glyph"
              aria-expanded={exportOpen}
            >
              {exportRunning ? (
                <span className="desk-spinner" aria-hidden="true" />
              ) : (
                <svg width="13" height="13" viewBox="0 0 16 16" fill="none" stroke="currentColor" strokeWidth="1.45" strokeLinecap="round" strokeLinejoin="round">
                  <path d="M8 10V2.5M5 5.2 8 2.2l3 3" />
                  <path d="M3 10.5v2.2a.8.8 0 0 0 .8.8h8.4a.8.8 0 0 0 .8-.8v-2.2" />
                </svg>
              )}
              <span>{exportRunning ? `${Math.round((exportJob?.progress ?? 0) * 100)}%` : 'Export'}</span>
            </button>
          </div>
        ) : null}
      </header>

      {/* Clean Monochrome Geist Export Popover (wired directly into dotwork-server) */}
      {exportOpen && activeTab ? (
        <div className="desk-export-backdrop" onClick={() => setExportOpen(false)}>
          <div className="desk-export-popover" onClick={(e) => e.stopPropagation()} role="dialog" aria-label="Export">
            <div className="desk-export-head">
              <span className="desk-export-title">Export</span>
              <span className="desk-export-sub">{activeTab.title}</span>
            </div>

            {(['Portable', 'Motion', 'Still'] as const).map((group) => (
              <div key={group} className="desk-export-group">
                <div className="desk-export-group-label">{group}</div>
                <div className="desk-export-grid">
                  {EXPORT_FORMATS.filter((f) => f.group === group).map((fmt) => (
                    <button
                      key={fmt.id}
                      type="button"
                      className={`desk-export-fmt ${exportFormat === fmt.id ? 'active' : ''}`}
                      onClick={() => setExportFormat(fmt.id)}
                      title={fmt.hint}
                    >
                      {fmt.label}
                    </button>
                  ))}
                </div>
              </div>
            ))}

            <div className="desk-export-hint">
              {EXPORT_FORMATS.find((f) => f.id === exportFormat)?.hint}
            </div>

            {exportFormat === 'mov' ||
            exportFormat === 'mp4' ||
            exportFormat === 'gif' ||
            exportFormat === 'sprite-sheet' ? (
              <div className="desk-export-opts">
                <div className="desk-export-row">
                  <span>Duration</span>
                  <div className="desk-export-pills">
                    {[2, 3, 4, 6].map((sec) => (
                      <button
                        key={sec}
                        type="button"
                        className={`desk-mini-pill ${exportDuration === sec ? 'active' : ''}`}
                        onClick={() => setExportDuration(sec)}
                      >
                        {sec}s
                      </button>
                    ))}
                  </div>
                </div>
                <div className="desk-export-row">
                  <span>FPS</span>
                  <div className="desk-export-pills">
                    {[15, 24, 30, 60].map((fps) => (
                      <button
                        key={fps}
                        type="button"
                        className={`desk-mini-pill ${exportFps === fps ? 'active' : ''}`}
                        onClick={() => setExportFps(fps)}
                      >
                        {fps}
                      </button>
                    ))}
                  </div>
                </div>
                <div className="desk-export-row">
                  <span>Loop</span>
                  <button
                    type="button"
                    className={`desk-toggle ${exportLoopEnabled ? 'on' : ''}`}
                    role="switch"
                    aria-checked={exportLoopEnabled}
                    onClick={() => setExportLoopEnabled((v) => !v)}
                  >
                    <span className="desk-toggle-thumb" />
                  </button>
                </div>
                {exportLoopEnabled ? (
                  <div className="desk-export-row">
                    <span>Loop Style</span>
                    <div className="desk-export-pills">
                      {(
                        [
                          ['crossfade', 'Seamless'],
                          ['ping-pong', 'Ping-Pong'],
                          ['native', 'Native'],
                        ] as const
                      ).map(([id, lbl]) => (
                        <button
                          key={id}
                          type="button"
                          className={`desk-mini-pill ${exportLoopKind === id ? 'active' : ''}`}
                          onClick={() => setExportLoopKind(id)}
                        >
                          {lbl}
                        </button>
                      ))}
                    </div>
                  </div>
                ) : null}
              </div>
            ) : null}

            {exportFormat === 'portable-html' ? (
              <div className="desk-export-opts">
                <div className="desk-export-row">
                  <span>Playback controls</span>
                  <button
                    type="button"
                    className={`desk-toggle ${exportIncludeControls ? 'on' : ''}`}
                    role="switch"
                    aria-checked={exportIncludeControls}
                    onClick={() => setExportIncludeControls((v) => !v)}
                  >
                    <span className="desk-toggle-thumb" />
                  </button>
                </div>
              </div>
            ) : null}

            {exportFormat === 'svg-glyph' ? (
              <div className="desk-export-opts">
                <div className="desk-export-row">
                  <span>Threshold</span>
                  <input
                    type="range"
                    min={0.15}
                    max={0.85}
                    step={0.05}
                    value={exportGlyphThreshold}
                    onChange={(e) => setExportGlyphThreshold(Number(e.target.value))}
                    className="desk-export-slider"
                  />
                </div>
              </div>
            ) : null}

            <button
              type="button"
              className="desk-export-go"
              disabled={exportRunning}
              onClick={() => void handleRunExport()}
            >
              {exportRunning
                ? 'Export in progress…'
                : `Export ${EXPORT_FORMATS.find((f) => f.id === exportFormat)?.label ?? ''}`}
            </button>
          </div>
        </div>
      ) : null}

      {/* Main Content: Figma-Style Home Gallery OR Real Tabbed @dotwork/studio */}
      <div className="desk-workspace">
        {activeTabId === 'home' ? (
          <div
            className={`desk-home ${draggingOverGallery ? 'dragging' : ''}`}
            onDragOver={(e) => {
              e.preventDefault();
              setDraggingOverGallery(true);
            }}
            onDragLeave={(e) => {
              if (e.currentTarget === e.target) setDraggingOverGallery(false);
            }}
            onDrop={(e) => {
              e.preventDefault();
              setDraggingOverGallery(false);
              // In Tauri Desktop, native `onDragDropEvent` already receives Finder drops;
              // skip WebView HTML5 `onDrop` to prevent duplicate/racing imports.
              if (isTauri()) return;
              const dropped = Array.from(e.dataTransfer.files);
              if (dropped.length > 0) void createFromDroppedMedia(dropped);
            }}
          >
            <aside className="desk-sidebar">
              <div className="desk-brand">
                <svg className="desk-brand-mark" width="18" height="18" viewBox="0 0 18 18" fill="none" aria-hidden="true">
                  <circle cx="9" cy="9" r="7.2" stroke="currentColor" strokeOpacity="0.22" strokeWidth="1.2" />
                  <circle cx="9" cy="9" r="1.65" fill="#ffffff" />
                </svg>
                <span className="desk-brand-name">Dotwork</span>
              </div>

              <div className="desk-nav-group">
                <button
                  type="button"
                  className={`desk-nav-item ${navFilter === 'all' ? 'active' : ''}`}
                  onClick={() => setNavFilter('all')}
                >
                  <span>All Projects</span>
                  <span className="desk-nav-count">{activeProjects.length}</span>
                </button>
                <button
                  type="button"
                  className={`desk-nav-item ${navFilter === 'recents' ? 'active' : ''}`}
                  onClick={() => setNavFilter('recents')}
                >
                  <span>Recents</span>
                  <span className="desk-nav-count">{activeProjects.filter((p) => p.isRecent).length}</span>
                </button>
                <button
                  type="button"
                  className={`desk-nav-item ${navFilter === 'local' ? 'active' : ''}`}
                  onClick={() => setNavFilter('local')}
                >
                  <span>Local Folder</span>
                  <span className="desk-nav-count">{activeProjects.filter((p) => p.isLocal).length}</span>
                </button>
                <button
                  type="button"
                  className={`desk-nav-item ${navFilter === 'archive' ? 'active' : ''}`}
                  onClick={() => setNavFilter('archive')}
                >
                  <span>Archive</span>
                  <span className="desk-nav-count">{archivedProjects.length}</span>
                </button>
              </div>

              <div className="desk-nav-divider" />

              <div className="desk-nav-group">
                <button type="button" className="desk-nav-item" onClick={() => void createFromMediaDialog()}>
                  <span>From Media…</span>
                  <span className="desk-kbd">⇧⌘N</span>
                </button>
                <button type="button" className="desk-nav-item" onClick={() => void openFromDiskDialog()}>
                  <span>Open…</span>
                  <span className="desk-kbd">⌘O</span>
                </button>
                <button type="button" className="desk-nav-item" onClick={() => void importDotworkDialog()}>
                  <span>Import .dotwork…</span>
                  <span className="desk-kbd">⌘I</span>
                </button>
              </div>

              {info ? (
                <div
                  className="desk-engine-foot"
                  title={`gRPC: ${info.grpcAddr}\nMCP: ${info.mcpUrl}\nVision: ${info.capabilities.vision.coremlAvailable ? 'CoreML' : info.capabilities.vision.provider}\nLLM: ${info.capabilities.designer.ready ? info.capabilities.designer.provider : 'Not configured'}`}
                >
                  <span className="desk-live-dot" />
                  <span>Local Engine</span>
                  <span className="desk-engine-meta">
                    {info.capabilities.vision.coremlAvailable ? 'CoreML' : 'Ready'}
                  </span>
                </div>
              ) : null}
            </aside>

            <main className="desk-gallery-main">
              <div className="desk-gallery-top">
                <h1 className="desk-gallery-title">
                  {navFilter === 'recents'
                    ? 'Recents'
                    : navFilter === 'local'
                      ? 'Local Folder'
                      : navFilter === 'archive'
                        ? 'Archive'
                        : 'Projects'}
                </h1>

                <div className="desk-gallery-controls">
                  <div className="desk-search-wrap">
                    <svg className="desk-search-icon" width="13" height="13" viewBox="0 0 16 16" fill="none" stroke="currentColor" strokeWidth="1.5" strokeLinecap="round" aria-hidden="true">
                      <circle cx="7" cy="7" r="4.5" />
                      <path d="m10.5 10.5 3 3" />
                    </svg>
                    <input
                      type="search"
                      className="desk-search"
                      placeholder="Search"
                      value={search}
                      onChange={(e) => setSearch(e.target.value)}
                    />
                  </div>
                  {navFilter === 'archive' ? (
                    archivedProjects.length > 0 ? (
                      <button
                        type="button"
                        className="desk-btn-danger-ghost"
                        onClick={() => void handleEmptyArchive()}
                      >
                        Empty Archive
                      </button>
                    ) : null
                  ) : (
                    <button
                      type="button"
                      className="desk-btn-primary"
                      onClick={() => void createProject(`Untitled ${projects.length + 1}`, 'blank')}
                    >
                      <svg width="12" height="12" viewBox="0 0 12 12" fill="none" stroke="currentColor" strokeWidth="1.75" strokeLinecap="round" aria-hidden="true">
                        <path d="M6 2v8M2 6h8" />
                      </svg>
                      <span>New Project</span>
                    </button>
                  )}
                </div>
              </div>

              {filteredProjects.length === 0 ? (
                <div className="desk-empty-gallery">
                  {navFilter === 'archive'
                    ? 'No archived projects. Right-click any project to archive it.'
                    : 'No matching projects.'}
                </div>
              ) : (
                <div className="dw-home-grid">
                  {filteredProjects.map((proj) => {
                    const isOpen = tabs.some((t) => t.path === proj.path);
                    return (
                      <button
                        key={proj.path}
                        type="button"
                        className={`dw-project-card${proj.isArchived ? ' archived' : ''}`}
                        onClick={() => {
                          if (!proj.isArchived) void openProjectPath(proj.path);
                        }}
                        onContextMenu={(e) => {
                          e.preventDefault();
                          const menuW = 210;
                          const menuH = proj.isArchived ? 148 : 184;
                          const x = Math.min(e.clientX, window.innerWidth - menuW - 12);
                          const y = Math.min(e.clientY, window.innerHeight - menuH - 12);
                          setContextMenu({ project: proj, x: Math.max(8, x), y: Math.max(8, y) });
                        }}
                      >
                        <div className="dw-project-card-media">
                          {proj.previewDataUrl ? (
                            <img src={proj.previewDataUrl} alt={proj.title} />
                          ) : (
                            <div className="dw-project-card-placeholder" />
                          )}
                        </div>
                        <div className="dw-project-card-body">
                          <div className="desk-card-title-row">
                            <span className="dw-project-card-title">{proj.title}</span>
                            {isOpen ? <span className="desk-open-dot" title="Open in tab" /> : null}
                          </div>
                          <div className="dw-project-card-sub">{proj.displayDir}</div>
                        </div>
                      </button>
                    );
                  })}
                </div>
              )}
            </main>
          </div>
        ) : null}

        {/* Real full-featured @dotwork/studio mounted inside each open project tab */}
        {tabs.map((tab) => {
          const isVisible = activeTabId === tab.sessionId;
          const tabRegistry = buildRegistryForSession(tab.sessionId);
          const projectEntry = toStudioProject(tab, tabRegistry);
          const registeredEngines = tabRegistry.list();
          const currentTargetId = resolveTargetId(tab, tabRegistry);
          const activeDropPrompt =
            pendingDropAction?.sessionId === tab.sessionId ? pendingDropAction : null;
          const activePipeline =
            pipelineRun?.sessionId === tab.sessionId ? pipelineRun : null;
          return (
            <div
              key={tab.sessionId}
              className="desk-tab-pane"
              style={{ display: isVisible ? 'flex' : 'none' }}
              onDragOver={(e) => {
                if (e.dataTransfer.types.includes('Files')) {
                  e.preventDefault();
                  if (tab.isBlank) setDraggingOverBlank(true);
                }
              }}
              onDragLeave={(e) => {
                if (e.currentTarget === e.target) setDraggingOverBlank(false);
              }}
              onDrop={(e) => {
                setDraggingOverBlank(false);
                // In Tauri, native `onDragDropEvent` already handles Finder drops cleanly — avoid double-ingesting!
                if (isTauri()) return;
                const dropped = Array.from(e.dataTransfer.files);
                const nonDotwork = dropped.filter((f) => !f.name.toLowerCase().endsWith('.dotwork'));
                if (nonDotwork.length > 0) {
                  e.preventDefault();
                  void attachDroppedFilesToTab(tab, nonDotwork);
                }
              }}
            >
              <div className="desk-studio-frame">
                {tab.isBlank ? (
                  <div className={`desk-blank-canvas${draggingOverBlank ? ' dragging' : ''}`}>
                    {ingestingMedia ? (
                      <div className="desk-loader-stage" role="status" aria-live="polite">
                        <span className="desk-loader-ring" aria-hidden="true" />
                        <div className="desk-loader-title">Reading {ingestingMedia.label}…</div>
                        <div className="desk-loader-sub">Preparing style previews</div>
                      </div>
                    ) : (
                      <div className="desk-blank-splash">
                        <div className="desk-blank-icon" aria-hidden="true">
                          <svg
                            width="26"
                            height="26"
                            viewBox="0 0 24 24"
                            fill="none"
                            stroke="currentColor"
                            strokeWidth="1.4"
                            strokeLinecap="round"
                            strokeLinejoin="round"
                          >
                            <rect x="3" y="4" width="18" height="16" rx="3" />
                            <circle cx="8.5" cy="9.5" r="1.4" />
                            <path d="M21 15.5 16.2 10.7a1.2 1.2 0 0 0-1.7 0L7 18.2" />
                          </svg>
                        </div>
                        <div className="desk-blank-title">
                          {draggingOverBlank ? 'Release to import' : 'Drop media onto the canvas'}
                        </div>
                        <button
                          type="button"
                          className="desk-btn-light"
                          onClick={() => void pickMediaForTab(tab)}
                        >
                          <svg
                            width="13"
                            height="13"
                            viewBox="0 0 16 16"
                            fill="none"
                            stroke="currentColor"
                            strokeWidth="1.5"
                            strokeLinecap="round"
                            strokeLinejoin="round"
                            aria-hidden="true"
                          >
                            <path d="M8 11V3M5 6l3-3 3 3" />
                            <path d="M3 11.5v1.2a.8.8 0 0 0 .8.8h8.4a.8.8 0 0 0 .8-.8v-1.2" />
                          </svg>
                          <span>Choose media</span>
                        </button>
                      </div>
                    )}
                  </div>
                ) : (
                  <>
                    <DotworkStudio
                      key={`${tab.sessionId}:${tab.reloadNonce ?? 0}`}
                      ref={(handle) => {
                        studioRefs.current[tab.sessionId] = handle;
                      }}
                      project={projectEntry}
                      sessionId={tab.sessionId}
                      endpoint={tab.endpoint}
                      layout="full"
                      enginePlugins={customPluginsBySession[tab.sessionId]}
                      engines={registeredEngines.map((eng) => ({
                        id: eng.targetId,
                        label: eng.capabilities.label,
                      }))}
                      activeEngineId={currentTargetId}
                      onSelectEngine={(targetId) => {
                        if (targetId !== currentTargetId) void switchTabTarget(tab, targetId);
                      }}
                      initialRightTab={rightTabByTab[tab.sessionId]}
                      onRightTabChange={(nextTab) =>
                        setRightTabByTab((prev) =>
                          prev[tab.sessionId] === nextTab
                            ? prev
                            : { ...prev, [tab.sessionId]: nextTab },
                        )
                      }
                      onDirty={() =>
                        setDirtyByTab((prev) =>
                          prev[tab.sessionId] ? prev : { ...prev, [tab.sessionId]: true },
                        )
                      }
                      onExportDotwork={handleExportDotwork}
                      onExportProgress={handleExportProgress}
                      onImportDotworkFile={createFromDroppedDotwork}
                      onSessionMutated={(snap, reason) =>
                        void handleSessionMutated(tab, snap, reason)
                      }
                    />

                    {activeDropPrompt ? (
                      <div className="desk-drop-action-bar" role="dialog" aria-label="Choose drop action">
                        <div className="desk-drop-action-head">
                          <span>
                            Dropped <strong>{activeDropPrompt.filename}</strong> ({activeDropPrompt.kind})
                          </span>
                          <button
                            type="button"
                            className="desk-mini-pill"
                            onClick={() => setPendingDropAction(null)}
                          >
                            Dismiss
                          </button>
                        </div>
                        <div className="desk-drop-action-row">
                          {activeDropPrompt.actions.map((act) => (
                            <button
                              key={act.id}
                              type="button"
                              className={`desk-drop-action-btn${act.defaultAction ? ' primary' : ''}`}
                              onClick={() => void executeDropAction(tab, act)}
                            >
                              <span className="desk-drop-action-label">{act.label}</span>
                              {act.description ? (
                                <span className="desk-drop-action-desc">{act.description}</span>
                              ) : null}
                            </button>
                          ))}
                        </div>
                      </div>
                    ) : null}

                    {activePipeline ? (
                      <div className="desk-pipeline-overlay" role="status" aria-live="polite">
                        {activePipeline.stages.map((stage, idx) => {
                          const state =
                            idx < activePipeline.activeIdx
                              ? 'done'
                              : idx === activePipeline.activeIdx
                                ? 'active'
                                : 'pending';
                          return (
                            <span key={stage} className={`desk-pipeline-step ${state}`}>
                              {state === 'done' ? '✓' : state === 'active' ? '●' : '○'} {stage}
                              {idx < activePipeline.stages.length - 1 ? ' →' : ''}
                            </span>
                          );
                        })}
                      </div>
                    ) : null}
                  </>
                )}
              </div>
            </div>
          );
        })}
      </div>

      {contextMenu ? (
        <div
          className="desk-context-menu"
          style={{ left: contextMenu.x, top: contextMenu.y }}
          role="menu"
          onClick={(e) => e.stopPropagation()}
        >
          {contextMenu.project.isArchived ? (
            <>
              <button
                type="button"
                className="desk-context-item"
                role="menuitem"
                onClick={() => void handleRestoreProject(contextMenu.project)}
              >
                Restore to Projects
              </button>
              <button
                type="button"
                className="desk-context-item"
                role="menuitem"
                onClick={() => {
                  const p = contextMenu.project.path;
                  setContextMenu(null);
                  void invoke('reveal_in_finder', { path: p });
                }}
              >
                Reveal in Finder
              </button>
              <div className="desk-context-sep" />
              <button
                type="button"
                className="desk-context-item danger"
                role="menuitem"
                onClick={() => void handleDeleteProjectPermanent(contextMenu.project)}
              >
                Delete Permanently
              </button>
            </>
          ) : (
            <>
              <button
                type="button"
                className="desk-context-item"
                role="menuitem"
                onClick={() => {
                  const p = contextMenu.project.path;
                  setContextMenu(null);
                  void openProjectPath(p);
                }}
              >
                Open
              </button>
              <button
                type="button"
                className="desk-context-item"
                role="menuitem"
                onClick={() => {
                  const p = contextMenu.project.path;
                  setContextMenu(null);
                  void invoke('reveal_in_finder', { path: p });
                }}
              >
                Reveal in Finder
              </button>
              <div className="desk-context-sep" />
              <button
                type="button"
                className="desk-context-item"
                role="menuitem"
                onClick={() => void handleArchiveProject(contextMenu.project)}
              >
                Archive
              </button>
              <button
                type="button"
                className="desk-context-item danger"
                role="menuitem"
                onClick={() => void handleDeleteProjectPermanent(contextMenu.project)}
              >
                Delete Permanently
              </button>
            </>
          )}
        </div>
      ) : null}

      {ingestingMedia && !pendingMedia && (!activeTab || !activeTab.isBlank) ? (
        <div className="desk-modal-backdrop">
          <div className="desk-loader-stage" role="status" aria-live="polite">
            <span className="desk-loader-ring" aria-hidden="true" />
            <div className="desk-loader-title">Reading {ingestingMedia.label}…</div>
            <div className="desk-loader-sub">Preparing style previews</div>
          </div>
        </div>
      ) : null}

      {pendingMedia ? (
        <MediaStylePickerModal
          pending={pendingMedia}
          busy={mediaBusy}
          synthesisProgress={synthesisProgress}
          onApplyStyle={(styleId) => void handlePendingApplyStyle(styleId)}
          onBack={handleClosePendingMedia}
          onClose={handleClosePendingMedia}
        />
      ) : null}

      {projectDrawerOpen && activeTab ? (
        <ProjectContextDrawer
          tab={activeTab}
          engines={buildRegistryForSession(activeTab.sessionId).capabilities()}
          refreshToken={drawerRefreshToken}
          onStyleApplied={handleTabStyleApplied}
          onHistoryRestored={(snap) =>
            void handleSessionMutated(
              activeTab,
              snap as unknown as StudioSessionSnapshot,
              'restored',
            )
          }
          onPcHotReloaded={() =>
            setTabs((prev) =>
              prev.map((t) =>
                t.sessionId === activeTab.sessionId
                  ? { ...t, reloadNonce: (t.reloadNonce ?? 0) + 1 }
                  : t,
              ),
            )
          }
          onNotify={flashNotice}
          onError={setError}
          onClose={() => setProjectDrawerOpen(false)}
        />
      ) : null}

      {exportJob ? (
        <div
          className={`desk-export-progress ${exportJob.phase === 'error' ? 'err' : ''}`}
          role="status"
          aria-live="polite"
        >
          <div className="desk-export-progress-head">
            <div className="desk-export-progress-title">
              {exportJob.phase === 'done' ? (
                <svg width="13" height="13" viewBox="0 0 16 16" fill="none" stroke="currentColor" strokeWidth="1.8" strokeLinecap="round" strokeLinejoin="round" aria-hidden="true">
                  <path d="M3.5 8.5 6.5 11.5 12.5 4.5" />
                </svg>
              ) : exportJob.phase === 'error' ? (
                <span className="desk-export-progress-dot err" aria-hidden="true" />
              ) : (
                <span className="desk-spinner" aria-hidden="true" />
              )}
              <span className="desk-export-progress-name">
                {exportJob.filename ?? 'Export'}
              </span>
            </div>
            <div className="desk-export-progress-right">
              {exportJob.phase !== 'done' && exportJob.phase !== 'error' ? (
                <span className="desk-export-progress-pct">
                  {Math.round(Math.max(0, Math.min(1, exportJob.progress)) * 100)}%
                </span>
              ) : null}
              {exportJob.phase === 'done' && exportJob.path ? (
                <button
                  type="button"
                  className="desk-export-reveal"
                  onClick={() => void invoke('reveal_in_finder', { path: exportJob.path })}
                >
                  Reveal
                </button>
              ) : null}
              <button
                type="button"
                className="desk-export-dismiss"
                aria-label="Dismiss export status"
                onClick={() => setExportJob(null)}
              >
                ×
              </button>
            </div>
          </div>

          {exportJob.phase !== 'done' && exportJob.phase !== 'error' ? (
            <div className="desk-progress-track">
              <div
                className="desk-progress-fill"
                style={{ width: `${Math.round(Math.max(0.03, Math.min(1, exportJob.progress)) * 100)}%` }}
              />
            </div>
          ) : null}

          <div className="desk-export-progress-msg">{exportJob.message}</div>
        </div>
      ) : null}

      {notice || error ? (
        <div className={`desk-toast ${error ? 'err' : ''}`}>
          <span>{error ?? notice}</span>
          <button
            type="button"
            onClick={() => {
              setNotice(null);
              setError(null);
            }}
          >
            ×
          </button>
        </div>
      ) : null}
    </div>
  );
}
