import { Modal } from '../../primitives/Modal.tsx';
import { JsonPreBox, PillButton } from '../../studio-ui.dotproj/pc/modals.pc.tsx';

export function JsonDrawer(props: {
  jsonText: string;
  onCopy: () => void;
  onClose: () => void;
}) {
  return (
    <Modal title="Production Book JSON" onClose={props.onClose}>
      <div style={{ display: 'flex', justifyContent: 'space-between', alignItems: 'center', marginTop: 10 }}>
        <span style={{ fontSize: 11.5, color: 'var(--dw-muted)' }}>
          Live document payload sent to the active render engine.
        </span>
        <PillButton tone="primary" root={{ onClick: props.onCopy }}>
          Copy JSON
        </PillButton>
      </div>
      <JsonPreBox>{props.jsonText}</JsonPreBox>
    </Modal>
  );
}
