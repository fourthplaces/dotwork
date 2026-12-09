import React from "react";
import "./tokens.pc.css";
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
    <_rootTag ref={ref as React.Ref<never>} {..._omit(props.root as Record<string, unknown> | undefined, ["as", "className", "style", "children"])} className={rootClasses} style={{ ...props.root?.style, ...props.style }}>
      {props.root?.children !== undefined ? props.root.children : (<>
        {props.children}
      </>)}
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
    <_rootTag ref={ref as React.Ref<never>} {..._omit(props.root as Record<string, unknown> | undefined, ["as", "className", "style", "children"])} className={rootClasses} style={{ ...props.root?.style, ...props.style }}>
      {props.root?.children !== undefined ? props.root.children : (<>
        {props.children}
      </>)}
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
    <_rootTag ref={ref as React.Ref<never>} {..._omit(props.root as Record<string, unknown> | undefined, ["as", "className", "style", "children"])} className={rootClasses} style={{ ...props.root?.style, ...props.style }}>
      {props.root?.children !== undefined ? props.root.children : (<>
        <_headTag type="button" {..._omit(props.head as Record<string, unknown> | undefined, ["as", "className", "children"])} className={["_pc_InspectorSection_button_0ca261e6_0", props.head?.className].filter(Boolean).join(" ")}>
          {props.head?.children !== undefined ? props.head.children : (<>
            <_titleGroupTag {..._omit(props.titleGroup as Record<string, unknown> | undefined, ["as", "className", "children"])} className={["_pc_InspectorSection_span_7debbcd9_0", props.titleGroup?.className].filter(Boolean).join(" ")}>
              {props.titleGroup?.children !== undefined ? props.titleGroup.children : (<>
                <span className="_pc_InspectorSection_span_ae0b8963_0">
                  {props.chevron}
                </span>
                <span className="_pc_InspectorSection_span_ac3655c6_0">
                  {props.title}
                </span>
              </>)}
            </_titleGroupTag>
            <span className="_pc_InspectorSection_span_12998c35_0">
              {props.meta}
            </span>
          </>)}
        </_headTag>
        <_bodyTag {..._omit(props.body as Record<string, unknown> | undefined, ["as", "className", "children"])} className={["_pc_InspectorSection_div_5374ecc3_0", props.body?.className].filter(Boolean).join(" ")}>
          {props.body?.children !== undefined ? props.body.children : (<>
            {props.children}
          </>)}
        </_bodyTag>
      </>)}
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
  error?: boolean;
  warning?: boolean;
  root?: { as?: React.ElementType; className?: string; [dataAttr: `data-${string}`]: string | number | boolean | undefined } & React.HTMLAttributes<HTMLElement>;
  className?: string;
  style?: React.CSSProperties;
  $$scopeClassName?: string;
  children?: React.ReactNode;
};

