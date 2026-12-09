import React from "react";
import "./tokens.pc.css";
import "./inspector-board.pc.css";

function _omit<T extends Record<string, unknown>>(obj: T | undefined, keys: readonly string[]): Record<string, unknown> {
if (!obj) return {};
const next: Record<string, unknown> = {};
for (const key of Object.keys(obj)) {
if (!keys.includes(key)) next[key] = obj[key];
}
return next;
}

export type BaseInspectorSectionHeaderProps = {
  title?: React.ReactNode;
  root?: { as?: React.ElementType; className?: string; [dataAttr: `data-${string}`]: string | number | boolean | undefined } & React.HTMLAttributes<HTMLElement>;
  className?: string;
  style?: React.CSSProperties;
  $$scopeClassName?: string;
  children?: React.ReactNode;
};

const _InspectorSectionHeader = React.forwardRef<HTMLElement, BaseInspectorSectionHeaderProps>(function _InspectorSectionHeader(props, ref) {
  const _rootTag = (props.root?.as ?? "div") as React.ElementType;
  const rootClasses = ["_pc_InspectorSectionHeader_div_fe4a41db_0", props.$$scopeClassName, props.className, props.root?.className].filter(Boolean).join(" ");
  return (
    <_rootTag ref={ref as React.Ref<never>} {..._omit(props.root as Record<string, unknown> | undefined, ["as", "className", "style", "children"])} className={rootClasses} style={{ ...props.root?.style, ...props.style }}>
      {props.root?.children !== undefined ? props.root.children : (<>
        {props.title}
      </>)}
    </_rootTag>
  );
});

export type InspectorSectionHeaderProps = BaseInspectorSectionHeaderProps;
export const InspectorSectionHeader = React.memo(_InspectorSectionHeader);

export type BaseInspectorControlRowProps = {
  overridden?: boolean;
  tokenized?: boolean;
  locked?: boolean;
  control?: React.ReactNode;
  label?: React.ReactNode;
  value?: React.ReactNode;
  labelGroup?: { as?: React.ElementType; className?: string; [dataAttr: `data-${string}`]: string | number | boolean | undefined } & React.HTMLAttributes<HTMLElement>;
  originDot?: { as?: React.ElementType; className?: string; [dataAttr: `data-${string}`]: string | number | boolean | undefined } & React.HTMLAttributes<HTMLElement>;
  root?: { as?: React.ElementType; className?: string; [dataAttr: `data-${string}`]: string | number | boolean | undefined } & React.HTMLAttributes<HTMLElement>;
  top?: { as?: React.ElementType; className?: string; [dataAttr: `data-${string}`]: string | number | boolean | undefined } & React.HTMLAttributes<HTMLElement>;
  className?: string;
  style?: React.CSSProperties;
  $$scopeClassName?: string;
  children?: React.ReactNode;
};

const _InspectorControlRow = React.forwardRef<HTMLElement, BaseInspectorControlRowProps>(function _InspectorControlRow(props, ref) {
  const _labelGroupTag = (props.labelGroup?.as ?? "div") as React.ElementType;
  const _originDotTag = (props.originDot?.as ?? "span") as React.ElementType;
  const _rootTag = (props.root?.as ?? "div") as React.ElementType;
  const _topTag = (props.top?.as ?? "div") as React.ElementType;
  const rootClasses = ["_pc_InspectorControlRow_div_0ccd5d02_0", props.overridden ? "v-overridden" : "", props.tokenized ? "v-tokenized" : "", props.locked ? "v-locked" : "", props.$$scopeClassName, props.className, props.root?.className].filter(Boolean).join(" ");
  return (
    <_rootTag ref={ref as React.Ref<never>} {..._omit(props.root as Record<string, unknown> | undefined, ["as", "className", "style", "children"])} className={rootClasses} style={{ ...props.root?.style, ...props.style }}>
      {props.root?.children !== undefined ? props.root.children : (<>
        <_topTag {..._omit(props.top as Record<string, unknown> | undefined, ["as", "className", "children"])} className={["_pc_InspectorControlRow_div_6f413228_0", props.top?.className].filter(Boolean).join(" ")}>
          {props.top?.children !== undefined ? props.top.children : (<>
            <_labelGroupTag {..._omit(props.labelGroup as Record<string, unknown> | undefined, ["as", "className", "children"])} className={["_pc_InspectorControlRow_div_8d032f04_0", props.labelGroup?.className].filter(Boolean).join(" ")}>
              {props.labelGroup?.children !== undefined ? props.labelGroup.children : (<>
                <_originDotTag {..._omit(props.originDot as Record<string, unknown> | undefined, ["as", "className"])} className={["_pc_InspectorControlRow_span_5a65b6fa_0", props.originDot?.className].filter(Boolean).join(" ")} />
                <span className="_pc_InspectorControlRow_span_1f77a58d_0">
                  {props.label}
                </span>
              </>)}
            </_labelGroupTag>
            <span className="_pc_InspectorControlRow_span_83160903_0">
              {props.value}
            </span>
          </>)}
        </_topTag>
        {props.control}
      </>)}
    </_rootTag>
  );
});

