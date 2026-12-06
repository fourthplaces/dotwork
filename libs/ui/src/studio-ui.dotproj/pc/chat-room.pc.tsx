import React from "react";
import "./chat-room.pc.css";

function _omit<T extends Record<string, unknown>>(obj: T | undefined, keys: readonly string[]): Record<string, unknown> {
if (!obj) return {};
const next: Record<string, unknown> = {};
for (const key of Object.keys(obj)) {
if (!keys.includes(key)) next[key] = obj[key];
}
return next;
}

export type BaseRoomThreadBarProps = {
  resolved?: boolean;
  actions?: React.ReactNode;
  status?: React.ReactNode;
  root?: { as?: React.ElementType; className?: string; [dataAttr: `data-${string}`]: string | number | boolean | undefined } & React.HTMLAttributes<HTMLElement>;
  className?: string;
  style?: React.CSSProperties;
  $$scopeClassName?: string;
  children?: React.ReactNode;
};

const _RoomThreadBar = React.forwardRef<HTMLElement, BaseRoomThreadBarProps>(function _RoomThreadBar(props, ref) {
  const _rootTag = (props.root?.as ?? "div") as React.ElementType;
  const rootClasses = ["_pc_RoomThreadBar_div_36b72148_2", props.resolved ? "v-resolved" : "", props.$$scopeClassName, props.className, props.root?.className].filter(Boolean).join(" ");
  return (
    <_rootTag ref={ref as React.Ref<never>} {..._omit(props.root as Record<string, unknown> | undefined, ["as", "className", "style"])} className={rootClasses} style={{ ...props.root?.style, ...props.style }}>
      <span className="_pc_RoomThreadBar_span_36b72148_0">
        {props.status}
      </span>
      <div className="_pc_RoomThreadBar_div_36b72148_1">
        {props.actions}
      </div>
    </_rootTag>
  );
});

export type RoomThreadBarProps = BaseRoomThreadBarProps;
export const RoomThreadBar = React.memo(_RoomThreadBar);

export type BaseRoomActionBtnProps = {
  hovered?: boolean;
  accent?: boolean;
  root?: { as?: React.ElementType; className?: string; [dataAttr: `data-${string}`]: string | number | boolean | undefined } & React.ButtonHTMLAttributes<HTMLButtonElement>;
  className?: string;
  style?: React.CSSProperties;
  $$scopeClassName?: string;
  children?: React.ReactNode;
};

const _RoomActionBtn = React.forwardRef<HTMLElement, BaseRoomActionBtnProps>(function _RoomActionBtn(props, ref) {
  const _rootTag = (props.root?.as ?? "button") as React.ElementType;
  const rootClasses = ["_pc_RoomActionBtn_button_c1e9dfa1_0", props.hovered ? "v-hovered" : "", props.accent ? "v-accent" : "", props.$$scopeClassName, props.className, props.root?.className].filter(Boolean).join(" ");
  return (
    <_rootTag ref={ref as React.Ref<never>} type="button" {..._omit(props.root as Record<string, unknown> | undefined, ["as", "className", "style"])} className={rootClasses} style={{ ...props.root?.style, ...props.style }}>
      {props.children}
    </_rootTag>
  );
});

export type RoomActionBtnProps = BaseRoomActionBtnProps;
export const RoomActionBtn = React.memo(_RoomActionBtn);

export type BaseChatUserBubbleProps = {
  attachments?: React.ReactNode;
  meta?: React.ReactNode;
  body?: { as?: React.ElementType; className?: string; [dataAttr: `data-${string}`]: string | number | boolean | undefined } & React.HTMLAttributes<HTMLElement>;
  root?: { as?: React.ElementType; className?: string; [dataAttr: `data-${string}`]: string | number | boolean | undefined } & React.HTMLAttributes<HTMLElement>;
  className?: string;
  style?: React.CSSProperties;
  $$scopeClassName?: string;
  children?: React.ReactNode;
};

const _ChatUserBubble = React.forwardRef<HTMLElement, BaseChatUserBubbleProps>(function _ChatUserBubble(props, ref) {
  const _bodyTag = (props.body?.as ?? "div") as React.ElementType;
  const _rootTag = (props.root?.as ?? "div") as React.ElementType;
  const rootClasses = ["_pc_ChatUserBubble_div_34f54d8b_2", props.$$scopeClassName, props.className, props.root?.className].filter(Boolean).join(" ");
  return (
    <_rootTag ref={ref as React.Ref<never>} {..._omit(props.root as Record<string, unknown> | undefined, ["as", "className", "style"])} className={rootClasses} style={{ ...props.root?.style, ...props.style }}>
      {props.attachments}
      <_bodyTag {..._omit(props.body as Record<string, unknown> | undefined, ["as", "className"])} className={["_pc_ChatUserBubble_div_34f54d8b_0", props.body?.className].filter(Boolean).join(" ")}>
        {props.children}
      </_bodyTag>
      <div className="_pc_ChatUserBubble_div_34f54d8b_1">
        {props.meta}
      </div>
    </_rootTag>
  );
});

