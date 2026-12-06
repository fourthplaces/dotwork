import {
  PipelinePillBar,
  PipelineStageBtn,
} from '../../studio-ui.dotproj/pc/stage-chrome.pc.tsx';

export type PipelineStageId = 'doodle' | 'study' | 'layers' | 'canvas';

export type PipelineStudyOption = {
  id: string;
  label: string;
  url: string;
  active: boolean;
};

export type PipelineStripProps = {
  activeStage: PipelineStageId;
  hasDoodle: boolean;
  hasStudies: boolean;
  layerCount: number;
  providerLabel: string;
  playbookCount: number;
  doodleUrl?: string | null;
  studies?: PipelineStudyOption[];
  onSelectStage: (stage: PipelineStageId) => void;
  onOpenDoodleEditor: () => void;
  onSelectStudy?: (study: PipelineStudyOption) => void;
};

const STAGES: Array<{ id: PipelineStageId; label: string }> = [
  { id: 'doodle', label: 'Doodle' },
  { id: 'study', label: 'Study' },
  { id: 'layers', label: 'Layers' },
  { id: 'canvas', label: 'Canvas' },
];

export function PipelineStrip(props: PipelineStripProps) {
  return (
    <div className="dw-pipeline-wrap" data-testid="pipeline-strip">
      <PipelinePillBar root={{ role: 'tablist', 'aria-label': 'Creation pipeline stages' }}>
        {STAGES.map((st, idx) => {
          const isActive = props.activeStage === st.id;
          const disabled =
            (st.id === 'layers' && props.layerCount === 0) ||
            (st.id === 'study' && !props.hasStudies);
          const countBadge = st.id === 'layers' && props.layerCount > 0 ? ` ${props.layerCount}` : '';
          return (
            <span key={st.id} className="dw-pipeline-step">
              {idx > 0 ? <span className="dw-pipeline-sep" aria-hidden="true">›</span> : null}
              <PipelineStageBtn
                active={isActive}
                disabled={disabled}
                root={{
                  role: 'tab',
                  'aria-selected': isActive,
                  disabled,
                  'data-testid': `pipeline-stage-${st.id}`,
                  onClick: () => props.onSelectStage(st.id),
                }}
              >
                <span>{st.label}</span>
                {countBadge ? <span className="dw-pipeline-count">{countBadge}</span> : null}
              </PipelineStageBtn>
            </span>
          );
        })}
        {props.providerLabel ? (
          <span className="dw-pipeline-meta" title="Active layer extraction engine">
            {props.providerLabel}
            {props.playbookCount > 0 ? ` · ${props.playbookCount} ★` : ''}
          </span>
        ) : null}
      </PipelinePillBar>

      {props.activeStage === 'doodle' ? (
        <div className="dw-pipeline-card" data-testid="pipeline-doodle-card">
          <div className="dw-pipeline-card-head">
            <span className="dw-pipeline-card-title">Source Doodle</span>
            <div className="dw-pipeline-card-actions">
              <button
                type="button"
                className="dw-pill-btn dw-pill-btn--primary"
                onClick={props.onOpenDoodleEditor}
              >
                Sketch / Edit Doodle
              </button>
              <button
                type="button"
                className="dw-pill-btn"
                onClick={() => props.onSelectStage('canvas')}
              >
                Done
              </button>
            </div>
          </div>
          {props.doodleUrl ? (
            <div className="dw-pipeline-doodle-frame">
              <img src={props.doodleUrl} alt="Source doodle sketch" />
            </div>
          ) : (
            <div className="dw-pipeline-empty">
              No reference doodle attached yet. Click <strong>Sketch / Edit Doodle</strong> to draw one directly over the canvas.
            </div>
          )}
        </div>
      ) : null}

      {props.activeStage === 'study' && props.studies && props.studies.length > 0 ? (
        <div className="dw-pipeline-card" data-testid="pipeline-study-card">
          <div className="dw-pipeline-card-head">
            <span className="dw-pipeline-card-title">Illustration Studies</span>
            <button
              type="button"
              className="dw-pill-btn"
              onClick={() => props.onSelectStage('canvas')}
            >
              Done
            </button>
          </div>
          <div className="dw-pipeline-study-grid">
            {props.studies.map((st) => (
              <button
                key={st.id}
                type="button"
                className={
                  'dw-pipeline-study-item' + (st.active ? ' dw-pipeline-study-item--active' : '')
                }
                onClick={() => props.onSelectStudy?.(st)}
              >
                <img src={st.url} alt={st.label} />
                <span>{st.label}</span>
              </button>
            ))}
          </div>
        </div>
      ) : null}
    </div>
  );
}
