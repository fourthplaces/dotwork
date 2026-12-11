import { useState } from 'react';
import { Modal } from '../../primitives/Modal.tsx';
import { KitButton } from '../../studio-ui.dotproj/pc/kit-atoms.pc.tsx';

export function NewProjectModal(props: {
  onSubmit: (title: string) => void;
  onClose: () => void;
}) {
  const [title, setTitle] = useState('');
  const trimmed = title.trim();

  const submit = () => {
    if (trimmed) props.onSubmit(trimmed);
  };

  return (
    <Modal
      title="New Study"
      onClose={props.onClose}
      footerRight={
        <>
          <KitButton tone="ghost" size="sm" root={{ onClick: props.onClose }}>
            Cancel
          </KitButton>
          <KitButton
            tone="solid"
            size="sm"
            root={{
              disabled: !trimmed,
              style: !trimmed ? { opacity: 0.4, cursor: 'default' } : undefined,
              onClick: submit,
            }}
          >
            Create
          </KitButton>
        </>
      }
    >
      <form
        onSubmit={(e) => {
          e.preventDefault();
          submit();
        }}
        style={{ display: 'flex', flexDirection: 'column', gap: 10 }}
      >
        <input
          type="text"
          autoFocus
          value={title}
          placeholder="Study title…"
          onChange={(e) => setTitle(e.target.value)}
          style={{
            height: 32,
            padding: '0 10px',
            borderRadius: 7,
            background: 'var(--dw-bgWell, rgba(255,255,255,0.045))',
            border: '1px solid var(--dw-border, rgba(255,255,255,0.1))',
            color: 'var(--dw-inkPrimary, var(--dw-ink))',
            fontSize: 'var(--dw-textCaption, 13px)',
            outline: 'none',
          }}
        />
      </form>
    </Modal>
  );
}
