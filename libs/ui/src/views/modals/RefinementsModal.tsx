import { useState } from 'react';
import { Modal } from '../../primitives/Modal.tsx';
import { PillButton } from '../../studio-ui.dotproj/pc/modals.pc.tsx';

export type RefinementItem = {
  id: string;
  title: string;
  projectTitle?: string;
  entityId?: string | null;
  userRequest?: string;
  whyBlocked?: string;
  status: 'open' | 'resolved' | 'dismissed';
};

export function RefinementsModal(props: {
  activeProjectTitle: string | null;
  selectedEntityName: string | null;
  items: RefinementItem[];
  onFlagNew: (title: string, details: string) => void;
  onChangeStatus: (id: string, status: 'open' | 'resolved' | 'dismissed') => void;
  onClose: () => void;
}) {
  const [title, setTitle] = useState('');
  const [details, setDetails] = useState('');
  const [showClosed, setShowClosed] = useState(false);

  const visible = props.items.filter((i) => showClosed || i.status === 'open');
  const openCount = props.items.filter((i) => i.status === 'open').length;

  const submit = () => {
    const cleanTitle = title.trim();
    if (!cleanTitle) return;
    props.onFlagNew(cleanTitle, details.trim() || cleanTitle);
    setTitle('');
    setDetails('');
  };

  return (
    <Modal title={`Engine & Editor Refinements (${openCount} open)`} onClose={props.onClose}>
      <div style={{ fontSize: 12, color: 'var(--dw-muted)', marginTop: 8, lineHeight: 1.45 }}>
        Log engine gaps or editor interaction tweaks here (saved to local{' '}
        <code>data/escalations.json</code> for training the system).
      </div>

      <div style={{ marginTop: 12, display: 'flex', flexDirection: 'column', gap: 8 }}>
        <input
          type="text"
          value={title}
          placeholder={
            props.selectedEntityName
              ? `Refinement for ${props.selectedEntityName}…`
              : 'Short title (e.g. Particle repulsion around curve)…'
          }
          onChange={(e) => setTitle(e.target.value)}
          style={{
            padding: '8px 10px',
            borderRadius: 8,
            background: 'rgba(255,255,255,0.05)',
            border: '1px solid var(--dw-border)',
            color: 'var(--dw-ink)',
            fontSize: 12.5,
          }}
        />
        <textarea
          value={details}
          placeholder="What felt off, or what engine/editor primitive would make this easy?"
          onChange={(e) => setDetails(e.target.value)}
          style={{
            minHeight: 58,
            resize: 'vertical',
            padding: '8px 10px',
            borderRadius: 8,
            background: 'rgba(255,255,255,0.04)',
            border: '1px solid var(--dw-border)',
            color: 'var(--dw-ink)',
            fontFamily: 'inherit',
            fontSize: 12,
          }}
        />
        <div style={{ display: 'flex', justifyContent: 'space-between', alignItems: 'center' }}>
          <label style={{ fontSize: 11.5, color: 'var(--dw-muted)', display: 'flex', gap: 6, alignItems: 'center' }}>
            <input type="checkbox" checked={showClosed} onChange={(e) => setShowClosed(e.target.checked)} />
            Show resolved/dismissed ({props.items.length - openCount})
          </label>
          <PillButton
            tone="primary"
            disabled={!title.trim()}
            root={{ disabled: !title.trim(), onClick: submit }}
          >
            Log Refinement
          </PillButton>
        </div>
      </div>

      <div style={{ marginTop: 14, display: 'flex', flexDirection: 'column', gap: 8 }}>
        {visible.length === 0 ? (
          <div style={{ fontSize: 12, color: 'var(--dw-faint)', padding: '12px 0' }}>
            No open refinements queued yet.
          </div>
        ) : (
          visible.map((item) => (
            <div
              key={item.id}
              data-refinement-id={item.id}
              style={{
                padding: '10px 12px',
                borderRadius: 10,
                background: 'rgba(255,255,255,0.03)',
                border: '1px solid var(--dw-border)',
                display: 'flex',
                flexDirection: 'column',
                gap: 6,
                opacity: item.status === 'open' ? 1 : 0.55,
              }}
            >
              <div style={{ display: 'flex', justifyContent: 'space-between', gap: 8, alignItems: 'center' }}>
                <strong style={{ fontSize: 12.5, fontWeight: 500 }}>{item.title}</strong>
                <span style={{ fontSize: 10.5, color: 'var(--dw-faint)', textTransform: 'uppercase' }}>
                  {item.status}
                </span>
              </div>
              {item.userRequest ? (
                <div style={{ fontSize: 12, color: 'var(--dw-prose)', lineHeight: 1.45 }}>
                  {item.userRequest}
                </div>
              ) : null}
              {item.whyBlocked && item.whyBlocked !== item.userRequest ? (
                <div style={{ fontSize: 11.5, color: 'var(--dw-muted)', lineHeight: 1.4 }}>
                  {item.whyBlocked}
                </div>
              ) : null}
              <div style={{ display: 'flex', justifyContent: 'space-between', alignItems: 'center', marginTop: 2 }}>
                <span style={{ fontSize: 11, color: 'var(--dw-faint)' }}>
                  {item.projectTitle || 'Studio'}
                  {item.entityId ? ` · ${item.entityId}` : ''}
                </span>
                <div style={{ display: 'flex', gap: 6 }}>
                  {item.status === 'open' ? (
                    <>
                      <button
                        type="button"
                        className="dw-pill-btn"
                        onClick={() => props.onChangeStatus(item.id, 'resolved')}
                      >
                        Resolve
                      </button>
                      <button
                        type="button"
                        className="dw-pill-btn"
                        onClick={() => props.onChangeStatus(item.id, 'dismissed')}
                      >
                        Dismiss
                      </button>
                    </>
                  ) : (
                    <button
                      type="button"
                      className="dw-pill-btn"
                      onClick={() => props.onChangeStatus(item.id, 'open')}
                    >
                      Reopen
                    </button>
                  )}
                </div>
              </div>
            </div>
          ))
        )}
      </div>
    </Modal>
  );
}
