import type { ReactNode } from 'react';
import { FloatingPanelCard } from '../studio-ui.dotproj/pc/stage-chrome.pc.tsx';

export type FloatingPanelProps = {
  side: 'left' | 'right';
  children: ReactNode;
  ariaLabel: string;
};

/** Shared floating translucent card used by BOTH Left & Right sidebars (Rule U2). */
export function FloatingPanel({ side, children, ariaLabel }: FloatingPanelProps) {
  return (
    <FloatingPanelCard
      side={side}
      className="dw-floating-panel"
      root={{
        'aria-label': ariaLabel,
        'data-floating-panel': side,
      }}
    >
      {children}
    </FloatingPanelCard>
  );
}
