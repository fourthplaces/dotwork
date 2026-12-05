import type React from 'react';
import type { BaseStatusToastProps } from './StatusToast.pc.tsx';

export type StatusToastControllerProps = {
  kind: 'error' | 'info';
  text: string;
  onDismiss: () => void;
};

/**
 * Inversion-of-control Paperclip React controller HOC (`Base => StatusToast`).
 * Binds ARIA `role` and `dismissBtn.onClick` onto the `.pc`-authored view.
 */
export function StatusToast(
  Base: React.ForwardRefExoticComponent<BaseStatusToastProps & React.RefAttributes<HTMLElement>>,
) {
  return function StatusToastController(props: StatusToastControllerProps) {
    return (
      <Base
        kind={props.kind}
        text={props.text}
        className={`dw-toast${props.kind === 'error' ? ' dw-toast--error' : ''}`}
        root={{ role: props.kind === 'error' ? 'alert' : 'status' }}
        dismissBtn={{ className: 'dw-pill-btn', onClick: props.onDismiss }}
      />
    );
  };
}
