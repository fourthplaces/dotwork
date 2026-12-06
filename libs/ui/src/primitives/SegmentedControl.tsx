import {
  FilterPillBtn,
  FilterPillGroup,
} from '../studio-ui.dotproj/pc/board-home.pc.tsx';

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
    <FilterPillGroup root={{ role: 'tablist' }}>
      {props.options.map((opt) => (
        <FilterPillBtn
          key={opt.value}
          active={props.value === opt.value}
          root={{
            role: 'tab',
            'aria-selected': props.value === opt.value,
            onClick: () => props.onChange(opt.value),
          }}
        >
          {opt.label}
        </FilterPillBtn>
      ))}
    </FilterPillGroup>
  );
}