export type InspectorControlRowProps = BaseInspectorControlRowProps;
export const InspectorControlRow = React.memo(_InspectorControlRow);

export type BaseInspectorSliderBarProps = {
  fill?: { as?: React.ElementType; className?: string; [dataAttr: `data-${string}`]: string | number | boolean | undefined } & React.HTMLAttributes<HTMLElement>;
  thumb?: { as?: React.ElementType; className?: string; [dataAttr: `data-${string}`]: string | number | boolean | undefined } & React.HTMLAttributes<HTMLElement>;
  track?: { as?: React.ElementType; className?: string; [dataAttr: `data-${string}`]: string | number | boolean | undefined } & React.HTMLAttributes<HTMLElement>;
  className?: string;
  style?: React.CSSProperties;
  $$scopeClassName?: string;
  children?: React.ReactNode;
};

const _InspectorSliderBar = React.forwardRef<HTMLElement, BaseInspectorSliderBarProps>(function _InspectorSliderBar(props, ref) {
  const _fillTag = (props.fill?.as ?? "div") as React.ElementType;
  const _thumbTag = (props.thumb?.as ?? "div") as React.ElementType;
  const _trackTag = (props.track?.as ?? "div") as React.ElementType;
  const rootClasses = ["_pc_InspectorSliderBar_div_9266258e_0", props.$$scopeClassName, props.className, props.track?.className].filter(Boolean).join(" ");
  return (
    <_trackTag ref={ref as React.Ref<never>} {..._omit(props.track as Record<string, unknown> | undefined, ["as", "className", "style", "children"])} className={rootClasses} style={{ ...props.track?.style, ...props.style }}>
      {props.track?.children !== undefined ? props.track.children : (<>
        <_fillTag {..._omit(props.fill as Record<string, unknown> | undefined, ["as", "className"])} className={["_pc_InspectorSliderBar_div_9e0bd85f_0", props.fill?.className].filter(Boolean).join(" ")} />
        <_thumbTag {..._omit(props.thumb as Record<string, unknown> | undefined, ["as", "className"])} className={["_pc_InspectorSliderBar_div_4ddcfd62_0", props.thumb?.className].filter(Boolean).join(" ")} />
      </>)}
    </_trackTag>
  );
});

export type InspectorSliderBarProps = BaseInspectorSliderBarProps;
export const InspectorSliderBar = React.memo(_InspectorSliderBar);

export type BaseInspectorSwatchChipProps = {
  active?: boolean;
  hovered?: boolean;
  swatch?: React.ReactNode;
  root?: { as?: React.ElementType; className?: string; [dataAttr: `data-${string}`]: string | number | boolean | undefined } & React.ButtonHTMLAttributes<HTMLButtonElement>;
  className?: string;
  style?: React.CSSProperties;
  $$scopeClassName?: string;
  children?: React.ReactNode;
};

const _InspectorSwatchChip = React.forwardRef<HTMLElement, BaseInspectorSwatchChipProps>(function _InspectorSwatchChip(props, ref) {
  const _rootTag = (props.root?.as ?? "button") as React.ElementType;
  const rootClasses = ["_pc_InspectorSwatchChip_button_a24ffce8_0", props.active ? "v-active" : "", props.hovered ? "v-hovered" : "", props.$$scopeClassName, props.className, props.root?.className].filter(Boolean).join(" ");
  return (
    <_rootTag ref={ref as React.Ref<never>} type="button" {..._omit(props.root as Record<string, unknown> | undefined, ["as", "className", "style", "children"])} className={rootClasses} style={{ ...props.root?.style, ...props.style }}>
      {props.root?.children !== undefined ? props.root.children : (<>
        {props.swatch}
        {props.children}
      </>)}
    </_rootTag>
  );
});

export type InspectorSwatchChipProps = BaseInspectorSwatchChipProps;
export const InspectorSwatchChip = React.memo(_InspectorSwatchChip);

export type BaseBoardNodeCardProps = {
  active?: boolean;
  hovered?: boolean;
  badge?: React.ReactNode;
  footer?: React.ReactNode;
  subtitle?: React.ReactNode;
  title?: React.ReactNode;
  head?: { as?: React.ElementType; className?: string; [dataAttr: `data-${string}`]: string | number | boolean | undefined } & React.HTMLAttributes<HTMLElement>;
  root?: { as?: React.ElementType; className?: string; [dataAttr: `data-${string}`]: string | number | boolean | undefined } & React.HTMLAttributes<HTMLElement>;
  className?: string;
  style?: React.CSSProperties;
  $$scopeClassName?: string;
  children?: React.ReactNode;
};

