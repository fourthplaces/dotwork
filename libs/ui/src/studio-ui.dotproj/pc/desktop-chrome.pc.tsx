import React from "react";
import "./tokens.pc.css";
import "./desktop-chrome.pc.css";

function _omit<T extends Record<string, unknown>>(obj: T | undefined, keys: readonly string[]): Record<string, unknown> {
if (!obj) return {};
const next: Record<string, unknown> = {};
for (const key of Object.keys(obj)) {
if (!keys.includes(key)) next[key] = obj[key];
}
return next;
}

export type BaseDesktopTabBarProps = {
  root?: { as?: React.ElementType; className?: string; [dataAttr: `data-${string}`]: string | number | boolean | undefined } & React.HTMLAttributes<HTMLElement>;
  className?: string;
  style?: React.CSSProperties;
  $$scopeClassName?: string;
  children?: React.ReactNode;
};

const _DesktopTabBar = React.forwardRef<HTMLElement, BaseDesktopTabBarProps>(function _DesktopTabBar(props, ref) {
  const _rootTag = (props.root?.as ?? "header") as React.ElementType;
  const rootClasses = ["_pc_DesktopTabBar_header_a4a4a961_0", props.$$scopeClassName, props.className, props.root?.className].filter(Boolean).join(" ");
  return (
    <_rootTag ref={ref as React.Ref<never>} {..._omit(props.root as Record<string, unknown> | undefined, ["as", "className", "style", "children"])} className={rootClasses} style={{ ...props.root?.style, ...props.style }}>
      {props.root?.children !== undefined ? props.root.children : (<>
        {props.children}
      </>)}
    </_rootTag>
  );
});

export type DesktopTabBarProps = BaseDesktopTabBarProps;
export const DesktopTabBar = React.memo(_DesktopTabBar);

export type BaseDesktopTabProps = {
  active?: boolean;
  dirty?: boolean;
  hovered?: boolean;
  close?: React.ReactNode;
  root?: { as?: React.ElementType; className?: string; [dataAttr: `data-${string}`]: string | number | boolean | undefined } & React.HTMLAttributes<HTMLElement>;
  className?: string;
  style?: React.CSSProperties;
  $$scopeClassName?: string;
  children?: React.ReactNode;
};

const _DesktopTab = React.forwardRef<HTMLElement, BaseDesktopTabProps>(function _DesktopTab(props, ref) {
  const _rootTag = (props.root?.as ?? "div") as React.ElementType;
  const rootClasses = ["_pc_DesktopTab_div_34f082c2_0", props.active ? "v-active" : "", props.dirty ? "v-dirty" : "", props.hovered ? "v-hovered" : "", props.$$scopeClassName, props.className, props.root?.className].filter(Boolean).join(" ");
  return (
    <_rootTag ref={ref as React.Ref<never>} {..._omit(props.root as Record<string, unknown> | undefined, ["as", "className", "style", "children"])} className={rootClasses} style={{ ...props.root?.style, ...props.style }}>
      {props.root?.children !== undefined ? props.root.children : (<>
        {props.children}
        {props.close}
      </>)}
    </_rootTag>
  );
});

export type DesktopTabProps = BaseDesktopTabProps;
export const DesktopTab = React.memo(_DesktopTab);

export type BaseDesktopActionBtnProps = {
  active?: boolean;
  primary?: boolean;
  hovered?: boolean;
  root?: { as?: React.ElementType; className?: string; [dataAttr: `data-${string}`]: string | number | boolean | undefined } & React.ButtonHTMLAttributes<HTMLButtonElement>;
  className?: string;
  style?: React.CSSProperties;
  $$scopeClassName?: string;
  children?: React.ReactNode;
};

const _DesktopActionBtn = React.forwardRef<HTMLElement, BaseDesktopActionBtnProps>(function _DesktopActionBtn(props, ref) {
  const _rootTag = (props.root?.as ?? "button") as React.ElementType;
  const rootClasses = ["_pc_DesktopActionBtn_button_6e78e42c_0", props.active ? "v-active" : "", props.primary ? "v-primary" : "", props.hovered ? "v-hovered" : "", props.$$scopeClassName, props.className, props.root?.className].filter(Boolean).join(" ");
  return (
    <_rootTag ref={ref as React.Ref<never>} type="button" {..._omit(props.root as Record<string, unknown> | undefined, ["as", "className", "style", "children"])} className={rootClasses} style={{ ...props.root?.style, ...props.style }}>
      {props.root?.children !== undefined ? props.root.children : (<>
        {props.children}
      </>)}
    </_rootTag>
  );
});

export type DesktopActionBtnProps = BaseDesktopActionBtnProps;
export const DesktopActionBtn = React.memo(_DesktopActionBtn);

export type BaseExportPopoverCardProps = {
  root?: { as?: React.ElementType; className?: string; [dataAttr: `data-${string}`]: string | number | boolean | undefined } & React.HTMLAttributes<HTMLElement>;
  className?: string;
  style?: React.CSSProperties;
  $$scopeClassName?: string;
  children?: React.ReactNode;
};

const _ExportPopoverCard = React.forwardRef<HTMLElement, BaseExportPopoverCardProps>(function _ExportPopoverCard(props, ref) {
  const _rootTag = (props.root?.as ?? "div") as React.ElementType;
  const rootClasses = ["_pc_ExportPopoverCard_div_4f5b3e2c_0", props.$$scopeClassName, props.className, props.root?.className].filter(Boolean).join(" ");
  return (
    <_rootTag ref={ref as React.Ref<never>} {..._omit(props.root as Record<string, unknown> | undefined, ["as", "className", "style", "children"])} className={rootClasses} style={{ ...props.root?.style, ...props.style }}>
      {props.root?.children !== undefined ? props.root.children : (<>
        {props.children}
      </>)}
    </_rootTag>
  );
});

export type ExportPopoverCardProps = BaseExportPopoverCardProps;
export const ExportPopoverCard = React.memo(_ExportPopoverCard);

export type BaseExportFormatChipProps = {
  active?: boolean;
  hovered?: boolean;
  root?: { as?: React.ElementType; className?: string; [dataAttr: `data-${string}`]: string | number | boolean | undefined } & React.ButtonHTMLAttributes<HTMLButtonElement>;
  className?: string;
  style?: React.CSSProperties;
  $$scopeClassName?: string;
  children?: React.ReactNode;
};

const _ExportFormatChip = React.forwardRef<HTMLElement, BaseExportFormatChipProps>(function _ExportFormatChip(props, ref) {
  const _rootTag = (props.root?.as ?? "button") as React.ElementType;
  const rootClasses = ["_pc_ExportFormatChip_button_22c8603b_0", props.active ? "v-active" : "", props.hovered ? "v-hovered" : "", props.$$scopeClassName, props.className, props.root?.className].filter(Boolean).join(" ");
  return (
    <_rootTag ref={ref as React.Ref<never>} type="button" {..._omit(props.root as Record<string, unknown> | undefined, ["as", "className", "style", "children"])} className={rootClasses} style={{ ...props.root?.style, ...props.style }}>
      {props.root?.children !== undefined ? props.root.children : (<>
        {props.children}
      </>)}
    </_rootTag>
  );
});

export type ExportFormatChipProps = BaseExportFormatChipProps;
export const ExportFormatChip = React.memo(_ExportFormatChip);

