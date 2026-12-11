import { useReducer } from 'react';
import { StudioSlider } from '../../primitives/StudioSlider.tsx';
import type {
  InspectorControlValue,
  InspectorSection,
  PlaytestStateSnapshot,
  RollMode,
  VariantItem,
} from '@dotwork/stage-protocol';
import {
  KitButton,
  KitCheckbox,
  KitIconButton,
  KitSegmentBar,
  KitSegmentItem,
  KitText,
} from '../../studio-ui.dotproj/pc/kit-atoms.pc.tsx';
import { IconCheck, IconClose } from '../../studio-ui.dotproj/pc/kit-icons.pc.tsx';
import { Panel } from '../../studio-ui.dotproj/pc/primitives.pc.tsx';
import { InspectorView } from './InspectorView.tsx';

export type DesignPopoverProps = {
  kind: 'explore' | 'transition';
  playtest: PlaytestStateSnapshot | null;
  rollMode: RollMode;
  morphAlpha: number;
  transitionSections: InspectorSection[];
  transitionTitle?: string;
  onClose: () => void;
  onChangeRollMode: (mode: RollMode) => void;
  onRoll: () => void;
  onSweep: (count: number, explore: boolean) => void;
  onPreviewCandidate: (candidateId: string | null) => void;
  onApplyCandidate: (candidateId: string, subset?: string[]) => void;
  onPromoteCandidate: (candidateId: string, label?: string) => void;
  onMorphCandidates: (fromId: string, toId: string, t: number) => void;
  onSaveCurrentVariant: (label?: string) => void;
  onInspectorChange: (
    targetId: string | null,
    controlId: string,
    value: InspectorControlValue,
    coalesceKey?: string,
  ) => void;
};

const LETTERS = ['A', 'B', 'C', 'D', 'E', 'F'];

const ROLL_MODE_OPTIONS: Array<{ value: RollMode; label: string; title: string }> = [
  { value: 'sweet_only', label: 'Sweet', title: 'Stay strictly inside curated sweet ranges' },
  { value: 'explore15', label: 'Explore', title: 'Sweet ranges with 15% bounded exploration' },
  { value: 'full_range', label: 'Wild', title: 'Full parameter range' },
];

type PickUiState = {
  pickingId: string | null;
  selectedParams: Record<string, boolean>;
};

type PickUiAction =
  | { type: 'open'; id: string; paramIds: string[] }
  | { type: 'close' }
  | { type: 'selectAll'; paramIds: string[] }
  | { type: 'selectNone' }
  | { type: 'toggleParam'; paramId: string };

function pickUiReducer(state: PickUiState, action: PickUiAction): PickUiState {
  switch (action.type) {
    case 'open': {
      const next: Record<string, boolean> = {};
      for (const id of action.paramIds) next[id] = true;
      return { pickingId: action.id, selectedParams: next };
    }
    case 'close':
      return { pickingId: null, selectedParams: {} };
    case 'selectAll': {
      const next: Record<string, boolean> = {};
      for (const id of action.paramIds) next[id] = true;
      return { ...state, selectedParams: next };
    }
    case 'selectNone':
      return { ...state, selectedParams: {} };
    case 'toggleParam':
      return {
        ...state,
        selectedParams: {
          ...state.selectedParams,
          [action.paramId]: !state.selectedParams[action.paramId],
        },
      };
  }
}

