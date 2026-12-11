import { StudioSlider } from '../../primitives/StudioSlider.tsx';
import { PillButton } from '../../studio-ui.dotproj/pc/modals.pc.tsx';
import { BadgePill } from '../../studio-ui.dotproj/pc/primitives.pc.tsx';

export type PipelineLayerCardItem = {
  id: string;
  label: string;
  role: string;
  renderMode: 'plane' | 'particles' | 'primitive';
  url: string;
  depth: number;
  dots: number;
  notes: string;
  hidden: boolean;
  focused: boolean;
  savedToPlaybook: boolean;
  savingToPlaybook: boolean;
};

export type LayersDrawerProps = {
  open: boolean;
  providerLabel: string;
  layers: PipelineLayerCardItem[];
  rechoreographing: boolean;
  playbookCount: number;
  onClose: () => void;
  onToggleMode: (layerId: string, nextMode: 'plane' | 'particles') => void;
  onChangeDepth: (layerId: string, nextDepth: number) => void;
  onToggleFocus: (layerId: string) => void;
  onToggleVisibility: (layerId: string) => void;
  onSaveToPlaybook: (layerId: string) => void;
  onRechoreograph: () => void;
};

export function LayersDrawer(props: LayersDrawerProps) {
  if (!props.open || props.layers.length === 0) return null;

  return (
    <div className="dw-layers-drawer" data-testid="layers-drawer">
      <div className="dw-layers-drawer-head">
        <div className="dw-layers-drawer-title">
          <strong>Multiplane Layers</strong>
          <span className="dw-layers-drawer-sub">
            {props.layers.length} layers · {props.providerLabel}
            {props.playbookCount > 0 ? ` · ${props.playbookCount} saved in Playbook` : ''}
          </span>
        </div>
        <div className="dw-layers-drawer-actions">
          <PillButton
            disabled={props.rechoreographing}
            root={{
              disabled: props.rechoreographing,
              'data-testid': 'rechoreograph-btn',
              title: 'Re-run Stage 2 Vision Director on these layers using your saved Playbook recipes',
              onClick: props.onRechoreograph,
            }}
          >
            {props.rechoreographing ? 'Re-directing…' : 'Re-direct with Playbook'}
          </PillButton>
          <PillButton root={{ onClick: props.onClose }}>
            Done
          </PillButton>
        </div>
      </div>

      <div className="dw-layers-strip">
        {props.layers.map((layer) => {
          const canSwitchMode = layer.renderMode !== 'primitive';
          return (
            <div
              key={layer.id}
              data-testid={`layer-card-${layer.id}`}
              className={
                'dw-layer-card' +
                (layer.focused ? ' dw-layer-card--focused' : '') +
                (layer.hidden ? ' dw-layer-card--hidden' : '')
              }
            >
              <div className="dw-layer-thumb">
                {layer.url ? (
                  <img src={layer.url} alt={layer.label} />
                ) : (
                  <div className="dw-layer-thumb-fallback">{layer.role}</div>
                )}
                <BadgePill root={{ className: 'dw-layer-role-badge' }}>
                  {layer.role.replace(/_/g, ' ')}
                </BadgePill>
                <button
                  type="button"
                  className={
                    'dw-layer-star-btn' + (layer.savedToPlaybook ? ' dw-layer-star-btn--saved' : '')
                  }
                  disabled={layer.savingToPlaybook}
                  data-testid={`save-playbook-${layer.id}`}
                  title={
                    layer.savedToPlaybook
                      ? 'Saved to Studio Playbook (click to update recipe)'
                      : 'Save this layer depth & motion recipe to Studio Playbook'
                  }
                  onClick={() => props.onSaveToPlaybook(layer.id)}
                >
                  {layer.savingToPlaybook ? '…' : layer.savedToPlaybook ? '★' : '☆'}
                </button>
              </div>

              <div className="dw-layer-body">
                <div className="dw-layer-name" title={layer.label}>
                  {layer.label}
                </div>

                {canSwitchMode ? (
                  <div className="dw-layer-mode-toggle" role="group" aria-label="Render mode">
                    <button
                      type="button"
                      data-testid={`layer-mode-plane-${layer.id}`}
                      className={
                        'dw-layer-mode-btn' +
                        (layer.renderMode === 'plane' ? ' dw-layer-mode-btn--active' : '')
                      }
                      onClick={() => props.onToggleMode(layer.id, 'plane')}
                    >
                      Plane
                    </button>
                    <button
                      type="button"
                      data-testid={`layer-mode-particles-${layer.id}`}
                      className={
                        'dw-layer-mode-btn' +
                        (layer.renderMode === 'particles' ? ' dw-layer-mode-btn--active' : '')
                      }
                      onClick={() => props.onToggleMode(layer.id, 'particles')}
                    >
                      Particles
                    </button>
                  </div>
                ) : (
                  <div className="dw-layer-mode-tag">Native 3D Primitive</div>
                )}

                <div className="dw-layer-depth-row">
                  <span>Depth</span>
                  <StudioSlider
                    min={-0.30}
                    max={0.55}
                    step={0.01}
                    value={layer.depth}
                    ariaLabel="Layer depth"
                    onChange={(next) => props.onChangeDepth(layer.id, next)}
                    readout={
                      <span className="dw-layer-depth-val">
                        {layer.depth > 0 ? `+${layer.depth.toFixed(2)}` : layer.depth.toFixed(2)}
                      </span>
                    }
                  />
                </div>

                {layer.notes ? (
                  <p className="dw-layer-notes" title={layer.notes}>
                    {layer.notes}
                  </p>
                ) : null}

                <div className="dw-layer-actions">
                  <button
                    type="button"
                    className={'dw-layer-act-btn' + (layer.focused ? ' dw-layer-act-btn--active' : '')}
                    onClick={() => props.onToggleFocus(layer.id)}
                  >
                    {layer.focused ? 'Unsolo' : 'Solo'}
                  </button>
                  <button
                    type="button"
                    className={'dw-layer-act-btn' + (layer.hidden ? ' dw-layer-act-btn--active' : '')}
                    onClick={() => props.onToggleVisibility(layer.id)}
                  >
                    {layer.hidden ? 'Show' : 'Hide'}
                  </button>
                </div>
              </div>
            </div>
          );
        })}
      </div>
    </div>
  );
}
