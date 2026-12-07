import React from "react";
import "./inspector-controls.pc.css";

function _omit<T extends Record<string, unknown>>(obj: T | undefined, keys: readonly string[]): Record<string, unknown> {
if (!obj) return {};
const next: Record<string, unknown> = {};
for (const key of Object.keys(obj)) {
if (!keys.includes(key)) next[key] = obj[key];
}
return next;
}

export type BaseInspectorPanelRootProps = {
  root?: { as?: React.ElementType; className?: string; [dataAttr: `data-${string}`]: string | number | boolean | undefined } & React.HTMLAttributes<HTMLElement>;
  className?: string;
  style?: React.CSSProperties;
  $$scopeClassName?: string;
  children?: React.ReactNode;
};

const _InspectorPanelRoot = React.forwardRef<HTMLElement, BaseInspectorPanelRootProps>(function _InspectorPanelRoot(props, ref) {
  const _rootTag = (props.root?.as ?? "div") as React.ElementType;
  const rootClasses = ["_pc_InspectorPanelRoot_div_c26a59f9_0", props.$$scopeClassName, props.className, props.root?.className].filter(Boolean).join(" ");
  return (
    <_rootTag ref={ref as React.Ref<never>} {..._omit(props.root as Record<string, unknown> | undefined, ["as", "className", "style"])} className={rootClasses} style={{ ...props.root?.style, ...props.style }}>
      {props.children}
    </_rootTag>
  );
});

export type InspectorPanelRootProps = BaseInspectorPanelRootProps;
export const InspectorPanelRoot = React.memo(_InspectorPanelRoot);

export type BaseInspectorEmptyStateProps = {
  root?: { as?: React.ElementType; className?: string; [dataAttr: `data-${string}`]: string | number | boolean | undefined } & React.HTMLAttributes<HTMLElement>;
  className?: string;
  style?: React.CSSProperties;
  $$scopeClassName?: string;
  children?: React.ReactNode;
};

const _InspectorEmptyState = React.forwardRef<HTMLElement, BaseInspectorEmptyStateProps>(function _InspectorEmptyState(props, ref) {
  const _rootTag = (props.root?.as ?? "div") as React.ElementType;
  const rootClasses = ["_pc_InspectorEmptyState_div_13337e49_0", props.$$scopeClassName, props.className, props.root?.className].filter(Boolean).join(" ");
  return (
    <_rootTag ref={ref as React.Ref<never>} {..._omit(props.root as Record<string, unknown> | undefined, ["as", "className", "style"])} className={rootClasses} style={{ ...props.root?.style, ...props.style }}>
      {props.children}
    </_rootTag>
  );
});

export type InspectorEmptyStateProps = BaseInspectorEmptyStateProps;
export const InspectorEmptyState = React.memo(_InspectorEmptyState);

export type BaseInspectorSectionProps = {
  collapsed?: boolean;
  chevron?: React.ReactNode;
  meta?: React.ReactNode;
  title?: React.ReactNode;
  body?: { as?: React.ElementType; className?: string; [dataAttr: `data-${string}`]: string | number | boolean | undefined } & React.HTMLAttributes<HTMLElement>;
  head?: { as?: React.ElementType; className?: string; [dataAttr: `data-${string}`]: string | number | boolean | undefined } & React.ButtonHTMLAttributes<HTMLButtonElement>;
  root?: { as?: React.ElementType; className?: string; [dataAttr: `data-${string}`]: string | number | boolean | undefined } & React.HTMLAttributes<HTMLElement>;
  titleGroup?: { as?: React.ElementType; className?: string; [dataAttr: `data-${string}`]: string | number | boolean | undefined } & React.HTMLAttributes<HTMLElement>;
  className?: string;
  style?: React.CSSProperties;
  $$scopeClassName?: string;
  children?: React.ReactNode;
};

const _InspectorSection = React.forwardRef<HTMLElement, BaseInspectorSectionProps>(function _InspectorSection(props, ref) {
  const _bodyTag = (props.body?.as ?? "div") as React.ElementType;
  const _headTag = (props.head?.as ?? "button") as React.ElementType;
  const _rootTag = (props.root?.as ?? "section") as React.ElementType;
  const _titleGroupTag = (props.titleGroup?.as ?? "span") as React.ElementType;
  const rootClasses = ["_pc_InspectorSection_section_def30304_0", props.collapsed ? "v-collapsed" : "", props.$$scopeClassName, props.className, props.root?.className].filter(Boolean).join(" ");
  return (
    <_rootTag ref={ref as React.Ref<never>} {..._omit(props.root as Record<string, unknown> | undefined, ["as", "className", "style"])} className={rootClasses} style={{ ...props.root?.style, ...props.style }}>
      <_headTag type="button" {..._omit(props.head as Record<string, unknown> | undefined, ["as", "className"])} className={["_pc_InspectorSection_button_0ca261e6_0", props.head?.className].filter(Boolean).join(" ")}>
        <_titleGroupTag {..._omit(props.titleGroup as Record<string, unknown> | undefined, ["as", "className"])} className={["_pc_InspectorSection_span_7debbcd9_0", props.titleGroup?.className].filter(Boolean).join(" ")}>
          <span className="_pc_InspectorSection_span_ae0b8963_0">
            {props.chevron}
          </span>
          <span className="_pc_InspectorSection_span_ac3655c6_0">
            {props.title}
          </span>
        </_titleGroupTag>
        <span className="_pc_InspectorSection_span_12998c35_0">
          {props.meta}
        </span>
      </_headTag>
      <_bodyTag {..._omit(props.body as Record<string, unknown> | undefined, ["as", "className"])} className={["_pc_InspectorSection_div_5374ecc3_0", props.body?.className].filter(Boolean).join(" ")}>
        {props.children}
      </_bodyTag>
    </_rootTag>
  );
});

export type InspectorSectionProps = BaseInspectorSectionProps;
export const InspectorSection = React.memo(_InspectorSection);

