import type { ReactNode } from 'react';
import { Panel } from '../studio-ui.dotproj/pc/primitives.pc.tsx';

export type FloatingPanelProps = {
  side: 'left' | 'right';
  children: ReactNode;
  ariaLabel: string;
};

/** Shared floating sidebar shell backed by the unified `Panel` primitive (Rule U2). */
export function FloatingPanel({ side, children, ariaLabel }: FloatingPanelProps) {
  return (
    <Panel
      placement={side}
      className="dw-floating-panel"
      root={{
        'aria-label': ariaLabel,
        'data-floating-panel': side,
      }}
    >
      {children}
    </Panel>
  );
}
