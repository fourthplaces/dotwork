import { useCallback, useMemo, useRef, useState } from 'react';
import type { EngineModeSpec, RenderEngineRegistry, StageHost } from '@dotwork/stage-protocol';
import {
  AttentionOverlay,
  BadgePill,
  DiagnosticRow,
  DiagnosticsBadge,
  DiagnosticsPopover,
  IconHistory,
  InspectorNoticeActionBtn,
  InspectorNoticeCard,
  PcCodeModal,
  PresenceAvatar,
  StageModeBtn,
  StagePresenceGroup,
  StageToolbarPill,
  StageToolSep,
  type PcCodeTarget,
  type PcCompiledFileView,
} from '@dotwork/ui';
import { useDotwork, useSend } from '../app/hooks.ts';
import { selectActiveBranch, selectActiveProject } from '../app/selectors.ts';
import type { DotworkSessionClient } from '../session/client.ts';
import { buildStagePlaytestPills, type DerivedPlaytestPill } from '../session/focusAndPatch.ts';
import { isPropDiagnosticCode } from '../session/pcDiagnostics.ts';
import { peerNameColor } from '../session/peerSelection.ts';
import { computeOffscreenEdgeIndicator } from '../session/smartFraming.ts';
import type { PcRefactorResult, StudioRecentEdit } from '../session/types.ts';

const DEFAULT_STAGE_MODES: readonly EngineModeSpec[] = [
  { id: 'design', label: 'Design', pointer: 'studio', clock: 'paused' },
  { id: 'preview', label: 'Preview', pointer: 'content', clock: 'running' },
];

function BotGlyph({ size = 14 }: { size?: number }) {
  return (
    <svg
      width={size}
      height={size}
      viewBox="0 0 16 16"
      fill="none"
      stroke="currentColor"
      strokeWidth="1.45"
      strokeLinecap="round"
      strokeLinejoin="round"
      data-icon="agent-bot"
      aria-hidden="true"
    >
      <path d="M8 2.2v2" />
      <circle cx="8" cy="1.8" r="0.8" fill="currentColor" stroke="none" />
      <rect x="2.6" y="4.3" width="10.8" height="8.4" rx="2.6" />
      <circle cx="6.1" cy="8.4" r="0.95" fill="currentColor" stroke="none" />
      <circle cx="9.9" cy="8.4" r="0.95" fill="currentColor" stroke="none" />
      <path d="M6.2 10.9h3.6" />
    </svg>
  );
}

function peerInitials(name: string, kind: string): string {
  const clean = name.trim();
  if (!clean) return kind === 'agent' ? 'AI' : 'ME';
  const words = clean.split(/[^a-zA-Z0-9]+/).filter(Boolean);
  if (words.length >= 2) {
    const first = words[0]![0] ?? '';
    const second = words[1]!;
    if (/^\d+$/.test(second)) {
      return `${first}${second.slice(-2)}`.toUpperCase();
    }
    return `${first}${second[0] ?? ''}`.toUpperCase();
  }
  return (words[0] ?? clean).slice(0, 2).toUpperCase();
}

/**
 * Top navigation bar mounted inside `StudioWorkspace`'s `topBar` slot (`centerHud`),
 * so it automatically stays equidistantly centered between the left and right sidebars
 * as they open, close, or resize.
 */
