import React, { useCallback, useEffect, useMemo, useRef, useState } from 'react';
import { createRoot } from 'react-dom/client';
import {
  IconArrowUpRight,
  IconClose,
  IconComment,
  IconSparkles,
  IconSplit,
  IconUndo,
  KitButton,
  KitDot,
  KitFloatingPill,
  KitIconButton,
  KitText,
  MetalMount,
  mountAttentionOverlayView,
  mountImpactGalleryView,
  mountPinOverlayStandalone,
  StatusToast,
  type AttentionHaloSpec,
  type ImpactGalleryCardItem,
  type ImpactGateBanner,
  type ImpactGraftStrategy,
  type PinOverlayData,
  type PinOverlayStandaloneCtx,
  type StageDraftPin,
  type StagePinItem,
} from '@dotwork/ui/live-bar';
import {
  resolveEditorHandoffUrl,
  type EditorHandoffSpec,
} from '@dotwork/stage-protocol';
import {
  applyFlightCssPatch,
  buildHitForElement,
  clearFlightCssPatch,
  inspectElementAtPoint,
  isEditableElement,
  toLiveHitTarget,
  type LiveDomHit,
  type PcSourceMap,
} from './domTarget.ts';

interface LiveDraftManifest {
  sessionId: string;
  refName: string;
  hasDraft: boolean;
  unsavedBeats: number;
  mainTreeSha256: string;
  draftTreeSha256?: string | null;
  changedPaths: Array<{ path: string; changeKind: string; sha256: string }>;
  designerReady: boolean;
  designerProvider: string;
  designerModel: string;
}

interface BarConfigResponse {
  sessionId: string;
  refName: string;
  mode: 'draft' | 'disk';
  projectRoot?: string;
  mcpEndpoint?: string;
  editorHandoff?: EditorHandoffSpec | null;
  manifest: LiveDraftManifest;
}

interface LivePinEntry {
  id: string;
  author: 'user' | 'designer';
  text: string;
  atMs: number;
}

interface LivePinRecord {
  id: string;
  threadId?: string;
  hit: LiveDomHit;
  prompt: string;
  status: 'working' | 'applied' | 'mcp_queued' | 'error';
  reply?: string;
  entries?: LivePinEntry[];
  resolved?: boolean;
  createdAt: number;
}

interface PreparedSaveState {
  open: boolean;
  preparing: boolean;
  compatibility: 'clean' | 'needsDependencies' | 'blockedByLock' | 'hasConflicts' | 'hasDiagnostics';
  changedPaths: string[];
  affectedComponentCount: number;
  strategy: ImpactGraftStrategy;
  gateVerdict: ImpactGateBanner | null;
  cards: ImpactGalleryCardItem[];
  lockedConflicts: string[];
  compositionConflicts: Array<{ path: string; reason: string }>;
  missingDependencyPaths: string[];
  diagnostics: Array<{ message: string; file?: string }>;
  elementScopeLabel?: string | null;
  scopeFile?: string;
  scopeElementId?: string;
}

const IDENTITY_TRANSFORM = { x: 0, y: 0, z: 1 } as const;

