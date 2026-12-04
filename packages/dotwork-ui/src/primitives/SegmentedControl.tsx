export type SegmentedOption<T extends string> = {
  value: T;
  label: string;
};

export function SegmentedControl<T extends string>(props: {
  options: SegmentedOption<T>[];
  value: T;
  onChange: (next: T) => void;
}) {
  return (
    <div className="dw-seg" role="tablist">
      {props.options.map((opt) => (
        <button
          key={opt.value}
          type="button"
          role="tab"
          aria-selected={props.value === opt.value}
          className={`dw-seg-btn${props.value === opt.value ? ' dw-seg-btn--active' : ''}`}
          onClick={() => props.onChange(opt.value)}
        >
          {opt.label}
        </button>
      ))}
    </div>
  );
}
