import React from "react";
import "./tokens.pc.css";
import "./typed-showcase.pc.css";

export type PcLength = number | string;
export type PcAngle = number | string;
export type PcInsets = PcLength | { top: PcLength; right: PcLength; bottom: PcLength; left: PcLength };

export type Border = { width: PcLength; style: "solid" | "dashed" | "dotted"; color: string };
export type FlexLayout = { display: "flex"; direction: "row" | "column"; gap: PcLength };
export type GridLayout = { display: "grid"; columns: number; gap: PcLength };
export type Layout = FlexLayout | GridLayout;
export type BadgeStyle = { tone: "neutral" | "accent" | "success" | "danger"; radius: PcLength };

const _pcLen = (v: PcLength): string => (typeof v === "number" ? `${v}px` : v);
const _pcInsets = (v: PcInsets): string => (typeof v === "object" && v !== null ? `${_pcLen(v.top)} ${_pcLen(v.right)} ${_pcLen(v.bottom)} ${_pcLen(v.left)}` : _pcLen(v));

function _omit<T extends Record<string, unknown>>(obj: T | undefined, keys: readonly string[]): Record<string, unknown> {
if (!obj) return {};
const next: Record<string, unknown> = {};
for (const key of Object.keys(obj)) {
if (!keys.includes(key)) next[key] = obj[key];
}
return next;
}

export type BaseSmartCardProps = {
  title?: string;
  subtitle?: string;
  layout?: Layout;
  border?: Border;
  badge?: BadgeStyle;
  padding?: PcInsets;
  offset?: [number, number];
  tilt?: PcAngle;
  elevation?: number;
  cardWidth?: PcLength;
  cardHeight?: PcLength;
  debugVersion?: string;
  content?: React.ReactNode;
  badgePill?: { as?: React.ElementType; className?: string; [dataAttr: `data-${string}`]: string | number | boolean | undefined } & React.HTMLAttributes<HTMLElement>;
  bodyGrid?: { as?: React.ElementType; className?: string; [dataAttr: `data-${string}`]: string | number | boolean | undefined } & React.HTMLAttributes<HTMLElement>;
  header?: { as?: React.ElementType; className?: string; [dataAttr: `data-${string}`]: string | number | boolean | undefined } & React.HTMLAttributes<HTMLElement>;
  root?: { as?: React.ElementType; className?: string; [dataAttr: `data-${string}`]: string | number | boolean | undefined } & React.HTMLAttributes<HTMLElement>;
  subtitleEl?: { as?: React.ElementType; className?: string; [dataAttr: `data-${string}`]: string | number | boolean | undefined } & React.HTMLAttributes<HTMLElement>;
  tileA?: { as?: React.ElementType; className?: string; [dataAttr: `data-${string}`]: string | number | boolean | undefined } & React.HTMLAttributes<HTMLElement>;
  tileB?: { as?: React.ElementType; className?: string; [dataAttr: `data-${string}`]: string | number | boolean | undefined } & React.HTMLAttributes<HTMLElement>;
  titleEl?: { as?: React.ElementType; className?: string; [dataAttr: `data-${string}`]: string | number | boolean | undefined } & React.HTMLAttributes<HTMLElement>;
  titleGroup?: { as?: React.ElementType; className?: string; [dataAttr: `data-${string}`]: string | number | boolean | undefined } & React.HTMLAttributes<HTMLElement>;
  className?: string;
  style?: React.CSSProperties;
  $$scopeClassName?: string;
  children?: React.ReactNode;
};

