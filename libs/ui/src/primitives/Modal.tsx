import type { ReactNode } from 'react';
import { KitIconButton, KitText } from '../studio-ui.dotproj/pc/kit-atoms.pc.tsx';
import { KitModal } from '../studio-ui.dotproj/pc/kit-chrome.pc.tsx';
import { IconClose } from '../studio-ui.dotproj/pc/kit-icons.pc.tsx';
import { ModalBackdrop } from '../studio-ui.dotproj/pc/modals.pc.tsx';

export function Modal(props: {
  title: string;
  onClose: () => void;
  wide?: boolean;
  footerLeft?: ReactNode;
  footerRight?: ReactNode;
  children: ReactNode;
}) {
  const hasFooter = Boolean(props.footerLeft || props.footerRight);
  return (
    <ModalBackdrop
      root={{
        role: 'dialog',
        'aria-modal': true,
        'aria-label': props.title,
        onClick: props.onClose,
      }}
    >
      <KitModal
        size={props.wide ? 'lg' : 'sm'}
        noFooter={!hasFooter}
        root={{
          onClick: (e) => e.stopPropagation(),
        }}
        title={
          <KitText role="body" tone="primary" weight="semibold">
            {props.title}
          </KitText>
        }
        close={
          <KitIconButton
            size="xs"
            tone="ghost"
            root={{
              'aria-label': 'Close',
              title: 'Close',
              onClick: props.onClose,
            }}
          >
            <IconClose size="xs" />
          </KitIconButton>
        }
        footerLeft={props.footerLeft ?? null}
        footerRight={props.footerRight ?? null}
      >
        {props.children}
      </KitModal>
    </ModalBackdrop>
  );
}
