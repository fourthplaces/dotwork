import { Modal } from '../../primitives/Modal.tsx';

export function ColoursModal(props: {
  targetLabel: string | null;
  swatches: Array<{ hex: string; name?: string }>;
  onPickColour: (hex: string) => void;
  onClose: () => void;
}) {
  return (
    <Modal title="Colours" onClose={props.onClose}>
      <div style={{ fontSize: 12, color: 'var(--dw-muted)', marginTop: 8 }}>
        {props.targetLabel
          ? `Tinting "${props.targetLabel}". Pick a swatch to apply live:`
          : 'Select an entity in the left panel or on stage first to tint it.'}
      </div>
      <div className="dw-palette-grid">
        {props.swatches.map((sw) => (
          <button
            key={sw.hex}
            type="button"
            className="dw-palette-tile"
            disabled={!props.targetLabel}
            onClick={() => props.onPickColour(sw.hex)}
          >
            <span className="dw-palette-dot" style={{ background: sw.hex }} />
            <span>{sw.name || sw.hex}</span>
          </button>
        ))}
      </div>
    </Modal>
  );
}
