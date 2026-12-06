import React from "react";
import "./right-panel.pc.css";

function _omit<T extends Record<string, unknown>>(obj: T | undefined, keys: readonly string[]): Record<string, unknown> {
if (!obj) return {};
const next: Record<string, unknown> = {};
for (const key of Object.keys(obj)) {
if (!keys.includes(key)) next[key] = obj[key];
}
return next;
}

export type BasePanelTabsHeadProps = {
  actions?: React.ReactNode;
  tabs?: React.ReactNode;
  root?: { as?: React.ElementType; className?: string; [dataAttr: `data-${string}`]: string | number | boolean | undefined } & React.HTMLAttributes<HTMLElement>;
  className?: string;
  style?: React.CSSProperties;
  $$scopeClassName?: string;
  children?: React.ReactNode;
};

const _PanelTabsHead = React.forwardRef<HTMLElement, BasePanelTabsHeadProps>(function _PanelTabsHead(props, ref) {
  const _rootTag = (props.root?.as ?? "header") as React.ElementType;
  const rootClasses = ["_pc_PanelTabsHead_header_e4330dfd_27", props.$$scopeClassName, props.className, props.root?.className].filter(Boolean).join(" ");
  return (
    <_rootTag ref={ref as React.Ref<never>} {..._omit(props.root as Record<string, unknown> | undefined, ["as", "className", "style"])} className={rootClasses} style={{ ...props.root?.style, ...props.style }}>
      <div className="_pc_PanelTabsHead_div_e4330dfd_19">
        {props.tabs}
      </div>
      <div className="_pc_PanelTabsHead_div_e4330dfd_26">
        {props.actions}
      </div>
    </_rootTag>
  );
});

export type PanelTabsHeadProps = BasePanelTabsHeadProps;
export const PanelTabsHead = React.memo(_PanelTabsHead);

export type BasePanelUnderlineTabProps = {
  active?: boolean;
  hovered?: boolean;
  root?: { as?: React.ElementType; className?: string; [dataAttr: `data-${string}`]: string | number | boolean | undefined } & React.ButtonHTMLAttributes<HTMLButtonElement>;
  className?: string;
  style?: React.CSSProperties;
  $$scopeClassName?: string;
  children?: React.ReactNode;
};

const _PanelUnderlineTab = React.forwardRef<HTMLElement, BasePanelUnderlineTabProps>(function _PanelUnderlineTab(props, ref) {
  const _rootTag = (props.root?.as ?? "button") as React.ElementType;
  const rootClasses = ["_pc_PanelUnderlineTab_button_e4330dfd_51", props.active ? "v-active" : "", props.hovered ? "v-hovered" : "", props.$$scopeClassName, props.className, props.root?.className].filter(Boolean).join(" ");
  return (
    <_rootTag ref={ref as React.Ref<never>} type="button" {..._omit(props.root as Record<string, unknown> | undefined, ["as", "className", "style"])} className={rootClasses} style={{ ...props.root?.style, ...props.style }}>
      {props.children}
    </_rootTag>
  );
});

export type PanelUnderlineTabProps = BasePanelUnderlineTabProps;
export const PanelUnderlineTab = React.memo(_PanelUnderlineTab);

export type BaseScopeSubheadProps = {
  root?: { as?: React.ElementType; className?: string; [dataAttr: `data-${string}`]: string | number | boolean | undefined } & React.HTMLAttributes<HTMLElement>;
  className?: string;
  style?: React.CSSProperties;
  $$scopeClassName?: string;
  children?: React.ReactNode;
};

const _ScopeSubhead = React.forwardRef<HTMLElement, BaseScopeSubheadProps>(function _ScopeSubhead(props, ref) {
  const _rootTag = (props.root?.as ?? "div") as React.ElementType;
  const rootClasses = ["_pc_ScopeSubhead_div_e4330dfd_63", props.$$scopeClassName, props.className, props.root?.className].filter(Boolean).join(" ");
  return (
    <_rootTag ref={ref as React.Ref<never>} {..._omit(props.root as Record<string, unknown> | undefined, ["as", "className", "style"])} className={rootClasses} style={{ ...props.root?.style, ...props.style }}>
      {props.children}
    </_rootTag>
  );
});

export type ScopeSubheadProps = BaseScopeSubheadProps;
export const ScopeSubhead = React.memo(_ScopeSubhead);

export type BaseSegmentedPillGroupProps = {
  root?: { as?: React.ElementType; className?: string; [dataAttr: `data-${string}`]: string | number | boolean | undefined } & React.HTMLAttributes<HTMLElement>;
  className?: string;
  style?: React.CSSProperties;
  $$scopeClassName?: string;
  children?: React.ReactNode;
};

const _SegmentedPillGroup = React.forwardRef<HTMLElement, BaseSegmentedPillGroupProps>(function _SegmentedPillGroup(props, ref) {
  const _rootTag = (props.root?.as ?? "div") as React.ElementType;
  const rootClasses = ["_pc_SegmentedPillGroup_div_e4330dfd_74", props.$$scopeClassName, props.className, props.root?.className].filter(Boolean).join(" ");
  return (
    <_rootTag ref={ref as React.Ref<never>} {..._omit(props.root as Record<string, unknown> | undefined, ["as", "className", "style"])} className={rootClasses} style={{ ...props.root?.style, ...props.style }}>
      {props.children}
    </_rootTag>
  );
});

