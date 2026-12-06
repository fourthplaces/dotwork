import React from "react";
import "./left-sidebar.pc.css";

function _omit<T extends Record<string, unknown>>(obj: T | undefined, keys: readonly string[]): Record<string, unknown> {
if (!obj) return {};
const next: Record<string, unknown> = {};
for (const key of Object.keys(obj)) {
if (!keys.includes(key)) next[key] = obj[key];
}
return next;
}

export type BaseSidebarTabBarProps = {
  actions?: React.ReactNode;
  tabs?: React.ReactNode;
  root?: { as?: React.ElementType; className?: string; [dataAttr: `data-${string}`]: string | number | boolean | undefined } & React.HTMLAttributes<HTMLElement>;
  className?: string;
  style?: React.CSSProperties;
  $$scopeClassName?: string;
  children?: React.ReactNode;
};

const _SidebarTabBar = React.forwardRef<HTMLElement, BaseSidebarTabBarProps>(function _SidebarTabBar(props, ref) {
  const _rootTag = (props.root?.as ?? "div") as React.ElementType;
  const rootClasses = ["_pc_SidebarTabBar_div_8d4b2eb4_25", props.$$scopeClassName, props.className, props.root?.className].filter(Boolean).join(" ");
  return (
    <_rootTag ref={ref as React.Ref<never>} {..._omit(props.root as Record<string, unknown> | undefined, ["as", "className", "style"])} className={rootClasses} style={{ ...props.root?.style, ...props.style }}>
      <div className="_pc_SidebarTabBar_div_8d4b2eb4_23">
        {props.tabs}
      </div>
      {props.actions}
    </_rootTag>
  );
});

export type SidebarTabBarProps = BaseSidebarTabBarProps;
export const SidebarTabBar = React.memo(_SidebarTabBar);

export type BaseSidebarTabProps = {
  active?: boolean;
  hovered?: boolean;
  count?: React.ReactNode;
  root?: { as?: React.ElementType; className?: string; [dataAttr: `data-${string}`]: string | number | boolean | undefined } & React.ButtonHTMLAttributes<HTMLButtonElement>;
  className?: string;
  style?: React.CSSProperties;
  $$scopeClassName?: string;
  children?: React.ReactNode;
};

const _SidebarTab = React.forwardRef<HTMLElement, BaseSidebarTabProps>(function _SidebarTab(props, ref) {
  const _rootTag = (props.root?.as ?? "button") as React.ElementType;
  const rootClasses = ["_pc_SidebarTab_button_8d4b2eb4_51", props.active ? "v-active" : "", props.hovered ? "v-hovered" : "", props.$$scopeClassName, props.className, props.root?.className].filter(Boolean).join(" ");
  return (
    <_rootTag ref={ref as React.Ref<never>} type="button" {..._omit(props.root as Record<string, unknown> | undefined, ["as", "className", "style"])} className={rootClasses} style={{ ...props.root?.style, ...props.style }}>
      {props.children}
      {props.count}
    </_rootTag>
  );
});

export type SidebarTabProps = BaseSidebarTabProps;
export const SidebarTab = React.memo(_SidebarTab);

export type BaseComponentDrillBarProps = {
  action?: React.ReactNode;
  back?: React.ReactNode;
  icon?: React.ReactNode;
  title?: React.ReactNode;
  root?: { as?: React.ElementType; className?: string; [dataAttr: `data-${string}`]: string | number | boolean | undefined } & React.HTMLAttributes<HTMLElement>;
  className?: string;
  style?: React.CSSProperties;
  $$scopeClassName?: string;
  children?: React.ReactNode;
};

const _ComponentDrillBar = React.forwardRef<HTMLElement, BaseComponentDrillBarProps>(function _ComponentDrillBar(props, ref) {
  const _rootTag = (props.root?.as ?? "div") as React.ElementType;
  const rootClasses = ["_pc_ComponentDrillBar_div_8d4b2eb4_76", props.$$scopeClassName, props.className, props.root?.className].filter(Boolean).join(" ");
  return (
    <_rootTag ref={ref as React.Ref<never>} {..._omit(props.root as Record<string, unknown> | undefined, ["as", "className", "style"])} className={rootClasses} style={{ ...props.root?.style, ...props.style }}>
      {props.back}
      {props.icon}
      <span className="_pc_ComponentDrillBar_span_8d4b2eb4_74">
        {props.title}
      </span>
      {props.action}
    </_rootTag>
  );
});

export type ComponentDrillBarProps = BaseComponentDrillBarProps;
export const ComponentDrillBar = React.memo(_ComponentDrillBar);

export type BaseLayerRowProps = {
  depth?: string | number;
  kind?: "canvas" | "component" | "instance" | "slot" | "insert" | "element" | "text" | "plane" | "state" | "pass" | "mask" | "input" | "entity";
  selected?: boolean;
  activeCanvas?: boolean;
  emptySlot?: boolean;
  dim?: boolean;
  drop?: "none" | "before" | "inside" | "after";
  hovered?: boolean;
  focused?: boolean;
  actions?: React.ReactNode;
  badge?: React.ReactNode;
  chevron?: React.ReactNode;
  extra?: React.ReactNode;
  guides?: React.ReactNode;
  icon?: React.ReactNode;
  dropLine?: { as?: React.ElementType; className?: string; [dataAttr: `data-${string}`]: string | number | boolean | undefined } & React.HTMLAttributes<HTMLElement>;
  label?: { as?: React.ElementType; className?: string; [dataAttr: `data-${string}`]: string | number | boolean | undefined } & React.HTMLAttributes<HTMLElement>;
  root?: { as?: React.ElementType; className?: string; [dataAttr: `data-${string}`]: string | number | boolean | undefined } & React.HTMLAttributes<HTMLElement>;
  className?: string;
  style?: React.CSSProperties;
  $$scopeClassName?: string;
  children?: React.ReactNode;
};

