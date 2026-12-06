import type { ReactNode } from 'react';
import {
  ModalBackdrop,
  ModalCard,
  PillButton,
} from '../studio-ui.dotproj/pc/modals.pc.tsx';

export function Modal(props: { title: string; onClose: () => void; children: ReactNode }) {
  return (
    <ModalBackdrop
      root={{
        role: 'dialog',
        'aria-modal': true,
        'aria-label': props.title,
        onClick: props.onClose,
      }}
    >
      <ModalCard
        root={{ onClick: (e) => e.stopPropagation() }}
        title={props.title}
        closeAction={
          <PillButton root={{ onClick: props.onClose }}>
            Close
          </PillButton>
        }
      >
        {props.children}
      </ModalCard>
    </ModalBackdrop>
  );
}