export function LiveDesignBarApp(props: { hostElement: HTMLElement }) {
  const [config, setConfig] = useState<BarConfigResponse | null>(null);
  const [sourceMap, setSourceMap] = useState<PcSourceMap | null>(null);
  const [armed, setArmed] = useState(false);
  const [targeting, setTargeting] = useState(false);
  const [compareMode, setCompareMode] = useState<'draft' | 'disk'>('draft');
  const [hoverHit, setHoverHit] = useState<LiveDomHit | null>(null);
  const [activeHit, setActiveHit] = useState<LiveDomHit | null>(null);
  const [pins, setPins] = useState<LivePinRecord[]>([]);
  const [activePinId, setActivePinId] = useState<string | null>(null);
  const [viewportSize, setViewportSize] = useState(() => ({
    width: typeof window !== 'undefined' ? window.innerWidth : 1280,
    height: typeof window !== 'undefined' ? window.innerHeight : 800,
  }));
  const [layoutTick, setLayoutTick] = useState(0);
  const [workingLabel, setWorkingLabel] = useState<string | null>(null);
  const [halo, setHalo] = useState<AttentionHaloSpec | null>(null);
  const [toast, setToast] = useState<{ text: string; tone?: 'info' | 'ok' | 'error' } | null>(null);
  const [saveState, setSaveState] = useState<PreparedSaveState | null>(null);
  const [saving, setSaving] = useState(false);

  const showToast = useCallback((text: string, tone: 'info' | 'ok' | 'error' = 'info') => {
    setToast({ text, tone });
  }, []);

  useEffect(() => {
    if (!toast) return;
    const t = window.setTimeout(() => setToast(null), 3200);
    return () => window.clearTimeout(t);
  }, [toast]);

  // Keep pinned markers glued to live DOM elements on scroll/resize.
  useEffect(() => {
    let raf = 0;
    const bump = () => {
      cancelAnimationFrame(raf);
      raf = requestAnimationFrame(() => {
        setViewportSize({ width: window.innerWidth, height: window.innerHeight });
        setLayoutTick((v) => v + 1);
      });
    };
    window.addEventListener('resize', bump, { passive: true });
    window.addEventListener('scroll', bump, { passive: true, capture: true });
    return () => {
      cancelAnimationFrame(raf);
      window.removeEventListener('resize', bump);
      window.removeEventListener('scroll', bump, true);
    };
  }, []);

  const refreshConfig = useCallback(async () => {
    try {
      const res = await fetch('/__dotwork/config', { cache: 'no-store' });
      if (!res.ok) return;
      const data = (await res.json()) as BarConfigResponse;
      setConfig(data);
      setCompareMode(data.mode);
      if (data.sessionId) {
        const smRes = await fetch(
          `/__dotwork/api/sessions/${encodeURIComponent(data.sessionId)}/draft/source-map?ref=${encodeURIComponent(data.mode === 'disk' ? 'main' : data.refName)}`,
          { cache: 'no-store' },
        );
        if (smRes.ok) {
          const smData = (await smRes.json()) as { sourceMap?: PcSourceMap };
          if (smData.sourceMap) setSourceMap(smData.sourceMap);
        }
      }
    } catch {
      // Daemon offline / restarting
    }
  }, []);

  useEffect(() => {
    void refreshConfig();
  }, [refreshConfig]);

  // Listen for Vite custom HMR settle event so transient Layer-1 flight CSS clears cleanly.
  useEffect(() => {
    const onHmr = (ev: Event) => {
      const detail = (ev as CustomEvent<{ kind?: string }>).detail;
      requestAnimationFrame(() => clearFlightCssPatch());
      if (detail?.kind) {
        void refreshConfig();
      }
    };
    window.addEventListener('dotwork:hmr-settled', onHmr);
    return () => window.removeEventListener('dotwork:hmr-settled', onHmr);
  }, [refreshConfig]);

  // Subscribe to SSE updates through same-origin `/__dotwork/api/...` proxy.
  useEffect(() => {
    if (!config?.sessionId) return;
    const es = new EventSource(
      `/__dotwork/api/sessions/${encodeURIComponent(config.sessionId)}/events`,
    );
    const onMsg = (ev: MessageEvent<string>) => {
      try {
        const parsed = JSON.parse(ev.data) as {
          eventType?: string;
          payload?: {
            treeSha256?: string;
            liveCssPatch?: Record<string, string>;
            threadId?: string;
            message?: {
              id?: string;
              threadId?: string;
              actor?: { kind?: string; name?: string };
              author?: { kind?: string; name?: string };
              text?: string;
              atMs?: number;
              blocks?: Array<{ kind?: string; text?: string }>;
            };
          };
        };
        if (parsed.eventType === 'live_draft_updated') {
          if (parsed.payload?.liveCssPatch && parsed.payload.treeSha256) {
            applyFlightCssPatch(parsed.payload.treeSha256, parsed.payload.liveCssPatch);
          }
          void refreshConfig();
        } else if (
          parsed.eventType === 'live_draft_saved' ||
          parsed.eventType === 'live_draft_discarded'
        ) {
          clearFlightCssPatch();
          void refreshConfig();
        } else if (
          parsed.eventType === 'room_message_appended' ||
          parsed.eventType === 'room_message'
        ) {
          const msg = parsed.payload?.message;
          const actor = msg?.actor ?? msg?.author;
          if (actor?.kind === 'agent') {
            const replyText =
              (typeof msg?.text === 'string' ? msg.text.trim() : '') ||
              (msg?.blocks ?? [])
                .map((b) => b.text ?? '')
                .filter(Boolean)
                .join(' ')
                .trim();
            const evThreadId = parsed.payload?.threadId ?? msg?.threadId;
            if (replyText) {
              setPins((prev) => {
                let idx = evThreadId
                  ? prev.findIndex((p) => p.threadId && p.threadId === evThreadId)
                  : -1;
                if (idx === -1 && !evThreadId) {
                  idx = prev.findIndex((p) => p.status === 'mcp_queued' || p.status === 'working');
                }
                if (idx === -1) return prev;
                return prev.map((p, i) => {
                  if (i !== idx) return p;
                  const entryId = msg?.id ?? `${p.id}-agent-${Date.now()}`;
                  const existingEntries = p.entries ?? [
                    { id: `${p.id}-u`, author: 'user' as const, text: p.prompt, atMs: p.createdAt },
                    ...(p.reply
                      ? [{ id: `${p.id}-a`, author: 'designer' as const, text: p.reply, atMs: p.createdAt + 1 }]
                      : []),
                  ];
                  if (existingEntries.some((e) => e.id === entryId)) return p;
                  return {
                    ...p,
                    status: 'applied',
                    reply: replyText,
                    entries: [
                      ...existingEntries,
                      {
                        id: entryId,
                        author: 'designer' as const,
                        text: replyText,
                        atMs: msg?.atMs ?? Date.now(),
                      },
                    ],
                  };
                });
              });
              showToast(`${actor.name ?? 'Agent'}: ${replyText.slice(0, 96)}`, 'ok');
            }
          }
        }
      } catch {
        // ignore keepalive
      }
    };
    es.addEventListener('message', onMsg);
    es.addEventListener('live_draft_updated', onMsg as EventListener);
    es.addEventListener('live_draft_saved', onMsg as EventListener);
    es.addEventListener('live_draft_discarded', onMsg as EventListener);
    es.addEventListener('room_message_appended', onMsg as EventListener);
    es.addEventListener('room_message', onMsg as EventListener);
    return () => es.close();
  }, [config?.sessionId, refreshConfig, showToast]);

  // Keyboard shortcuts: Cmd+. arms the bar; Esc collapses cleanly.
  useEffect(() => {
    const onKeyDown = (e: KeyboardEvent) => {
      if ((e.metaKey || e.ctrlKey || e.altKey) && e.key === '.') {
        if (isEditableElement(document.activeElement)) return;
        e.preventDefault();
        setArmed((prev) => {
          const next = !prev;
          setTargeting(next);
          if (!next) {
            setHoverHit(null);
            setActiveHit(null);
            setActivePinId(null);
          }
          return next;
        });
      } else if (
        e.key === 'Escape' &&
        (armed || targeting || activeHit || activePinId || saveState?.open)
      ) {
        if (saveState?.open) {
          setSaveState(null);
          return;
        }
        if (activeHit) {
          setActiveHit(null);
          return;
        }
        if (activePinId) {
          setActivePinId(null);
          return;
        }
        setTargeting(false);
        setHoverHit(null);
      }
    };
    window.addEventListener('keydown', onKeyDown, true);
    return () => window.removeEventListener('keydown', onKeyDown, true);
  }, [armed, targeting, activeHit, activePinId, saveState?.open]);

  // Open-state shield: keep host dropdowns/menus open when clicking non-editable bar controls.
  useEffect(() => {
    const host = props.hostElement;
    const isInsideBar = (e: Event): boolean => {
      const path = typeof e.composedPath === 'function' ? e.composedPath() : [];
      return path.includes(host) || host.contains(e.target as Node);
    };
    const onBarPointerOrMouseDown = (e: Event) => {
      if (!isInsideBar(e)) return;
      const path = typeof e.composedPath === 'function' ? e.composedPath() : [];
      const leaf = path[0] as Element | undefined;
      if (leaf && isEditableElement(leaf)) return;
      e.preventDefault();
      e.stopImmediatePropagation();
    };
    const stopBubbleToHost = (e: Event) => {
      e.stopPropagation();
    };
    const bubbleEvents = [
      'pointerdown',
      'mousedown',
      'pointerup',
      'mouseup',
      'click',
      'contextmenu',
    ] as const;

    window.addEventListener('pointerdown', onBarPointerOrMouseDown, true);
    window.addEventListener('mousedown', onBarPointerOrMouseDown, true);
    for (const ev of bubbleEvents) {
      host.addEventListener(ev, stopBubbleToHost, false);
    }
    return () => {
      window.removeEventListener('pointerdown', onBarPointerOrMouseDown, true);
      window.removeEventListener('mousedown', onBarPointerOrMouseDown, true);
      for (const ev of bubbleEvents) {
        host.removeEventListener(ev, stopBubbleToHost, false);
      }
    };
  }, [props.hostElement]);

  // Hover & click targeting when armed + targeting (0 overhead when dormant).
  useEffect(() => {
    if (!targeting) {
      setHoverHit(null);
      return;
    }
    let rafId = 0;
    const isInsideBar = (e: Event): boolean => {
      const path = typeof e.composedPath === 'function' ? e.composedPath() : [];
      return path.includes(props.hostElement) || props.hostElement.contains(e.target as Node);
    };
    const onMove = (e: PointerEvent) => {
      if (isInsideBar(e)) return;
      cancelAnimationFrame(rafId);
      rafId = requestAnimationFrame(() => {
        const hit = inspectElementAtPoint(e.clientX, e.clientY, props.hostElement, sourceMap);
        setHoverHit(hit);
      });
    };
    const onPointerSuppress = (e: Event) => {
      if (isInsideBar(e)) return;
      e.preventDefault();
      e.stopImmediatePropagation();
    };
    const onClick = (e: MouseEvent) => {
      if (isInsideBar(e)) return;
      const hit = inspectElementAtPoint(e.clientX, e.clientY, props.hostElement, sourceMap);
      if (!hit) return;
      e.preventDefault();
      e.stopImmediatePropagation();
      setActivePinId(null);
      setActiveHit(hit);
    };
    window.addEventListener('pointermove', onMove, { passive: true });
    window.addEventListener('pointerdown', onPointerSuppress, true);
    window.addEventListener('mousedown', onPointerSuppress, true);
    window.addEventListener('pointerup', onPointerSuppress, true);
    window.addEventListener('mouseup', onPointerSuppress, true);
    window.addEventListener('click', onClick, true);
    return () => {
      cancelAnimationFrame(rafId);
      window.removeEventListener('pointermove', onMove);
      window.removeEventListener('pointerdown', onPointerSuppress, true);
      window.removeEventListener('mousedown', onPointerSuppress, true);
      window.removeEventListener('pointerup', onPointerSuppress, true);
      window.removeEventListener('mouseup', onPointerSuppress, true);
      window.removeEventListener('click', onClick, true);
    };
  }, [targeting, props.hostElement, sourceMap]);

  const handleOpenEditor = useCallback(
    (hit?: LiveDomHit | null) => {
      const handoff = config?.editorHandoff;
      if (!handoff || !config?.sessionId) return;
      const ctx = {
        sessionId: config.sessionId,
        refName: config.refName,
        pcId: hit?.pcId,
        file: hit?.file,
        nodeId: hit?.nodeId,
        componentName: hit?.componentName,
        layerId: hit?.layerId,
      };
      if (handoff.mode === 'event') {
        window.dispatchEvent(
          new CustomEvent(handoff.eventName || 'dotwork:open-editor', {
            detail: { ...ctx, target: hit ? toLiveHitTarget(hit) : null },
          }),
        );
        return;
      }
      if (!handoff.urlTemplate) return;
      const url = resolveEditorHandoffUrl(handoff.urlTemplate, ctx);
      if (handoff.mode === 'deeplink') {
        window.location.assign(url);
      } else {
        window.open(url, '_blank', 'noopener,noreferrer');
      }
    },
    [config],
  );

  const dispatchPinTurn = useCallback(
    async (pinId: string, hit: LiveDomHit, prompt: string) => {
      if (!config?.sessionId) return;
      setWorkingLabel(`Editing ${hit.label}`);
      setHalo({
        x: hit.rect.x,
        y: hit.rect.y,
        width: hit.rect.width,
        height: hit.rect.height,
        authorName: 'Dotwork AI',
        authorColor: '#c2ade0',
        label: `Editing ${hit.label}…`,
        instanceIndex: 0,
        instanceCount: Math.max(1, hit.visibleInstances),
      });
      setPins((prev) => prev.map((p) => (p.id === pinId ? { ...p, status: 'working' } : p)));

      try {
        const res = await fetch(
          `/__dotwork/api/sessions/${encodeURIComponent(config.sessionId)}/draft/pin-turn`,
          {
            method: 'POST',
            headers: { 'content-type': 'application/json' },
            body: JSON.stringify({
              prompt,
              refName: config.refName,
              target: {
                pcId: hit.pcId,
                instId: hit.instId,
                layerId: hit.layerId,
                layerLabel: hit.layerLabel,
                engineKind: hit.engineKind,
                file: hit.file,
                nodeId: hit.nodeId,
                componentName: hit.componentName,
                elementName: hit.elementName,
                instancePath: hit.instancePath,
                srcHint: hit.srcHint,
                tagName: hit.tagName,
                textPreview: hit.textPreview,
                x: hit.rect.x,
                y: hit.rect.y,
              },
            }),
          },
        );
        const data = (await res.json()) as {
          ok?: boolean;
          mode?: 'applied' | 'mcp_queued' | 'error';
          threadId?: string;
          reply?: string;
          error?: string;
          treeSha256?: string;
          liveCssPatch?: Record<string, string>;
          gateVerdict?: ImpactGateBanner;
          impactGallery?: ImpactGalleryCardItem[];
          changedPaths?: Array<{ path: string }>;
          affectedComponentCount?: number;
          compatibility?: PreparedSaveState['compatibility'];
        };

        if (data.liveCssPatch && data.treeSha256) {
          applyFlightCssPatch(data.treeSha256, data.liveCssPatch);
        }

        const appendPinReply = (
          p: LivePinRecord,
          nextStatus: LivePinRecord['status'],
          replyText: string | undefined,
        ): LivePinRecord => {
          const baseEntries: LivePinEntry[] = p.entries ?? [
            { id: `${p.id}-u`, author: 'user', text: p.prompt, atMs: p.createdAt },
          ];
          const nextEntries = replyText
            ? [
                ...baseEntries,
                {
                  id: `${p.id}-r-${baseEntries.length}`,
                  author: 'designer' as const,
                  text: replyText,
                  atMs: Date.now(),
                },
              ]
            : baseEntries;
          return {
            ...p,
            threadId: data.threadId ?? p.threadId,
            status: nextStatus,
            reply: replyText ?? p.reply,
            entries: nextEntries,
          };
        };

        if (data.mode === 'mcp_queued') {
          setPins((prev) =>
            prev.map((p) => (p.id === pinId ? appendPinReply(p, 'mcp_queued', data.reply) : p)),
          );
          showToast(data.reply ?? 'Sent to connected agent (MCP).', 'info');
        } else if (data.ok === false) {
          setPins((prev) =>
            prev.map((p) => (p.id === pinId ? appendPinReply(p, 'error', data.error) : p)),
          );
          showToast(data.error ?? 'Edit failed pre-flight validation.', 'error');
        } else {
          setPins((prev) =>
            prev.map((p) => (p.id === pinId ? appendPinReply(p, 'applied', data.reply) : p)),
          );
          showToast(data.reply ?? 'Updated live.', 'ok');
          await refreshConfig();

          if (data.gateVerdict?.status === 'requireReview' && (data.impactGallery?.length ?? 0) > 0) {
            setSaveState({
              open: true,
              preparing: false,
              compatibility: data.compatibility ?? 'clean',
              changedPaths: (data.changedPaths ?? []).map((c) => c.path),
              affectedComponentCount: data.affectedComponentCount ?? data.impactGallery?.length ?? 0,
              strategy: { kind: 'upstream', includeSharedTokens: true },
              gateVerdict: data.gateVerdict,
              cards: data.impactGallery ?? [],
              lockedConflicts: [],
              compositionConflicts: [],
              missingDependencyPaths: [],
              diagnostics: [],
              elementScopeLabel: hit.badge,
              scopeFile: hit.file,
              scopeElementId: hit.nodeId,
            });
          }
        }
      } catch (err) {
        showToast(err instanceof Error ? err.message : 'Request failed', 'error');
        setPins((prev) => prev.map((p) => (p.id === pinId ? { ...p, status: 'error' } : p)));
      } finally {
        setWorkingLabel(null);
        setTimeout(() => setHalo(null), 900);
      }
    },
    [config, refreshConfig, showToast],
  );

  const handleSubmitDraftPin = useCallback(
    (text: string) => {
      if (!activeHit || !text.trim()) return;
      const pinId = `pin-${Date.now()}-${Math.random().toString(36).slice(2, 6)}`;
      const nextPin: LivePinRecord = {
        id: pinId,
        hit: activeHit,
        prompt: text.trim(),
        status: 'working',
        createdAt: Date.now(),
      };
      setPins((prev) => [...prev, nextPin]);
      setActiveHit(null);
      setActivePinId(pinId);
      void dispatchPinTurn(pinId, activeHit, text.trim());
    },
    [activeHit, dispatchPinTurn],
  );

  const handleToggleCompare = useCallback(async () => {
    const nextMode: 'draft' | 'disk' = compareMode === 'draft' ? 'disk' : 'draft';
    clearFlightCssPatch();
    setCompareMode(nextMode);
    try {
      await fetch('/__dotwork/compare', {
        method: 'POST',
        headers: { 'content-type': 'application/json' },
        body: JSON.stringify({ mode: nextMode }),
      });
      showToast(nextMode === 'disk' ? 'Showing original disk files' : 'Showing live state', 'info');
    } catch {
      showToast('Failed to switch compare mode', 'error');
    }
  }, [compareMode, showToast]);

  const commitSaveToDisk = useCallback(
    async (strategy?: ImpactGraftStrategy, scopeFile?: string, scopeElementId?: string) => {
      if (!config?.sessionId) return;
      setSaving(true);
      try {
        const res = await fetch(
          `/__dotwork/api/sessions/${encodeURIComponent(config.sessionId)}/draft/save`,
          {
            method: 'POST',
            headers: { 'content-type': 'application/json' },
            body: JSON.stringify({
              refName: config.refName,
              regenerateCompiled: true,
              strategy:
                strategy && scopeFile && scopeElementId
                  ? {
                      kind: strategy.kind,
                      file: scopeFile,
                      elementId: scopeElementId,
                      preserveHeadProps:
                        strategy.kind === 'detach' ? strategy.preserveHeadProps : undefined,
                      componentName:
                        strategy.kind === 'fork' ? strategy.componentName : undefined,
                      includeSharedTokens:
                        strategy.kind === 'upstream' ? strategy.includeSharedTokens : undefined,
                    }
                  : undefined,
            }),
          },
        );
        const data = (await res.json()) as { ok?: boolean; error?: string; diskWrittenPaths?: string[] };
        if (!res.ok || data.ok === false) {
          showToast(data.error ?? 'Save failed', 'error');
          return;
        }
        clearFlightCssPatch();
        setSaveState(null);
        setCompareMode('draft');
        await refreshConfig();
        const count = data.diskWrittenPaths?.length ?? 1;
        showToast(`Saved ${count} file${count === 1 ? '' : 's'}`, 'ok');
      } catch (err) {
        showToast(err instanceof Error ? err.message : 'Save failed', 'error');
      } finally {
        setSaving(false);
      }
    },
    [config, refreshConfig, showToast],
  );

  const handleRevertDraft = useCallback(async () => {
    if (!config?.sessionId) return;
    try {
      await fetch(
        `/__dotwork/api/sessions/${encodeURIComponent(config.sessionId)}/draft/discard`,
        {
          method: 'POST',
          headers: { 'content-type': 'application/json' },
          body: JSON.stringify({ refName: config.refName }),
        },
      );
      clearFlightCssPatch();
      setSaveState(null);
      setPins([]);
      setActivePinId(null);
      setCompareMode('draft');
      await refreshConfig();
      showToast('Reverted changes', 'info');
    } catch {
      showToast('Failed to revert changes', 'error');
    }
  }, [config, refreshConfig, showToast]);

  const manifest = config?.manifest;
  const hasChanges = Boolean(manifest?.hasDraft);

  // Project persistent live DOM pins into `@dotwork/ui`'s unified `StagePinItem[]`.
  const stagePins = useMemo<StagePinItem[]>(() => {
    void layoutTick;
    return pins.map((pin, idx) => {
      const liveRect = pin.hit.element.isConnected
        ? pin.hit.element.getBoundingClientRect()
        : pin.hit.rect;
      const worldX = liveRect.x + Math.min(liveRect.width - 14, Math.max(14, liveRect.width * 0.85));
      const worldY = liveRect.y + Math.min(20, Math.max(12, liveRect.height * 0.3));
      const entries: LivePinEntry[] =
        pin.entries && pin.entries.length > 0
          ? pin.entries
          : [
              {
                id: `${pin.id}-u`,
                author: 'user' as const,
                text: pin.prompt,
                atMs: pin.createdAt,
              },
              ...(pin.reply
                ? [
                    {
                      id: `${pin.id}-a`,
                      author: 'designer' as const,
                      text: pin.reply,
                      atMs: pin.createdAt + 1,
                    },
                  ]
                : []),
            ];
      return {
        id: pin.id,
        index: idx + 1,
        x: 0,
        y: 0,
        worldX,
        worldY,
        active: activePinId === pin.id,
        label: pin.prompt,
        entityName: pin.hit.label,
        activityLabel: pin.status === 'working' ? `Editing ${pin.hit.label}…` : null,
        replyCount: Math.max(0, entries.length - 1),
        resolved: pin.resolved,
        entries,
      };
    });
  }, [activePinId, layoutTick, pins]);

  // Project active draft target into `@dotwork/ui`'s unified `StageDraftPin`.
  const draftPin = useMemo<StageDraftPin | null>(() => {
    void layoutTick;
    if (!activeHit) return null;
    const rect = activeHit.element.isConnected
      ? activeHit.element.getBoundingClientRect()
      : activeHit.rect;
    // Parent -> child breadcrumb order matching Studio's unified KitPinCard
    const parentToChild = activeHit.breadcrumbs.slice(0, 3).reverse();
    return {
      x: 0,
      y: 0,
      worldX: rect.x + Math.min(rect.width, 240),
      worldY: rect.y + Math.min(rect.height, 28),
      entityName: activeHit.label,
      breadcrumbs: parentToChild.map((crumb) => ({
        label: crumb.label,
        onSelect: () => setActiveHit(buildHitForElement(crumb.element, sourceMap)),
      })),
      headerActionLabel: config?.editorHandoff ? (config.editorHandoff.label ?? 'Studio') : undefined,
      onHeaderAction: config?.editorHandoff ? () => handleOpenEditor(activeHit) : undefined,
      submitLabel: 'Pin',
    };
  }, [activeHit, config?.editorHandoff, handleOpenEditor, layoutTick, sourceMap]);

  return (
    <div
      onKeyDown={(e) => e.stopPropagation()}
      style={{
        position: 'fixed',
        inset: 0,
        zIndex: 2147483647,
        pointerEvents: 'none',
        fontFamily: 'var(--dw-fontSans, var(--dw-font-sans, -apple-system, BlinkMacSystemFont, "Inter", sans-serif))',
        color: 'var(--dw-inkPrimary, var(--dw-ink, #eef2f6))',
      }}
    >
      {/* 2-Color Discipline Hover Target Outline (Accent = .pc, Prop = Host DOM) */}
      {targeting && hoverHit && !activeHit && (
        <div
          style={{
            position: 'fixed',
            left: hoverHit.rect.x,
            top: hoverHit.rect.y,
            width: hoverHit.rect.width,
            height: hoverHit.rect.height,
            border: `1.5px solid ${
              hoverHit.isPaperclip ? 'var(--dw-accent, #85aed1)' : 'var(--dw-prop, #c2ade0)'
            }`,
            borderRadius: 6,
            background: hoverHit.isPaperclip
              ? 'var(--dw-accentSoft, rgba(133, 174, 209, 0.14))'
              : 'var(--dw-propSoft, rgba(194, 173, 224, 0.14))',
            boxSizing: 'border-box',
            pointerEvents: 'none',
          }}
        >
          <div
            style={{
              position: 'absolute',
              ...(hoverHit.rect.x + 280 > window.innerWidth ? { right: 0 } : { left: 0 }),
              top: hoverHit.rect.y > 28 ? -24 : hoverHit.rect.height + 4,
              maxWidth: 'min(360px, calc(100vw - 24px))',
              overflow: 'hidden',
              textOverflow: 'ellipsis',
              background: hoverHit.isPaperclip
                ? 'var(--dw-accent, #85aed1)'
                : 'var(--dw-prop, #c2ade0)',
              color: 'var(--dw-inkOnSolid, #11151a)',
              borderRadius: 5,
              padding: '2px 7px',
              fontSize: 10.5,
              fontWeight: 600,
              whiteSpace: 'nowrap',
              boxShadow: '0 4px 12px rgba(0,0,0,0.35)',
            }}
          >
            {hoverHit.badge}
          </div>
        </div>
      )}

      {/* Plucked AttentionOverlay halo */}
      {halo && <LiveBarAttentionMount halo={halo} />}

      {/* Unified Studio PinOverlay (Persistent Markers + Draft Composer) */}
      {armed || pins.length > 0 ? (
        <LiveBarPinOverlayMount
          data={{
            stageSize: viewportSize,
            transform: IDENTITY_TRANSFORM,
            pins: stagePins,
            draftPin,
            onPinClick: (pinId) => {
              setActiveHit(null);
              setActivePinId((prev) => (prev === pinId ? null : pinId));
            },
            onPinClose: () => setActivePinId(null),
            onPinReply: (pinId, text) => {
              const targetPin = pins.find((p) => p.id === pinId);
              if (!targetPin) return;
              const clean = text.trim();
              if (!clean) return;
              setPins((prev) =>
                prev.map((p) => {
                  if (p.id !== pinId) return p;
                  const baseEntries: LivePinEntry[] = p.entries ?? [
                    { id: `${p.id}-u`, author: 'user', text: p.prompt, atMs: p.createdAt },
                    ...(p.reply
                      ? [{ id: `${p.id}-a`, author: 'designer' as const, text: p.reply, atMs: p.createdAt + 1 }]
                      : []),
                  ];
                  return {
                    ...p,
                    status: 'working',
                    entries: [
                      ...baseEntries,
                      {
                        id: `${p.id}-u-${baseEntries.length}`,
                        author: 'user',
                        text: clean,
                        atMs: Date.now(),
                      },
                    ],
                  };
                }),
              );
              void dispatchPinTurn(pinId, targetPin.hit, clean);
            },
            onPinToggleResolve: (pinId, nextResolved) => {
              setPins((prev) =>
                prev.map((p) => (p.id === pinId ? { ...p, resolved: nextResolved } : p)),
              );
            },
            onDraftPinSubmit: (text) => handleSubmitDraftPin(text),
            onDraftPinDismiss: () => setActiveHit(null),
          }}
        />
      ) : null}

      {/* Plucked zero-React ImpactGalleryView when shared-component review is required */}
      {saveState?.open && (
        <div style={{ pointerEvents: 'auto' }}>
          <LiveBarImpactGalleryMount
            open={saveState.open}
            beatLabel="Shared Component Review"
            compatibility={saveState.compatibility}
            changedPaths={saveState.changedPaths}
            affectedComponentCount={saveState.affectedComponentCount}
            elementScopeLabel={saveState.elementScopeLabel}
            strategy={saveState.strategy}
            onChangeStrategy={(next) =>
              setSaveState((prev) => (prev ? { ...prev, strategy: next } : null))
            }
            gateVerdict={saveState.gateVerdict}
            cards={saveState.cards}
            lockedConflicts={saveState.lockedConflicts}
            compositionConflicts={saveState.compositionConflicts}
            missingDependencyPaths={saveState.missingDependencyPaths}
            diagnostics={saveState.diagnostics}
            preparing={saveState.preparing}
            applying={saving}
            onCancel={() => setSaveState(null)}
            onCommit={() =>
              void commitSaveToDisk(
                saveState.strategy,
                saveState.scopeFile,
                saveState.scopeElementId,
              )
            }
          />
        </div>
      )}

      {/* Calm toast */}
      {toast && (
        <div
          style={{
            position: 'fixed',
            right: 16,
            bottom: 72,
            pointerEvents: 'auto',
          }}
        >
          <StatusToast
            kind={toast.tone === 'error' ? 'error' : 'info'}
            role={toast.tone === 'error' ? 'alert' : 'status'}
            text={toast.text}
            onDismiss={() => setToast(null)}
          />
        </div>
      )}

      {/* Concentric Kit Floating Pill (`40px` outer / `28px` inner / `6px` inset — Matches Studio) */}
      <div
        style={{
          position: 'fixed',
          left: '50%',
          bottom: 16,
          transform: 'translateX(-50%)',
          pointerEvents: 'auto',
          display: 'flex',
          alignItems: 'center',
          gap: 8,
        }}
      >
        {!armed ? (
          <KitFloatingPill>
            <KitIconButton
              size="pill"
              tone="ghost"
              root={{
                title: 'Dotwork Live Design (⌘.)',
                'aria-label': 'Open Dotwork Live Design',
                onClick: () => {
                  setArmed(true);
                  setTargeting(true);
                },
              }}
            >
              <IconSparkles size="sm" />
            </KitIconButton>
            {workingLabel ? <KitDot tone="prop" /> : null}
          </KitFloatingPill>
        ) : workingLabel ? (
          <KitFloatingPill>
            <span
              style={{
                display: 'inline-flex',
                alignItems: 'center',
                gap: 6,
                height: 28,
                padding: '0 8px',
                whiteSpace: 'nowrap',
              }}
            >
              <KitDot tone="prop" />
              <KitText role="caption" tone="primary" weight="medium">
                {workingLabel}
              </KitText>
            </span>
          </KitFloatingPill>
        ) : (
          <KitFloatingPill>
            <KitIconButton
              size="pill"
              tone={targeting ? 'accent' : 'ghost'}
              root={{
                title: targeting ? 'Click any element to comment (Esc)' : 'Pick element to comment',
                'aria-label': 'Toggle pin targeting',
                onClick: () => setTargeting((v) => !v),
              }}
            >
              <IconComment size="sm" />
            </KitIconButton>

            {hasChanges ? (
              <>
                <span
                  style={{
                    width: 1,
                    height: 16,
                    background: 'var(--dw-borderHairline, rgba(255,255,255,0.08))',
                  }}
                />
                <KitIconButton
                  size="pill"
                  tone={compareMode === 'disk' ? 'accent' : 'ghost'}
                  root={{
                    title: compareMode === 'disk' ? 'Back to live changes' : 'Compare against disk',
                    'aria-label': 'Toggle disk compare',
                    onClick: () => void handleToggleCompare(),
                  }}
                >
                  <IconSplit size="sm" />
                </KitIconButton>
                <KitIconButton
                  size="pill"
                  tone="ghost"
                  root={{
                    title: 'Revert changes',
                    'aria-label': 'Revert changes',
                    onClick: () => void handleRevertDraft(),
                  }}
                >
                  <IconUndo size="sm" />
                </KitIconButton>
                <KitButton
                  tone="solid"
                  size="bar"
                  root={{
                    title: 'Apply changes to disk',
                    disabled: saving,
                    onClick: () =>
                      void commitSaveToDisk({ kind: 'upstream', includeSharedTokens: true }),
                  }}
                >
                  {saving ? 'Applying…' : 'Keep'}
                </KitButton>
              </>
            ) : null}

            {config?.editorHandoff ? (
              <>
                <span
                  style={{
                    width: 1,
                    height: 16,
                    background: 'var(--dw-borderHairline, rgba(255,255,255,0.08))',
                  }}
                />
                <KitIconButton
                  size="pill"
                  tone="ghost"
                  root={{
                    title: `Open in ${config.editorHandoff.label ?? 'Studio'}`,
                    'aria-label': 'Open in Studio',
                    onClick: () => handleOpenEditor(activeHit),
                  }}
                >
                  <IconArrowUpRight size="sm" />
                </KitIconButton>
              </>
            ) : null}

            <span
              style={{
                width: 1,
                height: 16,
                background: 'var(--dw-borderHairline, rgba(255,255,255,0.08))',
              }}
            />
            <KitIconButton
              size="pill"
              tone="ghost"
              root={{
                title: 'Minimize (Esc)',
                'aria-label': 'Minimize live bar',
                onClick: () => {
                  setArmed(false);
                  setTargeting(false);
                  setActiveHit(null);
                  setActivePinId(null);
                },
              }}
            >
              <IconClose size="xs" />
            </KitIconButton>
          </KitFloatingPill>
        )}
      </div>
    </div>
  );
}

