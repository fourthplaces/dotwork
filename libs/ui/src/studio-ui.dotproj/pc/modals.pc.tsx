import React from "react";
import "./tokens.pc.css";
import "./modals.pc.css";

function _omit<T extends Record<string, unknown>>(obj: T | undefined, keys: readonly string[]): Record<string, unknown> {
if (!obj) return {};
const next: Record<string, unknown> = {};
for (const key of Object.keys(obj)) {
if (!keys.includes(key)) next[key] = obj[key];
}
return next;
}

export type BaseModalBackdropProps = {
  root?: { as?: React.ElementType; className?: string; [dataAttr: `data-${string}`]: string | number | boolean | undefined } & React.HTMLAttributes<HTMLElement>;
  className?: string;
  style?: React.CSSProperties;
  $$scopeClassName?: string;
  children?: React.ReactNode;
};

const _ModalBackdrop = React.forwardRef<HTMLElement, BaseModalBackdropProps>(function _ModalBackdrop(props, ref) {
  const _rootTag = (props.root?.as ?? "div") as React.ElementType;
  const rootClasses = ["_pc_ModalBackdrop_div_5cf01b45_0", props.$$scopeClassName, props.className, props.root?.className].filter(Boolean).join(" ");
  return (
    <_rootTag ref={ref as React.Ref<never>} {..._omit(props.root as Record<string, unknown> | undefined, ["as", "className", "style", "children"])} className={rootClasses} style={{ ...props.root?.style, ...props.style }}>
      {props.root?.children !== undefined ? props.root.children : (<>
        {props.children}
      </>)}
    </_rootTag>
  );
});

export type ModalBackdropProps = BaseModalBackdropProps;
export const ModalBackdrop = React.memo(_ModalBackdrop);

export type BaseModalCardProps = {
  closeAction?: React.ReactNode;
  title?: React.ReactNode;
  body?: { as?: React.ElementType; className?: string; [dataAttr: `data-${string}`]: string | number | boolean | undefined } & React.HTMLAttributes<HTMLElement>;
  header?: { as?: React.ElementType; className?: string; [dataAttr: `data-${string}`]: string | number | boolean | undefined } & React.HTMLAttributes<HTMLElement>;
  root?: { as?: React.ElementType; className?: string; [dataAttr: `data-${string}`]: string | number | boolean | undefined } & React.HTMLAttributes<HTMLElement>;
  className?: string;
  style?: React.CSSProperties;
  $$scopeClassName?: string;
  children?: React.ReactNode;
};

const _ModalCard = React.forwardRef<HTMLElement, BaseModalCardProps>(function _ModalCard(props, ref) {
  const _bodyTag = (props.body?.as ?? "div") as React.ElementType;
  const _headerTag = (props.header?.as ?? "div") as React.ElementType;
  const _rootTag = (props.root?.as ?? "div") as React.ElementType;
  const rootClasses = ["_pc_ModalCard_div_0a0f3369_0", props.$$scopeClassName, props.className, props.root?.className].filter(Boolean).join(" ");
  return (
    <_rootTag ref={ref as React.Ref<never>} {..._omit(props.root as Record<string, unknown> | undefined, ["as", "className", "style", "children"])} className={rootClasses} style={{ ...props.root?.style, ...props.style }}>
      {props.root?.children !== undefined ? props.root.children : (<>
        <_headerTag {..._omit(props.header as Record<string, unknown> | undefined, ["as", "className", "children"])} className={["_pc_ModalCard_div_9edb4756_0", props.header?.className].filter(Boolean).join(" ")}>
          {props.header?.children !== undefined ? props.header.children : (<>
            <strong className="_pc_ModalCard_strong_7747f41b_0">
              {props.title}
            </strong>
            <div className="_pc_ModalCard_div_7f490c45_0">
              {props.closeAction}
            </div>
          </>)}
        </_headerTag>
        <_bodyTag {..._omit(props.body as Record<string, unknown> | undefined, ["as", "className", "children"])} className={["_pc_ModalCard_div_e5df6ed7_0", props.body?.className].filter(Boolean).join(" ")}>
          {props.body?.children !== undefined ? props.body.children : (<>
            {props.children}
          </>)}
        </_bodyTag>
      </>)}
    </_rootTag>
  );
});

