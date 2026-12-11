export function MotesSpinner(props: { label?: string }) {
  return (
    <span style={{ display: 'inline-flex', alignItems: 'center', gap: 8 }}>
      <span className="dw-motes" aria-hidden="true">
        <span className="dw-mote" />
        <span className="dw-mote" />
        <span className="dw-mote" />
        <span className="dw-mote" />
        <span className="dw-mote" />
      </span>
      {props.label ? <span style={{ fontSize: 'var(--dw-textCaption, 13px)', color: 'var(--dw-muted)' }}>{props.label}</span> : null}
    </span>
  );
}
