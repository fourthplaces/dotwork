import React from "react";
import "./primitives.pc.css";

function _omit<T extends Record<string, unknown>>(obj: T | undefined, keys: readonly string[]): Record<string, unknown> {
if (!obj) return {};
const next: Record<string, unknown> = {};
for (const key of Object.keys(obj)) {
if (!keys.includes(key)) next[key] = obj[key];
}
return next;
}

export type BaseBadgePillProps = {
  tone?: "neutral" | "slot" | "active" | "component";
  root?: { as?: React.ElementType; className?: string; [dataAttr: `data-${string}`]: string | number | boolean | undefined } & React.HTMLAttributes<HTMLElement>;
  className?: string;
  style?: React.CSSProperties;
  $$scopeClassName?: string;
  children?: React.ReactNode;
};

const _BadgePill = React.forwardRef<HTMLElement, BaseBadgePillProps>(function _BadgePill(props, ref) {
  const _rootTag = (props.root?.as ?? "span") as React.ElementType;
  const rootClasses = ["_pc_BadgePill_span_0bffe582_26", `v-${props.tone ?? "neutral"}`, props.$$scopeClassName, props.className, props.root?.className].filter(Boolean).join(" ");
  return (
    <_rootTag ref={ref as React.Ref<never>} {..._omit(props.root as Record<string, unknown> | undefined, ["as", "className", "style"])} className={rootClasses} style={{ ...props.root?.style, ...props.style }}>
      {props.children}
    </_rootTag>
  );
});

export type BadgePillProps = BaseBadgePillProps;
export const BadgePill = React.memo(_BadgePill);

export type BasePopoverSurfaceProps = {
  placement?: "absolute" | "fixed" | "centered";
  root?: { as?: React.ElementType; className?: string; [dataAttr: `data-${string}`]: string | number | boolean | undefined } & React.HTMLAttributes<HTMLElement>;
  className?: string;
  style?: React.CSSProperties;
  $$scopeClassName?: string;
  children?: React.ReactNode;
};

const _PopoverSurface = React.forwardRef<HTMLElement, BasePopoverSurfaceProps>(function _PopoverSurface(props, ref) {
  const _rootTag = (props.root?.as ?? "div") as React.ElementType;
  const rootClasses = ["_pc_PopoverSurface_div_0bffe582_61", `v-${props.placement ?? "absolute"}`, props.$$scopeClassName, props.className, props.root?.className].filter(Boolean).join(" ");
  return (
    <_rootTag ref={ref as React.Ref<never>} {..._omit(props.root as Record<string, unknown> | undefined, ["as", "className", "style"])} className={rootClasses} style={{ ...props.root?.style, ...props.style }}>
      {props.children}
    </_rootTag>
  );
});

export type PopoverSurfaceProps = BasePopoverSurfaceProps;
export const PopoverSurface = React.memo(_PopoverSurface);

export type BaseMenuRowProps = {
  active?: boolean;
  danger?: boolean;
  hovered?: boolean;
  icon?: React.ReactNode;
  meta?: React.ReactNode;
  label?: { as?: React.ElementType; className?: string; [dataAttr: `data-${string}`]: string | number | boolean | undefined } & React.HTMLAttributes<HTMLElement>;
  root?: { as?: React.ElementType; className?: string; [dataAttr: `data-${string}`]: string | number | boolean | undefined } & React.ButtonHTMLAttributes<HTMLButtonElement>;
  className?: string;
  style?: React.CSSProperties;
  $$scopeClassName?: string;
  children?: React.ReactNode;
};

const _MenuRow = React.forwardRef<HTMLElement, BaseMenuRowProps>(function _MenuRow(props, ref) {
  const _labelTag = (props.label?.as ?? "span") as React.ElementType;
  const _rootTag = (props.root?.as ?? "button") as React.ElementType;
  const rootClasses = ["_pc_MenuRow_button_0bffe582_102", props.active ? "v-active" : "", props.danger ? "v-danger" : "", props.hovered ? "v-hovered" : "", props.$$scopeClassName, props.className, props.root?.className].filter(Boolean).join(" ");
  return (
    <_rootTag ref={ref as React.Ref<never>} type="button" {..._omit(props.root as Record<string, unknown> | undefined, ["as", "className", "style"])} className={rootClasses} style={{ ...props.root?.style, ...props.style }}>
      {props.icon}
      <_labelTag {..._omit(props.label as Record<string, unknown> | undefined, ["as", "className"])} className={["_pc_MenuRow_span_0bffe582_100", props.label?.className].filter(Boolean).join(" ")}>
        {props.children}
      </_labelTag>
      {props.meta}
    </_rootTag>
  );
});

export type MenuRowProps = BaseMenuRowProps;
export const MenuRow = React.memo(_MenuRow);

export type BaseMenuDividerProps = {
  root?: { as?: React.ElementType; className?: string; [dataAttr: `data-${string}`]: string | number | boolean | undefined } & React.HTMLAttributes<HTMLElement>;
  className?: string;
  style?: React.CSSProperties;
  $$scopeClassName?: string;
  children?: React.ReactNode;
};

const _MenuDivider = React.forwardRef<HTMLElement, BaseMenuDividerProps>(function _MenuDivider(props, ref) {
  const _rootTag = (props.root?.as ?? "div") as React.ElementType;
  const rootClasses = ["_pc_MenuDivider_div_0bffe582_108", props.$$scopeClassName, props.className, props.root?.className].filter(Boolean).join(" ");
  return (
    <_rootTag ref={ref as React.Ref<never>} {..._omit(props.root as Record<string, unknown> | undefined, ["as", "className", "style"])} className={rootClasses} style={{ ...props.root?.style, ...props.style }} />
  );
});

export type MenuDividerProps = BaseMenuDividerProps;
export const MenuDivider = React.memo(_MenuDivider);

export type BaseMenuHeadingProps = {
  root?: { as?: React.ElementType; className?: string; [dataAttr: `data-${string}`]: string | number | boolean | undefined } & React.HTMLAttributes<HTMLElement>;
  className?: string;
  style?: React.CSSProperties;
  $$scopeClassName?: string;
  children?: React.ReactNode;
};

const _MenuHeading = React.forwardRef<HTMLElement, BaseMenuHeadingProps>(function _MenuHeading(props, ref) {
  const _rootTag = (props.root?.as ?? "div") as React.ElementType;
  const rootClasses = ["_pc_MenuHeading_div_0bffe582_117", props.$$scopeClassName, props.className, props.root?.className].filter(Boolean).join(" ");
  return (
    <_rootTag ref={ref as React.Ref<never>} {..._omit(props.root as Record<string, unknown> | undefined, ["as", "className", "style"])} className={rootClasses} style={{ ...props.root?.style, ...props.style }}>
      {props.children}
    </_rootTag>
  );
});

export type MenuHeadingProps = BaseMenuHeadingProps;
export const MenuHeading = React.memo(_MenuHeading);

