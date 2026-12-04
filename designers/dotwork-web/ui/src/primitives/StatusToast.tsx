export function StatusToast(props: {
  kind: 'error' | 'info';
  text: string;
  onDismiss: () => void;
}) {
  return (
    <div
      className={`dw-toast${props.kind === 'error' ? ' dw-toast--error' : ''}`}
      role={props.kind === 'error' ? 'alert' : 'status'}
    >
      <span>{props.text}</span>
      <button type="button" className="dw-pill-btn" onClick={props.onDismiss}>
        Dismiss
      </button>
    </div>
  );
}