export function DesignPopover(props: DesignPopoverProps) {
  const { kind, playtest, rollMode, morphAlpha } = props;
  const [pickUi, dispatchPick] = useReducer(pickUiReducer, {
    pickingId: null,
    selectedParams: {},
  });

  const ephemeralVariants: VariantItem[] = (playtest?.variants ?? []).filter(
    (v) => v.lifecycle === 'ephemeral',
  );
  // Purely derived — stale pickingId automatically becomes null without any useEffect!
  const pickingCand = pickUi.pickingId
    ? ephemeralVariants.find((c) => c.id === pickUi.pickingId) ?? null
    : null;
  const pickingId = pickingCand?.id ?? null;
  const selectedParams = pickUi.selectedParams;

  const openPicker = (cand: VariantItem) => {
    if (pickingId === cand.id) {
      dispatchPick({ type: 'close' });
      return;
    }
    dispatchPick({
      type: 'open',
      id: cand.id,
      paramIds: (cand.patches ?? []).map((p) => p.paramId),
    });
    props.onPreviewCandidate(cand.id);
  };

  const chosenIds = pickingCand
    ? (pickingCand.patches ?? []).map((p) => p.paramId).filter((id) => Boolean(selectedParams[id]))
    : [];

  const hasMorphPair = ephemeralVariants.length >= 2;
  const firstCand = ephemeralVariants[0];
  const secondCand = ephemeralVariants[1];

  return (
    <Panel
      placement="popover"
      className="dw-design-popover"
      root={{
        as: 'aside',
        role: 'dialog',
        'aria-label': kind === 'explore' ? 'Explore variations' : 'Transition settings',
        'data-testid': 'design-popover',
        'data-popover-kind': kind,
      }}
    >
      <div className="dw-design-popover-head">
        <KitText role="caption" tone="primary" weight="semibold">
          {kind === 'explore' ? 'Explore' : (props.transitionTitle || 'Transition')}
        </KitText>
        <KitIconButton
          size="xs"
          tone="ghost"
          root={{
            title: 'Close (Esc)',
            'aria-label': 'Close popover',
            'data-testid': 'close-design-popover',
            onClick: props.onClose,
          }}
        >
          <IconClose size="xs" />
        </KitIconButton>
      </div>

      <div className="dw-design-popover-body">
        {kind === 'transition' ? (
          <div
            className={props.transitionSections.length === 1 ? 'dw-popover-transition-single' : undefined}
            data-testid="popover-transition-content"
          >
            <InspectorView
              sections={props.transitionSections}
              onChange={props.onInspectorChange}
            />
          </div>
        ) : (
          <div className="dw-popover-explore" data-testid="popover-explore-content">
            <div className="dw-popover-mode-row">
              <KitText role="caption" tone="muted">
                Range
              </KitText>
              <KitSegmentBar root={{ role: 'radiogroup', 'aria-label': 'Roll tightness' }}>
                {ROLL_MODE_OPTIONS.map((opt) => {
                  const active = rollMode === opt.value;
                  return (
                    <KitSegmentItem
                      key={opt.value}
                      active={active}
                      root={{
                        role: 'radio',
                        'aria-checked': active,
                        title: opt.title,
                        'data-testid': `roll-mode-${opt.value}`,
                        onClick: () => props.onChangeRollMode(opt.value),
                      }}
                    >
                      {opt.label}
                    </KitSegmentItem>
                  );
                })}
              </KitSegmentBar>
            </div>

            <div className="dw-wb-btn-row">
              {playtest?.supportsRoll ? (
                <KitButton
                  tone="subtle"
                  size="sm"
                  root={{
                    'data-testid': 'design-roll',
                    title: 'Roll unlocked dials (respects locked controls)',
                    style: { flex: 1 },
                    onClick: props.onRoll,
                  }}
                >
                  Roll
                </KitButton>
              ) : null}
              <KitButton
                tone="solid"
                size="sm"
                root={{
                  'data-testid': 'design-sweep',
                  title: 'Generate 4 bounded look candidates',
                  style: { flex: 1 },
                  onClick: () => props.onSweep(4, rollMode !== 'sweet_only'),
                }}
              >
                Sweep 4
              </KitButton>
            </div>

            {ephemeralVariants.length > 0 ? (
              <div className="dw-wb-candidates" data-testid="design-candidates">
                <div className="dw-wb-cand-list">
                  {ephemeralVariants.map((cand, idx) => {
                    const active = playtest?.previewCandidateId === cand.id;
                    const badge = LETTERS[idx] ?? String(idx + 1);
                    const hasPatches = Boolean(cand.patches && cand.patches.length > 0);
                    return (
                      <div
                        key={cand.id}
                        className={`dw-wb-cand-row${active ? ' dw-wb-cand-row--active' : ''}`}
                      >
                        <button
                          type="button"
                          className="dw-wb-cand-preview"
                          data-testid={`candidate-preview-${idx}`}
                          aria-pressed={active}
                          title={cand.label}
                          onClick={() => props.onPreviewCandidate(active ? null : cand.id)}
                        >
                          <span className="dw-playtest-idx">{badge}</span>
                          <span>{cand.exploredOutsideSweet ? 'Take ✦' : `Take ${idx + 1}`}</span>
                        </button>
                        <div className="dw-wb-cand-actions">
                          {hasPatches ? (
                            <button
                              type="button"
                              className={`dw-wb-mini${pickingId === cand.id ? ' dw-wb-mini--active' : ''}`}
                              data-testid={`candidate-pick-${idx}`}
                              onClick={() => openPicker(cand)}
                            >
                              Pick
                            </button>
                          ) : null}
                          <button
                            type="button"
                            className="dw-wb-mini"
                            data-testid={`candidate-apply-${idx}`}
                            onClick={() => {
                              dispatchPick({ type: 'close' });
                              props.onApplyCandidate(cand.id);
                            }}
                          >
                            Apply
                          </button>
                          {playtest?.supportsSaveVariant ? (
                            <button
                              type="button"
                              className="dw-wb-mini"
                              title="Save as permanent State"
                              data-testid={`candidate-save-${idx}`}
                              onClick={() => {
                                dispatchPick({ type: 'close' });
                                props.onPromoteCandidate(cand.id);
                              }}
                            >
                              Save
                            </button>
                          ) : null}
                        </div>
                      </div>
                    );
                  })}
                </div>

                {pickingCand && pickingCand.patches && pickingCand.patches.length > 0 ? (
                  <div className="dw-wb-pick-box" data-testid="candidate-pick-popover">
                    <div className="dw-pick-head">
                      <span className="dw-pick-title">Pick from {pickingCand.label}</span>
                      <div className="dw-pick-head-actions">
                        <button
                          type="button"
                          className="dw-pick-link"
                          onClick={() =>
                            dispatchPick({
                              type: 'selectAll',
                              paramIds: (pickingCand.patches ?? []).map((p) => p.paramId),
                            })
                          }
                        >
                          All
                        </button>
                        <button
                          type="button"
                          className="dw-pick-link"
                          onClick={() => dispatchPick({ type: 'selectNone' })}
                        >
                          None
                        </button>
                      </div>
                    </div>
                    <div className="dw-pick-list">
                      {pickingCand.patches.map((patch) => {
                        const checked = Boolean(selectedParams[patch.paramId]);
                        return (
                          <button
                            key={patch.paramId}
                            type="button"
                            role="checkbox"
                            aria-checked={checked}
                            className="dw-pick-row"
                            data-testid={`candidate-pick-param-${patch.paramId}`}
                            style={{
                              border: 'none',
                              background: 'transparent',
                              width: '100%',
                              textAlign: 'left',
                              cursor: 'pointer',
                            }}
                            onClick={() =>
                              dispatchPick({ type: 'toggleParam', paramId: patch.paramId })
                            }
                          >
                            <KitCheckbox
                              state={checked ? 'checked' : 'unchecked'}
                              mark={checked ? <IconCheck size="xs" /> : null}
                            />
                            <span className="dw-pick-param">{patch.label}</span>
                            <span className="dw-pick-val">{patch.valueText}</span>
                          </button>
                        );
                      })}
                    </div>
                    <div className="dw-pick-foot">
                      <KitButton
                        tone="accent"
                        size="sm"
                        root={{
                          disabled: chosenIds.length === 0,
                          'data-testid': 'candidate-pick-apply',
                          onClick: () => {
                            props.onApplyCandidate(pickingCand.id, chosenIds);
                            dispatchPick({ type: 'close' });
                          },
                        }}
                      >
                        Apply ({chosenIds.length})
                      </KitButton>
                    </div>
                  </div>
                ) : null}

                {hasMorphPair && firstCand && secondCand ? (
                  <div className="dw-insp-row dw-insp-row--stack">
                    <div className="dw-insp-label-row">
                      <span className="dw-insp-label">Morph A ↔ B</span>
                      <span className="dw-insp-val">{Math.round(morphAlpha * 100)}%</span>
                    </div>
                    <StudioSlider
                      min={0}
                      max={1}
                      step={0.005}
                      value={morphAlpha}
                      ariaLabel="Morph between candidate A and B"
                      testId="candidate-morph-slider"
                      onChange={(next) =>
                        props.onMorphCandidates(firstCand.id, secondCand.id, next)
                      }
                    />
                  </div>
                ) : null}

                {playtest?.previewCandidateId ? (
                  <button
                    type="button"
                    className="dw-wb-btn"
                    data-testid="candidate-exit-preview"
                    onClick={() => {
                      dispatchPick({ type: 'close' });
                      props.onPreviewCandidate(null);
                    }}
                  >
                    Exit Preview
                  </button>
                ) : null}
              </div>
            ) : (
              <p className="dw-popover-hint">
                Roll unlocked dials live, or Sweep 4 to compare, pick individual dials, and morph between takes.
              </p>
            )}

            {playtest?.supportsSaveVariant ? (
              <div className="dw-popover-foot">
                <button
                  type="button"
                  className="dw-wb-btn"
                  data-testid="popover-save-state"
                  onClick={() => props.onSaveCurrentVariant()}
                >
                  + Save Current as State
                </button>
              </div>
            ) : null}
          </div>
        )}
      </div>
    </Panel>
  );
}