export type BaseInspectorRowProps = {
  layout?: "stack" | "inline";
  overridden?: boolean;
  tokenized?: boolean;
  locked?: boolean;
  root?: { as?: React.ElementType; className?: string; [dataAttr: `data-${string}`]: string | number | boolean | undefined } & React.HTMLAttributes<HTMLElement>;
  className?: string;
  style?: React.CSSProperties;
  $$scopeClassName?: string;
  children?: React.ReactNode;
};

const _InspectorRow = React.forwardRef<HTMLElement, BaseInspectorRowProps>(function _InspectorRow(props, ref) {
  const _rootTag = (props.root?.as ?? "div") as React.ElementType;
  const rootClasses = ["_pc_InspectorRow_div_44303dbf_0", `v-${props.layout ?? "stack"}`, props.overridden ? "v-overridden" : "", props.tokenized ? "v-tokenized" : "", props.locked ? "v-locked" : "", props.$$scopeClassName, props.className, props.root?.className].filter(Boolean).join(" ");
  return (
    <_rootTag ref={ref as React.Ref<never>} {..._omit(props.root as Record<string, unknown> | undefined, ["as", "className", "style"])} className={rootClasses} style={{ ...props.root?.style, ...props.style }}>
      {props.children}
    </_rootTag>
  );
});

export type InspectorRowProps = BaseInspectorRowProps;
export const InspectorRow = React.memo(_InspectorRow);

export type BaseInspectorRowHeaderProps = {
  left?: React.ReactNode;
  right?: React.ReactNode;
  labelWrap?: { as?: React.ElementType; className?: string; [dataAttr: `data-${string}`]: string | number | boolean | undefined } & React.HTMLAttributes<HTMLElement>;
  root?: { as?: React.ElementType; className?: string; [dataAttr: `data-${string}`]: string | number | boolean | undefined } & React.HTMLAttributes<HTMLElement>;
  valueWrap?: { as?: React.ElementType; className?: string; [dataAttr: `data-${string}`]: string | number | boolean | undefined } & React.HTMLAttributes<HTMLElement>;
  className?: string;
  style?: React.CSSProperties;
  $$scopeClassName?: string;
  children?: React.ReactNode;
};

const _InspectorRowHeader = React.forwardRef<HTMLElement, BaseInspectorRowHeaderProps>(function _InspectorRowHeader(props, ref) {
  const _labelWrapTag = (props.labelWrap?.as ?? "div") as React.ElementType;
  const _rootTag = (props.root?.as ?? "div") as React.ElementType;
  const _valueWrapTag = (props.valueWrap?.as ?? "div") as React.ElementType;
  const rootClasses = ["_pc_InspectorRowHeader_div_9c6ee176_0", props.$$scopeClassName, props.className, props.root?.className].filter(Boolean).join(" ");
  return (
    <_rootTag ref={ref as React.Ref<never>} {..._omit(props.root as Record<string, unknown> | undefined, ["as", "className", "style"])} className={rootClasses} style={{ ...props.root?.style, ...props.style }}>
      <_labelWrapTag {..._omit(props.labelWrap as Record<string, unknown> | undefined, ["as", "className"])} className={["_pc_InspectorRowHeader_div_172269b8_0", props.labelWrap?.className].filter(Boolean).join(" ")}>
        {props.left}
      </_labelWrapTag>
      <_valueWrapTag {..._omit(props.valueWrap as Record<string, unknown> | undefined, ["as", "className"])} className={["_pc_InspectorRowHeader_div_928becef_0", props.valueWrap?.className].filter(Boolean).join(" ")}>
        {props.right}
      </_valueWrapTag>
    </_rootTag>
  );
});

export type InspectorRowHeaderProps = BaseInspectorRowHeaderProps;
export const InspectorRowHeader = React.memo(_InspectorRowHeader);

export type BaseInspectorLabelProps = {
  scrub?: boolean;
  locked?: boolean;
  origin?: "none" | "local" | "override" | "token" | "inherited";
  resettable?: boolean;
  root?: { as?: React.ElementType; className?: string; [dataAttr: `data-${string}`]: string | number | boolean | undefined } & React.LabelHTMLAttributes<HTMLLabelElement>;
  className?: string;
  style?: React.CSSProperties;
  $$scopeClassName?: string;
  children?: React.ReactNode;
};

const _InspectorLabel = React.forwardRef<HTMLElement, BaseInspectorLabelProps>(function _InspectorLabel(props, ref) {
  const _rootTag = (props.root?.as ?? "label") as React.ElementType;
  const rootClasses = ["_pc_InspectorLabel_label_44176baa_0", props.scrub ? "v-scrub" : "", props.locked ? "v-locked" : "", `v-${props.origin ?? "none"}`, props.resettable ? "v-resettable" : "", props.$$scopeClassName, props.className, props.root?.className].filter(Boolean).join(" ");
  return (
    <_rootTag ref={ref as React.Ref<never>} {..._omit(props.root as Record<string, unknown> | undefined, ["as", "className", "style"])} className={rootClasses} style={{ ...props.root?.style, ...props.style }}>
      {props.children}
    </_rootTag>
  );
});

export type InspectorLabelProps = BaseInspectorLabelProps;
export const InspectorLabel = React.memo(_InspectorLabel);

export type BaseInspectorValueProps = {
  resettable?: boolean;
  root?: { as?: React.ElementType; className?: string; [dataAttr: `data-${string}`]: string | number | boolean | undefined } & React.HTMLAttributes<HTMLElement>;
  className?: string;
  style?: React.CSSProperties;
  $$scopeClassName?: string;
  children?: React.ReactNode;
};

const _InspectorValue = React.forwardRef<HTMLElement, BaseInspectorValueProps>(function _InspectorValue(props, ref) {
  const _rootTag = (props.root?.as ?? "span") as React.ElementType;
  const rootClasses = ["_pc_InspectorValue_span_a09dfc27_0", props.resettable ? "v-resettable" : "", props.$$scopeClassName, props.className, props.root?.className].filter(Boolean).join(" ");
  return (
    <_rootTag ref={ref as React.Ref<never>} {..._omit(props.root as Record<string, unknown> | undefined, ["as", "className", "style"])} className={rootClasses} style={{ ...props.root?.style, ...props.style }}>
      {props.children}
    </_rootTag>
  );
});

