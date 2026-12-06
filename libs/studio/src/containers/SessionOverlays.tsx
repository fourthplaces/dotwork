import { useState } from 'react';
import type { EngineModeSpec, RenderEngineRegistry } from '@dotwork/stage-protocol';
import {
  DiagnosticRow,
  DiagnosticsBadge,
  DiagnosticsPopover,
  GlobalModePill,
  PresenceAvatar,
  PresenceCluster,
  StageModeBtn,
  StageModeSegmented,
} from '@dotwork/ui';
import { useDotwork, useSend } from '../app/hooks.ts';
import { selectActiveProject } from '../app/selectors.ts';
import type { DotworkSessionClient } from '../session/client.ts';
import { peerAccentColor } from '../session/peerSelection.ts';
import type { StudioRecentEdit } from '../session/types.ts';

const DEFAULT_STAGE_MODES: readonly EngineModeSpec[] = [
  { id: 'design', label: 'Design', pointer: 'studio', clock: 'paused' },
  { id: 'preview', label: 'Preview', pointer: 'content', clock: 'running' },
];

function peerInitials(name: string, kind: string): string {
  const clean = name.trim();
  if (!clean) return kind === 'agent' ? 'AI' : 'ME';
  const words = clean.split(/[\s:_-]+/).filter(Boolean);
  if (words.length >= 2) {
    return `${words[0][0] ?? ''}${words[1][0] ?? ''}`.toUpperCase();
  }
  return clean.slice(0, 2).toUpperCase();
}