export type ModalCardProps = BaseModalCardProps;
export const ModalCard = React.memo(_ModalCard);

export type BasePillButtonProps = {
  tone?: "subtle" | "primary";
  disabled?: boolean;
  hovered?: boolean;
  root?: { as?: React.ElementType; className?: string; [dataAttr: `data-${string}`]: string | number | boolean | undefined } & React.ButtonHTMLAttributes<HTMLButtonElement>;
  className?: string;
  style?: React.CSSProperties;
  $$scopeClassName?: string;
  children?: React.ReactNode;
};

const _PillButton = React.forwardRef<HTMLElement, BasePillButtonProps>(function _PillButton(props, ref) {
  const _rootTag = (props.root?.as ?? "button") as React.ElementType;
  const rootClasses = ["_pc_PillButton_button_1cc96edc_0", `v-${props.tone ?? "subtle"}`, props.disabled ? "v-disabled" : "", props.hovered ? "v-hovered" : "", props.$$scopeClassName, props.className, props.root?.className].filter(Boolean).join(" ");
  return (
    <_rootTag ref={ref as React.Ref<never>} type="button" {..._omit(props.root as Record<string, unknown> | undefined, ["as", "className", "style", "children"])} className={rootClasses} style={{ ...props.root?.style, ...props.style }}>
      {props.root?.children !== undefined ? props.root.children : (<>
        {props.children}
      </>)}
    </_rootTag>
  );
});

export type PillButtonProps = BasePillButtonProps;
export const PillButton = React.memo(_PillButton);

export type BaseIconCircleBtnProps = {
  tone?: "subtle" | "ivory";
  size?: "md" | "sm";
  active?: boolean;
  disabled?: boolean;
  hovered?: boolean;
  root?: { as?: React.ElementType; className?: string; [dataAttr: `data-${string}`]: string | number | boolean | undefined } & React.ButtonHTMLAttributes<HTMLButtonElement>;
  className?: string;
  style?: React.CSSProperties;
  $$scopeClassName?: string;
  children?: React.ReactNode;
};

const _IconCircleBtn = React.forwardRef<HTMLElement, BaseIconCircleBtnProps>(function _IconCircleBtn(props, ref) {
  const _rootTag = (props.root?.as ?? "button") as React.ElementType;
  const rootClasses = ["_pc_IconCircleBtn_button_ad5e5676_0", `v-${props.tone ?? "subtle"}`, `v-${props.size ?? "md"}`, props.active ? "v-active" : "", props.disabled ? "v-disabled" : "", props.hovered ? "v-hovered" : "", props.$$scopeClassName, props.className, props.root?.className].filter(Boolean).join(" ");
  return (
    <_rootTag ref={ref as React.Ref<never>} type="button" {..._omit(props.root as Record<string, unknown> | undefined, ["as", "className", "style", "children"])} className={rootClasses} style={{ ...props.root?.style, ...props.style }}>
      {props.root?.children !== undefined ? props.root.children : (<>
        {props.children}
      </>)}
    </_rootTag>
  );
});

export type IconCircleBtnProps = BaseIconCircleBtnProps;
export const IconCircleBtn = React.memo(_IconCircleBtn);

