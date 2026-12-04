import type { ReactNode } from 'react';

export type FloatingPanelProps = {
  side: 'left' | 'right';
  children: ReactNode;
  ariaLabel: string;
};

/** Shared floating translucent card used by BOTH Left & Right sidebars (Rule U2). */
export function FloatingPanel({ side, children, ariaLabel }: FloatingPanelProps) {
  return (
    <aside
      className={`dw-floating-panel dw-floating-panel--${side}`}
      aria-label={ariaLabel}
    >
      {children}
    </aside>
  );
}