const _BoardNodeCard = React.forwardRef<HTMLElement, BaseBoardNodeCardProps>(function _BoardNodeCard(props, ref) {
  const _headTag = (props.head?.as ?? "div") as React.ElementType;
  const _rootTag = (props.root?.as ?? "div") as React.ElementType;
  const rootClasses = ["_pc_BoardNodeCard_div_60e0c68e_0", props.active ? "v-active" : "", props.hovered ? "v-hovered" : "", props.$$scopeClassName, props.className, props.root?.className].filter(Boolean).join(" ");
  return (
    <_rootTag ref={ref as React.Ref<never>} {..._omit(props.root as Record<string, unknown> | undefined, ["as", "className", "style", "children"])} className={rootClasses} style={{ ...props.root?.style, ...props.style }}>
      {props.root?.children !== undefined ? props.root.children : (<>
        <_headTag {..._omit(props.head as Record<string, unknown> | undefined, ["as", "className", "children"])} className={["_pc_BoardNodeCard_div_4875d6f7_0", props.head?.className].filter(Boolean).join(" ")}>
          {props.head?.children !== undefined ? props.head.children : (<>
            <span className="_pc_BoardNodeCard_span_6fa07b31_0">
              {props.title}
            </span>
            {props.badge}
          </>)}
        </_headTag>
        <div className="_pc_BoardNodeCard_div_8dbec225_0">
          {props.subtitle}
        </div>
        <div className="_pc_BoardNodeCard_div_e0c9613e_0">
          {props.footer}
        </div>
      </>)}
    </_rootTag>
  );
});

export type BoardNodeCardProps = BaseBoardNodeCardProps;
export const BoardNodeCard = React.memo(_BoardNodeCard);

export type BaseActivityRowProps = {
  agent?: boolean;
  hovered?: boolean;
  actor?: React.ReactNode;
  time?: React.ReactNode;
  clock?: { as?: React.ElementType; className?: string; [dataAttr: `data-${string}`]: string | number | boolean | undefined } & React.HTMLAttributes<HTMLElement>;
  left?: { as?: React.ElementType; className?: string; [dataAttr: `data-${string}`]: string | number | boolean | undefined } & React.HTMLAttributes<HTMLElement>;
  root?: { as?: React.ElementType; className?: string; [dataAttr: `data-${string}`]: string | number | boolean | undefined } & React.HTMLAttributes<HTMLElement>;
  summary?: { as?: React.ElementType; className?: string; [dataAttr: `data-${string}`]: string | number | boolean | undefined } & React.HTMLAttributes<HTMLElement>;
  className?: string;
  style?: React.CSSProperties;
  $$scopeClassName?: string;
  children?: React.ReactNode;
};

const _ActivityRow = React.forwardRef<HTMLElement, BaseActivityRowProps>(function _ActivityRow(props, ref) {
  const _clockTag = (props.clock?.as ?? "span") as React.ElementType;
  const _leftTag = (props.left?.as ?? "div") as React.ElementType;
  const _rootTag = (props.root?.as ?? "div") as React.ElementType;
  const _summaryTag = (props.summary?.as ?? "span") as React.ElementType;
  const rootClasses = ["_pc_ActivityRow_div_b8295bc7_0", props.agent ? "v-agent" : "", props.hovered ? "v-hovered" : "", props.$$scopeClassName, props.className, props.root?.className].filter(Boolean).join(" ");
  return (
    <_rootTag ref={ref as React.Ref<never>} {..._omit(props.root as Record<string, unknown> | undefined, ["as", "className", "style", "children"])} className={rootClasses} style={{ ...props.root?.style, ...props.style }}>
      {props.root?.children !== undefined ? props.root.children : (<>
        <_leftTag {..._omit(props.left as Record<string, unknown> | undefined, ["as", "className", "children"])} className={["_pc_ActivityRow_div_c85a6ee8_0", props.left?.className].filter(Boolean).join(" ")}>
          {props.left?.children !== undefined ? props.left.children : (<>
            {props.actor}
            <_summaryTag {..._omit(props.summary as Record<string, unknown> | undefined, ["as", "className", "children"])} className={["_pc_ActivityRow_span_030252bb_0", props.summary?.className].filter(Boolean).join(" ")}>
              {props.summary?.children !== undefined ? props.summary.children : (<>
                {props.children}
              </>)}
            </_summaryTag>
          </>)}
        </_leftTag>
        <_clockTag {..._omit(props.clock as Record<string, unknown> | undefined, ["as", "className", "children"])} className={["_pc_ActivityRow_span_16842e2c_0", props.clock?.className].filter(Boolean).join(" ")}>
          {props.clock?.children !== undefined ? props.clock.children : (<>
            {props.time}
          </>)}
        </_clockTag>
      </>)}
    </_rootTag>
  );
});

export type ActivityRowProps = BaseActivityRowProps;
export const ActivityRow = React.memo(_ActivityRow);