const LIVE_BAR_IMPACT_STRATEGIES: ReadonlyArray<{
  readonly id: string;
  readonly label: string;
  readonly hint: string;
  readonly value: ImpactGraftStrategy;
}> = [
  { id: 'detach', label: 'Detach', hint: 'Isolate changes onto this instance only (zero blast radius)', value: { kind: 'detach', preserveHeadProps: true } },
  { id: 'fork', label: 'Fork Component', hint: 'Create a sibling variant component and swap only this instance', value: { kind: 'fork' } },
  { id: 'upstream', label: 'Upstream', hint: 'Update the shared component definition for all callers', value: { kind: 'upstream', includeSharedTokens: false } },
  { id: 'upstream-tokens', label: 'Upstream + Tokens', hint: 'Update the shared component and its referenced design tokens', value: { kind: 'upstream', includeSharedTokens: true } },
];

const LIVE_BAR_COMPAT_LABELS: Readonly<Record<string, string>> = {
  clean: 'Clean',
  needsDependencies: 'Needs Dependencies',
  blockedByLock: 'Blocked by Lock',
  hasConflicts: 'Symbol Conflicts',
  hasDiagnostics: 'Validation Warnings',
};

function LiveBarAttentionMount(props: { halo: AttentionHaloSpec }) {
  const haloRef = useRef(props.halo);
  haloRef.current = props.halo;
  const listenersRef = useRef(new Set<() => void>());
  const rtRef = useRef<{
    views: { ui(): Record<string, unknown> };
    in: Record<string, () => void>;
    subscribe(fn: () => void): () => void;
  } | null>(null);
  if (!rtRef.current) {
    rtRef.current = {
      views: {
        ui: () => {
          const h = haloRef.current;
          return {
            arrowX: '0px',
            arrowY: '0px',
            arrowText: '',
            haloX: `${Math.round(h.x - 4)}px`,
            haloY: `${Math.round(h.y - 4)}px`,
            haloW: `${Math.round(h.width + 8)}px`,
            haloH: `${Math.round(h.height + 8)}px`,
            haloAuthor: h.authorName,
            haloLabel: `· ${h.label}`,
            instanceText: `${h.instanceIndex + 1}/${h.instanceCount} ›`,
            showEdgeArrow: false,
            showHalo: true,
            isGhost: Boolean(h.hiddenGhost),
            hasMultipleInstances: h.instanceCount > 1,
          };
        },
      },
      in: { centerClicked: () => {}, cycleClicked: () => {}, dismissClicked: () => {} },
      subscribe: (fn) => {
        listenersRef.current.add(fn);
        return () => listenersRef.current.delete(fn);
      },
    };
  }
  useEffect(() => {
    for (const fn of listenersRef.current) fn();
  });
  const mountFn = useCallback(
    (rootEl: Element, rt: typeof rtRef.current) => mountAttentionOverlayView(rootEl, rt as never),
    [],
  );
  return <MetalMount ctx={rtRef.current} mount={mountFn} />;
}