const _InspectorRow = React.forwardRef<HTMLElement, BaseInspectorRowProps>(function _InspectorRow(props, ref) {
  const _rootTag = (props.root?.as ?? "div") as React.ElementType;
  const rootClasses = ["_pc_InspectorRow_div_44303dbf_0", `v-${props.layout ?? "stack"}`, props.overridden ? "v-overridden" : "", props.tokenized ? "v-tokenized" : "", props.locked ? "v-locked" : "", props.error ? "v-error" : "", props.warning ? "v-warning" : "", props.$$scopeClassName, props.className, props.root?.className].filter(Boolean).join(" ");
  return (
    <_rootTag ref={ref as React.Ref<never>} {..._omit(props.root as Record<string, unknown> | undefined, ["as", "className", "style", "children"])} className={rootClasses} style={{ ...props.root?.style, ...props.style }}>
      {props.root?.children !== undefined ? props.root.children : (<>
        {props.children}
      </>)}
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
    <_rootTag ref={ref as React.Ref<never>} {..._omit(props.root as Record<string, unknown> | undefined, ["as", "className", "style", "children"])} className={rootClasses} style={{ ...props.root?.style, ...props.style }}>
      {props.root?.children !== undefined ? props.root.children : (<>
        <_labelWrapTag {..._omit(props.labelWrap as Record<string, unknown> | undefined, ["as", "className", "children"])} className={["_pc_InspectorRowHeader_div_172269b8_0", props.labelWrap?.className].filter(Boolean).join(" ")}>
          {props.labelWrap?.children !== undefined ? props.labelWrap.children : (<>
            {props.left}
          </>)}
        </_labelWrapTag>
        <_valueWrapTag {..._omit(props.valueWrap as Record<string, unknown> | undefined, ["as", "className", "children"])} className={["_pc_InspectorRowHeader_div_928becef_0", props.valueWrap?.className].filter(Boolean).join(" ")}>
          {props.valueWrap?.children !== undefined ? props.valueWrap.children : (<>
            {props.right}
          </>)}
        </_valueWrapTag>
      </>)}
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
    <_rootTag ref={ref as React.Ref<never>} {..._omit(props.root as Record<string, unknown> | undefined, ["as", "className", "style", "children"])} className={rootClasses} style={{ ...props.root?.style, ...props.style }}>
      {props.root?.children !== undefined ? props.root.children : (<>
        {props.children}
      </>)}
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
    <_rootTag ref={ref as React.Ref<never>} {..._omit(props.root as Record<string, unknown> | undefined, ["as", "className", "style", "children"])} className={rootClasses} style={{ ...props.root?.style, ...props.style }}>
      {props.root?.children !== undefined ? props.root.children : (<>
        {props.children}
      </>)}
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
    <_rootTag ref={ref as React.Ref<never>} type="button" {..._omit(props.root as Record<string, unknown> | undefined, ["as", "className", "style", "children"])} className={rootClasses} style={{ ...props.root?.style, ...props.style }}>
      {props.root?.children !== undefined ? props.root.children : (<>
        {props.children}
      </>)}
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
    <_rootTag ref={ref as React.Ref<never>} {..._omit(props.root as Record<string, unknown> | undefined, ["as", "className", "style", "children"])} className={rootClasses} style={{ ...props.root?.style, ...props.style }}>
      {props.root?.children !== undefined ? props.root.children : (<>
        {props.label}
        {props.action}
      </>)}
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
    <_wrapTag ref={ref as React.Ref<never>} {..._omit(props.wrap as Record<string, unknown> | undefined, ["as", "className", "style", "children"])} className={rootClasses} style={{ ...props.wrap?.style, ...props.style }}>
      {props.wrap?.children !== undefined ? props.wrap.children : (<>
        <_sweetBandTag {..._omit(props.sweetBand as Record<string, unknown> | undefined, ["as", "className"])} className={["_pc_InspectorSlider_div_616902d6_0", props.sweetBand?.className].filter(Boolean).join(" ")} />
        <_rangeTag max="100" min="0" type="range" value="62" {..._omit(props.range as Record<string, unknown> | undefined, ["as", "className"])} className={["_pc_InspectorSlider_input_4abb29f3_0", props.range?.className].filter(Boolean).join(" ")} />
      </>)}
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
    <_rootTag ref={ref as React.Ref<never>} {..._omit(props.root as Record<string, unknown> | undefined, ["as", "className", "style", "children"])} className={rootClasses} style={{ ...props.root?.style, ...props.style }}>
      {props.root?.children !== undefined ? props.root.children : (<>
        <span className="_pc_InspectorNumberBox_span_45196ef3_0">
          {props.prefix}
        </span>
        <_fieldTag placeholder="16" type="text" {..._omit(props.field as Record<string, unknown> | undefined, ["as", "className"])} className={["_pc_InspectorNumberBox_input_89473b2d_0", props.field?.className].filter(Boolean).join(" ")} />
        <span className="_pc_InspectorNumberBox_span_3e7d43dd_0">
          {props.unit}
        </span>
      </>)}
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
    <_rootTag ref={ref as React.Ref<never>} {..._omit(props.root as Record<string, unknown> | undefined, ["as", "className", "style", "children"])} className={rootClasses} style={{ ...props.root?.style, ...props.style }}>
      {props.root?.children !== undefined ? props.root.children : (<>
        {props.children}
      </>)}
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
    <_rootTag ref={ref as React.Ref<never>} {..._omit(props.root as Record<string, unknown> | undefined, ["as", "className", "style", "children"])} className={rootClasses} style={{ ...props.root?.style, ...props.style }}>
      {props.root?.children !== undefined ? props.root.children : (<>
        <_dialTag {..._omit(props.dial as Record<string, unknown> | undefined, ["as", "className", "children"])} className={["_pc_InspectorAngleField_div_860b272c_0", props.dial?.className].filter(Boolean).join(" ")}>
          {props.dial?.children !== undefined ? props.dial.children : (<>
            <_needleTag {..._omit(props.needle as Record<string, unknown> | undefined, ["as", "className"])} className={["_pc_InspectorAngleField_div_5ab21fc3_0", props.needle?.className].filter(Boolean).join(" ")} />
          </>)}
        </_dialTag>
        <_readoutTag {..._omit(props.readout as Record<string, unknown> | undefined, ["as", "className", "children"])} className={["_pc_InspectorAngleField_div_e9f06686_0", props.readout?.className].filter(Boolean).join(" ")}>
          {props.readout?.children !== undefined ? props.readout.children : (<>
            {props.input}
          </>)}
        </_readoutTag>
      </>)}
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
    <_rootTag ref={ref as React.Ref<never>} {..._omit(props.root as Record<string, unknown> | undefined, ["as", "className", "style", "children"])} className={rootClasses} style={{ ...props.root?.style, ...props.style }}>
      {props.root?.children !== undefined ? props.root.children : (<>
        {props.children}
      </>)}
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
    <_rootTag ref={ref as React.Ref<never>} type="button" {..._omit(props.root as Record<string, unknown> | undefined, ["as", "className", "style", "children"])} className={rootClasses} style={{ ...props.root?.style, ...props.style }}>
      {props.root?.children !== undefined ? props.root.children : (<>
        {props.children}
      </>)}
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
    <_rootTag ref={ref as React.Ref<never>} {..._omit(props.root as Record<string, unknown> | undefined, ["as", "className", "style", "children"])} className={rootClasses} style={{ ...props.root?.style, ...props.style }}>
      {props.root?.children !== undefined ? props.root.children : (<>
        {props.children}
      </>)}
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
    <_rootTag ref={ref as React.Ref<never>} type="button" {..._omit(props.root as Record<string, unknown> | undefined, ["as", "className", "style", "children"])} className={rootClasses} style={{ ...props.root?.style, ...props.style }}>
      {props.root?.children !== undefined ? props.root.children : (<>
        <_thumbTag {..._omit(props.thumb as Record<string, unknown> | undefined, ["as", "className"])} className={["_pc_InspectorToggle_span_35a54567_0", props.thumb?.className].filter(Boolean).join(" ")} />
      </>)}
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
    <_rootTag ref={ref as React.Ref<never>} {..._omit(props.root as Record<string, unknown> | undefined, ["as", "className", "style", "children"])} className={rootClasses} style={{ ...props.root?.style, ...props.style }}>
      {props.root?.children !== undefined ? props.root.children : (<>
        <_dotTag {..._omit(props.dot as Record<string, unknown> | undefined, ["as", "className"])} className={["_pc_InspectorColorChip_span_330198f6_0", props.dot?.className].filter(Boolean).join(" ")} />
        <span className="_pc_InspectorColorChip_span_1fb42d94_0">
          {props.hex}
        </span>
        {props.nativeInput}
      </>)}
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
    <_rootTag ref={ref as React.Ref<never>} {..._omit(props.root as Record<string, unknown> | undefined, ["as", "className", "style", "children"])} className={rootClasses} style={{ ...props.root?.style, ...props.style }}>
      {props.root?.children !== undefined ? props.root.children : (<>
        {props.children}
      </>)}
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
    <_rootTag ref={ref as React.Ref<never>} {..._omit(props.root as Record<string, unknown> | undefined, ["as", "className", "style", "children"])} className={rootClasses} style={{ ...props.root?.style, ...props.style }}>
      {props.root?.children !== undefined ? props.root.children : (<>
        {props.input}
        {props.reroll}
      </>)}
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
    <_rootTag ref={ref as React.Ref<never>} type="button" {..._omit(props.root as Record<string, unknown> | undefined, ["as", "className", "style", "children"])} className={rootClasses} style={{ ...props.root?.style, ...props.style }}>
      {props.root?.children !== undefined ? props.root.children : (<>
        {props.children}
      </>)}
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
    <_rootTag ref={ref as React.Ref<never>} {..._omit(props.root as Record<string, unknown> | undefined, ["as", "className", "style", "children"])} className={rootClasses} style={{ ...props.root?.style, ...props.style }}>
      {props.root?.children !== undefined ? props.root.children : (<>
        {props.children}
      </>)}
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
    <_rootTag ref={ref as React.Ref<never>} type="button" {..._omit(props.root as Record<string, unknown> | undefined, ["as", "className", "style", "children"])} className={rootClasses} style={{ ...props.root?.style, ...props.style }}>
      {props.root?.children !== undefined ? props.root.children : (<>
        {props.children}
      </>)}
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
    <_rootTag ref={ref as React.Ref<never>} type="button" {..._omit(props.root as Record<string, unknown> | undefined, ["as", "className", "style", "children"])} className={rootClasses} style={{ ...props.root?.style, ...props.style }}>
      {props.root?.children !== undefined ? props.root.children : (<>
        {props.children}
      </>)}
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
    <_rootTag ref={ref as React.Ref<never>} {..._omit(props.root as Record<string, unknown> | undefined, ["as", "className", "style", "children"])} className={rootClasses} style={{ ...props.root?.style, ...props.style }}>
      {props.root?.children !== undefined ? props.root.children : (<>
        {props.name}
        {props.value}
      </>)}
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
    <_rootTag ref={ref as React.Ref<never>} type="button" {..._omit(props.root as Record<string, unknown> | undefined, ["as", "className", "style", "children"])} className={rootClasses} style={{ ...props.root?.style, ...props.style }}>
      {props.root?.children !== undefined ? props.root.children : (<>
        <span className="_pc_InspectorOptionalAddRow_span_d94d4864_0">
          {props.label}
        </span>
        <_plusTag {..._omit(props.plus as Record<string, unknown> | undefined, ["as", "className", "children"])} className={["_pc_InspectorOptionalAddRow_span_3bdbff92_0", props.plus?.className].filter(Boolean).join(" ")}>
          {props.plus?.children !== undefined ? props.plus.children : (<>
            +
          </>)}
        </_plusTag>
      </>)}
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
    <_rootTag ref={ref as React.Ref<never>} {..._omit(props.root as Record<string, unknown> | undefined, ["as", "className", "style", "children"])} className={rootClasses} style={{ ...props.root?.style, ...props.style }}>
      {props.root?.children !== undefined ? props.root.children : (<>
        {props.children}
      </>)}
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
    <_rootTag ref={ref as React.Ref<never>} type="button" {..._omit(props.root as Record<string, unknown> | undefined, ["as", "className", "style", "children"])} className={rootClasses} style={{ ...props.root?.style, ...props.style }}>
      {props.root?.children !== undefined ? props.root.children : (<>
        {props.children}
      </>)}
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
    <_rootTag ref={ref as React.Ref<never>} type="button" {..._omit(props.root as Record<string, unknown> | undefined, ["as", "className", "style", "children"])} className={rootClasses} style={{ ...props.root?.style, ...props.style }}>
      {props.root?.children !== undefined ? props.root.children : (<>
        {props.children}
      </>)}
    </_rootTag>
  );
});