export type InspectorValueProps = BaseInspectorValueProps;
export const InspectorValue = React.memo(_InspectorValue);

export type BaseInspectorLockBtnProps = {
  locked?: boolean;
  root?: { as?: React.ElementType; className?: string; [dataAttr: `data-${string}`]: string | number | boolean | undefined } & React.ButtonHTMLAttributes<HTMLButtonElement>;
  className?: string;
  style?: React.CSSProperties;
  $$scopeClassName?: string;
  children?: React.ReactNode;
};

const _InspectorLockBtn = React.forwardRef<HTMLElement, BaseInspectorLockBtnProps>(function _InspectorLockBtn(props, ref) {
  const _rootTag = (props.root?.as ?? "button") as React.ElementType;
  const rootClasses = ["_pc_InspectorLockBtn_button_94788333_0", props.locked ? "v-locked" : "", props.$$scopeClassName, props.className, props.root?.className].filter(Boolean).join(" ");
  return (
    <_rootTag ref={ref as React.Ref<never>} type="button" {..._omit(props.root as Record<string, unknown> | undefined, ["as", "className", "style"])} className={rootClasses} style={{ ...props.root?.style, ...props.style }}>
      {props.children}
    </_rootTag>
  );
});

export type InspectorLockBtnProps = BaseInspectorLockBtnProps;
export const InspectorLockBtn = React.memo(_InspectorLockBtn);

export type BaseInspectorProvenanceChipProps = {
  kind?: "local" | "inherited" | "override" | "token";
  action?: React.ReactNode;
  label?: React.ReactNode;
  root?: { as?: React.ElementType; className?: string; [dataAttr: `data-${string}`]: string | number | boolean | undefined } & React.HTMLAttributes<HTMLElement>;
  className?: string;
  style?: React.CSSProperties;
  $$scopeClassName?: string;
  children?: React.ReactNode;
};

const _InspectorProvenanceChip = React.forwardRef<HTMLElement, BaseInspectorProvenanceChipProps>(function _InspectorProvenanceChip(props, ref) {
  const _rootTag = (props.root?.as ?? "span") as React.ElementType;
  const rootClasses = ["_pc_InspectorProvenanceChip_span_5f7fe897_0", `v-${props.kind ?? "local"}`, props.$$scopeClassName, props.className, props.root?.className].filter(Boolean).join(" ");
  return (
    <_rootTag ref={ref as React.Ref<never>} {..._omit(props.root as Record<string, unknown> | undefined, ["as", "className", "style"])} className={rootClasses} style={{ ...props.root?.style, ...props.style }}>
      {props.label}
      {props.action}
    </_rootTag>
  );
});

export type InspectorProvenanceChipProps = BaseInspectorProvenanceChipProps;
export const InspectorProvenanceChip = React.memo(_InspectorProvenanceChip);

export type BaseInspectorSliderProps = {
  range?: { as?: React.ElementType; className?: string; [dataAttr: `data-${string}`]: string | number | boolean | undefined } & React.InputHTMLAttributes<HTMLInputElement>;
  sweetBand?: { as?: React.ElementType; className?: string; [dataAttr: `data-${string}`]: string | number | boolean | undefined } & React.HTMLAttributes<HTMLElement>;
  wrap?: { as?: React.ElementType; className?: string; [dataAttr: `data-${string}`]: string | number | boolean | undefined } & React.HTMLAttributes<HTMLElement>;
  className?: string;
  style?: React.CSSProperties;
  $$scopeClassName?: string;
  children?: React.ReactNode;
};

const _InspectorSlider = React.forwardRef<HTMLElement, BaseInspectorSliderProps>(function _InspectorSlider(props, ref) {
  const _rangeTag = (props.range?.as ?? "input") as React.ElementType;
  const _sweetBandTag = (props.sweetBand?.as ?? "div") as React.ElementType;
  const _wrapTag = (props.wrap?.as ?? "div") as React.ElementType;
  const rootClasses = ["_pc_InspectorSlider_div_41f7b3ca_0", props.$$scopeClassName, props.className, props.wrap?.className].filter(Boolean).join(" ");
  return (
    <_wrapTag ref={ref as React.Ref<never>} {..._omit(props.wrap as Record<string, unknown> | undefined, ["as", "className", "style"])} className={rootClasses} style={{ ...props.wrap?.style, ...props.style }}>
      <_sweetBandTag {..._omit(props.sweetBand as Record<string, unknown> | undefined, ["as", "className"])} className={["_pc_InspectorSlider_div_616902d6_0", props.sweetBand?.className].filter(Boolean).join(" ")} />
      <_rangeTag max="100" min="0" type="range" value="62" {..._omit(props.range as Record<string, unknown> | undefined, ["as", "className"])} className={["_pc_InspectorSlider_input_4abb29f3_0", props.range?.className].filter(Boolean).join(" ")} />
    </_wrapTag>
  );
});

export type InspectorSliderProps = BaseInspectorSliderProps;
export const InspectorSlider = React.memo(_InspectorSlider);

export type BaseInspectorNumberBoxProps = {
  focused?: boolean;
  prefix?: React.ReactNode;
  unit?: React.ReactNode;
  field?: { as?: React.ElementType; className?: string; [dataAttr: `data-${string}`]: string | number | boolean | undefined } & React.InputHTMLAttributes<HTMLInputElement>;
  root?: { as?: React.ElementType; className?: string; [dataAttr: `data-${string}`]: string | number | boolean | undefined } & React.HTMLAttributes<HTMLElement>;
  className?: string;
  style?: React.CSSProperties;
  $$scopeClassName?: string;
  children?: React.ReactNode;
};

