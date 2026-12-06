import React, { useCallback, useEffect, useRef, useState } from 'react';
import { invoke } from '@tauri-apps/api/core';
import {
  RenderEngineRegistry,
  type EngineCapabilities,
  type NodeRect,
  type StageHost,
} from '@dotwork/stage-protocol';
import {
  htmlEnginePlugin,
  type HtmlCssOutput,
  type HtmlPatch,
} from '@dotwork/html-host';
import { skinEnginePlugin } from '@dotwork/render-host';
import { brushworkEnginePlugin } from '@dotwork/particle-host';

export type SourceRole =
  | 'subject'
  | 'style-ref'
  | 'motion-ref'
  | 'palette-ref'
  | 'audio'
  | 'note'
  | 'unknown';

export interface DerivedArtifact {
  kind: string;
  path: string;
  mediaType: string;
  width?: number | null;
  height?: number | null;
}

export interface ProjectSourceItem {
  id: string;
  filename: string;
  mediaType: string;
  role: SourceRole;
  storage: 'embedded' | 'linked';
  embeddedPath?: string | null;
  externalPath?: string | null;
  bytesLen: number;
  sha256: string;
  width?: number | null;
  height?: number | null;
  durationSecs?: number | null;
  palette: string[];
  derived: DerivedArtifact[];
  note?: string | null;
}

export interface StyleOption {
  id: string;
  label: string;
  target: string;
  badge: string;
  description: string;
  recommended: boolean;
  previewKind?: string;
}

export interface StyleSuggestionSet {
  prompt: string;
  palette: string[];
  options: StyleOption[];
}

export interface PcEntrypoint {
  id: string;
  path: string;
  target: string;
  label: string;
  active: boolean;
}

export interface ConversationMessage {
  id: string;
  atMs: number;
  role: string;
  author: string;
  text: string;
  sourceIds?: string[];
  pcFilesTouched?: string[];
  rev?: number | null;
  styleId?: string | null;
}

export interface OpenedTabInfo {
  path: string;
  title: string;
  sessionId: string;
  endpoint: string;
  renderModuleId: string | null;
  engine: string;
  targetId?: string;
  activePcPath?: string;
  reloadNonce?: number;
  isBlank?: boolean;
}

export interface PcIndexSummary {
  tokenFiles: Array<{ path: string; tokens: Record<string, unknown> }>;
  styleLibraries: Array<{ path: string; target: string; styles: string[]; triggers: string[] }>;
  canvases: Array<{ path: string; target: string; label: string; components: string[] }>;
  embeddableWidgets: Array<{ path: string; target: string; component: string }>;
  allTokens: Record<string, unknown>;
}

export interface CreatedFromMediaReply {
  opened: OpenedTabInfo;
  sources: ProjectSourceItem[];
  styleSuggestions: StyleSuggestionSet;
}

const ROLE_OPTIONS: Array<{ value: SourceRole; label: string }> = [
  { value: 'subject', label: 'Subject' },
  { value: 'style-ref', label: 'Style Ref' },
  { value: 'motion-ref', label: 'Motion Ref' },
  { value: 'palette-ref', label: 'Palette Ref' },
  { value: 'audio', label: 'Audio' },
  { value: 'note', label: 'Note' },
];

function previewUrlForSource(endpoint: string, src: ProjectSourceItem): string | null {
  const sheet = src.derived.find((d) => d.kind === 'contact-sheet');
  if (sheet) return `${endpoint}/source-files/${sheet.path}`;
  const thumb = src.derived.find((d) => d.kind === 'thumbnail');
  if (thumb) return `${endpoint}/source-files/${thumb.path}`;
  if (src.embeddedPath && src.mediaType.startsWith('image/')) {
    return `${endpoint}/source-files/${src.embeddedPath}`;
  }
  return null;
}

function formatBytes(n: number | undefined | null): string {
  if (typeof n !== 'number' || !Number.isFinite(n) || n < 0) return '0 B';
  if (n >= 1024 * 1024) return `${(n / (1024 * 1024)).toFixed(1)} MB`;
  if (n >= 1024) return `${Math.max(1, Math.round(n / 1024))} KB`;
  return `${Math.round(n)} B`;
}

export interface SynthesisProgressState {
  styleId: string;
  styleLabel: string;
  stages: string[];
  activeIdx: number;
  progress: number;
  detail?: string | null;
  previewDataUrl?: string | null;
}

const GALAXY_DOTS = Array.from({ length: 108 }, (_, i) => {
  const arm = i % 3;
  const t = (i / 108) ** 0.85;
  const angle = arm * ((Math.PI * 2) / 3) + t * 5.2 + Math.sin(i * 12.7) * 0.28;
  const r = 6 + t * 72;
  const x = 140 + Math.cos(angle) * r * 1.18;
  const y = 84 + Math.sin(angle) * r * 0.54;
  const size = 1.2 + (1 - t) * 2.1 + (i % 4 === 0 ? 0.8 : 0);
  const opacity = 0.35 + (1 - t * 0.55) * 0.65;
  return { x, y, size, opacity, ci: i % 5 };
});

const BRUSH_MOTES = Array.from({ length: 42 }, (_, i) => {
  const a = (i / 42) * Math.PI * 2 + (i % 5) * 0.19;
  const rx = 54 + ((i * 37) % 68);
  const ry = 28 + ((i * 29) % 44);
  const x = 140 + Math.cos(a) * rx;
  const y = 84 + Math.sin(a) * ry;
  const r = 1.3 + ((i * 13) % 10) * 0.22;
  const opacity = 0.4 + ((i * 19) % 10) * 0.055;
  return { x, y, r, opacity, ci: i % 5 };
});