export type ChatUserBubbleProps = BaseChatUserBubbleProps;
export const ChatUserBubble = React.memo(_ChatUserBubble);

export type BaseChatAgentBubbleProps = {
  actions?: React.ReactNode;
  media?: React.ReactNode;
  replies?: React.ReactNode;
  steps?: React.ReactNode;
  body?: { as?: React.ElementType; className?: string; [dataAttr: `data-${string}`]: string | number | boolean | undefined } & React.HTMLAttributes<HTMLElement>;
  root?: { as?: React.ElementType; className?: string; [dataAttr: `data-${string}`]: string | number | boolean | undefined } & React.HTMLAttributes<HTMLElement>;
  className?: string;
  style?: React.CSSProperties;
  $$scopeClassName?: string;
  children?: React.ReactNode;
};

const _ChatAgentBubble = React.forwardRef<HTMLElement, BaseChatAgentBubbleProps>(function _ChatAgentBubble(props, ref) {
  const _bodyTag = (props.body?.as ?? "div") as React.ElementType;
  const _rootTag = (props.root?.as ?? "div") as React.ElementType;
  const rootClasses = ["_pc_ChatAgentBubble_div_8ec9270f_1", props.$$scopeClassName, props.className, props.root?.className].filter(Boolean).join(" ");
  return (
    <_rootTag ref={ref as React.Ref<never>} {..._omit(props.root as Record<string, unknown> | undefined, ["as", "className", "style"])} className={rootClasses} style={{ ...props.root?.style, ...props.style }}>
      {props.steps}
      <_bodyTag {..._omit(props.body as Record<string, unknown> | undefined, ["as", "className"])} className={["_pc_ChatAgentBubble_div_8ec9270f_0", props.body?.className].filter(Boolean).join(" ")}>
        {props.children}
      </_bodyTag>
      {props.actions}
      {props.replies}
      {props.media}
    </_rootTag>
  );
});

export type ChatAgentBubbleProps = BaseChatAgentBubbleProps;
export const ChatAgentBubble = React.memo(_ChatAgentBubble);

export type BaseQuickReplyChipProps = {
  hovered?: boolean;
  root?: { as?: React.ElementType; className?: string; [dataAttr: `data-${string}`]: string | number | boolean | undefined } & React.ButtonHTMLAttributes<HTMLButtonElement>;
  className?: string;
  style?: React.CSSProperties;
  $$scopeClassName?: string;
  children?: React.ReactNode;
};

const _QuickReplyChip = React.forwardRef<HTMLElement, BaseQuickReplyChipProps>(function _QuickReplyChip(props, ref) {
  const _rootTag = (props.root?.as ?? "button") as React.ElementType;
  const rootClasses = ["_pc_QuickReplyChip_button_959bfe97_0", props.hovered ? "v-hovered" : "", props.$$scopeClassName, props.className, props.root?.className].filter(Boolean).join(" ");
  return (
    <_rootTag ref={ref as React.Ref<never>} type="button" {..._omit(props.root as Record<string, unknown> | undefined, ["as", "className", "style"])} className={rootClasses} style={{ ...props.root?.style, ...props.style }}>
      {props.children}
    </_rootTag>
  );
});

export type QuickReplyChipProps = BaseQuickReplyChipProps;
export const QuickReplyChip = React.memo(_QuickReplyChip);

export type BaseCanvasPinMarkerProps = {
  active?: boolean;
  claimed?: boolean;
  orphaned?: boolean;
  hovered?: boolean;
  root?: { as?: React.ElementType; className?: string; [dataAttr: `data-${string}`]: string | number | boolean | undefined } & React.ButtonHTMLAttributes<HTMLButtonElement>;
  className?: string;
  style?: React.CSSProperties;
  $$scopeClassName?: string;
  children?: React.ReactNode;
};

const _CanvasPinMarker = React.forwardRef<HTMLElement, BaseCanvasPinMarkerProps>(function _CanvasPinMarker(props, ref) {
  const _rootTag = (props.root?.as ?? "button") as React.ElementType;
  const rootClasses = ["_pc_CanvasPinMarker_button_bf0a210b_0", props.active ? "v-active" : "", props.claimed ? "v-claimed" : "", props.orphaned ? "v-orphaned" : "", props.hovered ? "v-hovered" : "", props.$$scopeClassName, props.className, props.root?.className].filter(Boolean).join(" ");
  return (
    <_rootTag ref={ref as React.Ref<never>} type="button" {..._omit(props.root as Record<string, unknown> | undefined, ["as", "className", "style"])} className={rootClasses} style={{ ...props.root?.style, ...props.style }}>
      {props.children}
    </_rootTag>
  );
});

export type CanvasPinMarkerProps = BaseCanvasPinMarkerProps;
export const CanvasPinMarker = React.memo(_CanvasPinMarker);

