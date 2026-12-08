import { useCallback, useRef, useState } from 'react';
import type { EngineModeSpec, RenderEngineRegistry } from '@dotwork/stage-protocol';
import {
  BadgePill,
  DiagnosticRow,
  DiagnosticsBadge,
  DiagnosticsPopover,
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
import { selectActiveProject } from '../app/selectors.ts';
import type { DotworkSessionClient } from '../session/client.ts';
import { isPropDiagnosticCode } from '../session/pcDiagnostics.ts';
import { peerAccentColor } from '../session/peerSelection.ts';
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
  const words = clean.split(/[\s:_-]+/).filter(Boolean);
  if (words.length >= 2) {
    return `${words[0][0] ?? ''}${words[1][0] ?? ''}`.toUpperCase();
  }
  return clean.slice(0, 2).toUpperCase();
}

/**
 * Top navigation bar mounted inside `StudioWorkspace`'s `topBar` slot (`centerHud`),
 * so it automatically stays equidistantly centered between the left and right sidebars
 * as they open, close, or resize.
 */
export function StageTopBar(props: {
  engineRegistry?: RenderEngineRegistry;
  sessionClient?: DotworkSessionClient | null;
  activePcPagePath?: string | null;
  onSelectPcPage?: (path: string, componentName?: string, nodeId?: string) => void;
}) {
  const send = useSend();
  const project = useDotwork(selectActiveProject);
  const previewMode = useDotwork((s) => s.workspace.previewMode);
  const collaborators = useDotwork((s) => s.session.collaborators);
  const followingPeerId = useDotwork((s) => s.session.followingPeerId);
  const pcDiagnostics = useDotwork((s) => s.stage.pcDiagnostics);
  const pcTree = useDotwork((s) => s.session.pcTree);
  const sessionRev = useDotwork((s) => s.session.pcTree?.revision ?? 0);
  const scopeStack = useDotwork((s) => s.selection.scopeStack);
  const [diagOpen, setDiagOpen] = useState(false);
  const [openPeerId, setOpenPeerId] = useState<string | null>(null);
  const [codeModal, setCodeModal] = useState<{
    open: boolean;
    target: PcCodeTarget;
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

  const runCompile = useCallback(
    (target: PcCodeTarget, packageName: string) => {
      if (!props.sessionClient) return;
      const entry =
        props.activePcPagePath ?? pcTree?.entry ?? project?.pcPath ?? 'page.pc';
      const seq = ++compileSeqRef.current;
      setCodeModal((prev) => ({
        ...prev,
        open: true,
        target,
        packageName,
        entry,
        loading: true,
        error: null,
      }));
      void props.sessionClient
        .compilePcTarget(target, {
          entry,
          ...(target === 'compose' && packageName.trim() ? { packageName: packageName.trim() } : {}),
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
    [props.sessionClient, props.activePcPagePath, pcTree?.entry, project?.pcPath, sessionRev],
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

  const activeDrillScope = scopeStack.length > 1 ? scopeStack[scopeStack.length - 1]! : null;

  return (
    <>
      <div className="dw-presence-bar" role="status" aria-live="polite" data-testid="presence-bar">
        {openPeerId ? (
          <div
            style={{ position: 'fixed', inset: 0, zIndex: 35, pointerEvents: 'auto' }}
            onMouseDown={() => setOpenPeerId(null)}
            aria-hidden="true"
          />
        ) : null}

        <StageToolbarPill
          root={{
            role: 'toolbar',
            'aria-label': 'Stage navigation',
            'data-testid': 'stage-top-bar',
            style: { position: 'relative', zIndex: 36, maxWidth: 'calc(100vw - 24px)' },
          }}
        >
          {project?.title || props.activePcPagePath ? (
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

          <StagePresenceGroup root={{ 'data-testid': 'presence-cluster' }}>
            <PresenceAvatar
              self
              root={{
                'data-testid': 'presence-avatar-self',
                title: 'Profile · Online in this room',
                'aria-label': 'Profile online',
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
              const accent = peerAccentColor(peer.id);
              return (
                <div key={`avatar-${peer.id}`} style={{ position: 'relative', display: 'inline-flex' }}>
                  <PresenceAvatar
                    agent={isAgent}
                    following={isFollowing}
                    root={{
                      'data-testid': `presence-avatar-${peer.id}`,
                      title: isFollowing
                        ? `Following ${peer.name} · ${statusText} (click for options)`
                        : `${peer.name}${isAgent ? ' (Agent)' : ''} · ${statusText} (click to follow)`,
                      'aria-pressed': isFollowing,
                      'aria-expanded': isMenuOpen,
                      style: !isAgent
                        ? {
                            borderColor: isFollowing ? accent.stroke : undefined,
                            boxShadow: isFollowing ? `0 0 0 2px ${accent.stroke}` : undefined,
                          }
                        : isFollowing
                          ? { boxShadow: `0 0 0 2px ${accent.stroke}` }
                          : undefined,
                      onClick: () => setOpenPeerId((cur) => (cur === peer.id ? null : peer.id)),
                    }}
                  >
                    {isAgent ? <BotGlyph size={14} /> : initials}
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
                          style={!isAgent ? { borderColor: accent.stroke, color: accent.stroke } : undefined}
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
          {props.sessionClient ? (
            <>
              <StageToolSep root={{ 'aria-hidden': true }} />
              <StageModeBtn
                active={codeModal.open}
                root={{
                  'data-testid': 'stage-code-btn',
                  title: 'Inspect compiled React TSX, SwiftUI, Jetpack Compose, and Design Tokens',
                  onClick: () => runCompile(codeModal.target, codeModal.packageName),
                }}
              >
                Code
              </StageModeBtn>
            </>
          ) : null}
        </StageToolbarPill>

        {codeModal.open ? (
          <PcCodeModal
            entry={codeModal.entry}
            target={codeModal.target}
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

        {collaborators.map((peer) => {
          const scopeLabel =
            peer.focus?.activePcPath ||
            peer.activity?.targetScope ||
            peer.focus?.selectedLayerName ||
            peer.focus?.activeStateLabel ||
            null;
          const statusText = peer.activity?.label || peer.activity?.status || null;
          const isFollowing = followingPeerId === peer.id;
          const isAgent = peer.kind === 'agent';
          const accent = peerAccentColor(peer.id);
          return (
            <button
              key={peer.id}
              type="button"
              className={`dw-presence-chip dw-presence-chip--${peer.kind}${isFollowing ? ' dw-presence-chip--following' : ''}`}
              style={isFollowing ? { borderColor: accent.stroke } : undefined}
              aria-pressed={isFollowing}
              data-testid={`presence-chip-${peer.id}`}
              title={
                isFollowing
                  ? `Following ${peer.name} (click to unfollow)`
                  : `Click to follow ${peer.name} across files, selections, and edits`
              }
              onClick={() => send({ type: 'session/followPeerToggled', peerId: peer.id })}
            >
              {isAgent ? (
                <span className="dw-presence-bot-ico" style={{ color: accent.stroke }}>
                  <BotGlyph size={12} />
                </span>
              ) : (
                <span
                  className="dw-presence-dot"
                  style={{ background: accent.stroke }}
                />
              )}
              <span className="dw-presence-name">{peer.name}</span>
              {statusText ? <span className="dw-presence-meta">{statusText}</span> : null}
              {scopeLabel ? <span className="dw-presence-scope">{scopeLabel}</span> : null}
              <span
                className="dw-presence-follow"
                style={isFollowing ? { background: accent.chipBg, color: accent.chipInk } : undefined}
              >
                {isFollowing ? 'Following' : 'Follow'}
              </span>
            </button>
          );
        })}
      </div>

      {followedPeer ? (
        <div
          className="dw-follow-banner"
          role="status"
          data-testid="follow-mode-banner"
          style={{ borderColor: peerAccentColor(followedPeer.id).stroke }}
        >
          <span
            className="dw-follow-banner-ico"
            style={{ color: peerAccentColor(followedPeer.id).stroke }}
          >
            {followedPeer.kind === 'agent' ? (
              <BotGlyph size={13} />
            ) : (
              <span
                className="dw-presence-dot"
                style={{ background: peerAccentColor(followedPeer.id).stroke }}
              />
            )}
          </span>
          <span className="dw-follow-banner-text">
            Following <strong>{followedPeer.name}</strong>
            {followedPeer.focus?.activePcPath ? (
              <span className="dw-presence-scope" style={{ marginLeft: 6 }}>
                {followedPeer.focus.activePcPath}
              </span>
            ) : null}
          </span>
          <button
            type="button"
            className="dw-follow-banner-stop"
            data-testid="follow-mode-stop-btn"
            onClick={() => send({ type: 'session/followPeerToggled', peerId: null })}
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

export function SessionOverlays(props: {
  sessionClient: DotworkSessionClient | null;
  engineRegistry?: RenderEngineRegistry;
  onRecordRecentEdit: (entry: Omit<StudioRecentEdit, 'at'>) => void;
  onPcRefactor?: (
    op: Record<string, unknown>,
    options?: { dryRun?: boolean },
  ) => Promise<PcRefactorResult | null>;
}) {
  const send = useSend();
  const previewMode = useDotwork((s) => s.workspace.previewMode);
  const rightPanelOpen = useDotwork((s) => s.workspace.rightPanelOpen);
  const rightPanelWidth = useDotwork((s) => s.workspace.rightPanelWidth);
  const collaborators = useDotwork((s) => s.session.collaborators);
  const followingPeerId = useDotwork((s) => s.session.followingPeerId);
  const staging = useDotwork((s) => s.session.staging);
  const synthesisProgress = useDotwork((s) => s.session.synthesisProgress);
  const refactorSuggestions = useDotwork((s) => s.session.refactorSuggestions);
  const { sessionClient, onRecordRecentEdit } = props;

  const followedPeer = followingPeerId
    ? collaborators.find((p) => p.id === followingPeerId) ?? null
    : null;

  return (
    <>
      {!previewMode && followedPeer ? (
        <div
          className="dw-follow-viewport-ring"
          style={{ boxShadow: `inset 0 0 0 2px ${peerAccentColor(followedPeer.id).stroke}` }}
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

    </>
  );
}