export type InspectorLinkToggleProps = BaseInspectorLinkToggleProps;
export const InspectorLinkToggle = React.memo(_InspectorLinkToggle);

export type BaseColorFieldTriggerProps = {
  open?: boolean;
  tokenized?: boolean;
  alpha?: React.ReactNode;
  value?: React.ReactNode;
  alphaText?: { as?: React.ElementType; className?: string; [dataAttr: `data-${string}`]: string | number | boolean | undefined } & React.HTMLAttributes<HTMLElement>;
  root?: { as?: React.ElementType; className?: string; [dataAttr: `data-${string}`]: string | number | boolean | undefined } & React.ButtonHTMLAttributes<HTMLButtonElement>;
  swatchBox?: { as?: React.ElementType; className?: string; [dataAttr: `data-${string}`]: string | number | boolean | undefined } & React.HTMLAttributes<HTMLElement>;
  swatchFill?: { as?: React.ElementType; className?: string; [dataAttr: `data-${string}`]: string | number | boolean | undefined } & React.HTMLAttributes<HTMLElement>;
  valueText?: { as?: React.ElementType; className?: string; [dataAttr: `data-${string}`]: string | number | boolean | undefined } & React.HTMLAttributes<HTMLElement>;
  className?: string;
  style?: React.CSSProperties;
  $$scopeClassName?: string;
  children?: React.ReactNode;
};

