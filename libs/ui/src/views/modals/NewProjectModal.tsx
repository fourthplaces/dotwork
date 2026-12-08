import { useState } from 'react';
import { Modal } from '../../primitives/Modal.tsx';
import { PillButton } from '../../studio-ui.dotproj/pc/modals.pc.tsx';

export function NewProjectModal(props: {
  onSubmit: (title: string) => void;
  onClose: () => void;
}) {
  const [title, setTitle] = useState('');
  return (
    <Modal title="New Study" onClose={props.onClose}>
      <div style={{ marginTop: 12, display: 'flex', flexDirection: 'column', gap: 10 }}>
        <input
          type="text"
          value={title}
          placeholder="Study title…"
          onChange={(e) => setTitle(e.target.value)}
          style={{
            padding: '9px 11px',
            borderRadius: 8,
            background: 'var(--dw-surfaceHover, rgba(255,255,255,0.05))',
            border: '1px solid var(--dw-border, #24242c)',
            color: 'var(--dw-ink, #f3f2ed)',
            fontSize: 13,
          }}
        />
        <div style={{ display: 'flex', justifyContent: 'flex-end', gap: 8 }}>
          <PillButton root={{ onClick: props.onClose }}>
            Cancel
          </PillButton>
          <PillButton
            tone="primary"
            disabled={!title.trim()}
            root={{
              disabled: !title.trim(),
              onClick: () => {
                if (title.trim()) props.onSubmit(title.trim());
              },
            }}
          >
            Create
          </PillButton>
        </div>
      </div>
    </Modal>
  );
}