function LiveBarPinThreadCard(props: {
  pin: StagePinItem;
  onReply?: (text: string) => void;
  onToggleResolve?: (nextResolved: boolean) => void;
  onClose?: () => void;
}) {
  const [replyText, setReplyText] = useState('');
  const { pin } = props;
  const submitReply = () => {
    const clean = replyText.trim();
    if (!clean) return;
    setReplyText('');
    props.onReply?.(clean);
  };
  return (
    <div
      data-testid="live-bar-pin-thread"
      onClick={(e) => e.stopPropagation()}
      onPointerDown={(e) => e.stopPropagation()}
      style={{
        display: 'flex',
        flexDirection: 'column',
        gap: 8,
        padding: 11,
        borderRadius: 'var(--dw-radiusMd, 12px)',
        background: 'var(--dw-bgPanel, #151920)',
        border: '1px solid var(--dw-borderStrong, rgba(255,255,255,0.16))',
        boxShadow: '0 14px 36px var(--dw-shadowOverlay, rgba(0,0,0,0.58))',
        color: 'var(--dw-inkPrimary, #eef2f6)',
      }}
    >
      <div style={{ display: 'flex', alignItems: 'center', justifyContent: 'space-between', gap: 6 }}>
        <div style={{ display: 'inline-flex', alignItems: 'center', gap: 6, minWidth: 0 }}>
          <KitText role="caption" tone="primary" weight="semibold">
            Comment #{pin.index}
          </KitText>
          {pin.entityName ? (
            <span
              style={{
                padding: '1px 6px',
                borderRadius: 4,
                background: 'var(--dw-bgWell, rgba(255,255,255,0.06))',
                color: 'var(--dw-inkMuted, #84909e)',
                fontSize: 10,
                overflow: 'hidden',
                textOverflow: 'ellipsis',
                whiteSpace: 'nowrap',
              }}
            >
              {pin.entityName}
            </span>
          ) : null}
        </div>
        <div style={{ display: 'inline-flex', alignItems: 'center', gap: 4 }}>
          {props.onToggleResolve ? (
            <KitButton
              tone={pin.resolved ? 'accent' : 'ghost'}
              size="bar"
              root={{
                title: pin.resolved ? 'Reopen comment' : 'Resolve comment',
                onClick: (e) => {
                  e.stopPropagation();
                  props.onToggleResolve?.(!pin.resolved);
                },
              }}
            >
              {pin.resolved ? 'Reopen' : 'Resolve'}
            </KitButton>
          ) : null}
          {props.onClose ? (
            <KitIconButton
              size="pill"
              tone="ghost"
              root={{
                'aria-label': 'Close comment thread',
                title: 'Close (Esc)',
                onClick: (e) => {
                  e.stopPropagation();
                  props.onClose?.();
                },
              }}
            >
              <IconClose size="xs" />
            </KitIconButton>
          ) : null}
        </div>
      </div>

      <div style={{ display: 'flex', flexDirection: 'column', gap: 6, maxHeight: 200, overflowY: 'auto' }}>
        {(pin.entries ?? []).map((entry) => (
          <div
            key={entry.id}
            style={{
              padding: '6px 8px',
              borderRadius: 'var(--dw-radiusSm, 6px)',
              background:
                entry.author === 'designer'
                  ? 'var(--dw-accentSoft, rgba(133,174,209,0.14))'
                  : 'var(--dw-bgWell, rgba(255,255,255,0.045))',
              fontSize: 12,
              lineHeight: 1.4,
            }}
          >
            <div style={{ fontSize: 10, fontWeight: 600, color: 'var(--dw-inkMuted, #84909e)', marginBottom: 2 }}>
              {entry.author === 'designer' ? 'Dotwork' : 'You'}
            </div>
            <div>{entry.text}</div>
          </div>
        ))}
        {pin.activityLabel ? (
          <div style={{ display: 'inline-flex', alignItems: 'center', gap: 6, fontSize: 11, color: 'var(--dw-accent, #85aed1)' }}>
            <KitDot tone="prop" />
            <span>{pin.activityLabel}</span>
          </div>
        ) : null}
      </div>

      {props.onReply ? (
        <div style={{ display: 'flex', gap: 6, alignItems: 'center' }}>
          <input
            type="text"
            value={replyText}
            placeholder="Follow up…"
            onChange={(e) => setReplyText(e.target.value)}
            onKeyDown={(e) => {
              if (e.key === 'Enter' && !e.shiftKey) {
                e.preventDefault();
                submitReply();
              } else if (e.key === 'Escape') {
                e.stopPropagation();
                props.onClose?.();
              }
            }}
            style={{
              flex: 1,
              minWidth: 0,
              height: 28,
              padding: '0 8px',
              borderRadius: 'var(--dw-radiusSm, 6px)',
              border: '1px solid var(--dw-border, rgba(255,255,255,0.1))',
              background: 'var(--dw-bgWell, rgba(255,255,255,0.045))',
              color: 'var(--dw-inkPrimary, #eef2f6)',
              fontFamily: 'inherit',
              fontSize: 12,
              outline: 'none',
            }}
          />
          <KitButton
            tone="solid"
            size="bar"
            root={{
              disabled: !replyText.trim(),
              onClick: (e) => {
                e.stopPropagation();
                submitReply();
              },
            }}
          >
            Send
          </KitButton>
        </div>
      ) : null}
    </div>
  );
}