const StyleVisualPreview: React.FC<{
  previewKind?: string;
  styleId: string;
  thumbUrls: string[];
  palette: string[];
  title: string;
}> = ({ previewKind, styleId, thumbUrls, palette, title }) => {
  const c0 = palette[0] ?? '#58c7e8';
  const c1 = palette[1] ?? '#8f9bff';
  const c2 = palette[2] ?? '#e08bd8';
  const c3 = palette[3] ?? '#f0c26e';
  const c4 = palette[4] ?? '#e6e8f0';
  const pal = [c0, c1, c2, c3, c4];
  const hero = thumbUrls[0] ?? null;
  const resolvedKind =
    previewKind ??
    (styleId.includes('storyboard')
      ? 'filmstrip'
      : styleId.includes('painting')
        ? 'hero-image'
        : styleId.includes('card') || styleId.includes('html')
          ? 'card'
          : styleId.includes('skin') || styleId.includes('wave')
            ? 'waves'
            : 'particles');

  if (resolvedKind === 'hero-image') {
    return (
      <div className="desk-style-preview brushwork">
        <div
          className="desk-preview-aura"
          style={{
            background: `radial-gradient(circle at 50% 48%, ${c0}44 0%, ${c1}22 42%, rgba(10,13,22,0.96) 78%)`,
          }}
        />
        {hero ? (
          <div className="desk-preview-brush-hero">
            <img src={hero} alt="" className="desk-preview-brush-img" />
            <div className="desk-preview-halftone" />
          </div>
        ) : null}
        <svg className="desk-preview-svg" viewBox="0 0 280 168" preserveAspectRatio="xMidYMid slice" aria-hidden="true">
          {BRUSH_MOTES.map((m, idx) => (
            <circle key={idx} cx={m.x} cy={m.y} r={m.r} fill={pal[m.ci]} fillOpacity={m.opacity} />
          ))}
          <path
            d="M36 122 C82 96, 120 132, 168 92 S234 62, 254 44"
            fill="none"
            stroke={c0}
            strokeWidth="1.2"
            strokeOpacity="0.38"
            strokeDasharray="3 5"
          />
        </svg>
      </div>
    );
  }

  if (resolvedKind === 'filmstrip') {
    const frames = thumbUrls.length > 0 ? thumbUrls.slice(0, 3) : [null, null, null];
    return (
      <div className="desk-style-preview storyboard">
        <div
          className="desk-preview-aura"
          style={{
            background: `linear-gradient(135deg, ${c0}24 0%, rgba(12,14,22,0.96) 55%, ${c2}22 100%)`,
          }}
        />
        <div className="desk-preview-filmstrip">
          {frames.map((url, idx) => (
            <div key={idx} className="desk-preview-frame">
              {url ? (
                <img src={url} alt="" />
              ) : (
                <div className="desk-preview-frame-fill" style={{ background: pal[idx % pal.length] }} />
              )}
              <span className="desk-preview-frame-num">0{idx + 1}</span>
            </div>
          ))}
        </div>
      </div>
    );
  }

  if (resolvedKind === 'card') {
    return (
      <div className="desk-style-preview htmlcard">
        <div
          className="desk-preview-aura"
          style={{
            background: `radial-gradient(circle at 80% 18%, ${c0}28 0%, rgba(13,14,18,0.97) 68%)`,
          }}
        />
        <div className="desk-preview-ui-card">
          <div className="desk-preview-ui-media">
            {hero ? (
              <img src={hero} alt="" />
            ) : (
              <div
                className="desk-preview-ui-swatch"
                style={{ background: `linear-gradient(135deg, ${c0}, ${c1})` }}
              />
            )}
          </div>
          <div className="desk-preview-ui-copy">
            <div className="desk-preview-ui-title">{title}</div>
            <div className="desk-preview-ui-line w75" />
            <div className="desk-preview-ui-line w50" />
            <div className="desk-preview-ui-foot">
              <span className="desk-preview-ui-cta" style={{ background: c0 }} />
              <span className="desk-preview-ui-dot" style={{ background: c1 }} />
              <span className="desk-preview-ui-dot" style={{ background: c2 }} />
            </div>
          </div>
        </div>
      </div>
    );
  }

  if (resolvedKind === 'waves') {
    return (
      <div className="desk-style-preview currents">
        <div
          className="desk-preview-aura"
          style={{
            background: `linear-gradient(180deg, #0b0e17 0%, #111626 100%)`,
          }}
        />
        <svg className="desk-preview-svg" viewBox="0 0 280 168" preserveAspectRatio="xMidYMid slice" aria-hidden="true">
          {Array.from({ length: 14 }, (_, idx) => {
            const y = 14 + idx * 11;
            const amp = 10 + (idx % 3) * 5;
            const col = pal[idx % pal.length];
            const w = idx % 4 === 1 ? 2.4 : 1.15;
            const op = idx % 4 === 1 ? 0.85 : 0.36;
            return (
              <path
                key={idx}
                d={`M -10 ${y} C 65 ${y - amp}, 125 ${y + amp}, 190 ${y - amp * 0.6} S 265 ${y + amp * 0.5}, 295 ${y}`}
                fill="none"
                stroke={col}
                strokeWidth={w}
                strokeOpacity={op}
                strokeLinecap="round"
              />
            );
          })}
          <circle cx="148" cy="84" r="14" fill={c0} fillOpacity="0.22" />
          <circle cx="148" cy="84" r="6" fill={c4} fillOpacity="0.88" />
        </svg>
      </div>
    );
  }

  // Default / brushwork-abstract (3D Particle Sculpture)
  return (
    <div className="desk-style-preview abstract">
      <div
        className="desk-preview-aura"
        style={{
          background: `radial-gradient(circle at 50% 50%, ${c1}36 0%, ${c0}16 38%, rgba(9,11,18,0.98) 76%)`,
        }}
      />
      <svg className="desk-preview-svg" viewBox="0 0 280 168" preserveAspectRatio="xMidYMid slice" aria-hidden="true">
        {GALAXY_DOTS.map((d, idx) => (
          <circle key={idx} cx={d.x} cy={d.y} r={d.size} fill={pal[d.ci]} fillOpacity={d.opacity} />
        ))}
      </svg>
    </div>
  );
};

