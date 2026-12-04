import { Modal } from '../../primitives/Modal.tsx';

export function JsonDrawer(props: {
  jsonText: string;
  onCopy: () => void;
  onClose: () => void;
}) {
  return (
    <Modal title="Production Book JSON" onClose={props.onClose}>
      <div style={{ display: 'flex', justifyContent: 'space-between', alignItems: 'center', marginTop: 10 }}>
        <span style={{ fontSize: 11.5, color: 'var(--dw-muted)' }}>
          Exact BookDocument sent to the encapsulated particle renderer.
        </span>
        <button type="button" className="dw-pill-btn dw-pill-btn--primary" onClick={props.onCopy}>
          Copy JSON
        </button>
      </div>
      <pre className="dw-json-pre">{props.jsonText}</pre>
    </Modal>
  );
}