const _ColorFieldTrigger = React.forwardRef<HTMLElement, BaseColorFieldTriggerProps>(function _ColorFieldTrigger(props, ref) {
  const _alphaTextTag = (props.alphaText?.as ?? "span") as React.ElementType;
  const _rootTag = (props.root?.as ?? "button") as React.ElementType;
  const _swatchBoxTag = (props.swatchBox?.as ?? "span") as React.ElementType;
  const _swatchFillTag = (props.swatchFill?.as ?? "span") as React.ElementType;
  const _valueTextTag = (props.valueText?.as ?? "span") as React.ElementType;
  const rootClasses = ["_pc_ColorFieldTrigger_button_83137902_0", props.open ? "v-open" : "", props.tokenized ? "v-tokenized" : "", props.$$scopeClassName, props.className, props.root?.className].filter(Boolean).join(" ");
  return (
    <_rootTag ref={ref as React.Ref<never>} type="button" {..._omit(props.root as Record<string, unknown> | undefined, ["as", "className", "style", "children"])} className={rootClasses} style={{ ...props.root?.style, ...props.style }}>
      {props.root?.children !== undefined ? props.root.children : (<>
        <_swatchBoxTag {..._omit(props.swatchBox as Record<string, unknown> | undefined, ["as", "className", "children"])} className={["_pc_ColorFieldTrigger_span_af1649c8_0", props.swatchBox?.className].filter(Boolean).join(" ")}>
          {props.swatchBox?.children !== undefined ? props.swatchBox.children : (<>
            <_swatchFillTag {..._omit(props.swatchFill as Record<string, unknown> | undefined, ["as", "className"])} className={["_pc_ColorFieldTrigger_span_fa9e6fe0_0", props.swatchFill?.className].filter(Boolean).join(" ")} />
          </>)}
        </_swatchBoxTag>
        <_valueTextTag {..._omit(props.valueText as Record<string, unknown> | undefined, ["as", "className", "children"])} className={["_pc_ColorFieldTrigger_span_e0c25ca3_0", props.valueText?.className].filter(Boolean).join(" ")}>
          {props.valueText?.children !== undefined ? props.valueText.children : (<>
            {props.value}
          </>)}
        </_valueTextTag>
        <_alphaTextTag {..._omit(props.alphaText as Record<string, unknown> | undefined, ["as", "className", "children"])} className={["_pc_ColorFieldTrigger_span_4734ee12_0", props.alphaText?.className].filter(Boolean).join(" ")}>
          {props.alphaText?.children !== undefined ? props.alphaText.children : (<>
            {props.alpha}
          </>)}
        </_alphaTextTag>
      </>)}
    </_rootTag>
  );
});

export type ColorFieldTriggerProps = BaseColorFieldTriggerProps;
export const ColorFieldTrigger = React.memo(_ColorFieldTrigger);

export type BaseColorPopoverCardProps = {
  root?: { as?: React.ElementType; className?: string; [dataAttr: `data-${string}`]: string | number | boolean | undefined } & React.HTMLAttributes<HTMLElement>;
  className?: string;
  style?: React.CSSProperties;
  $$scopeClassName?: string;
  children?: React.ReactNode;
};

const _ColorPopoverCard = React.forwardRef<HTMLElement, BaseColorPopoverCardProps>(function _ColorPopoverCard(props, ref) {
  const _rootTag = (props.root?.as ?? "div") as React.ElementType;
  const rootClasses = ["_pc_ColorPopoverCard_div_7be3b57e_0", props.$$scopeClassName, props.className, props.root?.className].filter(Boolean).join(" ");
  return (
    <_rootTag ref={ref as React.Ref<never>} {..._omit(props.root as Record<string, unknown> | undefined, ["as", "className", "style", "children"])} className={rootClasses} style={{ ...props.root?.style, ...props.style }}>
      {props.root?.children !== undefined ? props.root.children : (<>
        {props.children}
      </>)}
    </_rootTag>
  );
});

export type ColorPopoverCardProps = BaseColorPopoverCardProps;
export const ColorPopoverCard = React.memo(_ColorPopoverCard);

export type BaseColorPopoverHeadProps = {
  closeIcon?: React.ReactNode;
  left?: React.ReactNode;
  closeBtn?: { as?: React.ElementType; className?: string; [dataAttr: `data-${string}`]: string | number | boolean | undefined } & React.ButtonHTMLAttributes<HTMLButtonElement>;
  root?: { as?: React.ElementType; className?: string; [dataAttr: `data-${string}`]: string | number | boolean | undefined } & React.HTMLAttributes<HTMLElement>;
  titleText?: { as?: React.ElementType; className?: string; [dataAttr: `data-${string}`]: string | number | boolean | undefined } & React.HTMLAttributes<HTMLElement>;
  className?: string;
  style?: React.CSSProperties;
  $$scopeClassName?: string;
  children?: React.ReactNode;
};

const _ColorPopoverHead = React.forwardRef<HTMLElement, BaseColorPopoverHeadProps>(function _ColorPopoverHead(props, ref) {
  const _closeBtnTag = (props.closeBtn?.as ?? "button") as React.ElementType;
  const _rootTag = (props.root?.as ?? "div") as React.ElementType;
  const _titleTextTag = (props.titleText?.as ?? "span") as React.ElementType;
  const rootClasses = ["_pc_ColorPopoverHead_div_e1df5daa_0", props.$$scopeClassName, props.className, props.root?.className].filter(Boolean).join(" ");
  return (
    <_rootTag ref={ref as React.Ref<never>} {..._omit(props.root as Record<string, unknown> | undefined, ["as", "className", "style", "children"])} className={rootClasses} style={{ ...props.root?.style, ...props.style }}>
      {props.root?.children !== undefined ? props.root.children : (<>
        <div className="_pc_ColorPopoverHead_div_9a0f4582_0">
          {props.left}
        </div>
        <_closeBtnTag type="button" {..._omit(props.closeBtn as Record<string, unknown> | undefined, ["as", "className", "children"])} className={["_pc_ColorPopoverHead_button_e84db710_0", props.closeBtn?.className].filter(Boolean).join(" ")}>
          {props.closeBtn?.children !== undefined ? props.closeBtn.children : (<>
            {props.closeIcon}
          </>)}
        </_closeBtnTag>
      </>)}
    </_rootTag>
  );
});

export type ColorPopoverHeadProps = BaseColorPopoverHeadProps;
export const ColorPopoverHead = React.memo(_ColorPopoverHead);

export type BaseColorSvCanvasProps = {
  blackGrad?: { as?: React.ElementType; className?: string; [dataAttr: `data-${string}`]: string | number | boolean | undefined } & React.HTMLAttributes<HTMLElement>;
  root?: { as?: React.ElementType; className?: string; [dataAttr: `data-${string}`]: string | number | boolean | undefined } & React.HTMLAttributes<HTMLElement>;
  thumb?: { as?: React.ElementType; className?: string; [dataAttr: `data-${string}`]: string | number | boolean | undefined } & React.HTMLAttributes<HTMLElement>;
  whiteGrad?: { as?: React.ElementType; className?: string; [dataAttr: `data-${string}`]: string | number | boolean | undefined } & React.HTMLAttributes<HTMLElement>;
  className?: string;
  style?: React.CSSProperties;
  $$scopeClassName?: string;
  children?: React.ReactNode;
};

