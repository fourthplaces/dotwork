import { useState } from 'react';
import { Modal } from '../../primitives/Modal.tsx';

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
            background: 'rgba(255,255,255,0.05)',
            border: '1px solid var(--dw-border)',
            color: 'var(--dw-ink)',
            fontSize: 13,
          }}
        />
        <div style={{ display: 'flex', justifyContent: 'flex-end', gap: 8 }}>
          <button type="button" className="dw-pill-btn" onClick={props.onClose}>
            Cancel
          </button>
          <button
            type="button"
            className="dw-pill-btn dw-pill-btn--primary"
            disabled={!title.trim()}
            onClick={() => {
              if (title.trim()) props.onSubmit(title.trim());
            }}
          >
            Create
          </button>
        </div>
      </div>
    </Modal>
  );
}
