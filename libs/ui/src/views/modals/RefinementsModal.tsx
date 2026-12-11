import { useState } from 'react';
import { Modal } from '../../primitives/Modal.tsx';
import {
  KitBadge,
  KitButton,
  KitCheckbox,
  KitText,
} from '../../studio-ui.dotproj/pc/kit-atoms.pc.tsx';
import { IconCheck } from '../../studio-ui.dotproj/pc/kit-icons.pc.tsx';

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
      <KitText role="caption" tone="muted" root={{ style: { lineHeight: 1.45 } }}>
        Log engine gaps or editor interaction tweaks (saved to local{' '}
        <code style={{ fontFamily: 'var(--dw-fontMono)' }}>data/escalations.json</code>).
      </KitText>

      <div style={{ display: 'flex', flexDirection: 'column', gap: 8 }}>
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
            height: 32,
            padding: '0 10px',
            borderRadius: 7,
            background: 'var(--dw-bgWell, rgba(255,255,255,0.045))',
            border: '1px solid var(--dw-border)',
            color: 'var(--dw-inkPrimary, var(--dw-ink))',
            fontSize: 'var(--dw-textCaption, 13px)',
            outline: 'none',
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
            borderRadius: 7,
            background: 'var(--dw-bgWell, rgba(255,255,255,0.045))',
            border: '1px solid var(--dw-border)',
            color: 'var(--dw-inkPrimary, var(--dw-ink))',
            fontFamily: 'inherit',
            fontSize: 'var(--dw-textCaption, 13px)',
            outline: 'none',
          }}
        />
        <div style={{ display: 'flex', justifyContent: 'space-between', alignItems: 'center' }}>
          <button
            type="button"
            role="checkbox"
            aria-checked={showClosed}
            onClick={() => setShowClosed((v) => !v)}
            style={{
              display: 'inline-flex',
              alignItems: 'center',
              gap: 6,
              padding: 0,
              border: 'none',
              background: 'transparent',
              color: 'var(--dw-inkMuted, var(--dw-muted))',
              fontSize: 'var(--dw-textSmall, 12px)',
              cursor: 'pointer',
            }}
          >
            <KitCheckbox
              state={showClosed ? 'checked' : 'unchecked'}
              mark={showClosed ? <IconCheck size="xs" /> : null}
            />
            <span>Show resolved/dismissed ({props.items.length - openCount})</span>
          </button>
          <KitButton
            tone="solid"
            size="sm"
            root={{
              disabled: !title.trim(),
              style: !title.trim() ? { opacity: 0.4, cursor: 'default' } : undefined,
              onClick: submit,
            }}
          >
            Log Refinement
          </KitButton>
        </div>
      </div>

      <div style={{ display: 'flex', flexDirection: 'column', gap: 8 }}>
        {visible.length === 0 ? (
          <KitText role="caption" tone="faint" root={{ style: { padding: '8px 0' } }}>
            No open refinements queued yet.
          </KitText>
        ) : (
          visible.map((item) => (
            <div
              key={item.id}
              data-refinement-id={item.id}
              style={{
                padding: '10px 12px',
                borderRadius: 8,
                background: 'var(--dw-bgPanelSubtle, rgba(255,255,255,0.03))',
                border: '1px solid var(--dw-borderHairline, var(--dw-border))',
                display: 'flex',
                flexDirection: 'column',
                gap: 6,
                opacity: item.status === 'open' ? 1 : 0.55,
              }}
            >
              <div style={{ display: 'flex', justifyContent: 'space-between', gap: 8, alignItems: 'center' }}>
                <KitText role="body" tone="primary" weight="medium">
                  {item.title}
                </KitText>
                <KitBadge tone={item.status === 'open' ? 'accent' : 'neutral'}>
                  {item.status}
                </KitBadge>
              </div>
              {item.userRequest ? (
                <KitText role="caption" tone="secondary" root={{ style: { lineHeight: 1.45 } }}>
                  {item.userRequest}
                </KitText>
              ) : null}
              {item.whyBlocked && item.whyBlocked !== item.userRequest ? (
                <KitText role="small" tone="muted" root={{ style: { lineHeight: 1.4 } }}>
                  {item.whyBlocked}
                </KitText>
              ) : null}
              <div style={{ display: 'flex', justifyContent: 'space-between', alignItems: 'center', marginTop: 2 }}>
                <KitText role="small" tone="faint">
                  {item.projectTitle || 'Studio'}
                  {item.entityId ? ` · ${item.entityId}` : ''}
                </KitText>
                <div style={{ display: 'flex', gap: 4 }}>
                  {item.status === 'open' ? (
                    <>
                      <KitButton
                        tone="subtle"
                        size="sm"
                        root={{ onClick: () => props.onChangeStatus(item.id, 'resolved') }}
                      >
                        Resolve
                      </KitButton>
                      <KitButton
                        tone="ghost"
                        size="sm"
                        root={{ onClick: () => props.onChangeStatus(item.id, 'dismissed') }}
                      >
                        Dismiss
                      </KitButton>
                    </>
                  ) : (
                    <KitButton
                      tone="subtle"
                      size="sm"
                      root={{ onClick: () => props.onChangeStatus(item.id, 'open') }}
                    >
                      Reopen
                    </KitButton>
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