const _ColorSvCanvas = React.forwardRef<HTMLElement, BaseColorSvCanvasProps>(function _ColorSvCanvas(props, ref) {
  const _blackGradTag = (props.blackGrad?.as ?? "div") as React.ElementType;
  const _rootTag = (props.root?.as ?? "div") as React.ElementType;
  const _thumbTag = (props.thumb?.as ?? "div") as React.ElementType;
  const _whiteGradTag = (props.whiteGrad?.as ?? "div") as React.ElementType;
  const rootClasses = ["_pc_ColorSvCanvas_div_d36b1a58_0", props.$$scopeClassName, props.className, props.root?.className].filter(Boolean).join(" ");
  return (
    <_rootTag ref={ref as React.Ref<never>} {..._omit(props.root as Record<string, unknown> | undefined, ["as", "className", "style", "children"])} className={rootClasses} style={{ ...props.root?.style, ...props.style }}>
      {props.root?.children !== undefined ? props.root.children : (<>
        <_whiteGradTag {..._omit(props.whiteGrad as Record<string, unknown> | undefined, ["as", "className"])} className={["_pc_ColorSvCanvas_div_17306ad5_0", props.whiteGrad?.className].filter(Boolean).join(" ")} />
        <_blackGradTag {..._omit(props.blackGrad as Record<string, unknown> | undefined, ["as", "className"])} className={["_pc_ColorSvCanvas_div_66b66943_0", props.blackGrad?.className].filter(Boolean).join(" ")} />
        <_thumbTag {..._omit(props.thumb as Record<string, unknown> | undefined, ["as", "className"])} className={["_pc_ColorSvCanvas_div_a58cf864_0", props.thumb?.className].filter(Boolean).join(" ")} />
      </>)}
    </_rootTag>
  );
});

export type ColorSvCanvasProps = BaseColorSvCanvasProps;
export const ColorSvCanvas = React.memo(_ColorSvCanvas);

export type BaseColorSliderTrackProps = {
  alpha?: boolean;
  fill?: { as?: React.ElementType; className?: string; [dataAttr: `data-${string}`]: string | number | boolean | undefined } & React.HTMLAttributes<HTMLElement>;
  root?: { as?: React.ElementType; className?: string; [dataAttr: `data-${string}`]: string | number | boolean | undefined } & React.HTMLAttributes<HTMLElement>;
  thumb?: { as?: React.ElementType; className?: string; [dataAttr: `data-${string}`]: string | number | boolean | undefined } & React.HTMLAttributes<HTMLElement>;
  className?: string;
  style?: React.CSSProperties;
  $$scopeClassName?: string;
  children?: React.ReactNode;
};

const _ColorSliderTrack = React.forwardRef<HTMLElement, BaseColorSliderTrackProps>(function _ColorSliderTrack(props, ref) {
  const _fillTag = (props.fill?.as ?? "div") as React.ElementType;
  const _rootTag = (props.root?.as ?? "div") as React.ElementType;
  const _thumbTag = (props.thumb?.as ?? "div") as React.ElementType;
  const rootClasses = ["_pc_ColorSliderTrack_div_4b22d369_0", props.alpha ? "v-alpha" : "", props.$$scopeClassName, props.className, props.root?.className].filter(Boolean).join(" ");
  return (
    <_rootTag ref={ref as React.Ref<never>} {..._omit(props.root as Record<string, unknown> | undefined, ["as", "className", "style", "children"])} className={rootClasses} style={{ ...props.root?.style, ...props.style }}>
      {props.root?.children !== undefined ? props.root.children : (<>
        <_fillTag {..._omit(props.fill as Record<string, unknown> | undefined, ["as", "className"])} className={["_pc_ColorSliderTrack_div_2dad075e_0", props.fill?.className].filter(Boolean).join(" ")} />
        <_thumbTag {..._omit(props.thumb as Record<string, unknown> | undefined, ["as", "className"])} className={["_pc_ColorSliderTrack_div_cd90525d_0", props.thumb?.className].filter(Boolean).join(" ")} />
      </>)}
    </_rootTag>
  );
});

export type ColorSliderTrackProps = BaseColorSliderTrackProps;
export const ColorSliderTrack = React.memo(_ColorSliderTrack);

export type BaseColorToolBtnProps = {
  root?: { as?: React.ElementType; className?: string; [dataAttr: `data-${string}`]: string | number | boolean | undefined } & React.ButtonHTMLAttributes<HTMLButtonElement>;
  className?: string;
  style?: React.CSSProperties;
  $$scopeClassName?: string;
  children?: React.ReactNode;
};

const _ColorToolBtn = React.forwardRef<HTMLElement, BaseColorToolBtnProps>(function _ColorToolBtn(props, ref) {
  const _rootTag = (props.root?.as ?? "button") as React.ElementType;
  const rootClasses = ["_pc_ColorToolBtn_button_b0a14ad8_0", props.$$scopeClassName, props.className, props.root?.className].filter(Boolean).join(" ");
  return (
    <_rootTag ref={ref as React.Ref<never>} type="button" {..._omit(props.root as Record<string, unknown> | undefined, ["as", "className", "style", "children"])} className={rootClasses} style={{ ...props.root?.style, ...props.style }}>
      {props.root?.children !== undefined ? props.root.children : (<>
        {props.children}
      </>)}
    </_rootTag>
  );
});

export type ColorToolBtnProps = BaseColorToolBtnProps;
export const ColorToolBtn = React.memo(_ColorToolBtn);

