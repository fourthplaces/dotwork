import React from "react";
import "./board-home.pc.css";

function _omit<T extends Record<string, unknown>>(obj: T | undefined, keys: readonly string[]): Record<string, unknown> {
if (!obj) return {};
const next: Record<string, unknown> = {};
for (const key of Object.keys(obj)) {
if (!keys.includes(key)) next[key] = obj[key];
}
return next;
}

export type BaseHomeLibraryShellProps = {
  root?: { as?: React.ElementType; className?: string; [dataAttr: `data-${string}`]: string | number | boolean | undefined } & React.HTMLAttributes<HTMLElement>;
  className?: string;
  style?: React.CSSProperties;
  $$scopeClassName?: string;
  children?: React.ReactNode;
};

const _HomeLibraryShell = React.forwardRef<HTMLElement, BaseHomeLibraryShellProps>(function _HomeLibraryShell(props, ref) {
  const _rootTag = (props.root?.as ?? "div") as React.ElementType;
  const rootClasses = ["_pc_HomeLibraryShell_div_2080f2b0_0", props.$$scopeClassName, props.className, props.root?.className].filter(Boolean).join(" ");
  return (
    <_rootTag ref={ref as React.Ref<never>} {..._omit(props.root as Record<string, unknown> | undefined, ["as", "className", "style"])} className={rootClasses} style={{ ...props.root?.style, ...props.style }}>
      {props.children}
    </_rootTag>
  );
});

export type HomeLibraryShellProps = BaseHomeLibraryShellProps;
export const HomeLibraryShell = React.memo(_HomeLibraryShell);

export type BaseHomeLibraryHeadProps = {
  actions?: React.ReactNode;
  title?: React.ReactNode;
  root?: { as?: React.ElementType; className?: string; [dataAttr: `data-${string}`]: string | number | boolean | undefined } & React.HTMLAttributes<HTMLElement>;
  className?: string;
  style?: React.CSSProperties;
  $$scopeClassName?: string;
  children?: React.ReactNode;
};

const _HomeLibraryHead = React.forwardRef<HTMLElement, BaseHomeLibraryHeadProps>(function _HomeLibraryHead(props, ref) {
  const _rootTag = (props.root?.as ?? "header") as React.ElementType;
  const rootClasses = ["_pc_HomeLibraryHead_header_a43e93b2_2", props.$$scopeClassName, props.className, props.root?.className].filter(Boolean).join(" ");
  return (
    <_rootTag ref={ref as React.Ref<never>} {..._omit(props.root as Record<string, unknown> | undefined, ["as", "className", "style"])} className={rootClasses} style={{ ...props.root?.style, ...props.style }}>
      <h1 className="_pc_HomeLibraryHead_h1_a43e93b2_0">
        {props.title}
      </h1>
      <div className="_pc_HomeLibraryHead_div_a43e93b2_1">
        {props.actions}
      </div>
    </_rootTag>
  );
});

export type HomeLibraryHeadProps = BaseHomeLibraryHeadProps;
export const HomeLibraryHead = React.memo(_HomeLibraryHead);

export type BaseFilterPillGroupProps = {
  root?: { as?: React.ElementType; className?: string; [dataAttr: `data-${string}`]: string | number | boolean | undefined } & React.HTMLAttributes<HTMLElement>;
  className?: string;
  style?: React.CSSProperties;
  $$scopeClassName?: string;
  children?: React.ReactNode;
};

const _FilterPillGroup = React.forwardRef<HTMLElement, BaseFilterPillGroupProps>(function _FilterPillGroup(props, ref) {
  const _rootTag = (props.root?.as ?? "div") as React.ElementType;
  const rootClasses = ["_pc_FilterPillGroup_div_67a63b0a_0", props.$$scopeClassName, props.className, props.root?.className].filter(Boolean).join(" ");
  return (
    <_rootTag ref={ref as React.Ref<never>} {..._omit(props.root as Record<string, unknown> | undefined, ["as", "className", "style"])} className={rootClasses} style={{ ...props.root?.style, ...props.style }}>
      {props.children}
    </_rootTag>
  );
});

export type FilterPillGroupProps = BaseFilterPillGroupProps;
export const FilterPillGroup = React.memo(_FilterPillGroup);

export type BaseFilterPillBtnProps = {
  active?: boolean;
  disabled?: boolean;
  hovered?: boolean;
  root?: { as?: React.ElementType; className?: string; [dataAttr: `data-${string}`]: string | number | boolean | undefined } & React.ButtonHTMLAttributes<HTMLButtonElement>;
  className?: string;
  style?: React.CSSProperties;
  $$scopeClassName?: string;
  children?: React.ReactNode;
};