export function SessionOverlays(props: {
  sessionClient: DotworkSessionClient | null;
  engineRegistry?: RenderEngineRegistry;
  onRecordRecentEdit: (entry: Omit<StudioRecentEdit, 'at'>) => void;
}) {
  const send = useSend();
  const project = useDotwork(selectActiveProject);
  const previewMode = useDotwork((s) => s.workspace.previewMode);
  const collaborators = useDotwork((s) => s.session.collaborators);
  const followingPeerId = useDotwork((s) => s.session.followingPeerId);
  const staging = useDotwork((s) => s.session.staging);
  const pcDiagnostics = useDotwork((s) => s.stage.pcDiagnostics);
  const docVariants = useDotwork((s) => s.stage.pcInterface?.docVariants ?? []);
  const activeDocVariants = useDotwork((s) => s.stage.activeDocVariants);
  const [diagOpen, setDiagOpen] = useState(false);
  const { sessionClient, onRecordRecentEdit } = props;

  const activeCaps = project?.targetId
    ? props.engineRegistry?.get(project.targetId)?.capabilities ?? null
    : null;
  const stageModes = activeCaps?.modes?.length ? activeCaps.modes : DEFAULT_STAGE_MODES;

  const errCount = pcDiagnostics.filter((d) => d.severity === 'error').length;
  const warnCount = pcDiagnostics.filter((d) => d.severity === 'warning').length;
  const infoCount = pcDiagnostics.filter((d) => d.severity === 'info').length;
  const badgeLabel =
    errCount > 0
      ? `${errCount} err${warnCount > 0 ? ` · ${warnCount} warn` : ''}`
      : warnCount > 0
        ? `${warnCount} warn${infoCount > 0 ? ` · ${infoCount} hint` : ''}`
        : infoCount > 0
          ? `${infoCount} lint hint${infoCount === 1 ? '' : 's'}`
          : '0 issues';

  return (
    <>
      {!previewMode ? (
      <div className="dw-presence-bar" role="status" aria-live="polite" data-testid="presence-bar">
        {stageModes.length > 1 ? (
          <StageModeSegmented
            root={{
              role: 'group',
              'aria-label': 'Stage mode',
              'data-testid': 'stage-mode-switcher',
            }}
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
          </StageModeSegmented>
        ) : null}

        {docVariants.length > 0 ? (
          <div
            style={{ display: 'inline-flex', alignItems: 'center', gap: 6 }}
            role="group"
            aria-label="Global theme and mode variants"
            data-testid="doc-variants-bar"
          >
            {docVariants.map((dv) => {
              const isActive = activeDocVariants.includes(dv.name);
              const label = dv.name.charAt(0).toUpperCase() + dv.name.slice(1);
              const tip = [
                dv.docText || `Toggle global variant "${dv.name}"`,
                dv.overrideCount > 0 ? `${dv.overrideCount} token override${dv.overrideCount === 1 ? '' : 's'}` : null,
              ]
                .filter(Boolean)
                .join(' · ');
              return (
                <GlobalModePill
                  key={dv.qualifiedName}
                  active={isActive}
                  root={{
                    'data-testid': `doc-variant-pill-${dv.name}`,
                    'aria-pressed': isActive,
                    title: tip,
                    onClick: () => send({ type: 'ui/docVariantToggled', name: dv.name }),
                  }}
                >
                  {label}
                </GlobalModePill>
              );
            })}
          </div>
        ) : null}

        <div style={{ position: 'relative', display: 'inline-flex', alignItems: 'center' }}>
          <DiagnosticsBadge
            clean={errCount === 0 && warnCount === 0}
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
            <div style={{ position: 'absolute', top: 'calc(100% + 8px)', right: 0, zIndex: 40 }}>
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
                {pcDiagnostics.length === 0 ? (
                  <DiagnosticRow info>
                    All Paperclip graphs, tokens, and component slots passed with 0 issues.
                  </DiagnosticRow>
                ) : (
                  pcDiagnostics.slice(0, 30).map((d, idx) => (
                    <DiagnosticRow
                      key={`${d.file}:${d.line}:${d.col}:${d.code}:${idx}`}
                      error={d.severity === 'error'}
                      warning={d.severity === 'warning'}
                      info={d.severity === 'info'}
                      meta={`${d.file}:${d.line} · ${d.code}`}
                      hint={d.hint ?? undefined}
                    >
                      {d.message}
                    </DiagnosticRow>
                  ))
                )}
              </DiagnosticsPopover>
            </div>
          ) : null}
        </div>

        <PresenceCluster root={{ 'data-testid': 'presence-cluster' }}>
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
            const statusText = peer.activity?.label || peer.activity?.status || 'Online';
            const initials = peerInitials(peer.name, peer.kind);
            return (
              <PresenceAvatar
                key={`avatar-${peer.id}`}
                agent={peer.kind === 'agent'}
                following={isFollowing}
                root={{
                  'data-testid': `presence-avatar-${peer.id}`,
                  title: isFollowing
                    ? `Following ${peer.name} · ${statusText} (click to unfollow)`
                    : `${peer.name} · ${statusText} (click to follow)`,
                  'aria-pressed': isFollowing,
                  onClick: () => send({ type: 'session/followPeerToggled', peerId: peer.id }),
                }}
              >
                {initials}
              </PresenceAvatar>
            );
          })}
        </PresenceCluster>

        {collaborators.map((peer) => {
          const scopeLabel =
            peer.activity?.targetScope ||
            peer.focus?.selectedLayerName ||
            peer.focus?.activeStateLabel ||
            null;
          const statusText = peer.activity?.label || peer.activity?.status || null;
          const isFollowing = followingPeerId === peer.id;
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
                  : `Click to follow ${peer.name}'s live selection on canvas`
              }
              onClick={() => send({ type: 'session/followPeerToggled', peerId: peer.id })}
            >
              <span
                className={`dw-presence-dot${peer.kind === 'agent' ? ' dw-presence-dot--pulse' : ''}`}
                style={{ background: accent.stroke }}
              />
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
      ) : null}

      {staging.proposals.length > 0 ? (
        <div className="dw-staging-tray" role="region" aria-label="AI proposed variations">
          <span className="dw-staging-label">AI Variations</span>
          <div className="dw-staging-chips">
            {staging.proposals.map((prop, idx) => {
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
    </>
  );
}
