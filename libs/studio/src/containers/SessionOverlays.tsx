import { PresenceAvatar, PresenceCluster } from '@dotwork/ui';
import { useDotwork, useSend } from '../app/hooks.ts';
import type { DotworkSessionClient } from '../session/client.ts';
import { peerAccentColor } from '../session/peerSelection.ts';
import type { StudioRecentEdit } from '../session/types.ts';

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
  onRecordRecentEdit: (entry: Omit<StudioRecentEdit, 'at'>) => void;
}) {
  const send = useSend();
  const collaborators = useDotwork((s) => s.session.collaborators);
  const followingPeerId = useDotwork((s) => s.session.followingPeerId);
  const staging = useDotwork((s) => s.session.staging);
  const { sessionClient, onRecordRecentEdit } = props;

  return (
    <>
      <div className="dw-presence-bar" role="status" aria-live="polite" data-testid="presence-bar">
        <PresenceCluster root={{ 'data-testid': 'presence-cluster' }}>
          <PresenceAvatar
            self
            root={{
              'data-testid': 'presence-avatar-self',
              title: 'You (Designer) · Online in this room',
              'aria-label': 'You (Designer) online',
            }}
          >
            You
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