const _InspectorNumberBox = React.forwardRef<HTMLElement, BaseInspectorNumberBoxProps>(function _InspectorNumberBox(props, ref) {
  const _fieldTag = (props.field?.as ?? "input") as React.ElementType;
  const _rootTag = (props.root?.as ?? "div") as React.ElementType;
  const rootClasses = ["_pc_InspectorNumberBox_div_7208a94d_0", props.focused ? "v-focused" : "", props.$$scopeClassName, props.className, props.root?.className].filter(Boolean).join(" ");
  return (
    <_rootTag ref={ref as React.Ref<never>} {..._omit(props.root as Record<string, unknown> | undefined, ["as", "className", "style"])} className={rootClasses} style={{ ...props.root?.style, ...props.style }}>
      <span className="_pc_InspectorNumberBox_span_45196ef3_0">
        {props.prefix}
      </span>
      <_fieldTag placeholder="16" type="text" {..._omit(props.field as Record<string, unknown> | undefined, ["as", "className"])} className={["_pc_InspectorNumberBox_input_89473b2d_0", props.field?.className].filter(Boolean).join(" ")} />
      <span className="_pc_InspectorNumberBox_span_3e7d43dd_0">
        {props.unit}
      </span>
    </_rootTag>
  );
});

export type InspectorNumberBoxProps = BaseInspectorNumberBoxProps;
export const InspectorNumberBox = React.memo(_InspectorNumberBox);

export type BaseInspectorPairedGridProps = {
  columns?: "two" | "three" | "four";
  root?: { as?: React.ElementType; className?: string; [dataAttr: `data-${string}`]: string | number | boolean | undefined } & React.HTMLAttributes<HTMLElement>;
  className?: string;
  style?: React.CSSProperties;
  $$scopeClassName?: string;
  children?: React.ReactNode;
};

const _InspectorPairedGrid = React.forwardRef<HTMLElement, BaseInspectorPairedGridProps>(function _InspectorPairedGrid(props, ref) {
  const _rootTag = (props.root?.as ?? "div") as React.ElementType;
  const rootClasses = ["_pc_InspectorPairedGrid_div_893bf076_0", `v-${props.columns ?? "two"}`, props.$$scopeClassName, props.className, props.root?.className].filter(Boolean).join(" ");
  return (
    <_rootTag ref={ref as React.Ref<never>} {..._omit(props.root as Record<string, unknown> | undefined, ["as", "className", "style"])} className={rootClasses} style={{ ...props.root?.style, ...props.style }}>
      {props.children}
    </_rootTag>
  );
});

export type InspectorPairedGridProps = BaseInspectorPairedGridProps;
export const InspectorPairedGrid = React.memo(_InspectorPairedGrid);

export type BaseInspectorAngleFieldProps = {
  input?: React.ReactNode;
  dial?: { as?: React.ElementType; className?: string; [dataAttr: `data-${string}`]: string | number | boolean | undefined } & React.HTMLAttributes<HTMLElement>;
  needle?: { as?: React.ElementType; className?: string; [dataAttr: `data-${string}`]: string | number | boolean | undefined } & React.HTMLAttributes<HTMLElement>;
  readout?: { as?: React.ElementType; className?: string; [dataAttr: `data-${string}`]: string | number | boolean | undefined } & React.HTMLAttributes<HTMLElement>;
  root?: { as?: React.ElementType; className?: string; [dataAttr: `data-${string}`]: string | number | boolean | undefined } & React.HTMLAttributes<HTMLElement>;
  className?: string;
  style?: React.CSSProperties;
  $$scopeClassName?: string;
  children?: React.ReactNode;
};

const _InspectorAngleField = React.forwardRef<HTMLElement, BaseInspectorAngleFieldProps>(function _InspectorAngleField(props, ref) {
  const _dialTag = (props.dial?.as ?? "div") as React.ElementType;
  const _needleTag = (props.needle?.as ?? "div") as React.ElementType;
  const _readoutTag = (props.readout?.as ?? "div") as React.ElementType;
  const _rootTag = (props.root?.as ?? "div") as React.ElementType;
  const rootClasses = ["_pc_InspectorAngleField_div_b11e3afa_0", props.$$scopeClassName, props.className, props.root?.className].filter(Boolean).join(" ");
  return (
    <_rootTag ref={ref as React.Ref<never>} {..._omit(props.root as Record<string, unknown> | undefined, ["as", "className", "style"])} className={rootClasses} style={{ ...props.root?.style, ...props.style }}>
      <_dialTag {..._omit(props.dial as Record<string, unknown> | undefined, ["as", "className"])} className={["_pc_InspectorAngleField_div_860b272c_0", props.dial?.className].filter(Boolean).join(" ")}>
        <_needleTag {..._omit(props.needle as Record<string, unknown> | undefined, ["as", "className"])} className={["_pc_InspectorAngleField_div_5ab21fc3_0", props.needle?.className].filter(Boolean).join(" ")} />
      </_dialTag>
      <_readoutTag {..._omit(props.readout as Record<string, unknown> | undefined, ["as", "className"])} className={["_pc_InspectorAngleField_div_e9f06686_0", props.readout?.className].filter(Boolean).join(" ")}>
        {props.input}
      </_readoutTag>
    </_rootTag>
  );
});

export type InspectorAngleFieldProps = BaseInspectorAngleFieldProps;
export const InspectorAngleField = React.memo(_InspectorAngleField);

export type BaseInspectorSegmentedProps = {
  root?: { as?: React.ElementType; className?: string; [dataAttr: `data-${string}`]: string | number | boolean | undefined } & React.HTMLAttributes<HTMLElement>;
  className?: string;
  style?: React.CSSProperties;
  $$scopeClassName?: string;
  children?: React.ReactNode;
};

const _InspectorSegmented = React.forwardRef<HTMLElement, BaseInspectorSegmentedProps>(function _InspectorSegmented(props, ref) {
  const _rootTag = (props.root?.as ?? "div") as React.ElementType;
  const rootClasses = ["_pc_InspectorSegmented_div_7e06382b_0", props.$$scopeClassName, props.className, props.root?.className].filter(Boolean).join(" ");
  return (
    <_rootTag ref={ref as React.Ref<never>} {..._omit(props.root as Record<string, unknown> | undefined, ["as", "className", "style"])} className={rootClasses} style={{ ...props.root?.style, ...props.style }}>
      {props.children}
    </_rootTag>
  );
});

