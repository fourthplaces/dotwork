import type { ReactNode } from 'react';
import { IconCircleBtn } from '../studio-ui.dotproj/pc/modals.pc.tsx';

export type IconButtonProps = {
  title: string;
  active?: boolean;
  variant?: 'default' | 'ivory';
  size?: 'md' | 'sm';
  disabled?: boolean;
  onClick: () => void;
  children: ReactNode;
};

export function IconButton({
  title,
  active,
  variant = 'default',
  size = 'md',
  disabled,
  onClick,
  children,
}: IconButtonProps) {
  return (
    <IconCircleBtn
      tone={variant === 'ivory' ? 'ivory' : 'subtle'}
      size={size}
      active={Boolean(active)}
      disabled={Boolean(disabled)}
      root={{
        title,
        'aria-label': title,
        disabled,
        onClick,
      }}
    >
      {children}
    </IconCircleBtn>
  );
}
