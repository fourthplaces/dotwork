import { useState } from 'react';
import type { InspectorControlValue, InspectorSection } from '@dotwork/stage-protocol';
import { IconChevron } from '../../primitives/Icons.tsx';
import { SidebarSectionPanel } from '../../studio-ui.dotproj/pc/primitives.pc.tsx';
import { InspectorView } from './InspectorView.tsx';

export type TransitionSectionProps = {
  title?: string;
  summary?: string | null;
  sections: InspectorSection[];
  defaultOpen?: boolean;
  onChange: (
    targetId: string | null,
    controlId: string,
    value: InspectorControlValue,
    coalesceKey?: string,
  ) => void;
};

export function TransitionSection(props: TransitionSectionProps) {
  const [open, setOpen] = useState(Boolean(props.defaultOpen));

  if (props.sections.length === 0) return null;

  const isInherited = Boolean(props.summary && props.summary.startsWith('Inherit'));

  return (
    <SidebarSectionPanel
      collapsed={!open}
      inherited={isInherited}
      root={{ 'data-testid': 'transition-section' }}
      toggleBtn={{
        'aria-expanded': open,
        'data-testid': 'toggle-transition-section',
        onClick: () => setOpen((v) => !v),
      }}
      chevron={<IconChevron open={open} />}
      title={props.title || 'Transition'}
      summary={props.summary ?? null}
    >
      {open ? (
        <div
          className={props.sections.length === 1 ? 'dw-popover-transition-single' : undefined}
          data-testid="transition-section-content"
        >
          <InspectorView sections={props.sections} onChange={props.onChange} />
        </div>
      ) : null}
    </SidebarSectionPanel>
  );
}