export type InspectorSegmentedProps = BaseInspectorSegmentedProps;
export const InspectorSegmented = React.memo(_InspectorSegmented);

export type BaseInspectorSegmentedOptionProps = {
  active?: boolean;
  root?: { as?: React.ElementType; className?: string; [dataAttr: `data-${string}`]: string | number | boolean | undefined } & React.ButtonHTMLAttributes<HTMLButtonElement>;
  className?: string;
  style?: React.CSSProperties;
  $$scopeClassName?: string;
  children?: React.ReactNode;
};

const _InspectorSegmentedOption = React.forwardRef<HTMLElement, BaseInspectorSegmentedOptionProps>(function _InspectorSegmentedOption(props, ref) {
  const _rootTag = (props.root?.as ?? "button") as React.ElementType;
  const rootClasses = ["_pc_InspectorSegmentedOption_button_4f80483f_0", props.active ? "v-active" : "", props.$$scopeClassName, props.className, props.root?.className].filter(Boolean).join(" ");
  return (
    <_rootTag ref={ref as React.Ref<never>} type="button" {..._omit(props.root as Record<string, unknown> | undefined, ["as", "className", "style"])} className={rootClasses} style={{ ...props.root?.style, ...props.style }}>
      {props.children}
    </_rootTag>
  );
});

export type InspectorSegmentedOptionProps = BaseInspectorSegmentedOptionProps;
export const InspectorSegmentedOption = React.memo(_InspectorSegmentedOption);

export type BaseInspectorSelectProps = {
  opt1?: { as?: React.ElementType; className?: string; [dataAttr: `data-${string}`]: string | number | boolean | undefined } & React.HTMLAttributes<HTMLElement>;
  opt2?: { as?: React.ElementType; className?: string; [dataAttr: `data-${string}`]: string | number | boolean | undefined } & React.HTMLAttributes<HTMLElement>;
  root?: { as?: React.ElementType; className?: string; [dataAttr: `data-${string}`]: string | number | boolean | undefined } & React.SelectHTMLAttributes<HTMLSelectElement>;
  className?: string;
  style?: React.CSSProperties;
  $$scopeClassName?: string;
  children?: React.ReactNode;
};

const _InspectorSelect = React.forwardRef<HTMLElement, BaseInspectorSelectProps>(function _InspectorSelect(props, ref) {
  const _opt1Tag = (props.opt1?.as ?? "option") as React.ElementType;
  const _opt2Tag = (props.opt2?.as ?? "option") as React.ElementType;
  const _rootTag = (props.root?.as ?? "select") as React.ElementType;
  const rootClasses = ["_pc_InspectorSelect_select_ffe290d8_0", props.$$scopeClassName, props.className, props.root?.className].filter(Boolean).join(" ");
  return (
    <_rootTag ref={ref as React.Ref<never>} {..._omit(props.root as Record<string, unknown> | undefined, ["as", "className", "style"])} className={rootClasses} style={{ ...props.root?.style, ...props.style }}>
      {props.children}
    </_rootTag>
  );
});

export type InspectorSelectProps = BaseInspectorSelectProps;
export const InspectorSelect = React.memo(_InspectorSelect);

export type BaseInspectorToggleProps = {
  on?: boolean;
  root?: { as?: React.ElementType; className?: string; [dataAttr: `data-${string}`]: string | number | boolean | undefined } & React.ButtonHTMLAttributes<HTMLButtonElement>;
  thumb?: { as?: React.ElementType; className?: string; [dataAttr: `data-${string}`]: string | number | boolean | undefined } & React.HTMLAttributes<HTMLElement>;
  className?: string;
  style?: React.CSSProperties;
  $$scopeClassName?: string;
  children?: React.ReactNode;
};

const _InspectorToggle = React.forwardRef<HTMLElement, BaseInspectorToggleProps>(function _InspectorToggle(props, ref) {
  const _rootTag = (props.root?.as ?? "button") as React.ElementType;
  const _thumbTag = (props.thumb?.as ?? "span") as React.ElementType;
  const rootClasses = ["_pc_InspectorToggle_button_92f818fc_0", props.on ? "v-on" : "", props.$$scopeClassName, props.className, props.root?.className].filter(Boolean).join(" ");
  return (
    <_rootTag ref={ref as React.Ref<never>} type="button" {..._omit(props.root as Record<string, unknown> | undefined, ["as", "className", "style"])} className={rootClasses} style={{ ...props.root?.style, ...props.style }}>
      <_thumbTag {..._omit(props.thumb as Record<string, unknown> | undefined, ["as", "className"])} className={["_pc_InspectorToggle_span_35a54567_0", props.thumb?.className].filter(Boolean).join(" ")} />
    </_rootTag>
  );
});

export type InspectorToggleProps = BaseInspectorToggleProps;
export const InspectorToggle = React.memo(_InspectorToggle);

export type BaseInspectorColorChipProps = {
  hex?: React.ReactNode;
  nativeInput?: React.ReactNode;
  dot?: { as?: React.ElementType; className?: string; [dataAttr: `data-${string}`]: string | number | boolean | undefined } & React.HTMLAttributes<HTMLElement>;
  root?: { as?: React.ElementType; className?: string; [dataAttr: `data-${string}`]: string | number | boolean | undefined } & React.LabelHTMLAttributes<HTMLLabelElement>;
  className?: string;
  style?: React.CSSProperties;
  $$scopeClassName?: string;
  children?: React.ReactNode;
};

