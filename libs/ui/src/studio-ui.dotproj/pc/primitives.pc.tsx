import React from "react";
import "./tokens.pc.css";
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
  const rootClasses = ["_pc_BadgePill_span_6fc8f957_0", `v-${props.tone ?? "neutral"}`, props.$$scopeClassName, props.className, props.root?.className].filter(Boolean).join(" ");
  return (
    <_rootTag ref={ref as React.Ref<never>} {..._omit(props.root as Record<string, unknown> | undefined, ["as", "className", "style", "children"])} className={rootClasses} style={{ ...props.root?.style, ...props.style }}>
      {props.root?.children !== undefined ? props.root.children : (<>
        {props.children}
      </>)}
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
  const rootClasses = ["_pc_PopoverSurface_div_0685a9e4_0", `v-${props.placement ?? "absolute"}`, props.$$scopeClassName, props.className, props.root?.className].filter(Boolean).join(" ");
  return (
    <_rootTag ref={ref as React.Ref<never>} {..._omit(props.root as Record<string, unknown> | undefined, ["as", "className", "style", "children"])} className={rootClasses} style={{ ...props.root?.style, ...props.style }}>
      {props.root?.children !== undefined ? props.root.children : (<>
        {props.children}
      </>)}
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
  const rootClasses = ["_pc_MenuRow_button_c785098c_0", props.active ? "v-active" : "", props.danger ? "v-danger" : "", props.hovered ? "v-hovered" : "", props.$$scopeClassName, props.className, props.root?.className].filter(Boolean).join(" ");
  return (
    <_rootTag ref={ref as React.Ref<never>} type="button" {..._omit(props.root as Record<string, unknown> | undefined, ["as", "className", "style", "children"])} className={rootClasses} style={{ ...props.root?.style, ...props.style }}>
      {props.root?.children !== undefined ? props.root.children : (<>
        {props.icon}
        <_labelTag {..._omit(props.label as Record<string, unknown> | undefined, ["as", "className", "children"])} className={["_pc_MenuRow_span_4257ef69_0", props.label?.className].filter(Boolean).join(" ")}>
          {props.label?.children !== undefined ? props.label.children : (<>
            {props.children}
          </>)}
        </_labelTag>
        {props.meta}
      </>)}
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
  const rootClasses = ["_pc_MenuDivider_div_90babd9e_0", props.$$scopeClassName, props.className, props.root?.className].filter(Boolean).join(" ");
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
  const rootClasses = ["_pc_MenuHeading_div_88c93a45_0", props.$$scopeClassName, props.className, props.root?.className].filter(Boolean).join(" ");
  return (
    <_rootTag ref={ref as React.Ref<never>} {..._omit(props.root as Record<string, unknown> | undefined, ["as", "className", "style", "children"])} className={rootClasses} style={{ ...props.root?.style, ...props.style }}>
      {props.root?.children !== undefined ? props.root.children : (<>
        {props.children}
      </>)}
    </_rootTag>
  );
});

export type MenuHeadingProps = BaseMenuHeadingProps;
export const MenuHeading = React.memo(_MenuHeading);

export type BasePanelProps = {
  placement?: "inline" | "left" | "right" | "popover" | "drawer";
  root?: { as?: React.ElementType; className?: string; [dataAttr: `data-${string}`]: string | number | boolean | undefined } & React.HTMLAttributes<HTMLElement>;
  className?: string;
  style?: React.CSSProperties;
  $$scopeClassName?: string;
  children?: React.ReactNode;
};

const _Panel = React.forwardRef<HTMLElement, BasePanelProps>(function _Panel(props, ref) {
  const _rootTag = (props.root?.as ?? "aside") as React.ElementType;
  const rootClasses = ["_pc_Panel_aside_f130f889_0", `v-${props.placement ?? "inline"}`, props.$$scopeClassName, props.className, props.root?.className].filter(Boolean).join(" ");
  return (
    <_rootTag ref={ref as React.Ref<never>} {..._omit(props.root as Record<string, unknown> | undefined, ["as", "className", "style", "children"])} className={rootClasses} style={{ ...props.root?.style, ...props.style }}>
      {props.root?.children !== undefined ? props.root.children : (<>
        {props.children}
      </>)}
    </_rootTag>
  );
});

export type PanelProps = BasePanelProps;
export const Panel = React.memo(_Panel);

export type BasePanelResizeHandleProps = {
  edge?: "left" | "right";
  active?: boolean;
  hovered?: boolean;
  indicator?: { as?: React.ElementType; className?: string; [dataAttr: `data-${string}`]: string | number | boolean | undefined } & React.HTMLAttributes<HTMLElement>;
  root?: { as?: React.ElementType; className?: string; [dataAttr: `data-${string}`]: string | number | boolean | undefined } & React.HTMLAttributes<HTMLElement>;
  className?: string;
  style?: React.CSSProperties;
  $$scopeClassName?: string;
  children?: React.ReactNode;
};

const _PanelResizeHandle = React.forwardRef<HTMLElement, BasePanelResizeHandleProps>(function _PanelResizeHandle(props, ref) {
  const _indicatorTag = (props.indicator?.as ?? "div") as React.ElementType;
  const _rootTag = (props.root?.as ?? "div") as React.ElementType;
  const rootClasses = ["_pc_PanelResizeHandle_div_4dde1176_0", `v-${props.edge ?? "left"}`, props.active ? "v-active" : "", props.hovered ? "v-hovered" : "", props.$$scopeClassName, props.className, props.root?.className].filter(Boolean).join(" ");
  return (
    <_rootTag ref={ref as React.Ref<never>} {..._omit(props.root as Record<string, unknown> | undefined, ["as", "className", "style", "children"])} className={rootClasses} style={{ ...props.root?.style, ...props.style }}>
      {props.root?.children !== undefined ? props.root.children : (<>
        <_indicatorTag {..._omit(props.indicator as Record<string, unknown> | undefined, ["as", "className"])} className={["_pc_PanelResizeHandle_div_58ab01f9_0", props.indicator?.className].filter(Boolean).join(" ")} />
      </>)}
    </_rootTag>
  );
});

export type PanelResizeHandleProps = BasePanelResizeHandleProps;
export const PanelResizeHandle = React.memo(_PanelResizeHandle);

export type BaseSidebarSectionPanelProps = {
  collapsed?: boolean;
  fill?: boolean;
  flush?: boolean;
  inherited?: boolean;
  headHovered?: boolean;
  actions?: React.ReactNode;
  chevron?: React.ReactNode;
  count?: React.ReactNode;
  summary?: React.ReactNode;
  title?: React.ReactNode;
  body?: { as?: React.ElementType; className?: string; [dataAttr: `data-${string}`]: string | number | boolean | undefined } & React.HTMLAttributes<HTMLElement>;
  header?: { as?: React.ElementType; className?: string; [dataAttr: `data-${string}`]: string | number | boolean | undefined } & React.HTMLAttributes<HTMLElement>;
  headerRight?: { as?: React.ElementType; className?: string; [dataAttr: `data-${string}`]: string | number | boolean | undefined } & React.HTMLAttributes<HTMLElement>;
  root?: { as?: React.ElementType; className?: string; [dataAttr: `data-${string}`]: string | number | boolean | undefined } & React.HTMLAttributes<HTMLElement>;
  summaryText?: { as?: React.ElementType; className?: string; [dataAttr: `data-${string}`]: string | number | boolean | undefined } & React.HTMLAttributes<HTMLElement>;
  toggleBtn?: { as?: React.ElementType; className?: string; [dataAttr: `data-${string}`]: string | number | boolean | undefined } & React.ButtonHTMLAttributes<HTMLButtonElement>;
  className?: string;
  style?: React.CSSProperties;
  $$scopeClassName?: string;
  children?: React.ReactNode;
};

const _SidebarSectionPanel = React.forwardRef<HTMLElement, BaseSidebarSectionPanelProps>(function _SidebarSectionPanel(props, ref) {
  const _bodyTag = (props.body?.as ?? "div") as React.ElementType;
  const _headerTag = (props.header?.as ?? "div") as React.ElementType;
  const _headerRightTag = (props.headerRight?.as ?? "div") as React.ElementType;
  const _rootTag = (props.root?.as ?? "section") as React.ElementType;
  const _summaryTextTag = (props.summaryText?.as ?? "span") as React.ElementType;
  const _toggleBtnTag = (props.toggleBtn?.as ?? "button") as React.ElementType;
  const rootClasses = ["_pc_SidebarSectionPanel_section_13b1e5a1_0", props.collapsed ? "v-collapsed" : "", props.fill ? "v-fill" : "", props.flush ? "v-flush" : "", props.inherited ? "v-inherited" : "", props.headHovered ? "v-headHovered" : "", props.$$scopeClassName, props.className, props.root?.className].filter(Boolean).join(" ");
  return (
    <_rootTag ref={ref as React.Ref<never>} {..._omit(props.root as Record<string, unknown> | undefined, ["as", "className", "style", "children"])} className={rootClasses} style={{ ...props.root?.style, ...props.style }}>
      {props.root?.children !== undefined ? props.root.children : (<>
        <_headerTag {..._omit(props.header as Record<string, unknown> | undefined, ["as", "className", "children"])} className={["_pc_SidebarSectionPanel_div_6063aa49_0", props.header?.className].filter(Boolean).join(" ")}>
          {props.header?.children !== undefined ? props.header.children : (<>
            <_toggleBtnTag type="button" {..._omit(props.toggleBtn as Record<string, unknown> | undefined, ["as", "className", "children"])} className={["_pc_SidebarSectionPanel_button_65d52b01_0", props.toggleBtn?.className].filter(Boolean).join(" ")}>
              {props.toggleBtn?.children !== undefined ? props.toggleBtn.children : (<>
                {props.chevron}
                <span className="_pc_SidebarSectionPanel_span_ce9ad2ec_0">
                  {props.title}
                </span>
                {props.count}
              </>)}
            </_toggleBtnTag>
            <_headerRightTag {..._omit(props.headerRight as Record<string, unknown> | undefined, ["as", "className", "children"])} className={["_pc_SidebarSectionPanel_div_5a203533_0", props.headerRight?.className].filter(Boolean).join(" ")}>
              {props.headerRight?.children !== undefined ? props.headerRight.children : (<>
                <_summaryTextTag {..._omit(props.summaryText as Record<string, unknown> | undefined, ["as", "className", "children"])} className={["_pc_SidebarSectionPanel_span_48ccbcfa_0", props.summaryText?.className].filter(Boolean).join(" ")}>
                  {props.summaryText?.children !== undefined ? props.summaryText.children : (<>
                    {props.summary}
                  </>)}
                </_summaryTextTag>
                {props.actions}
              </>)}
            </_headerRightTag>
          </>)}
        </_headerTag>
        <_bodyTag {..._omit(props.body as Record<string, unknown> | undefined, ["as", "className", "children"])} className={["_pc_SidebarSectionPanel_div_52130d78_0", props.body?.className].filter(Boolean).join(" ")}>
          {props.body?.children !== undefined ? props.body.children : (<>
            {props.children}
          </>)}
        </_bodyTag>
      </>)}
    </_rootTag>
  );
});

export type SidebarSectionPanelProps = BaseSidebarSectionPanelProps;
export const SidebarSectionPanel = React.memo(_SidebarSectionPanel);

