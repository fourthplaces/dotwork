import { useReducer } from 'react';
import type { InspectorControlValue, InspectorSection } from '@dotwork/stage-protocol';
import { IconChevron } from '../../primitives/Icons.tsx';
import { StudioSlider } from '../../primitives/StudioSlider.tsx';
import { KitButton } from '../../studio-ui.dotproj/pc/kit-atoms.pc.tsx';
import { BadgePill, SidebarSectionPanel } from '../../studio-ui.dotproj/pc/primitives.pc.tsx';
import { InspectorView } from './InspectorView.tsx';

export type PlaybackDriverItem = {
  id: string;
  label: string;
  value: number;
};

export type PlaybackCueItem = {
  id: string;
  label: string;
};

export type TriggersPlaybackSectionProps = {
  stateSections: InspectorSection[];
  drivers: PlaybackDriverItem[];
  cues: PlaybackCueItem[];
  crossingFlash?: boolean;
  flashedCueId?: string | null;
  defaultOpen?: boolean;
  onInspectorChange: (
    targetId: string | null,
    controlId: string,
    value: InspectorControlValue,
    coalesceKey?: string,
  ) => void;
  onDriverChange: (driverId: string, value: number) => void;
  onFireCue: (cueId: string) => void;
};

function toggleReducer(open: boolean): boolean {
  return !open;
}

/**
 * Unified collapsible Triggers & Playback section for dynamic/interactive engines.
 * Built on `SidebarSectionPanel` so it shares the exact visual hierarchy of every other Right Panel section.
 */
export function TriggersPlaybackSection(props: TriggersPlaybackSectionProps) {
  const [open, toggleOpen] = useReducer(toggleReducer, props.defaultOpen ?? true);

  const totalCount =
    props.stateSections.reduce((sum, s) => sum + s.controls.length, 0) +
    props.drivers.length +
    props.cues.length;

  if (totalCount === 0) return null;

  return (
    <SidebarSectionPanel
      collapsed={!open}
      root={{ 'data-testid': 'design-triggers-section' }}
      toggleBtn={{
        'aria-expanded': open,
        'data-testid': 'toggle-triggers-section',
        onClick: toggleOpen,
      }}
      chevron={<IconChevron open={open} />}
      title="Triggers & Playback"
      count={<BadgePill>{totalCount}</BadgePill>}
      body={{ style: { gap: '8px', padding: '4px 10px 10px' } }}
    >
      {open ? (
        <>
          {props.stateSections.length > 0 ? (
            <InspectorView
              sections={props.stateSections}
              onChange={props.onInspectorChange}
            />
          ) : null}
          {props.drivers.length > 0 || props.cues.length > 0 ? (
            <div className="dw-insp-controls">
              {props.drivers.map((driver) => {
                const pct = Math.round(Math.max(0, Math.min(1, driver.value)) * 100);
                return (
                  <div key={driver.id} className="dw-insp-row dw-insp-row--stack">
                    <div className="dw-insp-label-row">
                      <span className="dw-insp-label-wrap">
                        <span className="dw-insp-label">{driver.label}</span>
                        {props.crossingFlash ? (
                          <span className="dw-playtest-cross-dot" title="Driver threshold crossed" />
                        ) : null}
                      </span>
                      <span className="dw-insp-val">{pct}%</span>
                    </div>
                    <StudioSlider
                      min={0}
                      max={1}
                      step={0.01}
                      value={driver.value}
                      ariaLabel={driver.label}
                      testId={`design-driver-${driver.id}`}
                      onChange={(next) => props.onDriverChange(driver.id, next)}
                    />
                  </div>
                );
              })}

              {props.cues.length > 0 ? (
                <div className="dw-wb-btn-row">
                  {props.cues.map((cue) => {
                    const flashed = props.flashedCueId === cue.id;
                    return (
                      <KitButton
                        key={cue.id}
                        tone={flashed ? 'accent' : 'subtle'}
                        size="xs"
                        root={{
                          'data-testid': `design-cue-${cue.id}`,
                          onClick: () => props.onFireCue(cue.id),
                        }}
                      >
                        {cue.label}
                      </KitButton>
                    );
                  })}
                </div>
              ) : null}
            </div>
          ) : null}
        </>
      ) : null}
    </SidebarSectionPanel>
  );
}
