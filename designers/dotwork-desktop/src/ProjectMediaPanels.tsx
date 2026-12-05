import React, { useCallback, useEffect, useRef, useState } from 'react';
import { invoke } from '@tauri-apps/api/core';
import {
  RenderEngineRegistry,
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
  bytes: number;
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

function formatBytes(n: number): string {
  if (n >= 1024 * 1024) return `${(n / (1024 * 1024)).toFixed(1)} MB`;
  if (n >= 1024) return `${Math.max(1, Math.round(n / 1024))} KB`;
  return `${n} B`;
}

export const MediaStylePickerModal: React.FC<{
  pending: CreatedFromMediaReply;
  busy: boolean;
  onApplyStyle: (styleId: string) => void;
  onRoleChange: (sourceId: string, role: SourceRole) => void;
  onClose: () => void;
}> = ({ pending, busy, onApplyStyle, onRoleChange, onClose }) => {
  const { opened, sources, styleSuggestions } = pending;
  const recommended =
    styleSuggestions.options.find((o) => o.recommended)?.id ??
    styleSuggestions.options[0]?.id ??
    'brushwork-painting';
  const [selectedStyle, setSelectedStyle] = useState<string>(recommended);

  useEffect(() => {
    setSelectedStyle(recommended);
  }, [recommended]);

  return (
    <div className="desk-modal-backdrop" onClick={onClose}>
      <div
        className="desk-media-modal"
        onClick={(e) => e.stopPropagation()}
        role="dialog"
        aria-label="Create Project From Media"
      >
        <div className="desk-media-head">
          <div>
            <div className="desk-media-title">{opened.title}</div>
            <div className="desk-media-sub">{styleSuggestions.prompt}</div>
          </div>
          <button type="button" className="desk-export-dismiss" onClick={onClose} aria-label="Close">
            ×
          </button>
        </div>

        {/* Attached source thumbnails + per-file role picker */}
        <div className="desk-source-strip">
          {sources.map((src) => {
            const thumb = previewUrlForSource(opened.endpoint, src);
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
                      {src.width && src.height
                        ? `${src.width}×${src.height}`
                        : src.durationSecs
                          ? `${src.durationSecs.toFixed(1)}s`
                          : formatBytes(src.bytes)}
                    </span>
                    <select
                      className="desk-role-select"
                      value={src.role}
                      onChange={(e) => onRoleChange(src.id, e.target.value as SourceRole)}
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

        {/* Extracted theme.pc palette swatches */}
        {styleSuggestions.palette.length > 0 ? (
          <div className="desk-palette-row">
            <span className="desk-export-group-label">Extracted pc/theme.pc palette</span>
            <div className="desk-swatches">
              {styleSuggestions.palette.slice(0, 7).map((hex) => (
                <span
                  key={hex}
                  className="desk-swatch"
                  style={{ background: hex }}
                  title={hex}
                />
              ))}
            </div>
          </div>
        ) : null}

        {/* Style Direction Cards */}
        <div className="desk-style-grid">
          {styleSuggestions.options.map((opt) => (
            <button
              key={opt.id}
              type="button"
              className={`desk-style-card ${selectedStyle === opt.id ? 'active' : ''}`}
              onClick={() => setSelectedStyle(opt.id)}
            >
              <div className="desk-style-card-top">
                <span className="desk-style-card-label">{opt.label}</span>
                <span className="desk-style-badge">
                  {opt.recommended ? `Recommended · ${opt.badge}` : opt.badge}
                </span>
              </div>
              <div className="desk-style-card-desc">{opt.description}</div>
            </button>
          ))}
        </div>

        <div className="desk-media-foot">
          <span className="desk-media-hint">
            Saves immutable <code>sources/</code>, <code>pc/theme.pc</code>, and chat context inside{' '}
            <code>{opened.path.split('/').pop()}</code>
          </span>
          <div className="desk-media-actions">
            <button type="button" className="desk-btn-ghost" onClick={onClose} disabled={busy}>
              Skip
            </button>
            <button
              type="button"
              className="desk-btn-primary"
              disabled={busy}
              onClick={() => onApplyStyle(selectedStyle)}
            >
              {busy ? 'Synthesizing…' : 'Synthesize & Open'}
            </button>
          </div>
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

export const ProjectContextDrawer: React.FC<{
  tab: OpenedTabInfo;
  refreshToken: number;
  onStyleApplied: (updated: OpenedTabInfo) => void;
  onPcHotReloaded: () => void;
  onNotify: (msg: string) => void;
  onError: (msg: string) => void;
  onClose: () => void;
}> = ({ tab, refreshToken, onStyleApplied, onPcHotReloaded, onNotify, onError, onClose }) => {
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
      const [srcRes, pcRes, convRes] = await Promise.all([
        fetch(`${tab.endpoint}/sources`).then((r) => r.json()),
        fetch(`${tab.endpoint}/pc`).then((r) => r.json()),
        fetch(`${tab.endpoint}/conversations/main`).then((r) => r.json()),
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

  const handleCreateCanvas = async (target: 'html' | 'dotwork/skin' | 'dotwork/brushwork') => {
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
            Log & Styles ({messages.length})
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
                            {formatBytes(src.bytes)}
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
                <button
                  type="button"
                  className="desk-mini-pill"
                  disabled={busy}
                  onClick={() => void handleCreateCanvas('dotwork/brushwork')}
                >
                  + Brushwork
                </button>
                <button
                  type="button"
                  className="desk-mini-pill"
                  disabled={busy}
                  onClick={() => void handleCreateCanvas('dotwork/skin')}
                >
                  + GPU Skin
                </button>
                <button
                  type="button"
                  className="desk-mini-pill"
                  disabled={busy}
                  onClick={() => void handleCreateCanvas('html')}
                >
                  + HTML
                </button>
              </div>
            </div>
            {Object.keys(pcFiles).length === 0 ? (
              <div className="desk-drawer-empty">
                No Paperclip <code>.pc</code> files yet. Drop media onto the canvas or click{' '}
                <strong>+ Brushwork / + GPU Skin / + HTML</strong> above.
              </div>
            ) : (
              <>
                <div className="desk-pc-pills">
                  {Object.keys(pcFiles).map((p) => {
                    const entry = pcEntries.find((e) => e.path === p);
                    const isToken = pcIndex?.tokenFiles.some((tf) => tf.path === p);
                    const badge = isToken
                      ? 'tokens'
                      : entry?.target === 'dotwork/brushwork'
                        ? 'brushwork'
                        : entry?.target === 'dotwork/skin'
                          ? 'skin'
                          : entry?.target ?? '';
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