const _InspectorColorChip = React.forwardRef<HTMLElement, BaseInspectorColorChipProps>(function _InspectorColorChip(props, ref) {
  const _dotTag = (props.dot?.as ?? "span") as React.ElementType;
  const _rootTag = (props.root?.as ?? "label") as React.ElementType;
  const rootClasses = ["_pc_InspectorColorChip_label_bd5c10f5_0", props.$$scopeClassName, props.className, props.root?.className].filter(Boolean).join(" ");
  return (
    <_rootTag ref={ref as React.Ref<never>} {..._omit(props.root as Record<string, unknown> | undefined, ["as", "className", "style"])} className={rootClasses} style={{ ...props.root?.style, ...props.style }}>
      <_dotTag {..._omit(props.dot as Record<string, unknown> | undefined, ["as", "className"])} className={["_pc_InspectorColorChip_span_330198f6_0", props.dot?.className].filter(Boolean).join(" ")} />
      <span className="_pc_InspectorColorChip_span_1fb42d94_0">
        {props.hex}
      </span>
      {props.nativeInput}
    </_rootTag>
  );
});

export type InspectorColorChipProps = BaseInspectorColorChipProps;
export const InspectorColorChip = React.memo(_InspectorColorChip);

export type BaseInspectorSwatchGridProps = {
  root?: { as?: React.ElementType; className?: string; [dataAttr: `data-${string}`]: string | number | boolean | undefined } & React.HTMLAttributes<HTMLElement>;
  className?: string;
  style?: React.CSSProperties;
  $$scopeClassName?: string;
  children?: React.ReactNode;
};

const _InspectorSwatchGrid = React.forwardRef<HTMLElement, BaseInspectorSwatchGridProps>(function _InspectorSwatchGrid(props, ref) {
  const _rootTag = (props.root?.as ?? "div") as React.ElementType;
  const rootClasses = ["_pc_InspectorSwatchGrid_div_28cd3957_0", props.$$scopeClassName, props.className, props.root?.className].filter(Boolean).join(" ");
  return (
    <_rootTag ref={ref as React.Ref<never>} {..._omit(props.root as Record<string, unknown> | undefined, ["as", "className", "style"])} className={rootClasses} style={{ ...props.root?.style, ...props.style }}>
      {props.children}
    </_rootTag>
  );
});

export type InspectorSwatchGridProps = BaseInspectorSwatchGridProps;
export const InspectorSwatchGrid = React.memo(_InspectorSwatchGrid);

export type BaseInspectorSwatchBtnProps = {
  active?: boolean;
  root?: { as?: React.ElementType; className?: string; [dataAttr: `data-${string}`]: string | number | boolean | undefined } & React.ButtonHTMLAttributes<HTMLButtonElement>;
  className?: string;
  style?: React.CSSProperties;
  $$scopeClassName?: string;
  children?: React.ReactNode;
};

const _InspectorSwatchBtn = React.forwardRef<HTMLElement, BaseInspectorSwatchBtnProps>(function _InspectorSwatchBtn(props, ref) {
  const _rootTag = (props.root?.as ?? "button") as React.ElementType;
  const rootClasses = ["_pc_InspectorSwatchBtn_button_38d05f2c_0", props.active ? "v-active" : "", props.$$scopeClassName, props.className, props.root?.className].filter(Boolean).join(" ");
  return (
    <_rootTag ref={ref as React.Ref<never>} type="button" {..._omit(props.root as Record<string, unknown> | undefined, ["as", "className", "style"])} className={rootClasses} style={{ ...props.root?.style, ...props.style }} />
  );
});

export type InspectorSwatchBtnProps = BaseInspectorSwatchBtnProps;
export const InspectorSwatchBtn = React.memo(_InspectorSwatchBtn);

export type BaseInspectorTextInputProps = {
  mono?: boolean;
  root?: { as?: React.ElementType; className?: string; [dataAttr: `data-${string}`]: string | number | boolean | undefined } & React.InputHTMLAttributes<HTMLInputElement>;
  className?: string;
  style?: React.CSSProperties;
  $$scopeClassName?: string;
  children?: React.ReactNode;
};

const _InspectorTextInput = React.forwardRef<HTMLElement, BaseInspectorTextInputProps>(function _InspectorTextInput(props, ref) {
  const _rootTag = (props.root?.as ?? "input") as React.ElementType;
  const rootClasses = ["_pc_InspectorTextInput_input_9d19406f_0", props.mono ? "v-mono" : "", props.$$scopeClassName, props.className, props.root?.className].filter(Boolean).join(" ");
  return (
    <_rootTag ref={ref as React.Ref<never>} placeholder="theme.border · 1px solid" type="text" {..._omit(props.root as Record<string, unknown> | undefined, ["as", "className", "style"])} className={rootClasses} style={{ ...props.root?.style, ...props.style }} />
  );
});

export type InspectorTextInputProps = BaseInspectorTextInputProps;
export const InspectorTextInput = React.memo(_InspectorTextInput);

export type BaseInspectorSeedRowProps = {
  input?: React.ReactNode;
  reroll?: React.ReactNode;
  root?: { as?: React.ElementType; className?: string; [dataAttr: `data-${string}`]: string | number | boolean | undefined } & React.HTMLAttributes<HTMLElement>;
  className?: string;
  style?: React.CSSProperties;
  $$scopeClassName?: string;
  children?: React.ReactNode;
};

const _InspectorSeedRow = React.forwardRef<HTMLElement, BaseInspectorSeedRowProps>(function _InspectorSeedRow(props, ref) {
  const _rootTag = (props.root?.as ?? "div") as React.ElementType;
  const rootClasses = ["_pc_InspectorSeedRow_div_dda02c3c_0", props.$$scopeClassName, props.className, props.root?.className].filter(Boolean).join(" ");
  return (
    <_rootTag ref={ref as React.Ref<never>} {..._omit(props.root as Record<string, unknown> | undefined, ["as", "className", "style"])} className={rootClasses} style={{ ...props.root?.style, ...props.style }}>
      {props.input}
      {props.reroll}
    </_rootTag>
  );
});

export type InspectorSeedRowProps = BaseInspectorSeedRowProps;
export const InspectorSeedRow = React.memo(_InspectorSeedRow);