const _SmartCard = React.forwardRef<HTMLElement, BaseSmartCardProps>(function _SmartCard(props, ref) {
  const _badgePillTag = (props.badgePill?.as ?? "div") as React.ElementType;
  const _bodyGridTag = (props.bodyGrid?.as ?? "div") as React.ElementType;
  const _headerTag = (props.header?.as ?? "div") as React.ElementType;
  const _rootTag = (props.root?.as ?? "div") as React.ElementType;
  const _subtitleElTag = (props.subtitleEl?.as ?? "div") as React.ElementType;
  const _tileATag = (props.tileA?.as ?? "div") as React.ElementType;
  const _tileBTag = (props.tileB?.as ?? "div") as React.ElementType;
  const _titleElTag = (props.titleEl?.as ?? "div") as React.ElementType;
  const _titleGroupTag = (props.titleGroup?.as ?? "div") as React.ElementType;
  const _p_badge: BadgeStyle = props.badge ?? { tone: "accent", radius: "var(--radiusPill)" };
  const _p_border = props.border;
  const _p_layout: Layout = props.layout ?? { display: "flex", direction: "column", gap: "var(--space03)" };
  const _v_hasBorder = _p_border !== undefined;
  const _v_isFlex = _p_layout.display === "flex";
  const _v_isGrid = _p_layout.display === "grid";
  const _v_toneAccent = _p_badge.tone === "accent";
  const _v_toneDanger = _p_badge.tone === "danger";
  const _v_toneSuccess = _p_badge.tone === "success";
  const rootClasses = ["_pc_SmartCard_div_f162d181_0", _v_isFlex ? "v-isFlex" : "", _v_isGrid ? "v-isGrid" : "", _v_hasBorder ? "v-hasBorder" : "", _v_toneAccent ? "v-toneAccent" : "", _v_toneSuccess ? "v-toneSuccess" : "", _v_toneDanger ? "v-toneDanger" : "", props.$$scopeClassName, props.className, props.root?.className].filter(Boolean).join(" ");
  const rootStyle = {
    ...(_p_badge.radius !== undefined ? { "--pc-badge-radius": _pcLen(_p_badge.radius) } : {}),
    ...(_p_border !== undefined && _p_border.color !== undefined ? { "--pc-border-color": _p_border.color } : {}),
    ...(_p_border !== undefined && _p_border.style !== undefined ? { "--pc-border-style": _p_border.style } : {}),
    ...(_p_border !== undefined && _p_border.width !== undefined ? { "--pc-border-width": _pcLen(_p_border.width) } : {}),
    ...(props.cardHeight !== undefined ? { "--pc-cardHeight": _pcLen(props.cardHeight) } : {}),
    ...(props.cardWidth !== undefined ? { "--pc-cardWidth": _pcLen(props.cardWidth) } : {}),
    ...(props.elevation !== undefined ? { "--pc-elevation": props.elevation } : {}),
    ...(_p_layout.display === "flex" && _p_layout.direction !== undefined ? { "--pc-layout-direction": _p_layout.direction } : {}),
    ...((_p_layout.display === "flex" || _p_layout.display === "grid") && _p_layout.gap !== undefined ? { "--pc-layout-gap": _pcLen(_p_layout.gap) } : {}),
    ...(props.padding !== undefined ? { "--pc-padding": _pcInsets(props.padding) } : {}),
    ...props.root?.style,
    ...props.style,
  } as React.CSSProperties;
  return (
    <_rootTag ref={ref as React.Ref<never>} {..._omit(props.root as Record<string, unknown> | undefined, ["as", "className", "style"])} className={rootClasses} style={rootStyle}>
      <_headerTag {..._omit(props.header as Record<string, unknown> | undefined, ["as", "className"])} className={["_pc_SmartCard_div_f1c6a855_0", props.header?.className].filter(Boolean).join(" ")}>
        <_titleGroupTag {..._omit(props.titleGroup as Record<string, unknown> | undefined, ["as", "className"])} className={["_pc_SmartCard_div_4e3cbd20_0", props.titleGroup?.className].filter(Boolean).join(" ")}>
          <_titleElTag {..._omit(props.titleEl as Record<string, unknown> | undefined, ["as", "className"])} className={["_pc_SmartCard_div_b63bcedf_0", props.titleEl?.className].filter(Boolean).join(" ")}>
            {props.title ?? "Typed Paperclip"}
          </_titleElTag>
          <_subtitleElTag {..._omit(props.subtitleEl as Record<string, unknown> | undefined, ["as", "className"])} className={["_pc_SmartCard_div_2beaf62d_0", props.subtitleEl?.className].filter(Boolean).join(" ")}>
            {props.subtitle ?? "Discriminated unions + optional records + Lego blocks"}
          </_subtitleElTag>
        </_titleGroupTag>
        <_badgePillTag {..._omit(props.badgePill as Record<string, unknown> | undefined, ["as", "className"])} className={["_pc_SmartCard_div_0b37cec3_0", props.badgePill?.className].filter(Boolean).join(" ")}>
          TYPED
        </_badgePillTag>
      </_headerTag>
      <_bodyGridTag {..._omit(props.bodyGrid as Record<string, unknown> | undefined, ["as", "className"])} className={["_pc_SmartCard_div_932ef1dc_0", props.bodyGrid?.className].filter(Boolean).join(" ")}>
        {props.content}
      </_bodyGridTag>
    </_rootTag>
  );
});