export const MediaStylePickerModal: React.FC<{
  pending: CreatedFromMediaReply;
  busy: boolean;
  synthesisProgress?: SynthesisProgressState | null;
  onApplyStyle: (styleId: string) => void;
  onBack?: () => void;
  onClose: () => void;
}> = ({ pending, busy, synthesisProgress, onApplyStyle, onBack, onClose }) => {
  const { opened, sources, styleSuggestions } = pending;
  const recommended =
    styleSuggestions.options.find((o) => o.recommended)?.id ??
    styleSuggestions.options[0]?.id ??
    '';
  const [selectedStyle, setSelectedStyle] = useState<string>(recommended);

  useEffect(() => {
    setSelectedStyle(recommended);
  }, [recommended]);

  const thumbUrls = sources
    .map((src) => previewUrlForSource(opened.endpoint, src))
    .filter((u): u is string => Boolean(u));
  const primaryThumb = thumbUrls[0] ?? null;
  const primaryFile = sources[0]?.filename ?? opened.title;
  const palette = styleSuggestions.palette;

  if (synthesisProgress || busy) {
    const prog = synthesisProgress ?? {
      styleId: selectedStyle,
      styleLabel:
        styleSuggestions.options.find((o) => o.id === selectedStyle)?.label ?? 'Project',
      stages: ['Connecting to engine…'],
      activeIdx: 0,
      progress: 0.1,
    };
    const accent = palette[0] ?? '#7fd8f0';
    const liveThumb = prog.previewDataUrl ?? primaryThumb;
    return (
      <div className="desk-modal-backdrop">
        <div
          className="desk-synth-card"
          role="status"
          aria-live="polite"
          aria-label="Synthesizing project"
        >
          <div className="desk-synth-visual">
            <div
              className="desk-synth-glow"
              style={{ background: `radial-gradient(circle, ${accent}40 0%, transparent 70%)` }}
            />
            {liveThumb ? (
              <img src={liveThumb} alt={primaryFile} className="desk-synth-thumb" />
            ) : (
              <div className="desk-synth-thumb-fallback">
                <span className="desk-loader-ring" />
              </div>
            )}
          </div>

          <div className="desk-synth-title">Synthesizing {prog.styleLabel}…</div>
          <div className="desk-synth-sub">{prog.detail ?? primaryFile}</div>

          <div className="desk-synth-bar-track">
            <div
              className="desk-synth-bar-fill"
              style={{ width: `${Math.round(Math.max(8, Math.min(100, prog.progress * 100)))}%` }}
            />
          </div>

          <div className="desk-synth-steps">
            {prog.stages.map((stage, idx) => {
              const state =
                idx < prog.activeIdx ? 'done' : idx === prog.activeIdx ? 'active' : 'pending';
              return (
                <div key={stage} className={`desk-synth-step ${state}`}>
                  <span className="desk-synth-step-icon" aria-hidden="true">
                    {state === 'done' ? (
                      <svg width="12" height="12" viewBox="0 0 16 16" fill="none" stroke="currentColor" strokeWidth="2" strokeLinecap="round" strokeLinejoin="round">
                        <path d="M3.5 8.5 6.5 11.5 12.5 4.5" />
                      </svg>
                    ) : state === 'active' ? (
                      <span className="desk-spinner" />
                    ) : (
                      <span className="desk-synth-step-dot" />
                    )}
                  </span>
                  <span>{stage}</span>
                </div>
              );
            })}
          </div>
        </div>
      </div>
    );
  }

  return (
    <div className="desk-modal-backdrop" onClick={onClose}>
      <div
        className="desk-gallery-modal"
        onClick={(e) => e.stopPropagation()}
        role="dialog"
        aria-label="Choose your style"
      >
        <div className="desk-gallery-modal-head">
          <div className="desk-gallery-modal-title">Choose your style</div>
          <button
            type="button"
            className="desk-export-dismiss"
            onClick={onClose}
            aria-label="Close"
          >
            ×
          </button>
        </div>

        {/* Visual Style Gallery */}
        <div className="desk-style-visual-grid">
          {styleSuggestions.options.map((opt) => {
            const isSelected = selectedStyle === opt.id;
            return (
              <button
                key={opt.id}
                type="button"
                className={`desk-style-visual-card ${isSelected ? 'active' : ''}`}
                onClick={() => setSelectedStyle(opt.id)}
              >
                <div className="desk-style-preview-wrap">
                  <StyleVisualPreview
                    previewKind={opt.previewKind}
                    styleId={opt.id}
                    thumbUrls={thumbUrls}
                    palette={palette}
                    title={opened.title}
                  />
                  {isSelected ? (
                    <span className="desk-style-check" aria-hidden="true">
                      <svg width="11" height="11" viewBox="0 0 16 16" fill="none" stroke="currentColor" strokeWidth="2.4" strokeLinecap="round" strokeLinejoin="round">
                        <path d="M3.5 8.5 6.5 11.5 12.5 4.5" />
                      </svg>
                    </span>
                  ) : null}
                </div>
                <div className="desk-style-visual-body">
                  <div className="desk-style-card-top">
                    <span className="desk-style-card-label">{opt.label}</span>
                    {opt.recommended ? (
                      <span className="desk-style-badge">Recommended</span>
                    ) : null}
                  </div>
                  <div className="desk-style-card-desc">{opt.description}</div>
                </div>
              </button>
            );
          })}
        </div>

        <div className="desk-gallery-modal-foot">
          <button
            type="button"
            className="desk-btn-ghost"
            onClick={onBack ?? onClose}
          >
            <svg width="12" height="12" viewBox="0 0 16 16" fill="none" stroke="currentColor" strokeWidth="1.6" strokeLinecap="round" strokeLinejoin="round" aria-hidden="true">
              <path d="M10 3.5 5.5 8 10 12.5" />
            </svg>
            <span>Back</span>
          </button>
          <button
            type="button"
            className="desk-btn-primary desk-btn-synthesize"
            onClick={() => onApplyStyle(selectedStyle)}
          >
            <svg width="13" height="13" viewBox="0 0 16 16" fill="currentColor" aria-hidden="true">
              <path d="M8 1.5c.35 2.85 1.15 4.15 4 4.5-2.85.35-3.65 1.65-4 4.5-.35-2.85-1.15-4.15-4-4.5 2.85-.35 3.65-1.65 4-4.5Z" />
              <path d="M12.8 9.8c.2 1.25.55 1.8 1.8 2-1.25.2-1.6.75-1.8 2-.2-1.25-.55-1.8-1.8-2 1.25-.2 1.6-.75 1.8-2Z" fillOpacity="0.82" />
            </svg>
            <span>Bring to life</span>
          </button>
        </div>
      </div>
    </div>
  );
};