export type BaseInspectorMicroBtnProps = {
  square?: boolean;
  root?: { as?: React.ElementType; className?: string; [dataAttr: `data-${string}`]: string | number | boolean | undefined } & React.ButtonHTMLAttributes<HTMLButtonElement>;
  className?: string;
  style?: React.CSSProperties;
  $$scopeClassName?: string;
  children?: React.ReactNode;
};

const _InspectorMicroBtn = React.forwardRef<HTMLElement, BaseInspectorMicroBtnProps>(function _InspectorMicroBtn(props, ref) {
  const _rootTag = (props.root?.as ?? "button") as React.ElementType;
  const rootClasses = ["_pc_InspectorMicroBtn_button_10f71c1c_0", props.square ? "v-square" : "", props.$$scopeClassName, props.className, props.root?.className].filter(Boolean).join(" ");
  return (
    <_rootTag ref={ref as React.Ref<never>} type="button" {..._omit(props.root as Record<string, unknown> | undefined, ["as", "className", "style"])} className={rootClasses} style={{ ...props.root?.style, ...props.style }}>
      {props.children}
    </_rootTag>
  );
});

export type InspectorMicroBtnProps = BaseInspectorMicroBtnProps;
export const InspectorMicroBtn = React.memo(_InspectorMicroBtn);

export type BaseInspectorPillGroupProps = {
  root?: { as?: React.ElementType; className?: string; [dataAttr: `data-${string}`]: string | number | boolean | undefined } & React.HTMLAttributes<HTMLElement>;
  className?: string;
  style?: React.CSSProperties;
  $$scopeClassName?: string;
  children?: React.ReactNode;
};

const _InspectorPillGroup = React.forwardRef<HTMLElement, BaseInspectorPillGroupProps>(function _InspectorPillGroup(props, ref) {
  const _rootTag = (props.root?.as ?? "div") as React.ElementType;
  const rootClasses = ["_pc_InspectorPillGroup_div_fc220d89_0", props.$$scopeClassName, props.className, props.root?.className].filter(Boolean).join(" ");
  return (
    <_rootTag ref={ref as React.Ref<never>} {..._omit(props.root as Record<string, unknown> | undefined, ["as", "className", "style"])} className={rootClasses} style={{ ...props.root?.style, ...props.style }}>
      {props.children}
    </_rootTag>
  );
});

export type InspectorPillGroupProps = BaseInspectorPillGroupProps;
export const InspectorPillGroup = React.memo(_InspectorPillGroup);

export type BaseInspectorPillProps = {
  active?: boolean;
  root?: { as?: React.ElementType; className?: string; [dataAttr: `data-${string}`]: string | number | boolean | undefined } & React.ButtonHTMLAttributes<HTMLButtonElement>;
  className?: string;
  style?: React.CSSProperties;
  $$scopeClassName?: string;
  children?: React.ReactNode;
};

const _InspectorPill = React.forwardRef<HTMLElement, BaseInspectorPillProps>(function _InspectorPill(props, ref) {
  const _rootTag = (props.root?.as ?? "button") as React.ElementType;
  const rootClasses = ["_pc_InspectorPill_button_05cd3f21_0", props.active ? "v-active" : "", props.$$scopeClassName, props.className, props.root?.className].filter(Boolean).join(" ");
  return (
    <_rootTag ref={ref as React.Ref<never>} type="button" {..._omit(props.root as Record<string, unknown> | undefined, ["as", "className", "style"])} className={rootClasses} style={{ ...props.root?.style, ...props.style }}>
      {props.children}
    </_rootTag>
  );
});

export type InspectorPillProps = BaseInspectorPillProps;
export const InspectorPill = React.memo(_InspectorPill);

export type BaseInspectorActionBtnProps = {
  accent?: boolean;
  active?: boolean;
  root?: { as?: React.ElementType; className?: string; [dataAttr: `data-${string}`]: string | number | boolean | undefined } & React.ButtonHTMLAttributes<HTMLButtonElement>;
  className?: string;
  style?: React.CSSProperties;
  $$scopeClassName?: string;
  children?: React.ReactNode;
};

const _InspectorActionBtn = React.forwardRef<HTMLElement, BaseInspectorActionBtnProps>(function _InspectorActionBtn(props, ref) {
  const _rootTag = (props.root?.as ?? "button") as React.ElementType;
  const rootClasses = ["_pc_InspectorActionBtn_button_f5a919e6_0", props.accent ? "v-accent" : "", props.active ? "v-active" : "", props.$$scopeClassName, props.className, props.root?.className].filter(Boolean).join(" ");
  return (
    <_rootTag ref={ref as React.Ref<never>} type="button" {..._omit(props.root as Record<string, unknown> | undefined, ["as", "className", "style"])} className={rootClasses} style={{ ...props.root?.style, ...props.style }}>
      {props.children}
    </_rootTag>
  );
});

export type InspectorActionBtnProps = BaseInspectorActionBtnProps;
export const InspectorActionBtn = React.memo(_InspectorActionBtn);

export type BaseInspectorDeclRowProps = {
  name?: React.ReactNode;
  value?: React.ReactNode;
  root?: { as?: React.ElementType; className?: string; [dataAttr: `data-${string}`]: string | number | boolean | undefined } & React.HTMLAttributes<HTMLElement>;
  className?: string;
  style?: React.CSSProperties;
  $$scopeClassName?: string;
  children?: React.ReactNode;
};

const _InspectorDeclRow = React.forwardRef<HTMLElement, BaseInspectorDeclRowProps>(function _InspectorDeclRow(props, ref) {
  const _rootTag = (props.root?.as ?? "div") as React.ElementType;
  const rootClasses = ["_pc_InspectorDeclRow_div_e77dbd33_0", props.$$scopeClassName, props.className, props.root?.className].filter(Boolean).join(" ");
  return (
    <_rootTag ref={ref as React.Ref<never>} {..._omit(props.root as Record<string, unknown> | undefined, ["as", "className", "style"])} className={rootClasses} style={{ ...props.root?.style, ...props.style }}>
      {props.name}
      {props.value}
    </_rootTag>
  );
});