export type SmartCardProps = BaseSmartCardProps;
export const SmartCard = React.memo(_SmartCard);

export type BaseTypedShowcaseArtboardProps = {
  flexCard?: { as?: React.ElementType; className?: string } & Partial<React.ComponentProps<typeof SmartCard>>;
  gridCard?: { as?: React.ElementType; className?: string } & Partial<React.ComponentProps<typeof SmartCard>>;
  rowCard?: { as?: React.ElementType; className?: string } & Partial<React.ComponentProps<typeof SmartCard>>;
  stage?: { as?: React.ElementType; className?: string; [dataAttr: `data-${string}`]: string | number | boolean | undefined } & React.HTMLAttributes<HTMLElement>;
  className?: string;
  style?: React.CSSProperties;
  $$scopeClassName?: string;
  children?: React.ReactNode;
};

const _TypedShowcaseArtboard = React.forwardRef<HTMLElement, BaseTypedShowcaseArtboardProps>(function _TypedShowcaseArtboard(props, ref) {
  const _stageTag = (props.stage?.as ?? "div") as React.ElementType;
  const rootClasses = ["_pc_TypedShowcaseArtboard_div_f04d9bda_0", props.$$scopeClassName, props.className, props.stage?.className].filter(Boolean).join(" ");
  return (
    <_stageTag ref={ref as React.Ref<never>} {..._omit(props.stage as Record<string, unknown> | undefined, ["as", "className", "style"])} className={rootClasses} style={{ ...props.stage?.style, ...props.style }}>
      <SmartCard $$scopeClassName="_pc_inst_ce7d9b79_0" subtitle="Click + Border or switch Flex -&gt; Grid" title="Flex Card (No Border)" {..._omit(props.flexCard as Record<string, unknown> | undefined, ["as", "className"])} className={props.flexCard?.className} />
      <SmartCard $$scopeClassName="_pc_inst_ff4636fe_0" badge={{ tone: "success", radius: "var(--radiusPill)" }} border={{ width: "1px", style: "dashed", color: "var(--slotBlue)" }} layout={{ display: "grid", columns: 2, gap: "var(--space04)" }} subtitle="2-col grid + dashed token border" tilt="2deg" title="Grid Card (Dashed Border)" {..._omit(props.gridCard as Record<string, unknown> | undefined, ["as", "className"])} className={props.gridCard?.className} />
      <SmartCard $$scopeClassName="_pc_inst_5fed77ea_0" badge={{ tone: "danger", radius: "var(--radiusSm)" }} border={{ width: "2px", style: "solid", color: "var(--dangerInk)" }} elevation={0.95} layout={{ display: "flex", direction: "row", gap: "var(--space03)" }} subtitle="Horizontal row + solid border" title="Row Card (Solid Danger)" {..._omit(props.rowCard as Record<string, unknown> | undefined, ["as", "className"])} className={props.rowCard?.className} />
    </_stageTag>
  );
});

export type TypedShowcaseArtboardProps = BaseTypedShowcaseArtboardProps;
export const TypedShowcaseArtboard = React.memo(_TypedShowcaseArtboard);