export type BaseColorGradientBarProps = {
  handles?: React.ReactNode;
  fill?: { as?: React.ElementType; className?: string; [dataAttr: `data-${string}`]: string | number | boolean | undefined } & React.HTMLAttributes<HTMLElement>;
  root?: { as?: React.ElementType; className?: string; [dataAttr: `data-${string}`]: string | number | boolean | undefined } & React.HTMLAttributes<HTMLElement>;
  track?: { as?: React.ElementType; className?: string; [dataAttr: `data-${string}`]: string | number | boolean | undefined } & React.HTMLAttributes<HTMLElement>;
  className?: string;
  style?: React.CSSProperties;
  $$scopeClassName?: string;
  children?: React.ReactNode;
};

const _ColorGradientBar = React.forwardRef<HTMLElement, BaseColorGradientBarProps>(function _ColorGradientBar(props, ref) {
  const _fillTag = (props.fill?.as ?? "div") as React.ElementType;
  const _rootTag = (props.root?.as ?? "div") as React.ElementType;
  const _trackTag = (props.track?.as ?? "div") as React.ElementType;
  const rootClasses = ["_pc_ColorGradientBar_div_b6451cb4_0", props.$$scopeClassName, props.className, props.root?.className].filter(Boolean).join(" ");
  return (
    <_rootTag ref={ref as React.Ref<never>} {..._omit(props.root as Record<string, unknown> | undefined, ["as", "className", "style", "children"])} className={rootClasses} style={{ ...props.root?.style, ...props.style }}>
      {props.root?.children !== undefined ? props.root.children : (<>
        <_trackTag {..._omit(props.track as Record<string, unknown> | undefined, ["as", "className", "children"])} className={["_pc_ColorGradientBar_div_2a0ca126_0", props.track?.className].filter(Boolean).join(" ")}>
          {props.track?.children !== undefined ? props.track.children : (<>
            <_fillTag {..._omit(props.fill as Record<string, unknown> | undefined, ["as", "className"])} className={["_pc_ColorGradientBar_div_9e35be20_0", props.fill?.className].filter(Boolean).join(" ")} />
          </>)}
        </_trackTag>
        {props.handles}
      </>)}
    </_rootTag>
  );
});

export type ColorGradientBarProps = BaseColorGradientBarProps;
export const ColorGradientBar = React.memo(_ColorGradientBar);

export type BaseColorGradientStopHandleProps = {
  active?: boolean;
  chip?: { as?: React.ElementType; className?: string; [dataAttr: `data-${string}`]: string | number | boolean | undefined } & React.HTMLAttributes<HTMLElement>;
  root?: { as?: React.ElementType; className?: string; [dataAttr: `data-${string}`]: string | number | boolean | undefined } & React.ButtonHTMLAttributes<HTMLButtonElement>;
  className?: string;
  style?: React.CSSProperties;
  $$scopeClassName?: string;
  children?: React.ReactNode;
};

const _ColorGradientStopHandle = React.forwardRef<HTMLElement, BaseColorGradientStopHandleProps>(function _ColorGradientStopHandle(props, ref) {
  const _chipTag = (props.chip?.as ?? "span") as React.ElementType;
  const _rootTag = (props.root?.as ?? "button") as React.ElementType;
  const rootClasses = ["_pc_ColorGradientStopHandle_button_1cfa8bdc_0", props.active ? "v-active" : "", props.$$scopeClassName, props.className, props.root?.className].filter(Boolean).join(" ");
  return (
    <_rootTag ref={ref as React.Ref<never>} type="button" {..._omit(props.root as Record<string, unknown> | undefined, ["as", "className", "style", "children"])} className={rootClasses} style={{ ...props.root?.style, ...props.style }}>
      {props.root?.children !== undefined ? props.root.children : (<>
        <_chipTag {..._omit(props.chip as Record<string, unknown> | undefined, ["as", "className"])} className={["_pc_ColorGradientStopHandle_span_3e816978_0", props.chip?.className].filter(Boolean).join(" ")} />
      </>)}
    </_rootTag>
  );
});

export type ColorGradientStopHandleProps = BaseColorGradientStopHandleProps;
export const ColorGradientStopHandle = React.memo(_ColorGradientStopHandle);

export type BaseColorTokensSectionProps = {
  action?: React.ReactNode;
  saveForm?: React.ReactNode;
  swatches?: React.ReactNode;
  title?: React.ReactNode;
  head?: { as?: React.ElementType; className?: string; [dataAttr: `data-${string}`]: string | number | boolean | undefined } & React.HTMLAttributes<HTMLElement>;
  root?: { as?: React.ElementType; className?: string; [dataAttr: `data-${string}`]: string | number | boolean | undefined } & React.HTMLAttributes<HTMLElement>;
  className?: string;
  style?: React.CSSProperties;
  $$scopeClassName?: string;
  children?: React.ReactNode;
};

const _ColorTokensSection = React.forwardRef<HTMLElement, BaseColorTokensSectionProps>(function _ColorTokensSection(props, ref) {
  const _headTag = (props.head?.as ?? "div") as React.ElementType;
  const _rootTag = (props.root?.as ?? "div") as React.ElementType;
  const rootClasses = ["_pc_ColorTokensSection_div_8a6d3928_0", props.$$scopeClassName, props.className, props.root?.className].filter(Boolean).join(" ");
  return (
    <_rootTag ref={ref as React.Ref<never>} {..._omit(props.root as Record<string, unknown> | undefined, ["as", "className", "style", "children"])} className={rootClasses} style={{ ...props.root?.style, ...props.style }}>
      {props.root?.children !== undefined ? props.root.children : (<>
        <_headTag {..._omit(props.head as Record<string, unknown> | undefined, ["as", "className", "children"])} className={["_pc_ColorTokensSection_div_42d7e73f_0", props.head?.className].filter(Boolean).join(" ")}>
          {props.head?.children !== undefined ? props.head.children : (<>
            <span className="_pc_ColorTokensSection_span_bbee35da_0">
              {props.title}
            </span>
            {props.action}
          </>)}
        </_headTag>
        <div className="_pc_ColorTokensSection_div_ba86b029_0">
          {props.swatches}
        </div>
        {props.saveForm}
      </>)}
    </_rootTag>
  );
});

export type ColorTokensSectionProps = BaseColorTokensSectionProps;
export const ColorTokensSection = React.memo(_ColorTokensSection);