export type SegmentedPillGroupProps = BaseSegmentedPillGroupProps;
export const SegmentedPillGroup = React.memo(_SegmentedPillGroup);

export type BaseSegmentedPillBtnProps = {
  active?: boolean;
  hovered?: boolean;
  root?: { as?: React.ElementType; className?: string; [dataAttr: `data-${string}`]: string | number | boolean | undefined } & React.ButtonHTMLAttributes<HTMLButtonElement>;
  className?: string;
  style?: React.CSSProperties;
  $$scopeClassName?: string;
  children?: React.ReactNode;
};

const _SegmentedPillBtn = React.forwardRef<HTMLElement, BaseSegmentedPillBtnProps>(function _SegmentedPillBtn(props, ref) {
  const _rootTag = (props.root?.as ?? "button") as React.ElementType;
  const rootClasses = ["_pc_SegmentedPillBtn_button_e4330dfd_101", props.active ? "v-active" : "", props.hovered ? "v-hovered" : "", props.$$scopeClassName, props.className, props.root?.className].filter(Boolean).join(" ");
  return (
    <_rootTag ref={ref as React.Ref<never>} type="button" {..._omit(props.root as Record<string, unknown> | undefined, ["as", "className", "style"])} className={rootClasses} style={{ ...props.root?.style, ...props.style }}>
      {props.children}
    </_rootTag>
  );
});

export type SegmentedPillBtnProps = BaseSegmentedPillBtnProps;
export const SegmentedPillBtn = React.memo(_SegmentedPillBtn);

export type BaseCollapsibleSectionProps = {
  open?: boolean;
  inherited?: boolean;
  headHovered?: boolean;
  body?: React.ReactNode;
  chevron?: React.ReactNode;
  summary?: React.ReactNode;
  title?: React.ReactNode;
  head?: { as?: React.ElementType; className?: string; [dataAttr: `data-${string}`]: string | number | boolean | undefined } & React.ButtonHTMLAttributes<HTMLButtonElement>;
  headLeft?: { as?: React.ElementType; className?: string; [dataAttr: `data-${string}`]: string | number | boolean | undefined } & React.HTMLAttributes<HTMLElement>;
  root?: { as?: React.ElementType; className?: string; [dataAttr: `data-${string}`]: string | number | boolean | undefined } & React.HTMLAttributes<HTMLElement>;
  summaryText?: { as?: React.ElementType; className?: string; [dataAttr: `data-${string}`]: string | number | boolean | undefined } & React.HTMLAttributes<HTMLElement>;
  titleText?: { as?: React.ElementType; className?: string; [dataAttr: `data-${string}`]: string | number | boolean | undefined } & React.HTMLAttributes<HTMLElement>;
  className?: string;
  style?: React.CSSProperties;
  $$scopeClassName?: string;
  children?: React.ReactNode;
};

const _CollapsibleSection = React.forwardRef<HTMLElement, BaseCollapsibleSectionProps>(function _CollapsibleSection(props, ref) {
  const _headTag = (props.head?.as ?? "button") as React.ElementType;
  const _headLeftTag = (props.headLeft?.as ?? "span") as React.ElementType;
  const _rootTag = (props.root?.as ?? "section") as React.ElementType;
  const _summaryTextTag = (props.summaryText?.as ?? "span") as React.ElementType;
  const _titleTextTag = (props.titleText?.as ?? "span") as React.ElementType;
  const rootClasses = ["_pc_CollapsibleSection_section_e4330dfd_165", props.open ? "v-open" : "", props.inherited ? "v-inherited" : "", props.headHovered ? "v-headHovered" : "", props.$$scopeClassName, props.className, props.root?.className].filter(Boolean).join(" ");
  return (
    <_rootTag ref={ref as React.Ref<never>} {..._omit(props.root as Record<string, unknown> | undefined, ["as", "className", "style"])} className={rootClasses} style={{ ...props.root?.style, ...props.style }}>
      <_headTag type="button" {..._omit(props.head as Record<string, unknown> | undefined, ["as", "className"])} className={["_pc_CollapsibleSection_button_e4330dfd_160", props.head?.className].filter(Boolean).join(" ")}>
        <_headLeftTag {..._omit(props.headLeft as Record<string, unknown> | undefined, ["as", "className"])} className={["_pc_CollapsibleSection_span_e4330dfd_148", props.headLeft?.className].filter(Boolean).join(" ")}>
          <span className="_pc_CollapsibleSection_span_e4330dfd_140">
            {props.chevron}
          </span>
          <_titleTextTag {..._omit(props.titleText as Record<string, unknown> | undefined, ["as", "className"])} className={["_pc_CollapsibleSection_span_e4330dfd_147", props.titleText?.className].filter(Boolean).join(" ")}>
            {props.title}
          </_titleTextTag>
        </_headLeftTag>
        <_summaryTextTag {..._omit(props.summaryText as Record<string, unknown> | undefined, ["as", "className"])} className={["_pc_CollapsibleSection_span_e4330dfd_159", props.summaryText?.className].filter(Boolean).join(" ")}>
          {props.summary}
        </_summaryTextTag>
      </_headTag>
      <div className="_pc_CollapsibleSection_div_e4330dfd_164">
        {props.body}
      </div>
    </_rootTag>
  );
});

export type CollapsibleSectionProps = BaseCollapsibleSectionProps;
export const CollapsibleSection = React.memo(_CollapsibleSection);