const _LayerRow = React.forwardRef<HTMLElement, BaseLayerRowProps>(function _LayerRow(props, ref) {
  const _dropLineTag = (props.dropLine?.as ?? "div") as React.ElementType;
  const _labelTag = (props.label?.as ?? "span") as React.ElementType;
  const _rootTag = (props.root?.as ?? "div") as React.ElementType;
  const rootClasses = ["_pc_LayerRow_div_8d4b2eb4_191", `v-${props.kind ?? "canvas"}`, props.selected ? "v-selected" : "", props.activeCanvas ? "v-activeCanvas" : "", props.emptySlot ? "v-emptySlot" : "", props.dim ? "v-dim" : "", `v-${props.drop ?? "none"}`, props.hovered ? "v-hovered" : "", props.focused ? "v-focused" : "", props.$$scopeClassName, props.className, props.root?.className].filter(Boolean).join(" ");
  const rootStyle = {
    ...(props.depth !== undefined ? { "--pc-depth": props.depth } : {}),
    ...props.root?.style,
    ...props.style,
  } as React.CSSProperties;
  return (
    <_rootTag ref={ref as React.Ref<never>} {..._omit(props.root as Record<string, unknown> | undefined, ["as", "className", "style"])} className={rootClasses} style={rootStyle}>
      <_dropLineTag {..._omit(props.dropLine as Record<string, unknown> | undefined, ["as", "className"])} className={["_pc_LayerRow_div_8d4b2eb4_152", props.dropLine?.className].filter(Boolean).join(" ")} />
      {props.guides}
      {props.chevron}
      {props.icon}
      <_labelTag {..._omit(props.label as Record<string, unknown> | undefined, ["as", "className"])} className={["_pc_LayerRow_span_8d4b2eb4_165", props.label?.className].filter(Boolean).join(" ")}>
        {props.children}
      </_labelTag>
      {props.extra}
      {props.badge}
      <div className="_pc_LayerRow_div_8d4b2eb4_190">
        {props.actions}
      </div>
    </_rootTag>
  );
});

export type LayerRowProps = BaseLayerRowProps;
export const LayerRow = React.memo(_LayerRow);

export type BaseComponentDefRowProps = {
  hovered?: boolean;
  focused?: boolean;
  actions?: React.ReactNode;
  icon?: React.ReactNode;
  meta?: React.ReactNode;
  label?: { as?: React.ElementType; className?: string; [dataAttr: `data-${string}`]: string | number | boolean | undefined } & React.HTMLAttributes<HTMLElement>;
  root?: { as?: React.ElementType; className?: string; [dataAttr: `data-${string}`]: string | number | boolean | undefined } & React.HTMLAttributes<HTMLElement>;
  className?: string;
  style?: React.CSSProperties;
  $$scopeClassName?: string;
  children?: React.ReactNode;
};

const _ComponentDefRow = React.forwardRef<HTMLElement, BaseComponentDefRowProps>(function _ComponentDefRow(props, ref) {
  const _labelTag = (props.label?.as ?? "span") as React.ElementType;
  const _rootTag = (props.root?.as ?? "div") as React.ElementType;
  const rootClasses = ["_pc_ComponentDefRow_div_8d4b2eb4_238", props.hovered ? "v-hovered" : "", props.focused ? "v-focused" : "", props.$$scopeClassName, props.className, props.root?.className].filter(Boolean).join(" ");
  return (
    <_rootTag ref={ref as React.Ref<never>} {..._omit(props.root as Record<string, unknown> | undefined, ["as", "className", "style"])} className={rootClasses} style={{ ...props.root?.style, ...props.style }}>
      {props.icon}
      <_labelTag {..._omit(props.label as Record<string, unknown> | undefined, ["as", "className"])} className={["_pc_ComponentDefRow_span_8d4b2eb4_220", props.label?.className].filter(Boolean).join(" ")}>
        {props.children}
      </_labelTag>
      {props.meta}
      <div className="_pc_ComponentDefRow_div_8d4b2eb4_237">
        {props.actions}
      </div>
    </_rootTag>
  );
});

export type ComponentDefRowProps = BaseComponentDefRowProps;
export const ComponentDefRow = React.memo(_ComponentDefRow);

export type BaseRowIconActionProps = {
  tone?: "neutral" | "slot" | "danger";
  hovered?: boolean;
  root?: { as?: React.ElementType; className?: string; [dataAttr: `data-${string}`]: string | number | boolean | undefined } & React.ButtonHTMLAttributes<HTMLButtonElement>;
  className?: string;
  style?: React.CSSProperties;
  $$scopeClassName?: string;
  children?: React.ReactNode;
};

const _RowIconAction = React.forwardRef<HTMLElement, BaseRowIconActionProps>(function _RowIconAction(props, ref) {
  const _rootTag = (props.root?.as ?? "button") as React.ElementType;
  const rootClasses = ["_pc_RowIconAction_button_8d4b2eb4_267", `v-${props.tone ?? "neutral"}`, props.hovered ? "v-hovered" : "", props.$$scopeClassName, props.className, props.root?.className].filter(Boolean).join(" ");
  return (
    <_rootTag ref={ref as React.Ref<never>} type="button" {..._omit(props.root as Record<string, unknown> | undefined, ["as", "className", "style"])} className={rootClasses} style={{ ...props.root?.style, ...props.style }}>
      {props.children}
    </_rootTag>
  );
});

export type RowIconActionProps = BaseRowIconActionProps;
export const RowIconAction = React.memo(_RowIconAction);