export interface PcDiagnostic {
  severity: 'error' | 'warning';
  file: string;
  line: number;
  col: number;
  code: string;
  message: string;
  hint?: string | null;
}

export interface HistoryCheckpointItem {
  id: string;
  rev: number;
  atMs: number;
  label: string;
  by: 'user' | 'ai';
  author: string;
  styleId?: string | null;
  engine?: string | null;
  renderModuleId?: string | null;
}

export const ProjectContextDrawer: React.FC<{
  tab: OpenedTabInfo;
  engines?: EngineCapabilities[];
  refreshToken: number;
  onStyleApplied: (updated: OpenedTabInfo) => void;
  onHistoryRestored?: (snapshot: Record<string, unknown>) => void;
  onPcHotReloaded: () => void;
  onNotify: (msg: string) => void;
  onError: (msg: string) => void;
  onClose: () => void;
}> = ({
  tab,
  engines,
  refreshToken,
  onStyleApplied,
  onHistoryRestored,
  onPcHotReloaded,
  onNotify,
  onError,
  onClose,
}) => {
  const [section, setSection] = useState<'sources' | 'pc' | 'log'>('sources');
  const [sources, setSources] = useState<ProjectSourceItem[]>([]);
  const [suggestions, setSuggestions] = useState<StyleSuggestionSet | null>(null);
  const [pcEntries, setPcEntries] = useState<PcEntrypoint[]>([]);
  const [pcFiles, setPcFiles] = useState<Record<string, string>>({});
  const [pcIndex, setPcIndex] = useState<PcIndexSummary | null>(null);
  const [activePcPath, setActivePcPath] = useState<string>('');
  const [pcDraft, setPcDraft] = useState<string>('');
  const [pcDirty, setPcDirty] = useState(false);
  const [pcDiagnostics, setPcDiagnostics] = useState<PcDiagnostic[]>([]);
  const [messages, setMessages] = useState<ConversationMessage[]>([]);
  const [historyEntries, setHistoryEntries] = useState<HistoryCheckpointItem[]>([]);
  const [historyCursor, setHistoryCursor] = useState(0);
  const [canUndo, setCanUndo] = useState(false);
  const [canRedo, setCanRedo] = useState(false);
  const [noteText, setNoteText] = useState('');
  const [busy, setBusy] = useState(false);
  const [htmlRects, setHtmlRects] = useState<Record<string, NodeRect>>({});
  const [htmlVariants, setHtmlVariants] = useState<Record<string, boolean>>({});
  const [htmlVariantNames, setHtmlVariantNames] = useState<string[]>([]);
  const [htmlPatchCount, setHtmlPatchCount] = useState<number>(0);
  const htmlContainerRef = useRef<HTMLDivElement | null>(null);
  const htmlHostRef = useRef<StageHost | null>(null);

  const activePcTarget = pcEntries.find((e) => e.path === activePcPath)?.target ?? 'any';

  useEffect(() => {
    if (section !== 'pc' || activePcTarget !== 'html' || !activePcPath) {
      htmlHostRef.current?.dispose();
      htmlHostRef.current = null;
      return;
    }
    const container = htmlContainerRef.current;
    if (!container) return;

    const registry = new RenderEngineRegistry()
      .register(htmlEnginePlugin)
      .register(skinEnginePlugin)
      .register(brushworkEnginePlugin);
    const host = registry.createHost('html');
    if (!host) return;
    htmlHostRef.current = host;

    const unsub = host.subscribe((fact) => {
      if (fact.kind === 'nodeRectsUpdated') {
        setHtmlRects(fact.rects);
      }
    });
    host.authoring?.attachSurfaceElement?.('pc-preview', container);

    let cancelled = false;
    fetch(`${tab.endpoint}/pc-compile/${activePcPath}`)
      .then((r) => r.json())
      .then((res) => {
        if (cancelled || !res.ok || !res.compiled?.payload) return;
        const payload = res.compiled.payload as HtmlCssOutput;
        const names = new Set<string>();
        for (const comp of payload.components ?? []) {
          for (const v of comp.variants ?? []) {
            const name = typeof v['name'] === 'string' ? (v['name'] as string) : null;
            if (name) names.add(name);
          }
        }
        setHtmlVariantNames(Array.from(names));
        setHtmlPatchCount(0);
        if (Array.isArray(res.compiled.diagnostics)) {
          setPcDiagnostics(res.compiled.diagnostics);
        }
        host.send({ kind: 'applyPayload', payload });
      })
      .catch(() => {});

    return () => {
      cancelled = true;
      unsub();
      host.dispose();
      if (htmlHostRef.current === host) htmlHostRef.current = null;
    };
  }, [section, activePcTarget, activePcPath, tab.endpoint]);

  const loadAll = useCallback(async () => {
    try {
      const [srcRes, pcRes, convRes, histRes] = await Promise.all([
        fetch(`${tab.endpoint}/sources`).then((r) => r.json()),
        fetch(`${tab.endpoint}/pc`).then((r) => r.json()),
        fetch(`${tab.endpoint}/conversations/main`).then((r) => r.json()),
        fetch(`${tab.endpoint}/history`).then((r) => r.json()),
      ]);
      if (srcRes.ok) {
        setSources(srcRes.sources ?? []);
        setSuggestions(srcRes.styleSuggestions ?? null);
      }
      if (pcRes.ok) {
        const entries: PcEntrypoint[] = pcRes.entries ?? [];
        const files: Record<string, string> = pcRes.files ?? {};
        setPcEntries(entries);
        setPcFiles(files);
        setPcIndex(pcRes.index ?? null);
        const keys = Object.keys(files);
        if (keys.length > 0 && (!activePcPath || !(activePcPath in files))) {
          const preferred = entries.find((e) => e.active)?.path ?? keys[0];
          setActivePcPath(preferred);
          setPcDraft(files[preferred] ?? '');
          setPcDirty(false);
        }
      }
      if (convRes.ok) {
        setMessages(convRes.messages ?? []);
      }
      if (histRes.ok && histRes.history) {
        setHistoryEntries(histRes.history.entries ?? []);
        setHistoryCursor(histRes.history.cursor ?? 0);
        setCanUndo(Boolean(histRes.history.canUndo));
        setCanRedo(Boolean(histRes.history.canRedo));
      }
    } catch (err) {
      onError(err instanceof Error ? err.message : String(err));
    }
  }, [tab.endpoint, activePcPath, onError]);

  useEffect(() => {
    void loadAll();
  }, [loadAll, refreshToken]);

  const handleAddMedia = async () => {
    try {
      setBusy(true);
      const res = await invoke<Record<string, unknown> | null>('pick_add_media_to_session', {
        sessionId: tab.sessionId,
        path: tab.path,
      });
      if (res) {
        await loadAll();
        onNotify('Added inspiration media to project');
      }
    } catch (err) {
      onError(err instanceof Error ? err.message : String(err));
    } finally {
      setBusy(false);
    }
  };

  const handleRoleChange = async (sourceId: string, role: SourceRole) => {
    try {
      await fetch(`${tab.endpoint}/sources/${encodeURIComponent(sourceId)}/role`, {
        method: 'POST',
        headers: { 'Content-Type': 'application/json' },
        body: JSON.stringify({ role }),
      });
      await loadAll();
    } catch (err) {
      onError(err instanceof Error ? err.message : String(err));
    }
  };

  const handleSavePc = async () => {
    if (!activePcPath) return;
    try {
      setBusy(true);
      const res = await fetch(`${tab.endpoint}/pc/${activePcPath}`, {
        method: 'PUT',
        headers: { 'Content-Type': 'application/json' },
        body: JSON.stringify({ content: pcDraft, author: 'designer' }),
      }).then((r) => r.json());
      if (!res.ok) {
        onError(res.error ?? 'Failed to save .pc file');
        return;
      }
      setPcDiagnostics(Array.isArray(res.diagnostics) ? res.diagnostics : []);
      if (htmlHostRef.current && Array.isArray(res.htmlPatches)) {
        htmlHostRef.current.send({
          kind: 'applyPatches',
          patches: res.htmlPatches as HtmlPatch[],
        });
        setHtmlPatchCount((c) => c + (res.htmlPatches as HtmlPatch[]).length);
      } else if (
        htmlHostRef.current &&
        res.htmlPatchesByCanvas &&
        activePcPath &&
        Array.isArray(res.htmlPatchesByCanvas[activePcPath])
      ) {
        const canvasPatches = res.htmlPatchesByCanvas[activePcPath] as HtmlPatch[];
        htmlHostRef.current.send({ kind: 'applyPatches', patches: canvasPatches });
        setHtmlPatchCount((c) => c + canvasPatches.length);
      } else if (htmlHostRef.current && res.htmlOutput) {
        htmlHostRef.current.send({
          kind: 'applyPayload',
          payload: res.htmlOutput as HtmlCssOutput,
        });
      }
      if (tab.path.endsWith('.dotproj')) {
        await invoke('gallery_save', {
          sessionId: tab.sessionId,
          path: tab.path,
          previewPngBase64: null,
        });
      }
      setPcDirty(false);
      await loadAll();
      if (res.hotReloaded) {
        onPcHotReloaded();
        onNotify(`Saved & hot-reloaded pc/${activePcPath}`);
      } else {
        onNotify(`Saved pc/${activePcPath}`);
      }
    } catch (err) {
      onError(err instanceof Error ? err.message : String(err));
    } finally {
      setBusy(false);
    }
  };

  const handleAppendNote = async (e: React.FormEvent) => {
    e.preventDefault();
    const trimmed = noteText.trim();
    if (!trimmed) return;
    try {
      const res = await fetch(`${tab.endpoint}/conversations/main`, {
        method: 'POST',
        headers: { 'Content-Type': 'application/json' },
        body: JSON.stringify({ role: 'user', author: 'Designer', text: trimmed }),
      }).then((r) => r.json());
      if (res.ok) {
        setNoteText('');
        if (tab.path.endsWith('.dotproj')) {
          await invoke('gallery_save', {
            sessionId: tab.sessionId,
            path: tab.path,
            previewPngBase64: null,
          });
        }
        await loadAll();
      }
    } catch (err) {
      onError(err instanceof Error ? err.message : String(err));
    }
  };

  const availableEngines: EngineCapabilities[] =
    engines && engines.length > 0
      ? engines
      : [
          brushworkEnginePlugin.capabilities,
          skinEnginePlugin.capabilities,
          htmlEnginePlugin.capabilities,
        ];
  const engineByTarget = new Map(availableEngines.map((e) => [e.targetId, e]));

  const handleCreateCanvas = async (target: string) => {
    try {
      setBusy(true);
      const res = await fetch(`${tab.endpoint}/pc/canvas`, {
        method: 'POST',
        headers: { 'Content-Type': 'application/json' },
        body: JSON.stringify({ target, author: 'designer' }),
      }).then((r) => r.json());
      if (!res.ok) {
        onError(res.error ?? 'Failed to create canvas');
        return;
      }
      if (tab.path.endsWith('.dotproj')) {
        await invoke('gallery_save', {
          sessionId: tab.sessionId,
          path: tab.path,
          previewPngBase64: null,
        });
      }
      await loadAll();
      if (typeof res.path === 'string') {
        const readRes = await fetch(`${tab.endpoint}/pc/${res.path}`).then((r) => r.json());
        setActivePcPath(res.path);
        setPcDraft(readRes.ok ? readRes.content : '');
        setPcDirty(false);
        setPcDiagnostics(Array.isArray(res.diagnostics) ? res.diagnostics : []);
      }
      onNotify(`Created ${res.path} (${target})`);
    } catch (err) {
      onError(err instanceof Error ? err.message : String(err));
    } finally {
      setBusy(false);
    }
  };

  const handleApplyStyle = async (styleId: string) => {
    try {
      setBusy(true);
      const updated = await invoke<OpenedTabInfo>('project_apply_style_and_save', {
        sessionId: tab.sessionId,
        path: tab.path,
        styleId,
      });
      onStyleApplied(updated);
      await loadAll();
      onNotify(`Synthesized ${styleId}`);
    } catch (err) {
      onError(err instanceof Error ? err.message : String(err));
    } finally {
      setBusy(false);
    }
  };

  const handleHistoryAction = async (
    action: 'undo' | 'redo' | 'restore',
    checkpointId?: string,
  ) => {
    try {
      setBusy(true);
      const url =
        action === 'undo'
          ? `${tab.endpoint}/history/undo`
          : action === 'redo'
            ? `${tab.endpoint}/history/redo`
            : `${tab.endpoint}/history/restore`;
      const res = await fetch(url, {
        method: 'POST',
        headers: { 'Content-Type': 'application/json' },
        body: action === 'restore' ? JSON.stringify({ checkpointId }) : '{}',
      }).then((r) => r.json());
      if (!res.ok) {
        onError(res.error ?? 'Failed to restore history');
        return;
      }
      if (res.snapshot) {
        onHistoryRestored?.(res.snapshot);
      }
      await loadAll();
      if (res.restored?.label) {
        onNotify(`Restored: ${res.restored.label}`);
      }
    } catch (err) {
      onError(err instanceof Error ? err.message : String(err));
    } finally {
      setBusy(false);
    }
  };

  return (
    <div className="desk-export-backdrop" onClick={onClose}>
      <aside
        className="desk-project-drawer"
        onClick={(e) => e.stopPropagation()}
        role="dialog"
        aria-label="Project Sources, Paperclip & Log"
      >
        <div className="desk-drawer-head">
          <div>
            <div className="desk-export-title">{tab.title}</div>
            <div className="desk-export-sub">
              {sources.length} source{sources.length === 1 ? '' : 's'} · {Object.keys(pcFiles).length} .pc ·{' '}
              {messages.length} log entries
            </div>
          </div>
          <button type="button" className="desk-export-dismiss" onClick={onClose} aria-label="Close">
            ×
          </button>
        </div>

        <div className="desk-drawer-tabs">
          <button
            type="button"
            className={`desk-drawer-tab ${section === 'sources' ? 'active' : ''}`}
            onClick={() => setSection('sources')}
          >
            Sources ({sources.length})
          </button>
          <button
            type="button"
            className={`desk-drawer-tab ${section === 'pc' ? 'active' : ''}`}
            onClick={() => setSection('pc')}
          >
            Paperclip ({Object.keys(pcFiles).length})
          </button>
          <button
            type="button"
            className={`desk-drawer-tab ${section === 'log' ? 'active' : ''}`}
            onClick={() => setSection('log')}
          >
            History & Log ({Math.max(0, historyEntries.length - 1)})
          </button>
        </div>

        {section === 'sources' ? (
          <div className="desk-drawer-body">
            <div className="desk-drawer-bar">
              <span className="desk-export-group-label">Attached Inspiration</span>
              <button
                type="button"
                className="desk-mini-pill active"
                disabled={busy}
                onClick={() => void handleAddMedia()}
              >
                + Add Media…
              </button>
            </div>

            {sources.length === 0 ? (
              <div className="desk-drawer-empty">
                Drop any image, sketch, video, SVG, audio, or note onto the canvas — or click{' '}
                <strong>+ Add Media…</strong> to attach inspiration into <code>sources/</code>.
              </div>
            ) : (
              <div className="desk-drawer-source-list">
                {sources.map((src) => {
                  const thumb = previewUrlForSource(tab.endpoint, src);
                  return (
                    <div key={src.id} className="desk-source-chip">
                      <div className="desk-source-thumb">
                        {thumb ? (
                          <img src={thumb} alt={src.filename} />
                        ) : (
                          <span className="desk-source-ext">
                            {src.filename.split('.').pop()?.toUpperCase() ?? 'FILE'}
                          </span>
                        )}
                      </div>
                      <div className="desk-source-meta">
                        <div className="desk-source-name" title={src.filename}>
                          {src.filename}
                        </div>
                        <div className="desk-source-info">
                          <span>
                            {src.storage === 'linked' ? 'Linked · ' : ''}
                            {formatBytes(src.bytesLen)}
                          </span>
                          <select
                            className="desk-role-select"
                            value={src.role}
                            onChange={(e) => void handleRoleChange(src.id, e.target.value as SourceRole)}
                          >
                            {ROLE_OPTIONS.map((r) => (
                              <option key={r.value} value={r.value}>
                                {r.label}
                              </option>
                            ))}
                          </select>
                        </div>
                      </div>
                    </div>
                  );
                })}
              </div>
            )}

            {suggestions && suggestions.options.length > 0 ? (
              <div className="desk-drawer-synth">
                <div className="desk-export-group-label">Synthesize Output Target</div>
                <div className="desk-export-grid">
                  {suggestions.options.map((opt) => (
                    <button
                      key={opt.id}
                      type="button"
                      className="desk-export-fmt"
                      disabled={busy}
                      onClick={() => void handleApplyStyle(opt.id)}
                      title={opt.description}
                    >
                      {opt.label}
                    </button>
                  ))}
                </div>
              </div>
            ) : null}
          </div>
        ) : null}

        {section === 'pc' ? (
          <div className="desk-drawer-body">
            <div className="desk-drawer-bar">
              <span className="desk-export-group-label">
                {pcIndex
                  ? `${pcIndex.tokenFiles.length} Token · ${pcIndex.canvases.length} Canvas${pcIndex.canvases.length === 1 ? '' : 'es'}`
                  : 'Paperclip Files'}
              </span>
              <div className="desk-pc-variant-pills">
                {availableEngines.map((eng) => (
                  <button
                    key={eng.targetId}
                    type="button"
                    className="desk-mini-pill"
                    disabled={busy}
                    onClick={() => void handleCreateCanvas(eng.targetId)}
                  >
                    + {eng.categoryLabel ?? eng.label}
                  </button>
                ))}
              </div>
            </div>
            {Object.keys(pcFiles).length === 0 ? (
              <div className="desk-drawer-empty">
                No Paperclip <code>.pc</code> files yet. Drop media onto the canvas or click a{' '}
                <strong>+ target</strong> button above.
              </div>
            ) : (
              <>
                <div className="desk-pc-pills">
                  {Object.keys(pcFiles).map((p) => {
                    const entry = pcEntries.find((e) => e.path === p);
                    const isToken = pcIndex?.tokenFiles.some((tf) => tf.path === p);
                    const cap = entry?.target ? engineByTarget.get(entry.target) : undefined;
                    const badge = isToken
                      ? 'tokens'
                      : (cap?.categoryLabel?.toLowerCase() ?? entry?.target ?? '');
                    return (
                      <button
                        key={p}
                        type="button"
                        className={`desk-mini-pill ${activePcPath === p ? 'active' : ''}`}
                        onClick={() => {
                          setActivePcPath(p);
                          setPcDraft(pcFiles[p] ?? '');
                          setPcDirty(false);
                        }}
                      >
                        {p}
                        {badge ? <span className="desk-pc-target-tag">{badge}</span> : null}
                      </button>
                    );
                  })}
                </div>
                {activePcTarget === 'html' ? (
                  <div className="desk-pc-html-stage">
                    <div className="desk-pc-html-bar">
                      <span className="desk-export-group-label">
                        Live Shadow DOM · {Object.keys(htmlRects).length} rects
                        {htmlPatchCount > 0 ? ` · ${htmlPatchCount} patched` : ''}
                      </span>
                      <div className="desk-pc-variant-pills">
                        {htmlVariantNames.map((v) => {
                          const on = Boolean(htmlVariants[v]);
                          return (
                            <button
                              key={v}
                              type="button"
                              className={`desk-mini-pill ${on ? 'active' : ''}`}
                              onClick={() => {
                                const next = { ...htmlVariants, [v]: !on };
                                setHtmlVariants(next);
                                htmlHostRef.current?.send({
                                  kind: 'setVariants',
                                  variants: next,
                                });
                              }}
                            >
                              {v}
                            </button>
                          );
                        })}
                      </div>
                    </div>
                    <div ref={htmlContainerRef} className="desk-pc-html-surface" />
                  </div>
                ) : null}
                <textarea
                  className="desk-pc-editor"
                  value={pcDraft}
                  spellCheck={false}
                  onChange={(e) => {
                    setPcDraft(e.target.value);
                    setPcDirty(true);
                  }}
                />
                {pcDiagnostics.length > 0 ? (
                  <div className="desk-pc-diags">
                    {pcDiagnostics.map((d, i) => (
                      <div key={`${d.code}-${i}`} className={`desk-pc-diag ${d.severity}`}>
                        <span className="desk-pc-diag-loc">
                          {d.severity.toUpperCase()} L{d.line}:{d.col}
                        </span>{' '}
                        <span>{d.message}</span>
                        {d.hint ? <div className="desk-pc-diag-hint">{d.hint}</div> : null}
                      </div>
                    ))}
                  </div>
                ) : null}
                <div className="desk-drawer-bar">
                  <span className="desk-export-sub">
                    {pcEntries.find((e) => e.path === activePcPath)?.target ?? 'any'}
                  </span>
                  <button
                    type="button"
                    className="desk-btn-primary"
                    disabled={!pcDirty || busy}
                    onClick={() => void handleSavePc()}
                  >
                    Save pc/{activePcPath}
                  </button>
                </div>
              </>
            )}
          </div>
        ) : null}

        {section === 'log' ? (
          <div className="desk-drawer-body">
            <div className="desk-drawer-bar">
              <span className="desk-export-group-label">
                Project History ({historyCursor}/{Math.max(0, historyEntries.length - 1)})
              </span>
              <div className="desk-pc-variant-pills">
                <button
                  type="button"
                  className="desk-mini-pill"
                  disabled={!canUndo || busy}
                  onClick={() => void handleHistoryAction('undo')}
                >
                  Undo
                </button>
                <button
                  type="button"
                  className="desk-mini-pill"
                  disabled={!canRedo || busy}
                  onClick={() => void handleHistoryAction('redo')}
                >
                  Redo
                </button>
              </div>
            </div>

            {historyEntries.length > 0 ? (
              <div className="desk-history-list">
                {historyEntries.map((cp, idx) => {
                  const isCurrent = idx === historyCursor;
                  const isFuture = idx > historyCursor;
                  return (
                    <div
                      key={cp.id}
                      className={`desk-history-row${isCurrent ? ' active' : ''}${isFuture ? ' future' : ''}`}
                    >
                      <div className="desk-history-meta">
                        <span className="desk-history-idx">{idx}</span>
                        <span className="desk-history-label">{cp.label}</span>
                        {cp.by === 'ai' ? <span className="desk-style-badge">AI</span> : null}
                      </div>
                      {!isCurrent ? (
                        <button
                          type="button"
                          className="desk-mini-pill"
                          disabled={busy}
                          onClick={() => void handleHistoryAction('restore', cp.id)}
                        >
                          Restore
                        </button>
                      ) : (
                        <span className="desk-history-current">Current</span>
                      )}
                    </div>
                  );
                })}
              </div>
            ) : null}

            <div className="desk-drawer-bar" style={{ marginTop: 6 }}>
              <span className="desk-export-group-label">Conversation Log</span>
            </div>
            <div className="desk-log-list">
              {messages.length === 0 ? (
                <div className="desk-drawer-empty">
                  Project conversation history (<code>conversations/main.jsonl</code>) will be saved here
                  automatically across Studio & MCP sessions.
                </div>
              ) : (
                messages.map((m) => (
                  <div key={m.id} className={`desk-log-item role-${m.role}`}>
                    <div className="desk-log-meta">
                      <span className="desk-log-author">{m.author}</span>
                      {m.styleId ? <span className="desk-style-badge">{m.styleId}</span> : null}
                      {m.pcFilesTouched && m.pcFilesTouched.length > 0 ? (
                        <span className="desk-log-files">{m.pcFilesTouched.join(', ')}</span>
                      ) : null}
                    </div>
                    <div className="desk-log-text">{m.text}</div>
                  </div>
                ))
              )}
            </div>
            <form className="desk-log-form" onSubmit={(e) => void handleAppendNote(e)}>
              <input
                type="text"
                className="desk-search"
                placeholder="Add note to project log…"
                value={noteText}
                onChange={(e) => setNoteText(e.target.value)}
              />
              <button type="submit" className="desk-mini-pill active">
                Log
              </button>
            </form>
          </div>
        ) : null}
      </aside>
    </div>
  );
};