export type BaseShortcutRowProps = {
  contextual?: boolean;
  label?: React.ReactNode;
  shortcut?: React.ReactNode;
  when?: React.ReactNode;
  labelWrap?: { as?: React.ElementType; className?: string; [dataAttr: `data-${string}`]: string | number | boolean | undefined } & React.HTMLAttributes<HTMLElement>;
  root?: { as?: React.ElementType; className?: string; [dataAttr: `data-${string}`]: string | number | boolean | undefined } & React.HTMLAttributes<HTMLElement>;
  shortcutKey?: { as?: React.ElementType; className?: string; [dataAttr: `data-${string}`]: string | number | boolean | undefined } & React.HTMLAttributes<HTMLElement>;
  className?: string;
  style?: React.CSSProperties;
  $$scopeClassName?: string;
  children?: React.ReactNode;
};

const _ShortcutRow = React.forwardRef<HTMLElement, BaseShortcutRowProps>(function _ShortcutRow(props, ref) {
  const _labelWrapTag = (props.labelWrap?.as ?? "span") as React.ElementType;
  const _rootTag = (props.root?.as ?? "div") as React.ElementType;
  const _shortcutKeyTag = (props.shortcutKey?.as ?? "kbd") as React.ElementType;
  const rootClasses = ["_pc_ShortcutRow_div_25e66fe8_0", props.contextual ? "v-contextual" : "", props.$$scopeClassName, props.className, props.root?.className].filter(Boolean).join(" ");
  return (
    <_rootTag ref={ref as React.Ref<never>} {..._omit(props.root as Record<string, unknown> | undefined, ["as", "className", "style", "children"])} className={rootClasses} style={{ ...props.root?.style, ...props.style }}>
      {props.root?.children !== undefined ? props.root.children : (<>
        <_labelWrapTag {..._omit(props.labelWrap as Record<string, unknown> | undefined, ["as", "className", "children"])} className={["_pc_ShortcutRow_span_73aeb988_0", props.labelWrap?.className].filter(Boolean).join(" ")}>
          {props.labelWrap?.children !== undefined ? props.labelWrap.children : (<>
            <span className="_pc_ShortcutRow_span_1d63feb9_0">
              {props.label}
            </span>
            <span className="_pc_ShortcutRow_span_917a200d_0">
              {props.when}
            </span>
          </>)}
        </_labelWrapTag>
        <_shortcutKeyTag {..._omit(props.shortcutKey as Record<string, unknown> | undefined, ["as", "className", "children"])} className={["_pc_ShortcutRow_kbd_89bc500a_0", props.shortcutKey?.className].filter(Boolean).join(" ")}>
          {props.shortcutKey?.children !== undefined ? props.shortcutKey.children : (<>
            {props.shortcut}
          </>)}
        </_shortcutKeyTag>
      </>)}
    </_rootTag>
  );
});

export type ShortcutRowProps = BaseShortcutRowProps;
export const ShortcutRow = React.memo(_ShortcutRow);

export type BaseJsonPreBoxProps = {
  root?: { as?: React.ElementType; className?: string; [dataAttr: `data-${string}`]: string | number | boolean | undefined } & React.HTMLAttributes<HTMLElement>;
  className?: string;
  style?: React.CSSProperties;
  $$scopeClassName?: string;
  children?: React.ReactNode;
};

const _JsonPreBox = React.forwardRef<HTMLElement, BaseJsonPreBoxProps>(function _JsonPreBox(props, ref) {
  const _rootTag = (props.root?.as ?? "pre") as React.ElementType;
  const rootClasses = ["_pc_JsonPreBox_pre_81658cda_0", props.$$scopeClassName, props.className, props.root?.className].filter(Boolean).join(" ");
  return (
    <_rootTag ref={ref as React.Ref<never>} {..._omit(props.root as Record<string, unknown> | undefined, ["as", "className", "style", "children"])} className={rootClasses} style={{ ...props.root?.style, ...props.style }}>
      {props.root?.children !== undefined ? props.root.children : (<>
        {props.children}
      </>)}
    </_rootTag>
  );
});

export type JsonPreBoxProps = BaseJsonPreBoxProps;
export const JsonPreBox = React.memo(_JsonPreBox);