const _FilterPillBtn = React.forwardRef<HTMLElement, BaseFilterPillBtnProps>(function _FilterPillBtn(props, ref) {
  const _rootTag = (props.root?.as ?? "button") as React.ElementType;
  const rootClasses = ["_pc_FilterPillBtn_button_e14163e7_0", props.active ? "v-active" : "", props.disabled ? "v-disabled" : "", props.hovered ? "v-hovered" : "", props.$$scopeClassName, props.className, props.root?.className].filter(Boolean).join(" ");
  return (
    <_rootTag ref={ref as React.Ref<never>} type="button" {..._omit(props.root as Record<string, unknown> | undefined, ["as", "className", "style"])} className={rootClasses} style={{ ...props.root?.style, ...props.style }}>
      {props.children}
    </_rootTag>
  );
});

export type FilterPillBtnProps = BaseFilterPillBtnProps;
export const FilterPillBtn = React.memo(_FilterPillBtn);

export type BaseProjectCardProps = {
  opening?: boolean;
  sketch?: boolean;
  hovered?: boolean;
  badge?: React.ReactNode;
  media?: React.ReactNode;
  subtitle?: React.ReactNode;
  tags?: React.ReactNode;
  title?: React.ReactNode;
  badgeSlot?: { as?: React.ElementType; className?: string; [dataAttr: `data-${string}`]: string | number | boolean | undefined } & React.HTMLAttributes<HTMLElement>;
  body?: { as?: React.ElementType; className?: string; [dataAttr: `data-${string}`]: string | number | boolean | undefined } & React.HTMLAttributes<HTMLElement>;
  root?: { as?: React.ElementType; className?: string; [dataAttr: `data-${string}`]: string | number | boolean | undefined } & React.ButtonHTMLAttributes<HTMLButtonElement>;
  className?: string;
  style?: React.CSSProperties;
  $$scopeClassName?: string;
  children?: React.ReactNode;
};

const _ProjectCard = React.forwardRef<HTMLElement, BaseProjectCardProps>(function _ProjectCard(props, ref) {
  const _badgeSlotTag = (props.badgeSlot?.as ?? "div") as React.ElementType;
  const _bodyTag = (props.body?.as ?? "div") as React.ElementType;
  const _rootTag = (props.root?.as ?? "button") as React.ElementType;
  const rootClasses = ["_pc_ProjectCard_button_47205fb7_6", props.opening ? "v-opening" : "", props.sketch ? "v-sketch" : "", props.hovered ? "v-hovered" : "", props.$$scopeClassName, props.className, props.root?.className].filter(Boolean).join(" ");
  return (
    <_rootTag ref={ref as React.Ref<never>} type="button" {..._omit(props.root as Record<string, unknown> | undefined, ["as", "className", "style"])} className={rootClasses} style={{ ...props.root?.style, ...props.style }}>
      <div className="_pc_ProjectCard_div_47205fb7_1">
        {props.media}
        <_badgeSlotTag {..._omit(props.badgeSlot as Record<string, unknown> | undefined, ["as", "className"])} className={["_pc_ProjectCard_div_47205fb7_0", props.badgeSlot?.className].filter(Boolean).join(" ")}>
          {props.badge}
        </_badgeSlotTag>
      </div>
      <_bodyTag {..._omit(props.body as Record<string, unknown> | undefined, ["as", "className"])} className={["_pc_ProjectCard_div_47205fb7_5", props.body?.className].filter(Boolean).join(" ")}>
        <span className="_pc_ProjectCard_span_47205fb7_2">
          {props.title}
        </span>
        <span className="_pc_ProjectCard_span_47205fb7_3">
          {props.subtitle}
        </span>
        <div className="_pc_ProjectCard_div_47205fb7_4">
          {props.tags}
        </div>
      </_bodyTag>
    </_rootTag>
  );
});

export type ProjectCardProps = BaseProjectCardProps;
export const ProjectCard = React.memo(_ProjectCard);

export type BasePaletteTileProps = {
  hovered?: boolean;
  label?: React.ReactNode;
  swatch?: React.ReactNode;
  root?: { as?: React.ElementType; className?: string; [dataAttr: `data-${string}`]: string | number | boolean | undefined } & React.ButtonHTMLAttributes<HTMLButtonElement>;
  className?: string;
  style?: React.CSSProperties;
  $$scopeClassName?: string;
  children?: React.ReactNode;
};

const _PaletteTile = React.forwardRef<HTMLElement, BasePaletteTileProps>(function _PaletteTile(props, ref) {
  const _rootTag = (props.root?.as ?? "button") as React.ElementType;
  const rootClasses = ["_pc_PaletteTile_button_bd87559f_2", props.hovered ? "v-hovered" : "", props.$$scopeClassName, props.className, props.root?.className].filter(Boolean).join(" ");
  return (
    <_rootTag ref={ref as React.Ref<never>} type="button" {..._omit(props.root as Record<string, unknown> | undefined, ["as", "className", "style"])} className={rootClasses} style={{ ...props.root?.style, ...props.style }}>
      <div className="_pc_PaletteTile_div_bd87559f_0">
        {props.swatch}
      </div>
      <span className="_pc_PaletteTile_span_bd87559f_1">
        {props.label}
      </span>
    </_rootTag>
  );
});

export type PaletteTileProps = BasePaletteTileProps;
export const PaletteTile = React.memo(_PaletteTile);

