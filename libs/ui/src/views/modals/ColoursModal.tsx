import { Modal } from '../../primitives/Modal.tsx';
import { KitText } from '../../studio-ui.dotproj/pc/kit-atoms.pc.tsx';
import { PaletteTile } from '../../studio-ui.dotproj/pc/board-home.pc.tsx';

export function ColoursModal(props: {
  targetLabel: string | null;
  swatches: Array<{ hex: string; name?: string }>;
  onPickColour: (hex: string) => void;
  onClose: () => void;
}) {
  return (
    <Modal title="Colours" onClose={props.onClose}>
      <KitText role="caption" tone="muted">
        {props.targetLabel
          ? `Tinting "${props.targetLabel}". Pick a swatch to apply live:`
          : 'Select an entity in the left panel or on stage first to tint it.'}
      </KitText>
      <div className="dw-palette-grid" style={{ marginTop: 4 }}>
        {props.swatches.map((sw) => (
          <PaletteTile
            key={sw.hex}
            root={{
              disabled: !props.targetLabel,
              onClick: () => props.onPickColour(sw.hex),
            }}
            swatch={
              <span
                style={{
                  display: 'block',
                  width: '100%',
                  height: '100%',
                  borderRadius: '999px',
                  background: sw.hex,
                }}
              />
            }
            label={sw.name || sw.hex}
          />
        ))}
      </div>
    </Modal>
  );
}