export type BaseColorTokenSwatchProps = {
  active?: boolean;
  fill?: { as?: React.ElementType; className?: string; [dataAttr: `data-${string}`]: string | number | boolean | undefined } & React.HTMLAttributes<HTMLElement>;
  root?: { as?: React.ElementType; className?: string; [dataAttr: `data-${string}`]: string | number | boolean | undefined } & React.ButtonHTMLAttributes<HTMLButtonElement>;
  className?: string;
  style?: React.CSSProperties;
  $$scopeClassName?: string;
  children?: React.ReactNode;
};

const _ColorTokenSwatch = React.forwardRef<HTMLElement, BaseColorTokenSwatchProps>(function _ColorTokenSwatch(props, ref) {
  const _fillTag = (props.fill?.as ?? "span") as React.ElementType;
  const _rootTag = (props.root?.as ?? "button") as React.ElementType;
  const rootClasses = ["_pc_ColorTokenSwatch_button_30b78189_0", props.active ? "v-active" : "", props.$$scopeClassName, props.className, props.root?.className].filter(Boolean).join(" ");
  return (
    <_rootTag ref={ref as React.Ref<never>} type="button" {..._omit(props.root as Record<string, unknown> | undefined, ["as", "className", "style", "children"])} className={rootClasses} style={{ ...props.root?.style, ...props.style }}>
      {props.root?.children !== undefined ? props.root.children : (<>
        <_fillTag {..._omit(props.fill as Record<string, unknown> | undefined, ["as", "className"])} className={["_pc_ColorTokenSwatch_span_7b535e6e_0", props.fill?.className].filter(Boolean).join(" ")} />
      </>)}
    </_rootTag>
  );
});

export type ColorTokenSwatchProps = BaseColorTokenSwatchProps;
export const ColorTokenSwatch = React.memo(_ColorTokenSwatch);

export type BaseColorSaveTokenBtnProps = {
  active?: boolean;
  root?: { as?: React.ElementType; className?: string; [dataAttr: `data-${string}`]: string | number | boolean | undefined } & React.ButtonHTMLAttributes<HTMLButtonElement>;
  className?: string;
  style?: React.CSSProperties;
  $$scopeClassName?: string;
  children?: React.ReactNode;
};

const _ColorSaveTokenBtn = React.forwardRef<HTMLElement, BaseColorSaveTokenBtnProps>(function _ColorSaveTokenBtn(props, ref) {
  const _rootTag = (props.root?.as ?? "button") as React.ElementType;
  const rootClasses = ["_pc_ColorSaveTokenBtn_button_84597a00_0", props.active ? "v-active" : "", props.$$scopeClassName, props.className, props.root?.className].filter(Boolean).join(" ");
  return (
    <_rootTag ref={ref as React.Ref<never>} type="button" {..._omit(props.root as Record<string, unknown> | undefined, ["as", "className", "style", "children"])} className={rootClasses} style={{ ...props.root?.style, ...props.style }}>
      {props.root?.children !== undefined ? props.root.children : (<>
        {props.children}
      </>)}
    </_rootTag>
  );
});

export type ColorSaveTokenBtnProps = BaseColorSaveTokenBtnProps;
export const ColorSaveTokenBtn = React.memo(_ColorSaveTokenBtn);

export type BaseInspectorInlineDiagnosticProps = {
  tone?: "error" | "warning";
  hint?: React.ReactNode;
  message?: { as?: React.ElementType; className?: string; [dataAttr: `data-${string}`]: string | number | boolean | undefined } & React.HTMLAttributes<HTMLElement>;
  root?: { as?: React.ElementType; className?: string; [dataAttr: `data-${string}`]: string | number | boolean | undefined } & React.HTMLAttributes<HTMLElement>;
  className?: string;
  style?: React.CSSProperties;
  $$scopeClassName?: string;
  children?: React.ReactNode;
};

const _InspectorInlineDiagnostic = React.forwardRef<HTMLElement, BaseInspectorInlineDiagnosticProps>(function _InspectorInlineDiagnostic(props, ref) {
  const _messageTag = (props.message?.as ?? "div") as React.ElementType;
  const _rootTag = (props.root?.as ?? "div") as React.ElementType;
  const rootClasses = ["_pc_InspectorInlineDiagnostic_div_eb1c56ed_0", `v-${props.tone ?? "error"}`, props.$$scopeClassName, props.className, props.root?.className].filter(Boolean).join(" ");
  return (
    <_rootTag ref={ref as React.Ref<never>} {..._omit(props.root as Record<string, unknown> | undefined, ["as", "className", "style", "children"])} className={rootClasses} style={{ ...props.root?.style, ...props.style }}>
      {props.root?.children !== undefined ? props.root.children : (<>
        <_messageTag {..._omit(props.message as Record<string, unknown> | undefined, ["as", "className", "children"])} className={["_pc_InspectorInlineDiagnostic_div_6a9f61d7_0", props.message?.className].filter(Boolean).join(" ")}>
          {props.message?.children !== undefined ? props.message.children : (<>
            {props.children}
          </>)}
        </_messageTag>
        <div className="_pc_InspectorInlineDiagnostic_div_b8c03f19_0">
          {props.hint}
        </div>
      </>)}
    </_rootTag>
  );
});

export type InspectorInlineDiagnosticProps = BaseInspectorInlineDiagnosticProps;
export const InspectorInlineDiagnostic = React.memo(_InspectorInlineDiagnostic);

export type BaseInspectorDiagStepBtnProps = {
  root?: { as?: React.ElementType; className?: string; [dataAttr: `data-${string}`]: string | number | boolean | undefined } & React.ButtonHTMLAttributes<HTMLButtonElement>;
  className?: string;
  style?: React.CSSProperties;
  $$scopeClassName?: string;
  children?: React.ReactNode;
};

