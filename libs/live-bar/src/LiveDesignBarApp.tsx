import React, { useCallback, useEffect, useMemo, useRef, useState } from 'react';
import {
  AttentionOverlay,
  BadgePill,
  ImpactGalleryDrawer,
  MotesSpinner,
  StageModeBtn,
  StageToolbarPill,
  StageToolBtn,
  StageToolSep,
  StatusToast,
  type AttentionHaloSpec,
  type ImpactGalleryCardItem,
  type ImpactGateBanner,
  type ImpactGraftStrategy,
} from '@dotwork/ui';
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

interface QueuedPin {
  id: string;
  hit: LiveDomHit;
  prompt: string;
  status: 'queued' | 'working' | 'applied' | 'mcp_queued' | 'error';
  reply?: string;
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

function StarGlyph() {
  return (
    <svg width="14" height="14" viewBox="0 0 16 16" fill="currentColor" aria-hidden="true">
      <path d="M8 1.2l1.85 4.45L14.5 7.5l-4.65 1.85L8 13.8l-1.85-4.45L1.5 7.5l4.65-1.85L8 1.2z" />
    </svg>
  );
}

function MicGlyph() {
  return (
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
      <rect x="5.5" y="1.8" width="5" height="8.2" rx="2.5" />
      <path d="M3.2 7.8a4.8 4.8 0 0 0 9.6 0" />
      <path d="M8 12.6v2.1" />
    </svg>
  );
}

interface SpeechRecognitionLike {
  continuous: boolean;
  interimResults: boolean;
  lang: string;
  onresult: ((ev: { results: ArrayLike<ArrayLike<{ transcript: string }>> }) => void) | null;
  onerror: (() => void) | null;
  onend: (() => void) | null;
  start(): void;
  stop(): void;
}

function createSpeechRecognition(): SpeechRecognitionLike | null {
  const w = window as unknown as Record<string, unknown>;
  const Ctor = (w.SpeechRecognition ?? w.webkitSpeechRecognition) as
    | (new () => SpeechRecognitionLike)
    | undefined;
  if (!Ctor) return null;
  try {
    const rec = new Ctor();
    rec.continuous = false;
    rec.interimResults = true;
    rec.lang = navigator.language || 'en-US';
    return rec;
  } catch {
    return null;
  }
}

export function LiveDesignBarApp(props: { hostElement: HTMLElement }) {
  const [config, setConfig] = useState<BarConfigResponse | null>(null);
  const [sourceMap, setSourceMap] = useState<PcSourceMap | null>(null);
  const [armed, setArmed] = useState(false);
  const [targeting, setTargeting] = useState(false);
  const [batchMode, setBatchMode] = useState(false);
  const [compareMode, setCompareMode] = useState<'draft' | 'disk'>('draft');
  const [hoverHit, setHoverHit] = useState<LiveDomHit | null>(null);
  const [activeHit, setActiveHit] = useState<LiveDomHit | null>(null);
  const [composerText, setComposerText] = useState('');
  const [listening, setListening] = useState(false);
  const [pins, setPins] = useState<QueuedPin[]>([]);
  const [workingLabel, setWorkingLabel] = useState<string | null>(null);
  const [halo, setHalo] = useState<AttentionHaloSpec | null>(null);
  const [toast, setToast] = useState<{ text: string; tone?: 'info' | 'ok' | 'error' } | null>(null);
  const [saveState, setSaveState] = useState<PreparedSaveState | null>(null);
  const [saving, setSaving] = useState(false);
  const [expandedCard, setExpandedCard] = useState<ImpactGalleryCardItem | null>(null);

  const speechRef = useRef<SpeechRecognitionLike | null>(null);
  const inputRef = useRef<HTMLTextAreaElement | null>(null);

  const showToast = useCallback((text: string, tone: 'info' | 'ok' | 'error' = 'info') => {
    setToast({ text, tone });
  }, []);

  useEffect(() => {
    if (!toast) return;
    const t = window.setTimeout(() => setToast(null), 3200);
    return () => window.clearTimeout(t);
  }, [toast]);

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
            message?: {
              author?: { kind?: string; name?: string };
              blocks?: Array<{ kind?: string; text?: string }>;
            };
            kind?: string;
            text?: string;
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
        } else if (parsed.eventType === 'room_message') {
          const msg = parsed.payload?.message;
          if (msg?.author?.kind === 'agent') {
            const replyText = (msg.blocks ?? [])
              .map((b) => b.text ?? '')
              .filter(Boolean)
              .join(' ')
              .trim();
            if (replyText) {
              setPins((prev) => {
                const idx = prev.findIndex((p) => p.status === 'mcp_queued' || p.status === 'working');
                if (idx === -1) return prev;
                return prev.map((p, i) =>
                  i === idx ? { ...p, status: 'applied', reply: replyText } : p,
                );
              });
              showToast(`${msg.author.name ?? 'Agent'}: ${replyText.slice(0, 96)}`, 'ok');
            }
          }
        }
      } catch {
        // ignore non-JSON keepalive
      }
    };
    es.addEventListener('message', onMsg);
    es.addEventListener('live_draft_updated', onMsg as EventListener);
    es.addEventListener('live_draft_saved', onMsg as EventListener);
    es.addEventListener('live_draft_discarded', onMsg as EventListener);
    es.addEventListener('room_message', onMsg as EventListener);
    return () => es.close();
  }, [config?.sessionId, refreshConfig, showToast]);

  // Keyboard shortcuts: Cmd+. / Alt+. arms the bar; Esc disarms cleanly without trapping inputs.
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
          }
          return next;
        });
      } else if (e.key === 'Escape' && (armed || targeting || activeHit || saveState?.open)) {
        if (saveState?.open) {
          setSaveState(null);
          return;
        }
        if (activeHit) {
          setActiveHit(null);
          return;
        }
        setTargeting(false);
        setHoverHit(null);
      }
    };
    window.addEventListener('keydown', onKeyDown, true);
    return () => window.removeEventListener('keydown', onKeyDown, true);
  }, [armed, targeting, activeHit, saveState?.open]);

  // Open-state shield: keep host dropdowns, popovers, and menus open when clicking any
  // non-editable button on `<dotwork-design-bar>`. Blocks both focus theft (preventDefault on
  // pointerdown/mousedown) and document/window outside-click listeners (capture & bubble).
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
      // Preserve activeElement on open host dropdowns and defeat capture-phase dismiss listeners
      // (e.g. Radix DismissableLayer) while allowing the separate `click` event to fire our buttons.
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

  // Hover & click targeting when targeting mode is armed (0 overhead when dormant!).
  // Suppresses host pointerdown/mousedown/mouseup/click at capture phase so picking an item
  // inside an open dropdown selects it cleanly without triggering it or closing the menu.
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
      setActiveHit(hit);
      setComposerText('');
      setTimeout(() => inputRef.current?.focus(), 0);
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
            detail: {
              ...ctx,
              target: hit ? toLiveHitTarget(hit) : null,
            },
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
      setWorkingLabel(`Drafting on ${hit.label}…`);
      setHalo({
        x: hit.rect.x,
        y: hit.rect.y,
        width: hit.rect.width,
        height: hit.rect.height,
        authorName: 'Dotwork AI',
        authorColor: '#f59e0b',
        label: `Editing ${hit.label}…`,
        instanceIndex: 0,
        instanceCount: Math.max(1, hit.visibleInstances),
      });
      setPins((prev) =>
        prev.map((p) => (p.id === pinId ? { ...p, status: 'working' } : p)),
      );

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

        if (data.mode === 'mcp_queued') {
          setPins((prev) =>
            prev.map((p) =>
              p.id === pinId ? { ...p, status: 'mcp_queued', reply: data.reply } : p,
            ),
          );
          showToast(data.reply ?? 'Pin queued for your connected coding agent (MCP).', 'info');
        } else if (data.ok === false) {
          setPins((prev) =>
            prev.map((p) =>
              p.id === pinId ? { ...p, status: 'error', reply: data.error } : p,
            ),
          );
          showToast(data.error ?? 'Draft edit failed pre-flight validation.', 'error');
        } else {
          setPins((prev) =>
            prev.map((p) =>
              p.id === pinId ? { ...p, status: 'applied', reply: data.reply } : p,
            ),
          );
          showToast(data.reply ?? 'Live draft updated (unsaved).', 'ok');
          await refreshConfig();

          // If blast radius surprises the requested scope, open ImpactGalleryDrawer automatically!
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

  const handleSubmitComposer = useCallback(() => {
    const trimmed = composerText.trim();
    if (!activeHit || !trimmed) return;
    const pinId = `pin-${Date.now()}-${Math.random().toString(36).slice(2, 6)}`;
    const nextPin: QueuedPin = {
      id: pinId,
      hit: activeHit,
      prompt: trimmed,
      status: batchMode ? 'queued' : 'working',
    };
    setPins((prev) => [...prev, nextPin]);
    setActiveHit(null);
    setComposerText('');
    if (!batchMode) {
      void dispatchPinTurn(pinId, activeHit, trimmed);
    } else {
      showToast(`Queued pin #${pins.length + 1} · click Apply All when ready`, 'info');
    }
  }, [activeHit, batchMode, composerText, dispatchPinTurn, pins.length, showToast]);

  const handleApplyBatch = useCallback(async () => {
    const queued = pins.filter((p) => p.status === 'queued');
    for (const pin of queued) {
      await dispatchPinTurn(pin.id, pin.hit, pin.prompt);
    }
  }, [pins, dispatchPinTurn]);

  const handleToggleVoice = useCallback(() => {
    if (listening) {
      speechRef.current?.stop();
      setListening(false);
      return;
    }
    const rec = createSpeechRecognition();
    if (!rec) {
      showToast('Browser speech recognition is unavailable here — type directly in the pin.', 'info');
      return;
    }
    speechRef.current = rec;
    setListening(true);
    rec.onresult = (ev) => {
      const chunks: string[] = [];
      for (let i = 0; i < ev.results.length; i += 1) {
        const res = ev.results[i];
        if (res && res[0]) chunks.push(res[0].transcript);
      }
      setComposerText(chunks.join(' ').trim());
    };
    rec.onerror = () => setListening(false);
    rec.onend = () => setListening(false);
    rec.start();
  }, [listening, showToast]);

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
      showToast(nextMode === 'disk' ? 'Showing original disk files' : 'Showing live draft', 'info');
    } catch {
      showToast('Failed to switch compare mode', 'error');
    }
  }, [compareMode, showToast]);

  const fetchPreparedSave = useCallback(
    async (strategy: ImpactGraftStrategy, scopeFile?: string, scopeElementId?: string) => {
      if (!config?.sessionId) return;
      setSaveState((prev) =>
        prev
          ? { ...prev, preparing: true, strategy }
          : {
              open: true,
              preparing: true,
              compatibility: 'clean',
              changedPaths: [],
              affectedComponentCount: 0,
              strategy,
              gateVerdict: null,
              cards: [],
              lockedConflicts: [],
              compositionConflicts: [],
              missingDependencyPaths: [],
              diagnostics: [],
              scopeFile,
              scopeElementId,
            },
      );
      try {
        const res = await fetch(
          `/__dotwork/api/sessions/${encodeURIComponent(config.sessionId)}/draft/prepare`,
          {
            method: 'POST',
            headers: { 'content-type': 'application/json' },
            body: JSON.stringify({
              refName: config.refName,
              strategy:
                scopeFile && scopeElementId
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
        const data = (await res.json()) as {
          compatibility?: PreparedSaveState['compatibility'];
          changedPaths?: string[];
          affectedComponentCount?: number;
          gateVerdict?: ImpactGateBanner;
          impactGallery?: ImpactGalleryCardItem[];
          lockedConflicts?: string[];
          compositionConflicts?: Array<{ path: string; reason: string }>;
          missingDependencyPaths?: string[];
          diagnostics?: Array<{ message: string; file?: string }>;
        };

        // Silent fast path: local-only change with zero conflicts/blast-radius surprise!
        const hasBlastRadius =
          (data.affectedComponentCount ?? 0) > 1 ||
          data.gateVerdict?.status === 'requireReview' ||
          (data.lockedConflicts?.length ?? 0) > 0 ||
          (data.compositionConflicts?.length ?? 0) > 0;

        if (!hasBlastRadius && !saveState?.open) {
          setSaveState(null);
          await commitSaveToDisk(strategy, scopeFile, scopeElementId);
          return;
        }

        setSaveState({
          open: true,
          preparing: false,
          compatibility: data.compatibility ?? 'clean',
          changedPaths: data.changedPaths ?? [],
          affectedComponentCount: data.affectedComponentCount ?? 0,
          strategy,
          gateVerdict: data.gateVerdict ?? null,
          cards: data.impactGallery ?? [],
          lockedConflicts: data.lockedConflicts ?? [],
          compositionConflicts: data.compositionConflicts ?? [],
          missingDependencyPaths: data.missingDependencyPaths ?? [],
          diagnostics: data.diagnostics ?? [],
          scopeFile,
          scopeElementId,
        });
      } catch (err) {
        setSaveState(null);
        showToast(err instanceof Error ? err.message : 'Prepare failed', 'error');
      }
    },
    [config, saveState?.open, showToast],
  );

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
        setPins([]);
        setCompareMode('draft');
        await refreshConfig();
        const count = data.diskWrittenPaths?.length ?? 1;
        showToast(`Saved ${count} file${count === 1 ? '' : 's'} to disk`, 'ok');
      } catch (err) {
        showToast(err instanceof Error ? err.message : 'Save failed', 'error');
      } finally {
        setSaving(false);
      }
    },
    [config, refreshConfig, showToast],
  );

  const handleDiscard = useCallback(async () => {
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
      setCompareMode('draft');
      await refreshConfig();
      showToast('Discarded draft — restored disk state', 'info');
    } catch {
      showToast('Failed to discard draft', 'error');
    }
  }, [config, refreshConfig, showToast]);

  const handleGalleryCardFocus = useCallback(
    (card: ImpactGalleryCardItem) => {
      // Smart non-brittle navigation: spotlight on-page element if present, otherwise expand live preview in drawer.
      try {
        const match = document.querySelector(`[data-pc-id^="${CSS.escape(card.file)}#"]`);
        if (match) {
          match.scrollIntoView({ behavior: 'smooth', block: 'center' });
          const hit = buildHitForElement(match, sourceMap);
          setHalo({
            x: hit.rect.x,
            y: hit.rect.y,
            width: hit.rect.width,
            height: hit.rect.height,
            authorName: card.componentName,
            authorColor: '#38bdf8',
            label: `${card.componentName} · affected`,
            instanceIndex: 0,
            instanceCount: Math.max(1, hit.visibleInstances),
          });
          setTimeout(() => setHalo(null), 2200);
          return;
        }
      } catch {
        // fall through to inline zoom
      }
      setExpandedCard(card);
    },
    [],
  );

  const manifest = config?.manifest;
  const unsavedCount = manifest?.hasDraft ? Math.max(1, manifest.unsavedBeats) : 0;
  const queuedCount = useMemo(() => pins.filter((p) => p.status === 'queued').length, [pins]);
  const readinessLabel = manifest?.designerReady
    ? `${manifest.designerProvider || 'Designer'} ready`
    : 'MCP Agent';

  const composerPos = useMemo(() => {
    if (!activeHit) return null;
    const width = 336;
    const x = Math.min(Math.max(12, activeHit.rect.x), Math.max(12, window.innerWidth - width - 12));
    const belowY = activeHit.rect.y + activeHit.rect.height + 10;
    const y = belowY + 180 < window.innerHeight ? belowY : Math.max(12, activeHit.rect.y - 170);
    return { x, y, width };
  }, [activeHit]);

  return (
    <div
      style={{
        position: 'fixed',
        inset: 0,
        zIndex: 2147483647,
        pointerEvents: 'none',
        fontFamily: 'var(--dw-font-sans, -apple-system, BlinkMacSystemFont, "Inter", sans-serif)',
        color: 'var(--dw-ink, #f4f4f6)',
      }}
    >
      {/* Live hover outline & context badge (only when armed + targeting) */}
      {targeting && hoverHit && !activeHit && (
        <div
          style={{
            position: 'fixed',
            left: hoverHit.rect.x,
            top: hoverHit.rect.y,
            width: hoverHit.rect.width,
            height: hoverHit.rect.height,
            border: `1.5px solid ${hoverHit.isPaperclip ? '#60a5fa' : '#f59e0b'}`,
            borderRadius: 4,
            background: hoverHit.isPaperclip
              ? 'rgba(96, 165, 250, 0.08)'
              : 'rgba(245, 158, 11, 0.08)',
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
              background: '#111216',
              color: '#f4f4f6',
              border: '1px solid rgba(255,255,255,0.14)',
              borderRadius: 6,
              padding: '2px 7px',
              fontSize: 11,
              fontWeight: 500,
              whiteSpace: 'nowrap',
              boxShadow: '0 4px 12px rgba(0,0,0,0.35)',
            }}
          >
            {hoverHit.badge}
          </div>
        </div>
      )}

      {/* Plucked AttentionOverlay halo for active AI work or blast-radius spotlight */}
      {halo && <AttentionOverlay halo={halo} />}

      {/* Active pin composer popover (stops keyboard events inside Shadow DOM) */}
      {activeHit && composerPos && (
        <div
          onKeyDown={(e) => e.stopPropagation()}
          onKeyUp={(e) => e.stopPropagation()}
          onKeyPress={(e) => e.stopPropagation()}
          style={{
            position: 'fixed',
            left: composerPos.x,
            top: composerPos.y,
            width: composerPos.width,
            pointerEvents: 'auto',
            background: 'rgba(19, 20, 25, 0.96)',
            backdropFilter: 'blur(16px)',
            border: '1px solid rgba(255,255,255,0.14)',
            borderRadius: 12,
            padding: 10,
            boxShadow: '0 14px 36px rgba(0,0,0,0.48)',
            display: 'flex',
            flexDirection: 'column',
            gap: 8,
          }}
        >
          {/* Semantic layer label + parent breadcrumbs + optional Studio handoff */}
          <div style={{ display: 'flex', alignItems: 'center', gap: 4, flexWrap: 'wrap' }}>
            {activeHit.breadcrumbs.slice(0, 4).map((crumb, idx) => (
              <React.Fragment key={`${crumb.label}-${idx}`}>
                {idx > 0 && <span style={{ opacity: 0.45, fontSize: 10 }}>←</span>}
                <button
                  type="button"
                  onClick={() => setActiveHit(buildHitForElement(crumb.element, sourceMap))}
                  style={{
                    background: idx === 0 ? 'rgba(96,165,250,0.2)' : 'rgba(255,255,255,0.06)',
                    color: idx === 0 ? '#93c5fd' : '#d4d4d8',
                    border: 'none',
                    borderRadius: 5,
                    padding: '2px 6px',
                    fontSize: 11,
                    fontWeight: idx === 0 ? 600 : 400,
                    cursor: 'pointer',
                  }}
                >
                  {crumb.label}
                </button>
              </React.Fragment>
            ))}
            {config?.editorHandoff && (
              <button
                type="button"
                onClick={() => handleOpenEditor(activeHit)}
                title={`Open ${activeHit.label} in ${config.editorHandoff.label ?? 'Studio'}`}
                style={{
                  marginLeft: 'auto',
                  background: 'transparent',
                  color: '#a1a1aa',
                  border: '1px solid rgba(255,255,255,0.12)',
                  borderRadius: 5,
                  padding: '1px 6px',
                  fontSize: 10,
                  fontWeight: 500,
                  cursor: 'pointer',
                  whiteSpace: 'nowrap',
                }}
              >
                {`${config.editorHandoff.label ?? 'Studio'} ↗`}
              </button>
            )}
          </div>

          <textarea
            ref={inputRef}
            value={composerText}
            onChange={(e) => setComposerText(e.target.value)}
            onKeyDown={(e) => {
              e.stopPropagation();
              if (e.key === 'Enter' && !e.shiftKey) {
                e.preventDefault();
                handleSubmitComposer();
              } else if (e.key === 'Escape') {
                e.preventDefault();
                setActiveHit(null);
              }
            }}
            placeholder={listening ? 'Listening… speak your change' : `Describe change for ${activeHit.label}…`}
            rows={2}
            style={{
              width: '100%',
              boxSizing: 'border-box',
              resize: 'none',
              background: 'rgba(255,255,255,0.05)',
              color: '#f4f4f6',
              border: '1px solid rgba(255,255,255,0.12)',
              borderRadius: 8,
              padding: '7px 9px',
              fontSize: 12,
              lineHeight: 1.4,
              outline: 'none',
              fontFamily: 'inherit',
            }}
          />

          <div style={{ display: 'flex', alignItems: 'center', gap: 6 }}>
            <button
              type="button"
              onClick={handleToggleVoice}
              title="Tap to speak"
              style={{
                display: 'inline-flex',
                alignItems: 'center',
                gap: 4,
                padding: '4px 8px',
                borderRadius: 7,
                border: '1px solid rgba(255,255,255,0.14)',
                background: listening ? 'rgba(239,68,68,0.22)' : 'rgba(255,255,255,0.06)',
                color: listening ? '#fca5a5' : '#e4e4e7',
                fontSize: 11,
                cursor: 'pointer',
              }}
            >
              <MicGlyph />
              {listening ? 'Stop' : 'Speak'}
            </button>
            <div style={{ flex: 1 }} />
            <button
              type="button"
              onClick={() => setActiveHit(null)}
              style={{
                padding: '4px 8px',
                borderRadius: 7,
                border: 'none',
                background: 'transparent',
                color: '#a1a1aa',
                fontSize: 11,
                cursor: 'pointer',
              }}
            >
              Cancel
            </button>
            <button
              type="button"
              onClick={handleSubmitComposer}
              disabled={!composerText.trim()}
              style={{
                padding: '5px 10px',
                borderRadius: 7,
                border: 'none',
                background: composerText.trim() ? '#3b82f6' : 'rgba(59,130,246,0.35)',
                color: '#ffffff',
                fontSize: 11,
                fontWeight: 600,
                cursor: composerText.trim() ? 'pointer' : 'default',
              }}
            >
              {batchMode ? 'Add to Queue' : 'Apply Draft'}
            </button>
          </div>
        </div>
      )}

      {/* Plucked ImpactGalleryDrawer for visual blast-radius review before saving to disk */}
      {saveState?.open && (
        <div style={{ pointerEvents: 'auto' }}>
          <ImpactGalleryDrawer
            open={saveState.open}
            beatLabel={`Live Draft (${unsavedCount} change${unsavedCount === 1 ? '' : 's'})`}
            compatibility={saveState.compatibility}
            changedPaths={saveState.changedPaths}
            affectedComponentCount={saveState.affectedComponentCount}
            elementScopeLabel={saveState.elementScopeLabel}
            strategy={saveState.strategy}
            onChangeStrategy={(next) =>
              void fetchPreparedSave(next, saveState.scopeFile, saveState.scopeElementId)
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
            onSelectCard={handleGalleryCardFocus}
          />
        </div>
      )}

      {/* Off-page card zoom preview modal (zero brittle router assumptions) */}
      {expandedCard && (
        <div
          onClick={() => setExpandedCard(null)}
          style={{
            position: 'fixed',
            inset: 0,
            background: 'rgba(0,0,0,0.58)',
            display: 'flex',
            alignItems: 'center',
            justifyContent: 'center',
            pointerEvents: 'auto',
          }}
        >
          <div
            onClick={(e) => e.stopPropagation()}
            style={{
              background: '#16171d',
              border: '1px solid rgba(255,255,255,0.14)',
              borderRadius: 14,
              padding: 16,
              maxWidth: 680,
              width: '90vw',
              display: 'flex',
              flexDirection: 'column',
              gap: 10,
            }}
          >
            <div style={{ display: 'flex', justifyContent: 'space-between', alignItems: 'center' }}>
              <strong style={{ fontSize: 13 }}>
                {expandedCard.componentName} · {expandedCard.file}
              </strong>
              <button
                type="button"
                onClick={() => setExpandedCard(null)}
                style={{
                  background: 'transparent',
                  border: 'none',
                  color: '#a1a1aa',
                  cursor: 'pointer',
                  fontSize: 12,
                }}
              >
                Close
              </button>
            </div>
            <div style={{ display: 'grid', gridTemplateColumns: '1fr 1fr', gap: 10 }}>
              <div>
                <div style={{ fontSize: 11, opacity: 0.65, marginBottom: 4 }}>Before (Disk)</div>
                {expandedCard.beforeImageUrl ? (
                  <img
                    src={expandedCard.beforeImageUrl}
                    alt="Before"
                    style={{ width: '100%', borderRadius: 8, border: '1px solid rgba(255,255,255,0.1)' }}
                  />
                ) : (
                  <div style={{ fontSize: 11, opacity: 0.5 }}>No preview image</div>
                )}
              </div>
              <div>
                <div style={{ fontSize: 11, opacity: 0.65, marginBottom: 4 }}>After (Draft)</div>
                {expandedCard.afterImageUrl ? (
                  <img
                    src={expandedCard.afterImageUrl}
                    alt="After"
                    style={{ width: '100%', borderRadius: 8, border: '1px solid rgba(255,255,255,0.1)' }}
                  />
                ) : (
                  <div style={{ fontSize: 11, opacity: 0.5 }}>No preview image</div>
                )}
              </div>
            </div>
          </div>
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
            text={toast.text}
            onDismiss={() => setToast(null)}
          />
        </div>
      )}

      {/* Bottom Floating Star Pill / Slimmed Plucked @dotwork/ui Design Bar */}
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
          <button
            type="button"
            onClick={() => {
              setArmed(true);
              setTargeting(true);
            }}
            title="Open Dotwork Live Design Bar (Cmd+.)"
            style={{
              display: 'inline-flex',
              alignItems: 'center',
              gap: 7,
              height: 36,
              padding: '0 12px',
              borderRadius: 999,
              border: '1px solid rgba(255,255,255,0.16)',
              background: 'rgba(18, 19, 24, 0.92)',
              backdropFilter: 'blur(14px)',
              color: '#f4f4f6',
              fontSize: 12,
              fontWeight: 600,
              cursor: 'pointer',
              boxShadow: '0 8px 24px rgba(0,0,0,0.42)',
            }}
          >
            <span style={{ color: '#f59e0b', display: 'inline-flex' }}>
              <StarGlyph />
            </span>
            <span>Design</span>
            {unsavedCount > 0 && (
              <BadgePill tone="active">{`${unsavedCount} unsaved`}</BadgePill>
            )}
          </button>
        ) : (
          <StageToolbarPill style={{ gap: 4, padding: '4px 6px' }}>
            <StageModeBtn
              active={targeting}
              onClick={() => setTargeting((v) => !v)}
              title="Click any element to comment (Cmd+.)"
              style={{
                display: 'inline-flex',
                alignItems: 'center',
                gap: 5,
                padding: '0 10px',
                height: 28,
                whiteSpace: 'nowrap',
              }}
            >
              <span style={{ color: targeting ? '#f59e0b' : 'currentColor', display: 'inline-flex' }}>
                <StarGlyph />
              </span>
              <span>{targeting ? 'Picking' : 'Pick'}</span>
            </StageModeBtn>

            <StageModeBtn
              active={batchMode}
              onClick={() => setBatchMode((v) => !v)}
              title="Queue multiple pins before applying"
              style={{ padding: '0 10px', height: 28, whiteSpace: 'nowrap' }}
            >
              {queuedCount > 0 ? `Queue (${queuedCount})` : 'Queue'}
            </StageModeBtn>

            {queuedCount > 0 && (
              <StageModeBtn
                active
                onClick={() => void handleApplyBatch()}
                style={{ padding: '0 10px', height: 28, whiteSpace: 'nowrap' }}
              >
                {`Apply All (${queuedCount})`}
              </StageModeBtn>
            )}

            {workingLabel && (
              <>
                <StageToolSep />
                <span style={{ display: 'inline-flex', alignItems: 'center', gap: 6, fontSize: 11, padding: '0 6px', whiteSpace: 'nowrap' }}>
                  <MotesSpinner />
                  <span>{workingLabel}</span>
                </span>
              </>
            )}

            {unsavedCount > 0 && (
              <>
                <StageToolSep />
                <StageModeBtn
                  active={compareMode === 'disk'}
                  onClick={() => void handleToggleCompare()}
                  title="Blink-compare Disk vs. Live Draft"
                  style={{ padding: '0 10px', height: 28, whiteSpace: 'nowrap' }}
                >
                  {compareMode === 'disk' ? 'Showing Disk' : 'Compare'}
                </StageModeBtn>
                <StageModeBtn
                  onClick={() => void handleDiscard()}
                  title="Discard unsaved draft changes"
                  style={{ padding: '0 10px', height: 28, whiteSpace: 'nowrap' }}
                >
                  Discard
                </StageModeBtn>
                <StageModeBtn
                  active
                  onClick={() =>
                    void fetchPreparedSave({ kind: 'upstream', includeSharedTokens: true })
                  }
                  title="Review blast radius and save draft to disk"
                  style={{ padding: '0 10px', height: 28, whiteSpace: 'nowrap' }}
                >
                  {`Save (${unsavedCount})`}
                </StageModeBtn>
              </>
            )}

            {config?.editorHandoff && (
              <>
                <StageToolSep />
                <StageModeBtn
                  onClick={() => handleOpenEditor(activeHit)}
                  title={`Open in ${config.editorHandoff.label ?? 'Studio'}`}
                  style={{ padding: '0 10px', height: 28, whiteSpace: 'nowrap' }}
                >
                  {`${config.editorHandoff.label ?? 'Studio'} ↗`}
                </StageModeBtn>
              </>
            )}

            <StageToolSep />
            <span
              style={{
                fontSize: 11,
                opacity: 0.72,
                padding: '0 6px',
                display: 'inline-flex',
                alignItems: 'center',
                gap: 5,
                whiteSpace: 'nowrap',
              }}
              title="Connected assistant status"
            >
              <span
                style={{
                  width: 6,
                  height: 6,
                  borderRadius: 999,
                  background: manifest?.designerReady ? '#22c55e' : '#f59e0b',
                }}
              />
              {readinessLabel}
            </span>

            <StageToolBtn
              onClick={() => {
                setArmed(false);
                setTargeting(false);
                setActiveHit(null);
              }}
              title="Minimize Design Bar (Esc)"
              style={{ width: 28, height: 28 }}
            >
              ✕
            </StageToolBtn>
          </StageToolbarPill>
        )}
      </div>
    </div>
  );
}