function LiveBarPinOverlayMount(props: { data: PinOverlayData }) {
  const dataRef = useRef(props.data);
  dataRef.current = props.data;
  const listenersRef = useRef(new Set<() => void>());
  const ctxRef = useRef<PinOverlayStandaloneCtx | null>(null);
  if (!ctxRef.current) {
    const mountPinThread = (hostEl: Element, initialPin: StagePinItem) => {
      const mountNode = document.createElement('div');
      hostEl.appendChild(mountNode);
      const root = createRoot(mountNode);
      const renderThread = (pin: StagePinItem) => {
        const d = dataRef.current;
        root.render(
          <LiveBarPinThreadCard
            pin={pin}
            onReply={d.onPinReply ? (text) => d.onPinReply?.(pin.id, text) : undefined}
            onToggleResolve={
              d.onPinToggleResolve
                ? (next) => d.onPinToggleResolve?.(pin.id, next)
                : undefined
            }
            onClose={d.onPinClose}
          />,
        );
      };
      renderThread(initialPin);
      return {
        update(nextPin: StagePinItem) {
          renderThread(nextPin);
        },
        destroy() {
          root.unmount();
          mountNode.remove();
        },
      };
    };
    ctxRef.current = {
      getOptions: () => ({ data: dataRef.current, mountPinThread }),
      subscribe: (fn) => {
        listenersRef.current.add(fn);
        return () => listenersRef.current.delete(fn);
      },
    };
  }
  useEffect(() => {
    for (const fn of listenersRef.current) fn();
  });
  const mountFn = useCallback(
    (rootEl: Element, ctx: PinOverlayStandaloneCtx) => mountPinOverlayStandalone(rootEl, ctx),
    [],
  );
  return <MetalMount ctx={ctxRef.current} mount={mountFn} />;
}