export type InspectorDeclRowProps = BaseInspectorDeclRowProps;
export const InspectorDeclRow = React.memo(_InspectorDeclRow);

export type BaseInspectorOptionalAddRowProps = {
  label?: React.ReactNode;
  plus?: { as?: React.ElementType; className?: string; [dataAttr: `data-${string}`]: string | number | boolean | undefined } & React.HTMLAttributes<HTMLElement>;
  root?: { as?: React.ElementType; className?: string; [dataAttr: `data-${string}`]: string | number | boolean | undefined } & React.ButtonHTMLAttributes<HTMLButtonElement>;
  className?: string;
  style?: React.CSSProperties;
  $$scopeClassName?: string;
  children?: React.ReactNode;
};

const _InspectorOptionalAddRow = React.forwardRef<HTMLElement, BaseInspectorOptionalAddRowProps>(function _InspectorOptionalAddRow(props, ref) {
  const _plusTag = (props.plus?.as ?? "span") as React.ElementType;
  const _rootTag = (props.root?.as ?? "button") as React.ElementType;
  const rootClasses = ["_pc_InspectorOptionalAddRow_button_aa5a02eb_0", props.$$scopeClassName, props.className, props.root?.className].filter(Boolean).join(" ");
  return (
    <_rootTag ref={ref as React.Ref<never>} type="button" {..._omit(props.root as Record<string, unknown> | undefined, ["as", "className", "style"])} className={rootClasses} style={{ ...props.root?.style, ...props.style }}>
      <span className="_pc_InspectorOptionalAddRow_span_d94d4864_0">
        {props.label}
      </span>
      <_plusTag {..._omit(props.plus as Record<string, unknown> | undefined, ["as", "className"])} className={["_pc_InspectorOptionalAddRow_span_3bdbff92_0", props.plus?.className].filter(Boolean).join(" ")}>
        +
      </_plusTag>
    </_rootTag>
  );
});

export type InspectorOptionalAddRowProps = BaseInspectorOptionalAddRowProps;
export const InspectorOptionalAddRow = React.memo(_InspectorOptionalAddRow);

export type BaseInspectorTokenChipBarProps = {
  root?: { as?: React.ElementType; className?: string; [dataAttr: `data-${string}`]: string | number | boolean | undefined } & React.HTMLAttributes<HTMLElement>;
  className?: string;
  style?: React.CSSProperties;
  $$scopeClassName?: string;
  children?: React.ReactNode;
};

const _InspectorTokenChipBar = React.forwardRef<HTMLElement, BaseInspectorTokenChipBarProps>(function _InspectorTokenChipBar(props, ref) {
  const _rootTag = (props.root?.as ?? "div") as React.ElementType;
  const rootClasses = ["_pc_InspectorTokenChipBar_div_8093b4cb_0", props.$$scopeClassName, props.className, props.root?.className].filter(Boolean).join(" ");
  return (
    <_rootTag ref={ref as React.Ref<never>} {..._omit(props.root as Record<string, unknown> | undefined, ["as", "className", "style"])} className={rootClasses} style={{ ...props.root?.style, ...props.style }}>
      {props.children}
    </_rootTag>
  );
});

export type InspectorTokenChipBarProps = BaseInspectorTokenChipBarProps;
export const InspectorTokenChipBar = React.memo(_InspectorTokenChipBar);

export type BaseInspectorTokenChipProps = {
  active?: boolean;
  root?: { as?: React.ElementType; className?: string; [dataAttr: `data-${string}`]: string | number | boolean | undefined } & React.ButtonHTMLAttributes<HTMLButtonElement>;
  className?: string;
  style?: React.CSSProperties;
  $$scopeClassName?: string;
  children?: React.ReactNode;
};

const _InspectorTokenChip = React.forwardRef<HTMLElement, BaseInspectorTokenChipProps>(function _InspectorTokenChip(props, ref) {
  const _rootTag = (props.root?.as ?? "button") as React.ElementType;
  const rootClasses = ["_pc_InspectorTokenChip_button_9f20d1d5_0", props.active ? "v-active" : "", props.$$scopeClassName, props.className, props.root?.className].filter(Boolean).join(" ");
  return (
    <_rootTag ref={ref as React.Ref<never>} type="button" {..._omit(props.root as Record<string, unknown> | undefined, ["as", "className", "style"])} className={rootClasses} style={{ ...props.root?.style, ...props.style }}>
      {props.children}
    </_rootTag>
  );
});

export type InspectorTokenChipProps = BaseInspectorTokenChipProps;
export const InspectorTokenChip = React.memo(_InspectorTokenChip);

export type BaseInspectorLinkToggleProps = {
  active?: boolean;
  root?: { as?: React.ElementType; className?: string; [dataAttr: `data-${string}`]: string | number | boolean | undefined } & React.ButtonHTMLAttributes<HTMLButtonElement>;
  className?: string;
  style?: React.CSSProperties;
  $$scopeClassName?: string;
  children?: React.ReactNode;
};

const _InspectorLinkToggle = React.forwardRef<HTMLElement, BaseInspectorLinkToggleProps>(function _InspectorLinkToggle(props, ref) {
  const _rootTag = (props.root?.as ?? "button") as React.ElementType;
  const rootClasses = ["_pc_InspectorLinkToggle_button_1e17816c_0", props.active ? "v-active" : "", props.$$scopeClassName, props.className, props.root?.className].filter(Boolean).join(" ");
  return (
    <_rootTag ref={ref as React.Ref<never>} type="button" {..._omit(props.root as Record<string, unknown> | undefined, ["as", "className", "style"])} className={rootClasses} style={{ ...props.root?.style, ...props.style }}>
      {props.children}
    </_rootTag>
  );
});

export type InspectorLinkToggleProps = BaseInspectorLinkToggleProps;
export const InspectorLinkToggle = React.memo(_InspectorLinkToggle);

