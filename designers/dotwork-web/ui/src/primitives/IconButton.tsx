import type { ReactNode } from 'react';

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
  const cls = [
    'dw-ico-btn',
    size === 'sm' ? 'dw-ico-btn--sm' : '',
    active ? 'dw-ico-btn--active' : '',
    variant === 'ivory' ? 'dw-ico-btn--ivory' : '',
  ]
    .filter(Boolean)
    .join(' ');
  return (
    <button
      type="button"
      className={cls}
      title={title}
      aria-label={title}
      disabled={disabled}
      onClick={onClick}
    >
      {children}
    </button>
  );
}