function LiveBarImpactGalleryMount(props: {
  open: boolean;
  beatLabel: string;
  compatibility: 'clean' | 'needsDependencies' | 'blockedByLock' | 'hasConflicts' | 'hasDiagnostics';
  changedPaths: string[];
  affectedComponentCount: number;
  elementScopeLabel?: string | null;
  strategy: ImpactGraftStrategy;
  onChangeStrategy?: (strategy: ImpactGraftStrategy) => void;
  gateVerdict?: ImpactGateBanner | null;
  cards: ImpactGalleryCardItem[];
  lockedConflicts: string[];
  compositionConflicts: Array<{ path: string; reason: string }>;
  missingDependencyPaths: string[];
  diagnostics: Array<{ message: string; file?: string }>;
  preparing: boolean;
  applying: boolean;
  onCommit: () => void;
  onCancel: () => void;
}) {
  const propsRef = useRef(props);
  propsRef.current = props;
  const listenersRef = useRef(new Set<() => void>());

  const ctx = useMemo(() => {
    const buildUi = () => {
      const p = propsRef.current;
      const isHardBlocked = p.compatibility === 'blockedByLock' || p.compatibility === 'hasConflicts';
      const hasSoftWarnings = p.compatibility === 'needsDependencies' || p.compatibility === 'hasDiagnostics';
      const activeKey =
        p.strategy.kind === 'detach'
          ? 'detach'
          : p.strategy.kind === 'fork'
            ? 'fork'
            : p.strategy.includeSharedTokens
              ? 'upstream-tokens'
              : 'upstream';
      const showStrategies = Boolean(p.elementScopeLabel) && Boolean(p.onChangeStrategy);
      const showGateBanner = p.gateVerdict?.status === 'requireReview';
      const alerts: Array<{ id: string; textVal: string; isError: boolean }> = [];
      if (p.lockedConflicts.length > 0) {
        alerts.push({ id: 'locks', textVal: `Active FieldLock(s) prevent modifying: ${p.lockedConflicts.join(', ')}`, isError: true });
      }
      p.compositionConflicts.forEach((c, idx) => alerts.push({ id: `comp-${idx}`, textVal: `${c.path}: ${c.reason}`, isError: true }));
      if (p.missingDependencyPaths.length > 0) {
        alerts.push({ id: 'deps', textVal: `Missing dependencies: ${p.missingDependencyPaths.join(', ')}`, isError: false });
      }
      p.diagnostics.slice(0, 4).forEach((d, idx) => alerts.push({ id: `diag-${idx}`, textVal: d.file ? `${d.file}: ${d.message}` : d.message, isError: false }));
      const cards = p.preparing
        ? []
        : p.cards.map((card) => {
            const hasVisualPair = Boolean(card.beforeImageUrl || card.afterImageUrl);
            const changeBadge = card.changeKind === 'added' ? 'New' : card.changeKind === 'removed' ? 'Removed' : '';
            return {
              id: `${card.targetId ?? 'default'}::${card.file}::${card.componentName}`,
              componentName: card.componentName,
              filePath: card.file,
              changeBadge,
              targetId: card.targetId ?? '',
              hopLabel: card.hopDepth === 0 ? 'Direct' : `Hop ${card.hopDepth}`,
              beforeUrl: card.beforeImageUrl ?? '',
              afterUrl: card.afterImageUrl ?? '',
              beforePlaceholder: card.changeKind === 'added' ? 'Not in Live' : 'No preview',
              afterPlaceholder: card.changeKind === 'removed' ? 'Removed in Draft' : 'No preview',
              diffSummary: card.diffSummary ?? '',
              visuallyChanged: card.visuallyChanged,
              selectable: false,
              hasChangeBadge: Boolean(changeBadge),
              hasTargetId: Boolean(card.targetId),
              hasVisualPair,
              hasBeforeImg: Boolean(card.beforeImageUrl),
              hasAfterImg: Boolean(card.afterImageUrl),
              hasDiffSummary: !hasVisualPair && Boolean(card.diffSummary),
              hasReasons: card.reasons.length > 0,
              reasons: card.reasons.slice(0, 3).map((r, i) => ({ id: `${card.componentName}-r-${i}`, reasonText: r })),
            };
          });
      const showChangedPaths = !p.preparing && cards.length === 0 && p.changedPaths.length > 0;
      const gateTokens = p.gateVerdict?.touchedSharedTokens?.length
        ? ` Shared tokens: ${p.gateVerdict.touchedSharedTokens.join(', ')}`
        : '';
      return {
        titleText: p.elementScopeLabel ? `Prepare Commit · ${p.elementScopeLabel}` : `Prepare Commit · ${p.beatLabel}`,
        subtitleText: `${p.changedPaths.length} ${p.changedPaths.length === 1 ? 'file' : 'files'} · ${p.affectedComponentCount} ${p.affectedComponentCount === 1 ? 'component' : 'components'} in blast radius`,
        compatLabel: LIVE_BAR_COMPAT_LABELS[p.compatibility] ?? p.compatibility,
        gateSummaryText: showGateBanner ? `Refactor Radar: ${p.gateVerdict?.surpriseReason || 'This edit reaches beyond the local scope.'}${gateTokens}` : '',
        commitBtnLabel: p.applying ? 'Committing…' : hasSoftWarnings ? 'Commit with Warnings' : 'Commit to Live',
        open: p.open,
        showStrategies,
        showGateBanner,
        hasAlerts: alerts.length > 0,
        preparing: p.preparing,
        hasCards: !p.preparing && cards.length > 0,
        hasChangedPaths: showChangedPaths,
        disableCancel: p.applying,
        disableCommit: p.preparing || p.applying || isHardBlocked,
        strategies: showStrategies
          ? LIVE_BAR_IMPACT_STRATEGIES.map((o) => ({
              id: o.id,
              label: o.label,
              hint: o.hint,
              testId: `impact-strategy-${o.id}`,
              active: activeKey === o.id,
              disabled: p.preparing || p.applying,
            }))
          : [],
        alerts,
        cards,
        files: showChangedPaths ? p.changedPaths.map((fp) => ({ id: fp, pathLabel: fp })) : [],
      };
    };
    return {
      views: { ui: buildUi },
      in: {
        strategySelected: (ev: { id: string }) => {
          const found = LIVE_BAR_IMPACT_STRATEGIES.find((o) => o.id === ev.id);
          if (found) propsRef.current.onChangeStrategy?.(found.value);
        },
        cardClicked: () => {},
        cancelClicked: () => propsRef.current.onCancel(),
        commitClicked: () => propsRef.current.onCommit(),
      },
      subscribe: (fn: () => void) => {
        listenersRef.current.add(fn);
        return () => listenersRef.current.delete(fn);
      },
    };
  }, []);

  useEffect(() => {
    for (const fn of listenersRef.current) fn();
  });

  return <MetalMount mount={mountImpactGalleryView} ctx={ctx} />;
}
