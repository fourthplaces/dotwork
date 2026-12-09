import React from "react";
import * as _script_0 from "./StatusToast.controller";
import "./StatusToast.pc.css";

function _omit<T extends Record<string, unknown>>(obj: T | undefined, keys: readonly string[]): Record<string, unknown> {
if (!obj) return {};
const next: Record<string, unknown> = {};
for (const key of Object.keys(obj)) {
if (!keys.includes(key)) next[key] = obj[key];
}
return next;
}

export type BaseStatusToastProps = {
  text?: string;
  kind?: "info" | "error";
  dismissBtn?: { as?: React.ElementType; className?: string; [dataAttr: `data-${string}`]: string | number | boolean | undefined } & React.ButtonHTMLAttributes<HTMLButtonElement>;
  message?: { as?: React.ElementType; className?: string; [dataAttr: `data-${string}`]: string | number | boolean | undefined } & React.HTMLAttributes<HTMLElement>;
  root?: { as?: React.ElementType; className?: string; [dataAttr: `data-${string}`]: string | number | boolean | undefined } & React.HTMLAttributes<HTMLElement>;
  className?: string;
  style?: React.CSSProperties;
  $$scopeClassName?: string;
  children?: React.ReactNode;
};

const _StatusToast = React.forwardRef<HTMLElement, BaseStatusToastProps>(function _StatusToast(props, ref) {
  const _dismissBtnTag = (props.dismissBtn?.as ?? "button") as React.ElementType;
  const _messageTag = (props.message?.as ?? "span") as React.ElementType;
  const _rootTag = (props.root?.as ?? "div") as React.ElementType;
  const rootClasses = ["_pc_StatusToast_div_ccd5e021_0", `v-${props.kind ?? "info"}`, props.$$scopeClassName, props.className, props.root?.className].filter(Boolean).join(" ");
  return (
    <_rootTag ref={ref as React.Ref<never>} {..._omit(props.root as Record<string, unknown> | undefined, ["as", "className", "style", "children"])} className={rootClasses} style={{ ...props.root?.style, ...props.style }}>
      {props.root?.children !== undefined ? props.root.children : (<>
        <_messageTag {..._omit(props.message as Record<string, unknown> | undefined, ["as", "className", "children"])} className={["_pc_StatusToast_span_a2583600_0", props.message?.className].filter(Boolean).join(" ")}>
          {props.message?.children !== undefined ? props.message.children : (<>
            {props.text ?? "Saved"}
          </>)}
        </_messageTag>
        <_dismissBtnTag type="button" {..._omit(props.dismissBtn as Record<string, unknown> | undefined, ["as", "className", "children"])} className={["_pc_StatusToast_button_b87f5ca1_0", props.dismissBtn?.className].filter(Boolean).join(" ")}>
          {props.dismissBtn?.children !== undefined ? props.dismissBtn.children : (<>
            Dismiss
          </>)}
        </_dismissBtnTag>
      </>)}
    </_rootTag>
  );
});

export const StatusToast = React.memo(_script_0.StatusToast(_StatusToast));
export type StatusToastProps = React.ComponentProps<typeof StatusToast>;