export type BaseCanvasPinComposerProps = {
  body?: React.ReactNode;
  footer?: React.ReactNode;
  header?: React.ReactNode;
  root?: { as?: React.ElementType; className?: string; [dataAttr: `data-${string}`]: string | number | boolean | undefined } & React.HTMLAttributes<HTMLElement>;
  className?: string;
  style?: React.CSSProperties;
  $$scopeClassName?: string;
  children?: React.ReactNode;
};

const _CanvasPinComposer = React.forwardRef<HTMLElement, BaseCanvasPinComposerProps>(function _CanvasPinComposer(props, ref) {
  const _rootTag = (props.root?.as ?? "div") as React.ElementType;
  const rootClasses = ["_pc_CanvasPinComposer_div_b2ba0e9b_2", props.$$scopeClassName, props.className, props.root?.className].filter(Boolean).join(" ");
  return (
    <_rootTag ref={ref as React.Ref<never>} {..._omit(props.root as Record<string, unknown> | undefined, ["as", "className", "style"])} className={rootClasses} style={{ ...props.root?.style, ...props.style }}>
      <div className="_pc_CanvasPinComposer_div_b2ba0e9b_0">
        {props.header}
      </div>
      {props.body}
      <div className="_pc_CanvasPinComposer_div_b2ba0e9b_1">
        {props.footer}
      </div>
    </_rootTag>
  );
});

export type CanvasPinComposerProps = BaseCanvasPinComposerProps;
export const CanvasPinComposer = React.memo(_CanvasPinComposer);

export type BasePresenceClusterProps = {
  root?: { as?: React.ElementType; className?: string; [dataAttr: `data-${string}`]: string | number | boolean | undefined } & React.HTMLAttributes<HTMLElement>;
  className?: string;
  style?: React.CSSProperties;
  $$scopeClassName?: string;
  children?: React.ReactNode;
};

const _PresenceCluster = React.forwardRef<HTMLElement, BasePresenceClusterProps>(function _PresenceCluster(props, ref) {
  const _rootTag = (props.root?.as ?? "div") as React.ElementType;
  const rootClasses = ["_pc_PresenceCluster_div_efd61ab3_0", props.$$scopeClassName, props.className, props.root?.className].filter(Boolean).join(" ");
  return (
    <_rootTag ref={ref as React.Ref<never>} {..._omit(props.root as Record<string, unknown> | undefined, ["as", "className", "style"])} className={rootClasses} style={{ ...props.root?.style, ...props.style }}>
      {props.children}
    </_rootTag>
  );
});

export type PresenceClusterProps = BasePresenceClusterProps;
export const PresenceCluster = React.memo(_PresenceCluster);

export type BasePresenceAvatarProps = {
  self?: boolean;
  agent?: boolean;
  following?: boolean;
  hovered?: boolean;
  initials?: { as?: React.ElementType; className?: string; [dataAttr: `data-${string}`]: string | number | boolean | undefined } & React.HTMLAttributes<HTMLElement>;
  onlineDot?: { as?: React.ElementType; className?: string; [dataAttr: `data-${string}`]: string | number | boolean | undefined } & React.HTMLAttributes<HTMLElement>;
  root?: { as?: React.ElementType; className?: string; [dataAttr: `data-${string}`]: string | number | boolean | undefined } & React.ButtonHTMLAttributes<HTMLButtonElement>;
  className?: string;
  style?: React.CSSProperties;
  $$scopeClassName?: string;
  children?: React.ReactNode;
};

const _PresenceAvatar = React.forwardRef<HTMLElement, BasePresenceAvatarProps>(function _PresenceAvatar(props, ref) {
  const _initialsTag = (props.initials?.as ?? "span") as React.ElementType;
  const _onlineDotTag = (props.onlineDot?.as ?? "span") as React.ElementType;
  const _rootTag = (props.root?.as ?? "button") as React.ElementType;
  const rootClasses = ["_pc_PresenceAvatar_button_fb6a45d2_2", props.self ? "v-self" : "", props.agent ? "v-agent" : "", props.following ? "v-following" : "", props.hovered ? "v-hovered" : "", props.$$scopeClassName, props.className, props.root?.className].filter(Boolean).join(" ");
  return (
    <_rootTag ref={ref as React.Ref<never>} type="button" {..._omit(props.root as Record<string, unknown> | undefined, ["as", "className", "style"])} className={rootClasses} style={{ ...props.root?.style, ...props.style }}>
      <_initialsTag {..._omit(props.initials as Record<string, unknown> | undefined, ["as", "className"])} className={["_pc_PresenceAvatar_span_fb6a45d2_0", props.initials?.className].filter(Boolean).join(" ")}>
        {props.children}
      </_initialsTag>
      <_onlineDotTag {..._omit(props.onlineDot as Record<string, unknown> | undefined, ["as", "className"])} className={["_pc_PresenceAvatar_span_fb6a45d2_1", props.onlineDot?.className].filter(Boolean).join(" ")} />
    </_rootTag>
  );
});

export type PresenceAvatarProps = BasePresenceAvatarProps;
export const PresenceAvatar = React.memo(_PresenceAvatar);

