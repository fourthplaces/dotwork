import { useState } from 'react';
import type { InspectorControlValue, InspectorSection } from '@dotwork/stage-protocol';
import { IconChevron } from '../../primitives/Icons.tsx';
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
    <section
      className={`dw-insp-section dw-collapsible-section${open ? ' dw-collapsible-section--open' : ''}`}
      data-testid="transition-section"
    >
      <button
        type="button"
        className="dw-collapsible-head"
        aria-expanded={open}
        data-testid="toggle-transition-section"
        onClick={() => setOpen((v) => !v)}
      >
        <span className="dw-collapsible-head-left">
          <span className="dw-collapsible-chevron">
            <IconChevron open={open} />
          </span>
          <span className="dw-insp-section-title">{props.title || 'Transition'}</span>
        </span>
        {props.summary ? (
          <span
            className={`dw-collapsible-summary${isInherited ? ' dw-collapsible-summary--inherited' : ''}`}
          >
            {props.summary}
          </span>
        ) : null}
      </button>

      {open ? (
        <div
          className={`dw-collapsible-body${props.sections.length === 1 ? ' dw-popover-transition-single' : ''}`}
          data-testid="transition-section-content"
        >
          <InspectorView sections={props.sections} onChange={props.onChange} />
        </div>
      ) : null}
    </section>
  );
}