export function StageTopBar(props: {
  engineRegistry?: RenderEngineRegistry;
  stageHost?: StageHost | null;
  sessionClient?: DotworkSessionClient | null;
  activePcPagePath?: string | null;
  onSelectPcPage?: (path: string, componentName?: string, nodeId?: string) => void;
}) {
  const send = useSend();
  const project = useDotwork(selectActiveProject);
  const activeBranch = useDotwork(selectActiveBranch);
  const previewMode = useDotwork((s) => s.workspace.previewMode);
  const leftPanelOpen = useDotwork((s) => s.workspace.leftPanelOpen);
  const collaborators = useDotwork((s) => s.session.collaborators);
  const followingPeerId = useDotwork((s) => s.session.followingPeerId);
  const followMode = useDotwork((s) => s.session.followMode);
  const pcDiagnostics = useDotwork((s) => s.stage.pcDiagnostics);
  const pcTree = useDotwork((s) => s.session.pcTree);
  const sessionRev = useDotwork((s) => s.session.pcTree?.revision ?? 0);
  const scopeStack = useDotwork((s) => s.selection.scopeStack);
  const playtest = useDotwork((s) => s.stage.playtest);
  const lastCueFlash = useDotwork((s) => s.stage.lastCueFlash);
  const sessionHistory = useDotwork((s) => s.stage.sessionHistory);
  const sessionHistoryCursor = useDotwork((s) => s.stage.sessionHistoryCursor);
  const [diagOpen, setDiagOpen] = useState(false);
  const [openPeerId, setOpenPeerId] = useState<string | null>(null);
  const [stateMenuOpen, setStateMenuOpen] = useState(false);
  const [historyOpen, setHistoryOpen] = useState(false);
  const [studioTheme, setStudioTheme] = useState<'dark' | 'light'>(() => {
    if (typeof document === 'undefined') return 'dark';
    const cur = document.documentElement.getAttribute('data-pc-variant') ?? '';
    return cur.split(/\s+/).includes('light') ? 'light' : 'dark';
  });

  const applyStudioTheme = useCallback((next: 'dark' | 'light') => {
    setStudioTheme(next);
    if (typeof document === 'undefined') return;
    const existing = (document.documentElement.getAttribute('data-pc-variant') ?? '')
      .split(/\s+/)
      .filter((t) => Boolean(t) && t !== 'light');
    if (next === 'light') existing.push('light');
    if (existing.length > 0) {
      document.documentElement.setAttribute('data-pc-variant', existing.join(' '));
    } else {
      document.documentElement.removeAttribute('data-pc-variant');
    }
  }, []);

  const historyItems =
    sessionHistory.length > 0
      ? sessionHistory
      : activeBranch.history.map((e) => ({ id: e.id, label: e.label, by: e.by }));
  const historyTotal = historyItems.length;
  const historyCursor = Math.max(
    0,
    Math.min(historyTotal, sessionHistory.length > 0 ? sessionHistoryCursor : activeBranch.cursor),
  );

  const playtestPills = useMemo(
    () => buildStagePlaytestPills(playtest, lastCueFlash, 12),
    [lastCueFlash, playtest],
  );
  const activePlaytestPill =
    playtestPills.find((p) => p.active) ?? playtestPills[0] ?? null;

  const handleSelectPlaytestPill = useCallback(
    (pill: DerivedPlaytestPill) => {
      setStateMenuOpen(false);
      if (pill.kind === 'cue') {
        send({ type: 'ui/cueFired', cueId: pill.id });
        return;
      }
      if (pill.kind === 'variant') {
        const matched = playtest?.variants?.find((v) => v.id === pill.id);
        send({
          type: 'ui/variantToggled',
          variantId: pill.id,
          active: !pill.active,
          group: matched?.group ?? null,
        });
        return;
      }
      const idx = Number(pill.id);
      if (Number.isFinite(idx)) {
        send({ type: 'ui/sceneTapped', sceneIndex: idx });
      }
    },
    [playtest?.variants, send],
  );
  const [codeModal, setCodeModal] = useState<{
    open: boolean;
    target: string;
    packageName: string;
    entry: string;
    files: PcCompiledFileView[];
    emittedTypes: string[];
    emittedComponents: string[];
    compiledRev: number;
    loading: boolean;
    error: string | null;
  }>({
    open: false,
    target: 'react',
    packageName: 'com.dotwork.ui',
    entry: '',
    files: [],
    emittedTypes: [],
    emittedComponents: [],
    compiledRev: 0,
    loading: false,
    error: null,
  });
  const compileSeqRef = useRef(0);

  const activePlugin = project?.targetId
    ? props.engineRegistry?.get(project.targetId) ?? null
    : null;
  const engineExportFormats = activePlugin?.exportFormats ?? [];

  const runCompile = useCallback(
    (target: string, packageName: string) => {
      const entry =
        props.activePcPagePath ?? pcTree?.entry ?? project?.pcPath ?? 'page.pc';
      const seq = ++compileSeqRef.current;
      const matchedExport = engineExportFormats.find((f) => f.id === target);
      setCodeModal((prev) => ({
        ...prev,
        open: true,
        target,
        packageName,
        entry,
        loading: true,
        error: null,
      }));
      if (matchedExport) {
        if (!props.stageHost?.authoring?.exportArtifact) {
          setCodeModal((prev) => ({
            ...prev,
            loading: false,
            error: `Active engine does not expose an artifact exporter for "${matchedExport.label}".`,
          }));
          return;
        }
        void Promise.resolve(props.stageHost.authoring.exportArtifact(matchedExport.id))
          .then((res) => {
            if (seq !== compileSeqRef.current) return;
            if (!res) {
              setCodeModal((prev) => ({
                ...prev,
                loading: false,
                error: `Engine returned no output for "${matchedExport.label}".`,
              }));
              return;
            }
            setCodeModal((prev) => ({
              ...prev,
              entry,
              files: [
                {
                  filename: res.filename || matchedExport.filename,
                  language: res.language ?? matchedExport.language ?? 'text',
                  code:
                    res.text ??
                    (res.bytes
                      ? `// Binary artifact ready for download (${res.bytes.byteLength.toLocaleString()} bytes)\n// Click "Download" to save ${res.filename || matchedExport.filename}.`
                      : ''),
                  bytes: res.bytes,
                  mimeType: res.mimeType || matchedExport.mimeType,
                },
              ],
              emittedTypes: [],
              emittedComponents: [],
              compiledRev: sessionRev,
              loading: false,
              error: null,
            }));
          })
          .catch((err) => {
            if (seq !== compileSeqRef.current) return;
            setCodeModal((prev) => ({
              ...prev,
              loading: false,
              error: err instanceof Error ? err.message : String(err),
            }));
          });
        return;
      }
      if (!props.sessionClient) {
        setCodeModal((prev) => ({
          ...prev,
          loading: false,
          error: 'No active Studio session connected for code compilation.',
        }));
        return;
      }
      const pcTarget = target as PcCodeTarget;
      void props.sessionClient
        .compilePcTarget(pcTarget, {
          entry,
          ...(pcTarget === 'compose' && packageName.trim() ? { packageName: packageName.trim() } : {}),
        })
        .then((res) => {
          if (seq !== compileSeqRef.current) return;
          setCodeModal((prev) => ({
            ...prev,
            entry: res.entry || entry,
            files: res.files,
            emittedTypes: res.emittedTypes,
            emittedComponents: res.emittedComponents,
            compiledRev: res.revision || sessionRev,
            loading: false,
            error: null,
          }));
        })
        .catch((err) => {
          if (seq !== compileSeqRef.current) return;
          setCodeModal((prev) => ({
            ...prev,
            loading: false,
            error: err instanceof Error ? err.message : String(err),
          }));
        });
    },
    [
      engineExportFormats,
      props.stageHost,
      props.sessionClient,
      props.activePcPagePath,
      pcTree?.entry,
      project?.pcPath,
      sessionRev,
    ],
  );

  if (previewMode) return null;

  const followedPeer = followingPeerId
    ? collaborators.find((p) => p.id === followingPeerId) ?? null
    : null;

  const activeCaps = project?.targetId
    ? props.engineRegistry?.get(project.targetId)?.capabilities ?? null
    : null;
  const stageModes = activeCaps?.modes?.length ? activeCaps.modes : DEFAULT_STAGE_MODES;

  const errCount = pcDiagnostics.filter((d) => d.severity === 'error').length;
  const warnCount = pcDiagnostics.filter((d) => d.severity === 'warning').length;
  const hasVisibleDiagnostics = errCount > 0 || warnCount > 0;
  const badgeLabel =
    errCount > 0
      ? `${errCount} err${warnCount > 0 ? ` · ${warnCount} warn` : ''}`
      : `${warnCount} warn`;

  const topScope = scopeStack.length > 1 ? scopeStack[scopeStack.length - 1]! : null;
  const isComponentWorkshopActive = topScope?.kind === 'component';
  // Component Workshop renders its own unified floating bar in `Stage.tsx`; only show mount breadcrumb for non-component scopes.
  const activeDrillScope = topScope && !isComponentWorkshopActive ? topScope : null;

  return (
    <>
      <div className="dw-presence-bar" role="status" aria-live="polite" data-testid="presence-bar">
        {openPeerId || stateMenuOpen || historyOpen ? (
          <div
            style={{ position: 'fixed', inset: 0, zIndex: 35, pointerEvents: 'auto' }}
            onMouseDown={() => {
              setOpenPeerId(null);
              setStateMenuOpen(false);
              setHistoryOpen(false);
            }}
            aria-hidden="true"
          />
        ) : null}

        <StageToolbarPill
          root={{
            role: 'toolbar',
            'aria-label': 'Stage navigation',
            'data-testid': 'stage-top-bar',
            className: 'dw-top-bar-pill',
            style: { position: 'relative', zIndex: 36 },
          }}
        >
          {!leftPanelOpen && (project?.title || props.activePcPagePath) ? (
            <>
              <div
                data-testid="stage-top-breadcrumb"
                title={
                  props.activePcPagePath
                    ? `${project?.title ?? 'Project'} / ${props.activePcPagePath}`
                    : (project?.title ?? '')
                }
                style={{
                  display: 'inline-flex',
                  alignItems: 'center',
                  gap: 5,
                  padding: '0 6px',
                  maxWidth: 210,
                  minWidth: 0,
                  fontSize: 12,
                  color: 'var(--dw-muted, var(--dw-muted))',
                  whiteSpace: 'nowrap',
                  overflow: 'hidden',
                }}
              >
                <span
                  style={{
                    color: 'var(--dw-ink, var(--dw-ink))',
                    fontWeight: 560,
                    overflow: 'hidden',
                    textOverflow: 'ellipsis',
                  }}
                >
                  {project?.title ?? 'Studio'}
                </span>
                {props.activePcPagePath ? (
                  <>
                    <span style={{ opacity: 0.45 }}>/</span>
                    <span
                      style={{
                        overflow: 'hidden',
                        textOverflow: 'ellipsis',
                      }}
                    >
                      {props.activePcPagePath.replace(/^\/+/, '').replace(/^pc\//, '').replace(/\.pc$/i, '')}
                    </span>
                  </>
                ) : null}
              </div>
              <StageToolSep root={{ 'aria-hidden': true }} />
            </>
          ) : null}
          {stageModes.length > 1 ? (
            <div
              role="group"
              aria-label="Stage mode"
              data-testid="stage-mode-switcher"
              style={{ display: 'inline-flex', alignItems: 'center', gap: 4 }}
            >
              {stageModes.map((mode) => {
                const isActive = mode.id === 'preview' ? previewMode : !previewMode;
                return (
                  <StageModeBtn
                    key={mode.id}
                    active={isActive}
                    root={{
                      'data-testid': mode.id === 'preview' ? 'stage-preview-btn' : 'stage-design-btn',
                      'aria-pressed': isActive,
                      title:
                        mode.id === 'preview'
                          ? 'Interactive Preview Mode (⌘P)'
                          : 'Design Mode (⌘P)',
                      onClick: () =>
                        send({ type: 'ui/previewToggled', active: mode.id === 'preview' }),
                    }}
                  >
                    {mode.label}
                  </StageModeBtn>
                );
              })}
            </div>
          ) : null}

          {stageModes.length > 1 ? <StageToolSep root={{ 'aria-hidden': true }} /> : null}

          {!isComponentWorkshopActive && playtestPills.length >= 2 && activePlaytestPill ? (
            <>
              <div
                style={{ position: 'relative', display: 'inline-flex', alignItems: 'center' }}
                onPointerDown={(e) => e.stopPropagation()}
              >
                <button
                  type="button"
                  className={`dw-top-state-btn${stateMenuOpen ? ' dw-top-state-btn--open' : ''}${activePlaytestPill.flashing ? ' dw-top-state-btn--flash' : ''}`}
                  data-testid="stage-playtest-trigger"
                  aria-haspopup="menu"
                  aria-expanded={stateMenuOpen}
                  title="Switch active state or marker"
                  onClick={() => {
                    setOpenPeerId(null);
                    setHistoryOpen(false);
                    setStateMenuOpen((v) => !v);
                  }}
                >
                  <span className="dw-top-state-dot" aria-hidden="true" />
                  <span>{activePlaytestPill.label}</span>
                  <span className="dw-top-state-caret" aria-hidden="true">▾</span>
                </button>
                {stateMenuOpen ? (
                  <div
                    className="dw-top-state-menu"
                    role="menu"
                    aria-label="States and markers"
                    data-testid="stage-playtest-pills"
                  >
                    {playtestPills.map((pill) => (
                      <button
                        key={`${pill.kind}:${pill.id}`}
                        type="button"
                        role="menuitemradio"
                        aria-checked={Boolean(pill.active)}
                        className={`dw-top-state-item${pill.active ? ' dw-top-state-item--active' : ''}`}
                        data-testid={`playtest-pill-${pill.id}`}
                        onClick={() => handleSelectPlaytestPill(pill)}
                      >
                        <span className="dw-top-state-item-dot" aria-hidden="true" />
                        <span>{pill.label}</span>
                      </button>
                    ))}
                  </div>
                ) : null}
              </div>
              <StageToolSep root={{ 'aria-hidden': true }} />
            </>
          ) : null}

          {historyTotal > 1 || (historyTotal === 1 && historyCursor > 0) ? (
            <>
              <div
                style={{ position: 'relative', display: 'inline-flex', alignItems: 'center' }}
                onPointerDown={(e) => e.stopPropagation()}
              >
                <button
                  type="button"
                  className={`dw-zoom-pct${historyOpen ? ' dw-tool-btn--active' : ''}`}
                  title={`Revision history (step ${historyCursor} of ${historyTotal})`}
                  aria-label={`Revision history: step ${historyCursor} of ${historyTotal}`}
                  data-testid="history-toggle"
                  style={{ display: 'inline-flex', alignItems: 'center', gap: 4 }}
                  onClick={() => {
                    setOpenPeerId(null);
                    setStateMenuOpen(false);
                    setHistoryOpen((o) => !o);
                  }}
                >
                  <IconHistory />
                  <span>{historyCursor}/{historyTotal}</span>
                </button>
                {historyOpen ? (
                  <div
                    className="dw-history-popover dw-history-popover--top"
                    data-testid="history-popover"
                  >
                    <div className="dw-history-head">
                      <input
                        type="range"
                        className="dw-history-slider"
                        min={0}
                        max={historyTotal}
                        step={1}
                        value={historyCursor}
                        aria-label="Scrub history"
                        onChange={(e) =>
                          send({ type: 'ui/historyScrubbed', cursor: Number(e.target.value) })
                        }
                      />
                      <span className="dw-history-count">
                        {historyCursor}/{historyTotal}
                      </span>
                    </div>
                    <div className="dw-history-list">
                      <button
                        type="button"
                        className={`dw-history-row${historyCursor === 0 ? ' dw-history-row--active' : ''}`}
                        onClick={() => send({ type: 'ui/historyScrubbed', cursor: 0 })}
                      >
                        <span className="dw-history-idx">0</span>
                        <span className="dw-history-lbl">Original</span>
                      </button>
                      {historyItems.map((item, i) => {
                        const step = i + 1;
                        const active = historyCursor === step;
                        const future = step > historyCursor;
                        return (
                          <button
                            key={item.id}
                            type="button"
                            className={`dw-history-row${active ? ' dw-history-row--active' : ''}${future ? ' dw-history-row--future' : ''}`}
                            onClick={() => send({ type: 'ui/historyScrubbed', cursor: step })}
                          >
                            <span className="dw-history-idx">{step}</span>
                            <span className="dw-history-lbl">{item.label}</span>
                          </button>
                        );
                      })}
                    </div>
                  </div>
                ) : null}
              </div>
              <StageToolSep root={{ 'aria-hidden': true }} />
            </>
          ) : null}

          <StagePresenceGroup root={{ 'data-testid': 'presence-cluster', className: 'dw-presence-stack' }}>
            <div
              className={`dw-presence-stack-item${openPeerId === '__self__' ? ' dw-presence-stack-item--open' : ''}`}
            >
              <PresenceAvatar
                self
                root={{
                  'data-testid': 'presence-avatar-self',
                  title: 'You · Online · Studio appearance',
                  'aria-label': 'Profile and Studio appearance',
                  'aria-expanded': openPeerId === '__self__',
                  className: 'dw-presence-avatar-ring',
                  style: { cursor: 'pointer' },
                  onClick: () => {
                    setStateMenuOpen(false);
                    setHistoryOpen(false);
                    setOpenPeerId((cur) => (cur === '__self__' ? null : '__self__'));
                  },
                }}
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
                  data-icon="user-profile"
                  aria-hidden="true"
                >
                  <circle cx="8" cy="5.4" r="2.6" />
                  <path d="M3.2 13.4c.7-2.2 2.4-3.4 4.8-3.4s4.1 1.2 4.8 3.4" />
                </svg>
              </PresenceAvatar>
              {openPeerId === '__self__' ? (
                <div
                  className="dw-peer-popover"
                  role="dialog"
                  aria-label="Profile and Studio appearance"
                  data-testid="presence-popover-self"
                >
                  <div className="dw-peer-popover-head">
                    <span className="dw-peer-popover-badge">ME</span>
                    <div className="dw-peer-popover-title-wrap">
                      <div className="dw-peer-popover-name">
                        <span>You</span>
                        <span className="dw-peer-popover-kind">Online</span>
                      </div>
                      <div className="dw-peer-popover-status">Studio appearance</div>
                    </div>
                  </div>
                  <div
                    className="dw-theme-segmented"
                    role="group"
                    aria-label="Studio theme"
                    data-testid="studio-theme-toggle"
                  >
                    <button
                      type="button"
                      className={`dw-theme-seg-btn${studioTheme === 'dark' ? ' dw-theme-seg-btn--active' : ''}`}
                      data-testid="studio-theme-dark"
                      aria-pressed={studioTheme === 'dark'}
                      onClick={() => applyStudioTheme('dark')}
                    >
                      Dark
                    </button>
                    <button
                      type="button"
                      className={`dw-theme-seg-btn${studioTheme === 'light' ? ' dw-theme-seg-btn--active' : ''}`}
                      data-testid="studio-theme-light"
                      aria-pressed={studioTheme === 'light'}
                      onClick={() => applyStudioTheme('light')}
                    >
                      Light
                    </button>
                  </div>
                </div>
              ) : null}
            </div>
            {collaborators.map((peer) => {
              const isFollowing = followingPeerId === peer.id;
              const isMenuOpen = openPeerId === peer.id;
              const isAgent = peer.kind === 'agent';
              const statusText = peer.activity?.label || peer.activity?.status || 'Online';
              const fileText = peer.focus?.activePcPath ?? null;
              const scopeText =
                peer.focus?.selectedLayerName ||
                peer.activity?.targetScope ||
                peer.focus?.activeStateLabel ||
                null;
              const initials = peerInitials(peer.name, peer.kind);
              const accent = peerNameColor(peer.name, peer.id);
              return (
                <div
                  key={`avatar-${peer.id}`}
                  className={`dw-presence-stack-item${isMenuOpen ? ' dw-presence-stack-item--open' : ''}`}
                >
                  <PresenceAvatar
                    agent={isAgent}
                    following={isFollowing}
                    root={{
                      'data-testid': `presence-avatar-${peer.id}`,
                      className: 'dw-presence-avatar-ring',
                      title: isFollowing
                        ? `Following ${peer.name} · ${statusText} (click for options)`
                        : `${peer.name}${isAgent ? ' (Agent)' : ''} · ${statusText} (click to follow)`,
                      'aria-pressed': isFollowing,
                      'aria-expanded': isMenuOpen,
                      style: {
                        background: accent.chipBg,
                        color: accent.chipInk,
                        borderColor: isFollowing ? '#ffffff' : 'var(--dw-panel-strong, #14151a)',
                        boxShadow: isFollowing ? `0 0 0 2px ${accent.stroke}` : undefined,
                      },
                      onClick: () => {
                        setStateMenuOpen(false);
                        setHistoryOpen(false);
                        setOpenPeerId((cur) => (cur === peer.id ? null : peer.id));
                      },
                    }}
                  >
                    {isAgent ? <BotGlyph size={13} /> : initials}
                  </PresenceAvatar>
                  {isMenuOpen ? (
                    <div
                      className="dw-peer-popover"
                      role="dialog"
                      aria-label={`${peer.name} presence`}
                      data-testid={`presence-popover-${peer.id}`}
                    >
                      <div className="dw-peer-popover-head">
                        <span
                          className={`dw-peer-popover-badge${isAgent ? ' dw-peer-popover-badge--agent' : ''}`}
                          style={{
                            background: accent.chipBg,
                            color: accent.chipInk,
                            borderColor: accent.stroke,
                          }}
                        >
                          {isAgent ? <BotGlyph size={13} /> : initials}
                        </span>
                        <div className="dw-peer-popover-title-wrap">
                          <div className="dw-peer-popover-name">
                            <span>{peer.name}</span>
                            <span className="dw-peer-popover-kind">{isAgent ? 'Agent' : 'Human'}</span>
                          </div>
                          <div className="dw-peer-popover-status">{statusText}</div>
                        </div>
                      </div>
                      {fileText || scopeText ? (
                        <div className="dw-peer-popover-meta">
                          {fileText ? <span className="dw-peer-popover-tag">{fileText}</span> : null}
                          {scopeText && scopeText !== fileText ? (
                            <span className="dw-peer-popover-tag">{scopeText}</span>
                          ) : null}
                        </div>
                      ) : null}
                      <button
                        type="button"
                        className={`dw-peer-popover-btn${isFollowing ? ' dw-peer-popover-btn--active' : ''}`}
                        data-testid={`presence-follow-btn-${peer.id}`}
                        onClick={() => {
                          send({ type: 'session/followPeerToggled', peerId: peer.id });
                          setOpenPeerId(null);
                        }}
                      >
                        {isFollowing ? `Stop following ${peer.name}` : `Follow ${peer.name}`}
                      </button>
                    </div>
                  ) : null}
                </div>
              );
            })}
            <button
              type="button"
              className={`dw-attention-autofollow-btn${
                followMode.kind === 'auto'
                  ? followMode.paused
                    ? ' dw-attention-autofollow-btn--paused'
                    : ' dw-attention-autofollow-btn--active'
                  : ''
              }`}
              data-testid="auto-follow-toggle-btn"
              aria-pressed={followMode.kind === 'auto'}
              title={
                followMode.kind === 'auto'
                  ? followMode.paused
                    ? 'Auto-Follow paused (click to stop, or Resume in banner)'
                    : 'Auto-Follow ON — glides calmly with active collaborator proposals'
                  : 'Turn on Auto-Follow to glide with active proposals automatically'
              }
              onClick={() => send({ type: 'session/autoFollowToggled' })}
            >
              <span>
                {followMode.kind === 'auto'
                  ? followMode.paused
                    ? 'Auto-Follow (Paused)'
                    : 'Auto-Follow On'
                  : 'Auto-Follow'}
              </span>
            </button>
          </StagePresenceGroup>

          {hasVisibleDiagnostics ? (
            <>
              <StageToolSep root={{ 'aria-hidden': true }} />
              <div style={{ position: 'relative', display: 'inline-flex', alignItems: 'center' }}>
                <DiagnosticsBadge
                  warn={errCount === 0 && warnCount > 0}
                  error={errCount > 0}
                  root={{
                    'data-testid': 'pc-diagnostics-badge',
                    'aria-expanded': diagOpen,
                    title: 'Live Paperclip evaluator & lint diagnostics',
                    onClick: () => setDiagOpen((v) => !v),
                  }}
                >
                  {badgeLabel}
                </DiagnosticsBadge>
                {diagOpen ? (
                  <div style={{ position: 'absolute', top: 'calc(100% + 10px)', right: 0, zIndex: 40 }}>
                    <DiagnosticsPopover
                      root={{ 'data-testid': 'pc-diagnostics-popover' }}
                      header={
                        <>
                          <span>Paperclip Diagnostics · {pcDiagnostics.length}</span>
                          <button
                            type="button"
                            style={{
                              background: 'none',
                              border: 0,
                              color: 'inherit',
                              cursor: 'pointer',
                              fontSize: 11,
                              padding: 0,
                            }}
                            onClick={() => setDiagOpen(false)}
                          >
                            Close
                          </button>
                        </>
                      }
                    >
                      {pcDiagnostics.slice(0, 30).map((d, idx) => {
                        const jumpToDiag = () => {
                          setDiagOpen(false);
                          const activeNorm = (props.activePcPagePath ?? '')
                            .trim()
                            .replace(/^\/+/, '')
                            .replace(/^pc\//, '');
                          const diagNorm = (d.file ?? '')
                            .trim()
                            .replace(/^\/+/, '')
                            .replace(/^pc\//, '');
                          if (diagNorm && diagNorm !== activeNorm && props.onSelectPcPage) {
                            props.onSelectPcPage(d.file);
                          }
                          send({
                            type: 'ui/rightTabSelected',
                            tab: isPropDiagnosticCode(d.code) ? 'properties' : 'design',
                          });
                        };
                        return (
                        <DiagnosticRow
                          key={`${d.file}:${d.line}:${d.col}:${d.code}:${idx}`}
                          error={d.severity === 'error'}
                          warning={d.severity === 'warning'}
                          info={d.severity === 'info'}
                          meta={`${d.file}:${d.line} · ${d.code}`}
                          hint={d.hint ?? undefined}
                          root={{
                            role: 'button',
                            tabIndex: 0,
                            style: { cursor: 'pointer' },
                            onClick: jumpToDiag,
                            onKeyDown: (e) => {
                              if (e.key === 'Enter' || e.key === ' ') {
                                e.preventDefault();
                                jumpToDiag();
                              }
                            },
                          }}
                        >
                          {d.message}
                        </DiagnosticRow>
                        );
                      })}
                    </DiagnosticsPopover>
                  </div>
                ) : null}
              </div>
            </>
          ) : null}
          {props.sessionClient || engineExportFormats.length > 0 ? (
            <>
              <StageToolSep root={{ 'aria-hidden': true }} />
              <StageModeBtn
                active={codeModal.open}
                root={{
                  'data-testid': 'stage-code-btn',
                  title:
                    engineExportFormats.length > 0
                      ? `Export ${engineExportFormats.map((f) => f.label).join(', ')} and Design Tokens`
                      : 'Inspect compiled React TSX, SwiftUI, Jetpack Compose, and Design Tokens',
                  onClick: () => {
                    const builtinTargets = new Set(['react', 'swiftui', 'compose', 'tokens']);
                    const activeTarget = (pcTree?.target ?? project?.targetId ?? '').toLowerCase();
                    const preferredBuiltin = builtinTargets.has(activeTarget)
                      ? activeTarget
                      : 'react';
                    const defaultTarget =
                      engineExportFormats.length > 0
                        ? engineExportFormats.some((f) => f.id === codeModal.target)
                          ? codeModal.target
                          : engineExportFormats[0]!.id
                        : codeModal.open && builtinTargets.has(codeModal.target)
                          ? codeModal.target
                          : preferredBuiltin;
                    runCompile(defaultTarget, codeModal.packageName);
                  },
                }}
              >
                {engineExportFormats.length > 0 ? 'Export' : 'Code'}
              </StageModeBtn>
            </>
          ) : null}
        </StageToolbarPill>

        {codeModal.open ? (
          <PcCodeModal
            entry={codeModal.entry}
            target={codeModal.target}
            extraTargets={engineExportFormats.map((f) => ({ id: f.id, label: f.label }))}
            hideBuiltinUiTargets={engineExportFormats.length > 0}
            onSelectTarget={(nextTarget) => runCompile(nextTarget, codeModal.packageName)}
            files={codeModal.files}
            emittedTypes={codeModal.emittedTypes}
            emittedComponents={codeModal.emittedComponents}
            loading={codeModal.loading}
            error={codeModal.error}
            packageName={codeModal.packageName}
            onPackageNameChange={(nextPkg) => runCompile('compose', nextPkg)}
            diagnosticCounts={
              errCount > 0 || warnCount > 0 ? { errors: errCount, warnings: warnCount } : null
            }
            stale={codeModal.compiledRev > 0 && sessionRev > codeModal.compiledRev}
            onRefresh={() => runCompile(codeModal.target, codeModal.packageName)}
            onClose={() => setCodeModal((prev) => ({ ...prev, open: false }))}
          />
        ) : null}
      </div>

      {followedPeer || followMode.kind === 'auto' ? (
        <div
          className="dw-follow-banner"
          role="status"
          data-testid="follow-mode-banner"
          style={{
            borderColor: followedPeer
              ? peerNameColor(followedPeer.name, followedPeer.id).stroke
              : followMode.kind === 'auto' && followMode.paused
                ? '#fbbf24'
                : '#38bdf8',
          }}
        >
          <span
            className="dw-follow-banner-ico"
            style={{
              color: followedPeer
                ? peerNameColor(followedPeer.name, followedPeer.id).stroke
                : '#38bdf8',
            }}
          >
            {followedPeer?.kind === 'agent' ? (
              <BotGlyph size={13} />
            ) : (
              <span
                className="dw-presence-dot"
                style={{
                  background: followedPeer
                    ? peerNameColor(followedPeer.name, followedPeer.id).stroke
                    : '#38bdf8',
                }}
              />
            )}
          </span>
          <span className="dw-follow-banner-text">
            {followMode.kind === 'auto' ? (
              followMode.paused ? (
                <>Auto-Follow <strong>paused</strong></>
              ) : (
                <>
                  Auto-following{' '}
                  <strong>
                    {collaborators.find((c) => c.id === followMode.activePeerId)?.name ??
                      'active collaborator'}
                  </strong>
                </>
              )
            ) : (
              <>
                Following <strong>{followedPeer?.name}</strong>
                {followedPeer?.focus?.activePcPath ? (
                  <span className="dw-presence-scope" style={{ marginLeft: 6 }}>
                    {followedPeer.focus.activePcPath}
                  </span>
                ) : null}
              </>
            )}
          </span>
          {followMode.kind !== 'off' && followMode.paused ? (
            <button
              type="button"
              className="dw-follow-banner-stop"
              data-testid="follow-mode-resume-btn"
              onClick={() => send({ type: 'session/followResumed' })}
            >
              Resume
            </button>
          ) : null}
          <button
            type="button"
            className="dw-follow-banner-stop"
            data-testid="follow-mode-stop-btn"
            onClick={() =>
              followMode.kind === 'auto'
                ? send({ type: 'session/autoFollowToggled' })
                : send({ type: 'session/followPeerToggled', peerId: null })
            }
          >
            Stop
          </button>
        </div>
      ) : null}

      {activeDrillScope ? (
        <div
          className="dw-drill-breadcrumb"
          data-testid="drill-in-breadcrumb"
          style={{
            display: 'inline-flex',
            alignItems: 'center',
            gap: 8,
            padding: '5px 12px',
            borderRadius: 999,
            background: 'rgba(18, 22, 32, 0.92)',
            border: '1px solid rgba(125, 211, 252, 0.35)',
            color: '#e6f1ff',
            fontSize: 12,
            backdropFilter: 'blur(12px)',
            pointerEvents: 'auto',
          }}
        >
          <span>
            {activeDrillScope.readOnly
              ? `Read-only external component · ${activeDrillScope.label}`
              : `Editing ${activeDrillScope.label} · ${activeDrillScope.usageCount} ${activeDrillScope.usageCount === 1 ? 'usage' : 'usages'}`}
          </span>
          {!activeDrillScope.readOnly &&
          activeDrillScope.sourceFile &&
          props.onSelectPcPage ? (
            <button
              type="button"
              data-testid="drill-in-open-source"
              onClick={() => {
                const file = activeDrillScope.sourceFile;
                send({ type: 'ui/scopePopped' });
                props.onSelectPcPage?.(file, activeDrillScope.label);
              }}
              style={{
                background: 'rgba(125, 211, 252, 0.16)',
                border: '1px solid rgba(125, 211, 252, 0.35)',
                borderRadius: 999,
                color: '#bae6fd',
                padding: '2px 9px',
                fontSize: 11,
                cursor: 'pointer',
              }}
            >
              Open {activeDrillScope.sourceFile.split('/').pop()} →
            </button>
          ) : null}
          <button
            type="button"
            onClick={() => send({ type: 'ui/scopePopped' })}
            style={{
              background: 'rgba(255,255,255,0.1)',
              border: 'none',
              borderRadius: 999,
              color: '#fff',
              padding: '2px 8px',
              fontSize: 11,
              cursor: 'pointer',
            }}
          >
            Exit (Esc)
          </button>
        </div>
      ) : null}
    </>
  );
}

export type SessionOverlayAttentionActions = {
  stepTour: (delta: number) => void;
  cycleInstance: (delta: number) => void;
  restoreBack: () => void;
  dismissBeacon: () => void;
  setBeaconHover: (hovering: boolean) => void;
  acceptNudge: () => void;
  dismissNudge: () => void;
  mutePeer: (peerId: string) => void;
  centerBeacon: () => void;
};

export function SessionOverlays(props: {
  sessionClient: DotworkSessionClient | null;
  engineRegistry?: RenderEngineRegistry;
  onRecordRecentEdit: (entry: Omit<StudioRecentEdit, 'at'>) => void;
  onPcRefactor?: (
    op: Record<string, unknown>,
    options?: { dryRun?: boolean },
  ) => Promise<PcRefactorResult | null>;
  attention?: SessionOverlayAttentionActions;
}) {
  const send = useSend();
  const previewMode = useDotwork((s) => s.workspace.previewMode);
  const leftPanelOpen = useDotwork((s) => s.workspace.leftPanelOpen);
  const leftPanelWidth = useDotwork((s) => s.workspace.leftPanelWidth);
  const rightPanelOpen = useDotwork((s) => s.workspace.rightPanelOpen);
  const rightPanelWidth = useDotwork((s) => s.workspace.rightPanelWidth);
  const canvasSize = useDotwork((s) => s.canvas.size);
  const canvasTransform = useDotwork((s) => s.canvas.transform);
  const collaborators = useDotwork((s) => s.session.collaborators);
  const followingPeerId = useDotwork((s) => s.session.followingPeerId);
  const followMode = useDotwork((s) => s.session.followMode);
  const activeBeacon = useDotwork((s) => s.session.activeBeacon);
  const attentionNudge = useDotwork((s) => s.session.attentionNudge);
  const backStack = useDotwork((s) => s.session.backStack);
  const staging = useDotwork((s) => s.session.staging);
  const synthesisProgress = useDotwork((s) => s.session.synthesisProgress);
  const refactorSuggestions = useDotwork((s) => s.session.refactorSuggestions);
  const { sessionClient, onRecordRecentEdit, attention } = props;

  const followedPeer = followingPeerId
    ? collaborators.find((p) => p.id === followingPeerId) ?? null
    : null;
  const autoFollowActive = followMode.kind === 'auto' && !followMode.paused;
  const followRingColor = followedPeer
    ? peerNameColor(followedPeer.name, followedPeer.id).stroke
    : autoFollowActive
      ? '#38bdf8'
      : null;

  return (
    <>
      {!previewMode && followRingColor ? (
        <div
          className="dw-follow-viewport-ring"
          style={{ boxShadow: `inset 0 0 0 2px ${followRingColor}` }}
          aria-hidden="true"
        />
      ) : null}

      {synthesisProgress ? (
        <div
          data-testid="live-pipeline-progress"
          role="status"
          aria-live="polite"
          style={{
            position: 'fixed',
            bottom: 72,
            left: '50%',
            transform: 'translateX(-50%)',
            zIndex: 45,
            minWidth: 280,
            maxWidth: 460,
            padding: '8px 12px',
            borderRadius: 12,
            background: 'var(--dw-glass, rgba(16, 17, 22, 0.94))',
            border: '1px solid var(--dw-border-strong, rgba(255,255,255,0.14))',
            backdropFilter: 'blur(16px)',
            boxShadow: '0 10px 28px rgba(0, 0, 0, 0.45)',
            display: 'flex',
            flexDirection: 'column',
            gap: 5,
            fontSize: 11,
            color: 'var(--dw-ink, #f8fafc)',
          }}
        >
          <div style={{ display: 'flex', alignItems: 'center', justifyContent: 'space-between', gap: 10 }}>
            <span style={{ fontWeight: 600 }}>
              {synthesisProgress.label}
              {synthesisProgress.totalSteps > 1
                ? ` (${Math.min(synthesisProgress.stepIndex + 1, synthesisProgress.totalSteps)}/${synthesisProgress.totalSteps})`
                : ''}
            </span>
            <span style={{ display: 'inline-flex', alignItems: 'center', gap: 6, color: 'var(--dw-muted, #94a3b8)' }}>
              <span>{synthesisProgress.targetId}</span>
              <button
                type="button"
                aria-label="Dismiss pipeline progress"
                onClick={() => send({ type: 'session/synthesisProgressCleared' })}
                style={{
                  border: 'none',
                  background: 'transparent',
                  color: 'inherit',
                  cursor: 'pointer',
                  padding: '0 2px',
                  fontSize: 11,
                }}
              >
                ✕
              </button>
            </span>
          </div>
          {synthesisProgress.detail ? (
            <div style={{ color: 'var(--dw-muted, #94a3b8)', fontSize: 10 }}>
              {synthesisProgress.detail}
            </div>
          ) : null}
          <div
            style={{
              height: 4,
              borderRadius: 999,
              background: 'rgba(255,255,255,0.1)',
              overflow: 'hidden',
            }}
          >
            <div
              style={{
                width: `${Math.round(Math.max(0, Math.min(1, synthesisProgress.fraction)) * 100)}%`,
                height: '100%',
                borderRadius: 999,
                background: synthesisProgress.fraction >= 1 ? '#6ee7b7' : '#7dd3fc',
                transition: 'width 180ms ease',
              }}
            />
          </div>
        </div>
      ) : null}

      {staging.proposals.some((p) => !p.private) ? (
        <div className="dw-staging-tray" role="region" aria-label="AI proposed variations">
          <span className="dw-staging-label">AI Variations</span>
          <div className="dw-staging-chips">
            {staging.proposals.filter((p) => !p.private).map((prop, idx) => {
              const isActive = staging.previewingId === prop.id;
              return (
                <span key={prop.id} style={{ display: 'inline-flex', alignItems: 'center', gap: 2 }}>
                  <button
                    type="button"
                    className={`dw-staging-chip${isActive ? ' dw-staging-chip--active' : ''}`}
                    title={prop.rationale || prop.label}
                    onMouseEnter={() => {
                      void sessionClient?.previewVariation(prop.id).catch(() => {});
                    }}
                    onClick={() => {
                      void sessionClient?.previewVariation(isActive ? null : prop.id).catch(() => {});
                    }}
                  >
                    {idx + 1}. {prop.label}
                  </button>
                  <button
                    type="button"
                    className="dw-staging-dismiss"
                    title={`Dismiss "${prop.label}" (logged to taste feed)`}
                    aria-label={`Dismiss ${prop.label}`}
                    onClick={() => {
                      onRecordRecentEdit({ kind: 'dismiss', target: prop.label });
                      const remaining = staging.proposals.filter((p) => p.id !== prop.id);
                      const nextPreview =
                        staging.previewingId === prop.id ? null : staging.previewingId;
                      if (remaining.length === 0) {
                        void sessionClient?.discardVariations().catch(() => {});
                      } else if (staging.previewingId === prop.id) {
                        void sessionClient?.previewVariation(null).catch(() => {});
                      }
                      send({
                        type: 'session/stagingUpdated',
                        staging: { proposals: remaining, previewingId: nextPreview },
                      });
                    }}
                  >
                    ×
                  </button>
                </span>
              );
            })}
          </div>
          {staging.previewingId ? (
            <button
              type="button"
              className="dw-staging-apply"
              onClick={() => {
                const id = staging.previewingId;
                const keptProp = staging.proposals.find((p) => p.id === id);
                if (keptProp) {
                  onRecordRecentEdit({ kind: 'keep', target: keptProp.label });
                }
                if (id) void sessionClient?.applyVariation(id).catch(() => {});
              }}
            >
              Keep
            </button>
          ) : null}
          <button
            type="button"
            className="dw-staging-dismiss"
            title="Dismiss proposed variations"
            aria-label="Dismiss proposed variations"
            onClick={() => {
              void sessionClient?.discardVariations().catch(() => {});
            }}
          >
            ×
          </button>
        </div>
      ) : null}

      {!previewMode && refactorSuggestions.length > 0 ? (
        <div
          data-testid="refactor-suggestions-stack"
          style={{
            position: 'fixed',
            right: rightPanelOpen ? rightPanelWidth + 24 : 16,
            bottom: 18,
            zIndex: 60,
            width: 320,
            maxWidth: 'calc(100vw - 32px)',
            display: 'flex',
            flexDirection: 'column',
            gap: 8,
            pointerEvents: 'auto',
          }}
        >
          {refactorSuggestions.map((sugg) => {
            const siteCount = sugg.impact?.sites?.length ?? 0;
            const affectedFiles = new Set((sugg.impact?.sites ?? []).map((s) => s.file)).size;
            return (
              <InspectorNoticeCard
                key={sugg.id}
                tone="slot"
                root={{ 'data-testid': `refactor-suggestion-${sugg.id}` }}
                title="Refactor Suggestion"
                badge={
                  siteCount > 0 ? (
                    <BadgePill>
                      {siteCount} ref{siteCount === 1 ? '' : 's'}
                    </BadgePill>
                  ) : null
                }
                body={
                  <div>
                    <div>{sugg.title}</div>
                    {siteCount > 0 ? (
                      <div style={{ opacity: 0.72, marginTop: 2 }}>
                        Updates {siteCount} reference{siteCount === 1 ? '' : 's'} across{' '}
                        {Math.max(1, affectedFiles)} file{affectedFiles === 1 ? '' : 's'}.
                      </div>
                    ) : null}
                  </div>
                }
                action={
                  <div style={{ display: 'flex', gap: 6 }}>
                    <InspectorNoticeActionBtn
                      primary
                      root={{
                        'data-testid': `refactor-suggestion-apply-${sugg.id}`,
                        onClick: () => {
                          send({ type: 'ui/refactorSuggestionDismissed', suggestionId: sugg.id });
                          if (props.onPcRefactor) {
                            void props.onPcRefactor(sugg.suggestedOp);
                          } else if (sessionClient) {
                            void sessionClient
                              .refactorPc(sugg.suggestedOp)
                              .then(() => send({ type: 'session/pcPagesRefreshRequested' }))
                              .catch((err) => console.warn('[SessionOverlays] refactorPc failed', err));
                          }
                        },
                      }}
                    >
                      Apply Refactor
                    </InspectorNoticeActionBtn>
                    <InspectorNoticeActionBtn
                      root={{
                        'data-testid': `refactor-suggestion-dismiss-${sugg.id}`,
                        onClick: () =>
                          send({ type: 'ui/refactorSuggestionDismissed', suggestionId: sugg.id }),
                      }}
                    >
                      Dismiss
                    </InspectorNoticeActionBtn>
                  </div>
                }
              />
            );
          })}
        </div>
      ) : null}

      {/* Pure Platform-Agnostic Spatial Attention Overlay (`@dotwork/ui`) */}
      {(() => {
        const z = Math.max(0.05, canvasTransform.z || 1);
        const worldBox = activeBeacon?.box
          ? activeBeacon.box
          : activeBeacon?.point
            ? {
                x: activeBeacon.point[0] - 18,
                y: activeBeacon.point[1] - 18,
                width: 36,
                height: 36,
              }
            : null;
        const edge =
          activeBeacon && worldBox
            ? computeOffscreenEdgeIndicator({
                worldPoint: [worldBox.x + worldBox.width / 2, worldBox.y + worldBox.height / 2],
                viewportSize: canvasSize,
                currentTransform: canvasTransform,
                panels: {
                  leftOpen: leftPanelOpen,
                  rightOpen: rightPanelOpen,
                  leftWidth: leftPanelWidth,
                  rightWidth: rightPanelWidth,
                },
              })
            : null;
        const halo =
          activeBeacon && worldBox && !edge
            ? {
                x: Math.round(worldBox.x * z + canvasTransform.x),
                y: Math.round(worldBox.y * z + canvasTransform.y),
                width: Math.max(24, Math.round(worldBox.width * z)),
                height: Math.max(24, Math.round(worldBox.height * z)),
                authorName: activeBeacon.authorName,
                authorColor: activeBeacon.authorColor,
                label: activeBeacon.label,
                hiddenGhost: activeBeacon.hiddenGhost,
                instanceIndex: activeBeacon.instanceIndex,
                instanceCount: activeBeacon.instanceCount,
              }
            : null;
        const edgeArrow =
          activeBeacon && edge
            ? {
                x: edge.x,
                y: edge.y,
                angleDeg: edge.angleDeg,
                authorName: activeBeacon.authorName,
                authorColor: activeBeacon.authorColor,
                label: activeBeacon.label,
              }
            : null;
        const tour =
          activeBeacon && activeBeacon.stops.length > 1
            ? {
                index: activeBeacon.stopIndex,
                total: activeBeacon.stops.length,
                label: activeBeacon.label,
              }
            : null;
        const nudge = attentionNudge
          ? {
              peerId: attentionNudge.peerId,
              authorName: attentionNudge.authorName,
              authorColor: attentionNudge.authorColor,
              targetLabel:
                attentionNudge.stop.caption ||
                ('id' in attentionNudge.stop.target
                  ? attentionNudge.stop.target.id
                  : 'file' in attentionNudge.stop.target && attentionNudge.stop.target.file
                    ? attentionNudge.stop.target.file
                    : 'canvas'),
            }
          : null;
        const backLabel = backStack.length > 0 ? backStack[backStack.length - 1]!.label : null;
        if (!halo && !edgeArrow && !tour && !nudge && !backLabel) return null;
        return (
          <AttentionOverlay
            halo={halo}
            edgeArrow={edgeArrow}
            tour={tour}
            nudge={nudge}
            backLabel={backLabel}
            onCenterBeacon={() => attention?.centerBeacon()}
            onCycleInstance={(d) => attention?.cycleInstance(d)}
            onDismissBeacon={() => attention?.dismissBeacon()}
            onBeaconHover={(h) => attention?.setBeaconHover(h)}
            onStepTour={(d) => attention?.stepTour(d)}
            onAcceptNudge={() => attention?.acceptNudge()}
            onDismissNudge={() => attention?.dismissNudge()}
            onMutePeer={(pid) => attention?.mutePeer(pid)}
            onRestoreBack={() => attention?.restoreBack()}
          />
        );
      })()}

    </>
  );
}