const _InspectorDiagStepBtn = React.forwardRef<HTMLElement, BaseInspectorDiagStepBtnProps>(function _InspectorDiagStepBtn(props, ref) {
  const _rootTag = (props.root?.as ?? "button") as React.ElementType;
  const rootClasses = ["_pc_InspectorDiagStepBtn_button_fed8e8dd_0", props.$$scopeClassName, props.className, props.root?.className].filter(Boolean).join(" ");
  return (
    <_rootTag ref={ref as React.Ref<never>} type="button" {..._omit(props.root as Record<string, unknown> | undefined, ["as", "className", "style", "children"])} className={rootClasses} style={{ ...props.root?.style, ...props.style }}>
      {props.root?.children !== undefined ? props.root.children : (<>
        {props.children}
      </>)}
    </_rootTag>
  );
});

export type InspectorDiagStepBtnProps = BaseInspectorDiagStepBtnProps;
export const InspectorDiagStepBtn = React.memo(_InspectorDiagStepBtn);

export type BaseInspectorDiagItemRowProps = {
  tone?: "error" | "warning";
  active?: boolean;
  hint?: React.ReactNode;
  meta?: React.ReactNode;
  body?: { as?: React.ElementType; className?: string; [dataAttr: `data-${string}`]: string | number | boolean | undefined } & React.HTMLAttributes<HTMLElement>;
  root?: { as?: React.ElementType; className?: string; [dataAttr: `data-${string}`]: string | number | boolean | undefined } & React.ButtonHTMLAttributes<HTMLButtonElement>;
  className?: string;
  style?: React.CSSProperties;
  $$scopeClassName?: string;
  children?: React.ReactNode;
};

const _InspectorDiagItemRow = React.forwardRef<HTMLElement, BaseInspectorDiagItemRowProps>(function _InspectorDiagItemRow(props, ref) {
  const _bodyTag = (props.body?.as ?? "div") as React.ElementType;
  const _rootTag = (props.root?.as ?? "button") as React.ElementType;
  const rootClasses = ["_pc_InspectorDiagItemRow_button_c22b5f64_0", `v-${props.tone ?? "error"}`, props.active ? "v-active" : "", props.$$scopeClassName, props.className, props.root?.className].filter(Boolean).join(" ");
  return (
    <_rootTag ref={ref as React.Ref<never>} type="button" {..._omit(props.root as Record<string, unknown> | undefined, ["as", "className", "style", "children"])} className={rootClasses} style={{ ...props.root?.style, ...props.style }}>
      {props.root?.children !== undefined ? props.root.children : (<>
        <div className="_pc_InspectorDiagItemRow_div_e4534a16_0">
          {props.meta}
        </div>
        <_bodyTag {..._omit(props.body as Record<string, unknown> | undefined, ["as", "className", "children"])} className={["_pc_InspectorDiagItemRow_div_5dad5f33_0", props.body?.className].filter(Boolean).join(" ")}>
          {props.body?.children !== undefined ? props.body.children : (<>
            {props.children}
          </>)}
        </_bodyTag>
        <div className="_pc_InspectorDiagItemRow_div_36a1c52a_0">
          {props.hint}
        </div>
      </>)}
    </_rootTag>
  );
});

export type InspectorDiagItemRowProps = BaseInspectorDiagItemRowProps;
export const InspectorDiagItemRow = React.memo(_InspectorDiagItemRow);

export type BaseInspectorDiagnosticsBannerProps = {
  tone?: "error" | "warning";
  controls?: React.ReactNode;
  summary?: React.ReactNode;
  header?: { as?: React.ElementType; className?: string; [dataAttr: `data-${string}`]: string | number | boolean | undefined } & React.HTMLAttributes<HTMLElement>;
  list?: { as?: React.ElementType; className?: string; [dataAttr: `data-${string}`]: string | number | boolean | undefined } & React.HTMLAttributes<HTMLElement>;
  root?: { as?: React.ElementType; className?: string; [dataAttr: `data-${string}`]: string | number | boolean | undefined } & React.HTMLAttributes<HTMLElement>;
  className?: string;
  style?: React.CSSProperties;
  $$scopeClassName?: string;
  children?: React.ReactNode;
};

const _InspectorDiagnosticsBanner = React.forwardRef<HTMLElement, BaseInspectorDiagnosticsBannerProps>(function _InspectorDiagnosticsBanner(props, ref) {
  const _headerTag = (props.header?.as ?? "div") as React.ElementType;
  const _listTag = (props.list?.as ?? "div") as React.ElementType;
  const _rootTag = (props.root?.as ?? "div") as React.ElementType;
  const rootClasses = ["_pc_InspectorDiagnosticsBanner_div_d857d519_0", `v-${props.tone ?? "error"}`, props.$$scopeClassName, props.className, props.root?.className].filter(Boolean).join(" ");
  return (
    <_rootTag ref={ref as React.Ref<never>} {..._omit(props.root as Record<string, unknown> | undefined, ["as", "className", "style", "children"])} className={rootClasses} style={{ ...props.root?.style, ...props.style }}>
      {props.root?.children !== undefined ? props.root.children : (<>
        <_headerTag {..._omit(props.header as Record<string, unknown> | undefined, ["as", "className", "children"])} className={["_pc_InspectorDiagnosticsBanner_div_bb6b25a5_0", props.header?.className].filter(Boolean).join(" ")}>
          {props.header?.children !== undefined ? props.header.children : (<>
            <div className="_pc_InspectorDiagnosticsBanner_div_d1fda213_0">
              {props.summary}
            </div>
            <div className="_pc_InspectorDiagnosticsBanner_div_5ccb0f17_0">
              {props.controls}
            </div>
          </>)}
        </_headerTag>
        <_listTag {..._omit(props.list as Record<string, unknown> | undefined, ["as", "className", "children"])} className={["_pc_InspectorDiagnosticsBanner_div_0b2a11b8_0", props.list?.className].filter(Boolean).join(" ")}>
          {props.list?.children !== undefined ? props.list.children : (<>
            {props.children}
          </>)}
        </_listTag>
      </>)}
    </_rootTag>
  );
});

export type InspectorDiagnosticsBannerProps = BaseInspectorDiagnosticsBannerProps;
export const InspectorDiagnosticsBanner = React.memo(_InspectorDiagnosticsBanner);

