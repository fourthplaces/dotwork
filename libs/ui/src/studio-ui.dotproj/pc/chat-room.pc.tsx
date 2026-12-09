import React from "react";
import "./tokens.pc.css";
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
  const rootClasses = ["_pc_RoomThreadBar_div_93e262d2_0", props.resolved ? "v-resolved" : "", props.$$scopeClassName, props.className, props.root?.className].filter(Boolean).join(" ");
  return (
    <_rootTag ref={ref as React.Ref<never>} {..._omit(props.root as Record<string, unknown> | undefined, ["as", "className", "style", "children"])} className={rootClasses} style={{ ...props.root?.style, ...props.style }}>
      {props.root?.children !== undefined ? props.root.children : (<>
        <span className="_pc_RoomThreadBar_span_a3c75a90_0">
          {props.status}
        </span>
        <div className="_pc_RoomThreadBar_div_46870668_0">
          {props.actions}
        </div>
      </>)}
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
  const rootClasses = ["_pc_RoomActionBtn_button_394f3e36_0", props.hovered ? "v-hovered" : "", props.accent ? "v-accent" : "", props.$$scopeClassName, props.className, props.root?.className].filter(Boolean).join(" ");
  return (
    <_rootTag ref={ref as React.Ref<never>} type="button" {..._omit(props.root as Record<string, unknown> | undefined, ["as", "className", "style", "children"])} className={rootClasses} style={{ ...props.root?.style, ...props.style }}>
      {props.root?.children !== undefined ? props.root.children : (<>
        {props.children}
      </>)}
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
  const rootClasses = ["_pc_ChatUserBubble_div_8fc82fd3_0", props.$$scopeClassName, props.className, props.root?.className].filter(Boolean).join(" ");
  return (
    <_rootTag ref={ref as React.Ref<never>} {..._omit(props.root as Record<string, unknown> | undefined, ["as", "className", "style", "children"])} className={rootClasses} style={{ ...props.root?.style, ...props.style }}>
      {props.root?.children !== undefined ? props.root.children : (<>
        {props.attachments}
        <_bodyTag {..._omit(props.body as Record<string, unknown> | undefined, ["as", "className", "children"])} className={["_pc_ChatUserBubble_div_eee18597_0", props.body?.className].filter(Boolean).join(" ")}>
          {props.body?.children !== undefined ? props.body.children : (<>
            {props.children}
          </>)}
        </_bodyTag>
        <div className="_pc_ChatUserBubble_div_edda7b32_0">
          {props.meta}
        </div>
      </>)}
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
  const rootClasses = ["_pc_ChatAgentBubble_div_a1010477_0", props.$$scopeClassName, props.className, props.root?.className].filter(Boolean).join(" ");
  return (
    <_rootTag ref={ref as React.Ref<never>} {..._omit(props.root as Record<string, unknown> | undefined, ["as", "className", "style", "children"])} className={rootClasses} style={{ ...props.root?.style, ...props.style }}>
      {props.root?.children !== undefined ? props.root.children : (<>
        {props.steps}
        <_bodyTag {..._omit(props.body as Record<string, unknown> | undefined, ["as", "className", "children"])} className={["_pc_ChatAgentBubble_div_210e55dc_0", props.body?.className].filter(Boolean).join(" ")}>
          {props.body?.children !== undefined ? props.body.children : (<>
            {props.children}
          </>)}
        </_bodyTag>
        {props.actions}
        {props.replies}
        {props.media}
      </>)}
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
  const rootClasses = ["_pc_QuickReplyChip_button_4a16847c_0", props.hovered ? "v-hovered" : "", props.$$scopeClassName, props.className, props.root?.className].filter(Boolean).join(" ");
  return (
    <_rootTag ref={ref as React.Ref<never>} type="button" {..._omit(props.root as Record<string, unknown> | undefined, ["as", "className", "style", "children"])} className={rootClasses} style={{ ...props.root?.style, ...props.style }}>
      {props.root?.children !== undefined ? props.root.children : (<>
        {props.children}
      </>)}
    </_rootTag>
  );
});

export type QuickReplyChipProps = BaseQuickReplyChipProps;
export const QuickReplyChip = React.memo(_QuickReplyChip);

export type BaseCanvasPinMarkerProps = {
  active?: boolean;
  claimed?: boolean;
  working?: boolean;
  responded?: boolean;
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
  const rootClasses = ["_pc_CanvasPinMarker_button_e8688210_0", props.active ? "v-active" : "", props.claimed ? "v-claimed" : "", props.working ? "v-working" : "", props.responded ? "v-responded" : "", props.orphaned ? "v-orphaned" : "", props.hovered ? "v-hovered" : "", props.$$scopeClassName, props.className, props.root?.className].filter(Boolean).join(" ");
  return (
    <_rootTag ref={ref as React.Ref<never>} type="button" {..._omit(props.root as Record<string, unknown> | undefined, ["as", "className", "style", "children"])} className={rootClasses} style={{ ...props.root?.style, ...props.style }}>
      {props.root?.children !== undefined ? props.root.children : (<>
        {props.children}
      </>)}
    </_rootTag>
  );
});

export type CanvasPinMarkerProps = BaseCanvasPinMarkerProps;
export const CanvasPinMarker = React.memo(_CanvasPinMarker);

export type BaseCanvasPinActivityPillProps = {
  dot?: { as?: React.ElementType; className?: string; [dataAttr: `data-${string}`]: string | number | boolean | undefined } & React.HTMLAttributes<HTMLElement>;
  label?: { as?: React.ElementType; className?: string; [dataAttr: `data-${string}`]: string | number | boolean | undefined } & React.HTMLAttributes<HTMLElement>;
  root?: { as?: React.ElementType; className?: string; [dataAttr: `data-${string}`]: string | number | boolean | undefined } & React.HTMLAttributes<HTMLElement>;
  className?: string;
  style?: React.CSSProperties;
  $$scopeClassName?: string;
  children?: React.ReactNode;
};

const _CanvasPinActivityPill = React.forwardRef<HTMLElement, BaseCanvasPinActivityPillProps>(function _CanvasPinActivityPill(props, ref) {
  const _dotTag = (props.dot?.as ?? "span") as React.ElementType;
  const _labelTag = (props.label?.as ?? "span") as React.ElementType;
  const _rootTag = (props.root?.as ?? "div") as React.ElementType;
  const rootClasses = ["_pc_CanvasPinActivityPill_div_08bdaa7f_0", props.$$scopeClassName, props.className, props.root?.className].filter(Boolean).join(" ");
  return (
    <_rootTag ref={ref as React.Ref<never>} {..._omit(props.root as Record<string, unknown> | undefined, ["as", "className", "style", "children"])} className={rootClasses} style={{ ...props.root?.style, ...props.style }}>
      {props.root?.children !== undefined ? props.root.children : (<>
        <_dotTag {..._omit(props.dot as Record<string, unknown> | undefined, ["as", "className"])} className={["_pc_CanvasPinActivityPill_span_81078816_0", props.dot?.className].filter(Boolean).join(" ")} />
        <_labelTag {..._omit(props.label as Record<string, unknown> | undefined, ["as", "className", "children"])} className={["_pc_CanvasPinActivityPill_span_32f71793_0", props.label?.className].filter(Boolean).join(" ")}>
          {props.label?.children !== undefined ? props.label.children : (<>
            {props.children}
          </>)}
        </_labelTag>
      </>)}
    </_rootTag>
  );
});

export type CanvasPinActivityPillProps = BaseCanvasPinActivityPillProps;
export const CanvasPinActivityPill = React.memo(_CanvasPinActivityPill);

export type BaseCanvasPinComposerProps = {
  responded?: boolean;
  body?: React.ReactNode;
  footer?: React.ReactNode;
  header?: React.ReactNode;
  anchorDot?: { as?: React.ElementType; className?: string; [dataAttr: `data-${string}`]: string | number | boolean | undefined } & React.HTMLAttributes<HTMLElement>;
  pointerBeak?: { as?: React.ElementType; className?: string; [dataAttr: `data-${string}`]: string | number | boolean | undefined } & React.HTMLAttributes<HTMLElement>;
  root?: { as?: React.ElementType; className?: string; [dataAttr: `data-${string}`]: string | number | boolean | undefined } & React.HTMLAttributes<HTMLElement>;
  className?: string;
  style?: React.CSSProperties;
  $$scopeClassName?: string;
  children?: React.ReactNode;
};

const _CanvasPinComposer = React.forwardRef<HTMLElement, BaseCanvasPinComposerProps>(function _CanvasPinComposer(props, ref) {
  const _anchorDotTag = (props.anchorDot?.as ?? "span") as React.ElementType;
  const _pointerBeakTag = (props.pointerBeak?.as ?? "span") as React.ElementType;
  const _rootTag = (props.root?.as ?? "div") as React.ElementType;
  const rootClasses = ["_pc_CanvasPinComposer_div_846b2103_0", props.responded ? "v-responded" : "", props.$$scopeClassName, props.className, props.root?.className].filter(Boolean).join(" ");
  return (
    <_rootTag ref={ref as React.Ref<never>} {..._omit(props.root as Record<string, unknown> | undefined, ["as", "className", "style", "children"])} className={rootClasses} style={{ ...props.root?.style, ...props.style }}>
      {props.root?.children !== undefined ? props.root.children : (<>
        <_anchorDotTag {..._omit(props.anchorDot as Record<string, unknown> | undefined, ["as", "className"])} className={["_pc_CanvasPinComposer_span_34c70dc8_0", props.anchorDot?.className].filter(Boolean).join(" ")} />
        <_pointerBeakTag {..._omit(props.pointerBeak as Record<string, unknown> | undefined, ["as", "className"])} className={["_pc_CanvasPinComposer_span_32033d08_0", props.pointerBeak?.className].filter(Boolean).join(" ")} />
        <div className="_pc_CanvasPinComposer_div_1a7bca16_0">
          {props.header}
        </div>
        {props.body}
        <div className="_pc_CanvasPinComposer_div_82e940fc_0">
          {props.footer}
        </div>
      </>)}
    </_rootTag>
  );
});

export type CanvasPinComposerProps = BaseCanvasPinComposerProps;
export const CanvasPinComposer = React.memo(_CanvasPinComposer);

export type BaseCanvasPinReplyProps = {
  author?: React.ReactNode;
  avatar?: React.ReactNode;
  status?: React.ReactNode;
  actorLeft?: { as?: React.ElementType; className?: string; [dataAttr: `data-${string}`]: string | number | boolean | undefined } & React.HTMLAttributes<HTMLElement>;
  actorRow?: { as?: React.ElementType; className?: string; [dataAttr: `data-${string}`]: string | number | boolean | undefined } & React.HTMLAttributes<HTMLElement>;
  badge?: { as?: React.ElementType; className?: string; [dataAttr: `data-${string}`]: string | number | boolean | undefined } & React.HTMLAttributes<HTMLElement>;
  message?: { as?: React.ElementType; className?: string; [dataAttr: `data-${string}`]: string | number | boolean | undefined } & React.HTMLAttributes<HTMLElement>;
  name?: { as?: React.ElementType; className?: string; [dataAttr: `data-${string}`]: string | number | boolean | undefined } & React.HTMLAttributes<HTMLElement>;
  root?: { as?: React.ElementType; className?: string; [dataAttr: `data-${string}`]: string | number | boolean | undefined } & React.HTMLAttributes<HTMLElement>;
  className?: string;
  style?: React.CSSProperties;
  $$scopeClassName?: string;
  children?: React.ReactNode;
};

const _CanvasPinReply = React.forwardRef<HTMLElement, BaseCanvasPinReplyProps>(function _CanvasPinReply(props, ref) {
  const _actorLeftTag = (props.actorLeft?.as ?? "div") as React.ElementType;
  const _actorRowTag = (props.actorRow?.as ?? "div") as React.ElementType;
  const _badgeTag = (props.badge?.as ?? "span") as React.ElementType;
  const _messageTag = (props.message?.as ?? "div") as React.ElementType;
  const _nameTag = (props.name?.as ?? "span") as React.ElementType;
  const _rootTag = (props.root?.as ?? "div") as React.ElementType;
  const rootClasses = ["_pc_CanvasPinReply_div_cef22865_0", props.$$scopeClassName, props.className, props.root?.className].filter(Boolean).join(" ");
  return (
    <_rootTag ref={ref as React.Ref<never>} {..._omit(props.root as Record<string, unknown> | undefined, ["as", "className", "style", "children"])} className={rootClasses} style={{ ...props.root?.style, ...props.style }}>
      {props.root?.children !== undefined ? props.root.children : (<>
        <_actorRowTag {..._omit(props.actorRow as Record<string, unknown> | undefined, ["as", "className", "children"])} className={["_pc_CanvasPinReply_div_b9adf305_0", props.actorRow?.className].filter(Boolean).join(" ")}>
          {props.actorRow?.children !== undefined ? props.actorRow.children : (<>
            <_actorLeftTag {..._omit(props.actorLeft as Record<string, unknown> | undefined, ["as", "className", "children"])} className={["_pc_CanvasPinReply_div_2b2bc220_0", props.actorLeft?.className].filter(Boolean).join(" ")}>
              {props.actorLeft?.children !== undefined ? props.actorLeft.children : (<>
                <_badgeTag {..._omit(props.badge as Record<string, unknown> | undefined, ["as", "className", "children"])} className={["_pc_CanvasPinReply_span_0a244255_0", props.badge?.className].filter(Boolean).join(" ")}>
                  {props.badge?.children !== undefined ? props.badge.children : (<>
                    {props.avatar}
                  </>)}
                </_badgeTag>
                <_nameTag {..._omit(props.name as Record<string, unknown> | undefined, ["as", "className", "children"])} className={["_pc_CanvasPinReply_span_0962bbed_0", props.name?.className].filter(Boolean).join(" ")}>
                  {props.name?.children !== undefined ? props.name.children : (<>
                    {props.author}
                  </>)}
                </_nameTag>
              </>)}
            </_actorLeftTag>
            <span className="_pc_CanvasPinReply_span_e60bff27_0">
              {props.status}
            </span>
          </>)}
        </_actorRowTag>
        <_messageTag {..._omit(props.message as Record<string, unknown> | undefined, ["as", "className", "children"])} className={["_pc_CanvasPinReply_div_31d08f2d_0", props.message?.className].filter(Boolean).join(" ")}>
          {props.message?.children !== undefined ? props.message.children : (<>
            {props.children}
          </>)}
        </_messageTag>
      </>)}
    </_rootTag>
  );
});

export type CanvasPinReplyProps = BaseCanvasPinReplyProps;
export const CanvasPinReply = React.memo(_CanvasPinReply);

export type BasePresenceClusterProps = {
  root?: { as?: React.ElementType; className?: string; [dataAttr: `data-${string}`]: string | number | boolean | undefined } & React.HTMLAttributes<HTMLElement>;
  className?: string;
  style?: React.CSSProperties;
  $$scopeClassName?: string;
  children?: React.ReactNode;
};

const _PresenceCluster = React.forwardRef<HTMLElement, BasePresenceClusterProps>(function _PresenceCluster(props, ref) {
  const _rootTag = (props.root?.as ?? "div") as React.ElementType;
  const rootClasses = ["_pc_PresenceCluster_div_0750d82b_0", props.$$scopeClassName, props.className, props.root?.className].filter(Boolean).join(" ");
  return (
    <_rootTag ref={ref as React.Ref<never>} {..._omit(props.root as Record<string, unknown> | undefined, ["as", "className", "style", "children"])} className={rootClasses} style={{ ...props.root?.style, ...props.style }}>
      {props.root?.children !== undefined ? props.root.children : (<>
        {props.children}
      </>)}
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
  const rootClasses = ["_pc_PresenceAvatar_button_176f7cfd_0", props.self ? "v-self" : "", props.agent ? "v-agent" : "", props.following ? "v-following" : "", props.hovered ? "v-hovered" : "", props.$$scopeClassName, props.className, props.root?.className].filter(Boolean).join(" ");
  return (
    <_rootTag ref={ref as React.Ref<never>} type="button" {..._omit(props.root as Record<string, unknown> | undefined, ["as", "className", "style", "children"])} className={rootClasses} style={{ ...props.root?.style, ...props.style }}>
      {props.root?.children !== undefined ? props.root.children : (<>
        <_initialsTag {..._omit(props.initials as Record<string, unknown> | undefined, ["as", "className", "children"])} className={["_pc_PresenceAvatar_span_a897e9da_0", props.initials?.className].filter(Boolean).join(" ")}>
          {props.initials?.children !== undefined ? props.initials.children : (<>
            {props.children}
          </>)}
        </_initialsTag>
        <_onlineDotTag {..._omit(props.onlineDot as Record<string, unknown> | undefined, ["as", "className"])} className={["_pc_PresenceAvatar_span_7a5cb41f_0", props.onlineDot?.className].filter(Boolean).join(" ")} />
      </>)}
    </_rootTag>
  );
});

export type PresenceAvatarProps = BasePresenceAvatarProps;
export const PresenceAvatar = React.memo(_PresenceAvatar);

export type BaseDiagnosticsBadgeProps = {
  clean?: boolean;
  warn?: boolean;
  error?: boolean;
  hovered?: boolean;
  dot?: { as?: React.ElementType; className?: string; [dataAttr: `data-${string}`]: string | number | boolean | undefined } & React.HTMLAttributes<HTMLElement>;
  root?: { as?: React.ElementType; className?: string; [dataAttr: `data-${string}`]: string | number | boolean | undefined } & React.ButtonHTMLAttributes<HTMLButtonElement>;
  className?: string;
  style?: React.CSSProperties;
  $$scopeClassName?: string;
  children?: React.ReactNode;
};

const _DiagnosticsBadge = React.forwardRef<HTMLElement, BaseDiagnosticsBadgeProps>(function _DiagnosticsBadge(props, ref) {
  const _dotTag = (props.dot?.as ?? "span") as React.ElementType;
  const _rootTag = (props.root?.as ?? "button") as React.ElementType;
  const rootClasses = ["_pc_DiagnosticsBadge_button_b90f8130_0", props.clean ? "v-clean" : "", props.warn ? "v-warn" : "", props.error ? "v-error" : "", props.hovered ? "v-hovered" : "", props.$$scopeClassName, props.className, props.root?.className].filter(Boolean).join(" ");
  return (
    <_rootTag ref={ref as React.Ref<never>} type="button" {..._omit(props.root as Record<string, unknown> | undefined, ["as", "className", "style", "children"])} className={rootClasses} style={{ ...props.root?.style, ...props.style }}>
      {props.root?.children !== undefined ? props.root.children : (<>
        <_dotTag {..._omit(props.dot as Record<string, unknown> | undefined, ["as", "className"])} className={["_pc_DiagnosticsBadge_span_b37831ec_0", props.dot?.className].filter(Boolean).join(" ")} />
        {props.children}
      </>)}
    </_rootTag>
  );
});

export type DiagnosticsBadgeProps = BaseDiagnosticsBadgeProps;
export const DiagnosticsBadge = React.memo(_DiagnosticsBadge);

export type BaseDiagnosticsPopoverProps = {
  header?: React.ReactNode;
  list?: { as?: React.ElementType; className?: string; [dataAttr: `data-${string}`]: string | number | boolean | undefined } & React.HTMLAttributes<HTMLElement>;
  root?: { as?: React.ElementType; className?: string; [dataAttr: `data-${string}`]: string | number | boolean | undefined } & React.HTMLAttributes<HTMLElement>;
  className?: string;
  style?: React.CSSProperties;
  $$scopeClassName?: string;
  children?: React.ReactNode;
};

const _DiagnosticsPopover = React.forwardRef<HTMLElement, BaseDiagnosticsPopoverProps>(function _DiagnosticsPopover(props, ref) {
  const _listTag = (props.list?.as ?? "div") as React.ElementType;
  const _rootTag = (props.root?.as ?? "div") as React.ElementType;
  const rootClasses = ["_pc_DiagnosticsPopover_div_18f45ba9_0", props.$$scopeClassName, props.className, props.root?.className].filter(Boolean).join(" ");
  return (
    <_rootTag ref={ref as React.Ref<never>} {..._omit(props.root as Record<string, unknown> | undefined, ["as", "className", "style", "children"])} className={rootClasses} style={{ ...props.root?.style, ...props.style }}>
      {props.root?.children !== undefined ? props.root.children : (<>
        <div className="_pc_DiagnosticsPopover_div_dca13e3e_0">
          {props.header}
        </div>
        <_listTag {..._omit(props.list as Record<string, unknown> | undefined, ["as", "className", "children"])} className={["_pc_DiagnosticsPopover_div_12daee1f_0", props.list?.className].filter(Boolean).join(" ")}>
          {props.list?.children !== undefined ? props.list.children : (<>
            {props.children}
          </>)}
        </_listTag>
      </>)}
    </_rootTag>
  );
});

export type DiagnosticsPopoverProps = BaseDiagnosticsPopoverProps;
export const DiagnosticsPopover = React.memo(_DiagnosticsPopover);

export type BaseDiagnosticRowProps = {
  error?: boolean;
  warning?: boolean;
  info?: boolean;
  hovered?: boolean;
  hint?: React.ReactNode;
  meta?: React.ReactNode;
  msg?: { as?: React.ElementType; className?: string; [dataAttr: `data-${string}`]: string | number | boolean | undefined } & React.HTMLAttributes<HTMLElement>;
  root?: { as?: React.ElementType; className?: string; [dataAttr: `data-${string}`]: string | number | boolean | undefined } & React.HTMLAttributes<HTMLElement>;
  topLine?: { as?: React.ElementType; className?: string; [dataAttr: `data-${string}`]: string | number | boolean | undefined } & React.HTMLAttributes<HTMLElement>;
  className?: string;
  style?: React.CSSProperties;
  $$scopeClassName?: string;
  children?: React.ReactNode;
};

const _DiagnosticRow = React.forwardRef<HTMLElement, BaseDiagnosticRowProps>(function _DiagnosticRow(props, ref) {
  const _msgTag = (props.msg?.as ?? "div") as React.ElementType;
  const _rootTag = (props.root?.as ?? "div") as React.ElementType;
  const _topLineTag = (props.topLine?.as ?? "div") as React.ElementType;
  const rootClasses = ["_pc_DiagnosticRow_div_755a526b_0", props.error ? "v-error" : "", props.warning ? "v-warning" : "", props.info ? "v-info" : "", props.hovered ? "v-hovered" : "", props.$$scopeClassName, props.className, props.root?.className].filter(Boolean).join(" ");
  return (
    <_rootTag ref={ref as React.Ref<never>} {..._omit(props.root as Record<string, unknown> | undefined, ["as", "className", "style", "children"])} className={rootClasses} style={{ ...props.root?.style, ...props.style }}>
      {props.root?.children !== undefined ? props.root.children : (<>
        <_topLineTag {..._omit(props.topLine as Record<string, unknown> | undefined, ["as", "className", "children"])} className={["_pc_DiagnosticRow_div_d1d76727_0", props.topLine?.className].filter(Boolean).join(" ")}>
          {props.topLine?.children !== undefined ? props.topLine.children : (<>
            {props.meta}
          </>)}
        </_topLineTag>
        <_msgTag {..._omit(props.msg as Record<string, unknown> | undefined, ["as", "className", "children"])} className={["_pc_DiagnosticRow_div_20954157_0", props.msg?.className].filter(Boolean).join(" ")}>
          {props.msg?.children !== undefined ? props.msg.children : (<>
            {props.children}
          </>)}
        </_msgTag>
        <div className="_pc_DiagnosticRow_div_f5e65dcf_0">
          {props.hint}
        </div>
      </>)}
    </_rootTag>
  );
});

export type DiagnosticRowProps = BaseDiagnosticRowProps;
export const DiagnosticRow = React.memo(_DiagnosticRow);

export type BaseGlobalModePillProps = {
  active?: boolean;
  hovered?: boolean;
  dot?: { as?: React.ElementType; className?: string; [dataAttr: `data-${string}`]: string | number | boolean | undefined } & React.HTMLAttributes<HTMLElement>;
  root?: { as?: React.ElementType; className?: string; [dataAttr: `data-${string}`]: string | number | boolean | undefined } & React.ButtonHTMLAttributes<HTMLButtonElement>;
  className?: string;
  style?: React.CSSProperties;
  $$scopeClassName?: string;
  children?: React.ReactNode;
};

const _GlobalModePill = React.forwardRef<HTMLElement, BaseGlobalModePillProps>(function _GlobalModePill(props, ref) {
  const _dotTag = (props.dot?.as ?? "span") as React.ElementType;
  const _rootTag = (props.root?.as ?? "button") as React.ElementType;
  const rootClasses = ["_pc_GlobalModePill_button_1236201c_0", props.active ? "v-active" : "", props.hovered ? "v-hovered" : "", props.$$scopeClassName, props.className, props.root?.className].filter(Boolean).join(" ");
  return (
    <_rootTag ref={ref as React.Ref<never>} type="button" {..._omit(props.root as Record<string, unknown> | undefined, ["as", "className", "style", "children"])} className={rootClasses} style={{ ...props.root?.style, ...props.style }}>
      {props.root?.children !== undefined ? props.root.children : (<>
        <_dotTag {..._omit(props.dot as Record<string, unknown> | undefined, ["as", "className"])} className={["_pc_GlobalModePill_span_dfb31b47_0", props.dot?.className].filter(Boolean).join(" ")} />
        {props.children}
      </>)}
    </_rootTag>
  );
});

export type GlobalModePillProps = BaseGlobalModePillProps;
export const GlobalModePill = React.memo(_GlobalModePill);

export type BaseQueuedMessageTrayProps = {
  headerAction?: React.ReactNode;
  heading?: React.ReactNode;
  headingRow?: { as?: React.ElementType; className?: string; [dataAttr: `data-${string}`]: string | number | boolean | undefined } & React.HTMLAttributes<HTMLElement>;
  list?: { as?: React.ElementType; className?: string; [dataAttr: `data-${string}`]: string | number | boolean | undefined } & React.HTMLAttributes<HTMLElement>;
  root?: { as?: React.ElementType; className?: string; [dataAttr: `data-${string}`]: string | number | boolean | undefined } & React.HTMLAttributes<HTMLElement>;
  className?: string;
  style?: React.CSSProperties;
  $$scopeClassName?: string;
  children?: React.ReactNode;
};

const _QueuedMessageTray = React.forwardRef<HTMLElement, BaseQueuedMessageTrayProps>(function _QueuedMessageTray(props, ref) {
  const _headingRowTag = (props.headingRow?.as ?? "div") as React.ElementType;
  const _listTag = (props.list?.as ?? "div") as React.ElementType;
  const _rootTag = (props.root?.as ?? "div") as React.ElementType;
  const rootClasses = ["_pc_QueuedMessageTray_div_4e50f412_0", props.$$scopeClassName, props.className, props.root?.className].filter(Boolean).join(" ");
  return (
    <_rootTag ref={ref as React.Ref<never>} {..._omit(props.root as Record<string, unknown> | undefined, ["as", "className", "style", "children"])} className={rootClasses} style={{ ...props.root?.style, ...props.style }}>
      {props.root?.children !== undefined ? props.root.children : (<>
        <_headingRowTag {..._omit(props.headingRow as Record<string, unknown> | undefined, ["as", "className", "children"])} className={["_pc_QueuedMessageTray_div_53aefc31_0", props.headingRow?.className].filter(Boolean).join(" ")}>
          {props.headingRow?.children !== undefined ? props.headingRow.children : (<>
            {props.heading}
            {props.headerAction}
          </>)}
        </_headingRowTag>
        <_listTag {..._omit(props.list as Record<string, unknown> | undefined, ["as", "className", "children"])} className={["_pc_QueuedMessageTray_div_0770f697_0", props.list?.className].filter(Boolean).join(" ")}>
          {props.list?.children !== undefined ? props.list.children : (<>
            {props.children}
          </>)}
        </_listTag>
      </>)}
    </_rootTag>
  );
});

export type QueuedMessageTrayProps = BaseQueuedMessageTrayProps;
export const QueuedMessageTray = React.memo(_QueuedMessageTray);

export type BaseQueuedMessageCardProps = {
  hovered?: boolean;
  actions?: React.ReactNode;
  badge?: React.ReactNode;
  meta?: React.ReactNode;
  actionsRow?: { as?: React.ElementType; className?: string; [dataAttr: `data-${string}`]: string | number | boolean | undefined } & React.HTMLAttributes<HTMLElement>;
  root?: { as?: React.ElementType; className?: string; [dataAttr: `data-${string}`]: string | number | boolean | undefined } & React.HTMLAttributes<HTMLElement>;
  textBody?: { as?: React.ElementType; className?: string; [dataAttr: `data-${string}`]: string | number | boolean | undefined } & React.HTMLAttributes<HTMLElement>;
  topRow?: { as?: React.ElementType; className?: string; [dataAttr: `data-${string}`]: string | number | boolean | undefined } & React.HTMLAttributes<HTMLElement>;
  className?: string;
  style?: React.CSSProperties;
  $$scopeClassName?: string;
  children?: React.ReactNode;
};

const _QueuedMessageCard = React.forwardRef<HTMLElement, BaseQueuedMessageCardProps>(function _QueuedMessageCard(props, ref) {
  const _actionsRowTag = (props.actionsRow?.as ?? "div") as React.ElementType;
  const _rootTag = (props.root?.as ?? "div") as React.ElementType;
  const _textBodyTag = (props.textBody?.as ?? "div") as React.ElementType;
  const _topRowTag = (props.topRow?.as ?? "div") as React.ElementType;
  const rootClasses = ["_pc_QueuedMessageCard_div_9b8fed80_0", props.hovered ? "v-hovered" : "", props.$$scopeClassName, props.className, props.root?.className].filter(Boolean).join(" ");
  return (
    <_rootTag ref={ref as React.Ref<never>} {..._omit(props.root as Record<string, unknown> | undefined, ["as", "className", "style", "children"])} className={rootClasses} style={{ ...props.root?.style, ...props.style }}>
      {props.root?.children !== undefined ? props.root.children : (<>
        <_topRowTag {..._omit(props.topRow as Record<string, unknown> | undefined, ["as", "className", "children"])} className={["_pc_QueuedMessageCard_div_56b2828b_0", props.topRow?.className].filter(Boolean).join(" ")}>
          {props.topRow?.children !== undefined ? props.topRow.children : (<>
            <_textBodyTag {..._omit(props.textBody as Record<string, unknown> | undefined, ["as", "className", "children"])} className={["_pc_QueuedMessageCard_div_54806728_0", props.textBody?.className].filter(Boolean).join(" ")}>
              {props.textBody?.children !== undefined ? props.textBody.children : (<>
                {props.children}
              </>)}
            </_textBodyTag>
            <span className="_pc_QueuedMessageCard_span_71e26753_0">
              {props.badge}
            </span>
          </>)}
        </_topRowTag>
        <_actionsRowTag {..._omit(props.actionsRow as Record<string, unknown> | undefined, ["as", "className", "children"])} className={["_pc_QueuedMessageCard_div_9b981387_0", props.actionsRow?.className].filter(Boolean).join(" ")}>
          {props.actionsRow?.children !== undefined ? props.actionsRow.children : (<>
            <div className="_pc_QueuedMessageCard_div_1a0fcb3a_0">
              {props.meta}
            </div>
            <div className="_pc_QueuedMessageCard_div_7ee785ba_0">
              {props.actions}
            </div>
          </>)}
        </_actionsRowTag>
      </>)}
    </_rootTag>
  );
});

export type QueuedMessageCardProps = BaseQueuedMessageCardProps;
export const QueuedMessageCard = React.memo(_QueuedMessageCard);

export type BaseRoomAttachmentChipProps = {
  detail?: React.ReactNode;
  name?: React.ReactNode;
  preview?: React.ReactNode;
  meta?: { as?: React.ElementType; className?: string; [dataAttr: `data-${string}`]: string | number | boolean | undefined } & React.HTMLAttributes<HTMLElement>;
  root?: { as?: React.ElementType; className?: string; [dataAttr: `data-${string}`]: string | number | boolean | undefined } & React.HTMLAttributes<HTMLElement>;
  className?: string;
  style?: React.CSSProperties;
  $$scopeClassName?: string;
  children?: React.ReactNode;
};

const _RoomAttachmentChip = React.forwardRef<HTMLElement, BaseRoomAttachmentChipProps>(function _RoomAttachmentChip(props, ref) {
  const _metaTag = (props.meta?.as ?? "div") as React.ElementType;
  const _rootTag = (props.root?.as ?? "div") as React.ElementType;
  const rootClasses = ["_pc_RoomAttachmentChip_div_ac9b89f0_0", props.$$scopeClassName, props.className, props.root?.className].filter(Boolean).join(" ");
  return (
    <_rootTag ref={ref as React.Ref<never>} {..._omit(props.root as Record<string, unknown> | undefined, ["as", "className", "style", "children"])} className={rootClasses} style={{ ...props.root?.style, ...props.style }}>
      {props.root?.children !== undefined ? props.root.children : (<>
        {props.preview}
        <_metaTag {..._omit(props.meta as Record<string, unknown> | undefined, ["as", "className", "children"])} className={["_pc_RoomAttachmentChip_div_7996f3e9_0", props.meta?.className].filter(Boolean).join(" ")}>
          {props.meta?.children !== undefined ? props.meta.children : (<>
            <span className="_pc_RoomAttachmentChip_span_68b69fd2_0">
              {props.name}
            </span>
            <span className="_pc_RoomAttachmentChip_span_63833ec8_0">
              {props.detail}
            </span>
          </>)}
        </_metaTag>
      </>)}
    </_rootTag>
  );
});

export type RoomAttachmentChipProps = BaseRoomAttachmentChipProps;
export const RoomAttachmentChip = React.memo(_RoomAttachmentChip);

export type BaseRoomPromptCardProps = {
  answered?: boolean;
  superseded?: boolean;
  meta?: React.ReactNode;
  question?: React.ReactNode;
  subtitle?: React.ReactNode;
  headingRow?: { as?: React.ElementType; className?: string; [dataAttr: `data-${string}`]: string | number | boolean | undefined } & React.HTMLAttributes<HTMLElement>;
  root?: { as?: React.ElementType; className?: string; [dataAttr: `data-${string}`]: string | number | boolean | undefined } & React.HTMLAttributes<HTMLElement>;
  className?: string;
  style?: React.CSSProperties;
  $$scopeClassName?: string;
  children?: React.ReactNode;
};

const _RoomPromptCard = React.forwardRef<HTMLElement, BaseRoomPromptCardProps>(function _RoomPromptCard(props, ref) {
  const _headingRowTag = (props.headingRow?.as ?? "div") as React.ElementType;
  const _rootTag = (props.root?.as ?? "div") as React.ElementType;
  const rootClasses = ["_pc_RoomPromptCard_div_f06c15f7_0", props.answered ? "v-answered" : "", props.superseded ? "v-superseded" : "", props.$$scopeClassName, props.className, props.root?.className].filter(Boolean).join(" ");
  return (
    <_rootTag ref={ref as React.Ref<never>} {..._omit(props.root as Record<string, unknown> | undefined, ["as", "className", "style", "children"])} className={rootClasses} style={{ ...props.root?.style, ...props.style }}>
      {props.root?.children !== undefined ? props.root.children : (<>
        <_headingRowTag {..._omit(props.headingRow as Record<string, unknown> | undefined, ["as", "className", "children"])} className={["_pc_RoomPromptCard_div_171258bd_0", props.headingRow?.className].filter(Boolean).join(" ")}>
          {props.headingRow?.children !== undefined ? props.headingRow.children : (<>
            <div className="_pc_RoomPromptCard_div_a6c144df_0">
              {props.question}
            </div>
            <span className="_pc_RoomPromptCard_span_b780cf5d_0">
              {props.meta}
            </span>
          </>)}
        </_headingRowTag>
        <div className="_pc_RoomPromptCard_div_9212e377_0">
          {props.subtitle}
        </div>
        {props.children}
      </>)}
    </_rootTag>
  );
});

export type RoomPromptCardProps = BaseRoomPromptCardProps;
export const RoomPromptCard = React.memo(_RoomPromptCard);

export type BaseRoomPromptAnsweredBannerProps = {
  root?: { as?: React.ElementType; className?: string; [dataAttr: `data-${string}`]: string | number | boolean | undefined } & React.HTMLAttributes<HTMLElement>;
  className?: string;
  style?: React.CSSProperties;
  $$scopeClassName?: string;
  children?: React.ReactNode;
};

const _RoomPromptAnsweredBanner = React.forwardRef<HTMLElement, BaseRoomPromptAnsweredBannerProps>(function _RoomPromptAnsweredBanner(props, ref) {
  const _rootTag = (props.root?.as ?? "div") as React.ElementType;
  const rootClasses = ["_pc_RoomPromptAnsweredBanner_div_69ab80dc_0", props.$$scopeClassName, props.className, props.root?.className].filter(Boolean).join(" ");
  return (
    <_rootTag ref={ref as React.Ref<never>} {..._omit(props.root as Record<string, unknown> | undefined, ["as", "className", "style", "children"])} className={rootClasses} style={{ ...props.root?.style, ...props.style }}>
      {props.root?.children !== undefined ? props.root.children : (<>
        {props.children}
      </>)}
    </_rootTag>
  );
});

export type RoomPromptAnsweredBannerProps = BaseRoomPromptAnsweredBannerProps;
export const RoomPromptAnsweredBanner = React.memo(_RoomPromptAnsweredBanner);

export type BaseRoomPromptOptionBtnProps = {
  selected?: boolean;
  hovered?: boolean;
  detail?: React.ReactNode;
  label?: React.ReactNode;
  media?: React.ReactNode;
  trailing?: React.ReactNode;
  copy?: { as?: React.ElementType; className?: string; [dataAttr: `data-${string}`]: string | number | boolean | undefined } & React.HTMLAttributes<HTMLElement>;
  root?: { as?: React.ElementType; className?: string; [dataAttr: `data-${string}`]: string | number | boolean | undefined } & React.ButtonHTMLAttributes<HTMLButtonElement>;
  className?: string;
  style?: React.CSSProperties;
  $$scopeClassName?: string;
  children?: React.ReactNode;
};

const _RoomPromptOptionBtn = React.forwardRef<HTMLElement, BaseRoomPromptOptionBtnProps>(function _RoomPromptOptionBtn(props, ref) {
  const _copyTag = (props.copy?.as ?? "div") as React.ElementType;
  const _rootTag = (props.root?.as ?? "button") as React.ElementType;
  const rootClasses = ["_pc_RoomPromptOptionBtn_button_12c03e6f_0", props.selected ? "v-selected" : "", props.hovered ? "v-hovered" : "", props.$$scopeClassName, props.className, props.root?.className].filter(Boolean).join(" ");
  return (
    <_rootTag ref={ref as React.Ref<never>} type="button" {..._omit(props.root as Record<string, unknown> | undefined, ["as", "className", "style", "children"])} className={rootClasses} style={{ ...props.root?.style, ...props.style }}>
      {props.root?.children !== undefined ? props.root.children : (<>
        {props.media}
        <_copyTag {..._omit(props.copy as Record<string, unknown> | undefined, ["as", "className", "children"])} className={["_pc_RoomPromptOptionBtn_div_ab46cab1_0", props.copy?.className].filter(Boolean).join(" ")}>
          {props.copy?.children !== undefined ? props.copy.children : (<>
            <span className="_pc_RoomPromptOptionBtn_span_cff463c7_0">
              {props.label}
            </span>
            <span className="_pc_RoomPromptOptionBtn_span_326c2d3e_0">
              {props.detail}
            </span>
          </>)}
        </_copyTag>
        {props.trailing}
      </>)}
    </_rootTag>
  );
});

export type RoomPromptOptionBtnProps = BaseRoomPromptOptionBtnProps;
export const RoomPromptOptionBtn = React.memo(_RoomPromptOptionBtn);

export type BaseRoomGalleryCardProps = {
  selected?: boolean;
  hovered?: boolean;
  badge?: React.ReactNode;
  detail?: React.ReactNode;
  label?: React.ReactNode;
  preview?: React.ReactNode;
  foot?: { as?: React.ElementType; className?: string; [dataAttr: `data-${string}`]: string | number | boolean | undefined } & React.HTMLAttributes<HTMLElement>;
  root?: { as?: React.ElementType; className?: string; [dataAttr: `data-${string}`]: string | number | boolean | undefined } & React.ButtonHTMLAttributes<HTMLButtonElement>;
  className?: string;
  style?: React.CSSProperties;
  $$scopeClassName?: string;
  children?: React.ReactNode;
};

const _RoomGalleryCard = React.forwardRef<HTMLElement, BaseRoomGalleryCardProps>(function _RoomGalleryCard(props, ref) {
  const _footTag = (props.foot?.as ?? "div") as React.ElementType;
  const _rootTag = (props.root?.as ?? "button") as React.ElementType;
  const rootClasses = ["_pc_RoomGalleryCard_button_2d481b7c_0", props.selected ? "v-selected" : "", props.hovered ? "v-hovered" : "", props.$$scopeClassName, props.className, props.root?.className].filter(Boolean).join(" ");
  return (
    <_rootTag ref={ref as React.Ref<never>} type="button" {..._omit(props.root as Record<string, unknown> | undefined, ["as", "className", "style", "children"])} className={rootClasses} style={{ ...props.root?.style, ...props.style }}>
      {props.root?.children !== undefined ? props.root.children : (<>
        {props.preview}
        <_footTag {..._omit(props.foot as Record<string, unknown> | undefined, ["as", "className", "children"])} className={["_pc_RoomGalleryCard_div_46132830_0", props.foot?.className].filter(Boolean).join(" ")}>
          {props.foot?.children !== undefined ? props.foot.children : (<>
            <span className="_pc_RoomGalleryCard_span_90a7ab4c_0">
              {props.label}
            </span>
            {props.badge}
          </>)}
        </_footTag>
        <div className="_pc_RoomGalleryCard_div_faea14dd_0">
          {props.detail}
        </div>
      </>)}
    </_rootTag>
  );
});

export type RoomGalleryCardProps = BaseRoomGalleryCardProps;
export const RoomGalleryCard = React.memo(_RoomGalleryCard);

export type BaseRoomReactionPillProps = {
  hovered?: boolean;
  count?: React.ReactNode;
  emoji?: React.ReactNode;
  root?: { as?: React.ElementType; className?: string; [dataAttr: `data-${string}`]: string | number | boolean | undefined } & React.ButtonHTMLAttributes<HTMLButtonElement>;
  className?: string;
  style?: React.CSSProperties;
  $$scopeClassName?: string;
  children?: React.ReactNode;
};

const _RoomReactionPill = React.forwardRef<HTMLElement, BaseRoomReactionPillProps>(function _RoomReactionPill(props, ref) {
  const _rootTag = (props.root?.as ?? "button") as React.ElementType;
  const rootClasses = ["_pc_RoomReactionPill_button_9a267b88_0", props.hovered ? "v-hovered" : "", props.$$scopeClassName, props.className, props.root?.className].filter(Boolean).join(" ");
  return (
    <_rootTag ref={ref as React.Ref<never>} type="button" {..._omit(props.root as Record<string, unknown> | undefined, ["as", "className", "style", "children"])} className={rootClasses} style={{ ...props.root?.style, ...props.style }}>
      {props.root?.children !== undefined ? props.root.children : (<>
        {props.emoji}
        <span className="_pc_RoomReactionPill_span_53de6958_0">
          {props.count}
        </span>
      </>)}
    </_rootTag>
  );
});

export type RoomReactionPillProps = BaseRoomReactionPillProps;
export const RoomReactionPill = React.memo(_RoomReactionPill);

export type BaseRoomDoodleCardProps = {
  meta?: React.ReactNode;
  title?: React.ReactNode;
  header?: { as?: React.ElementType; className?: string; [dataAttr: `data-${string}`]: string | number | boolean | undefined } & React.HTMLAttributes<HTMLElement>;
  preview?: { as?: React.ElementType; className?: string; [dataAttr: `data-${string}`]: string | number | boolean | undefined } & React.HTMLAttributes<HTMLElement>;
  root?: { as?: React.ElementType; className?: string; [dataAttr: `data-${string}`]: string | number | boolean | undefined } & React.HTMLAttributes<HTMLElement>;
  className?: string;
  style?: React.CSSProperties;
  $$scopeClassName?: string;
  children?: React.ReactNode;
};

const _RoomDoodleCard = React.forwardRef<HTMLElement, BaseRoomDoodleCardProps>(function _RoomDoodleCard(props, ref) {
  const _headerTag = (props.header?.as ?? "div") as React.ElementType;
  const _previewTag = (props.preview?.as ?? "div") as React.ElementType;
  const _rootTag = (props.root?.as ?? "div") as React.ElementType;
  const rootClasses = ["_pc_RoomDoodleCard_div_0b1057c8_0", props.$$scopeClassName, props.className, props.root?.className].filter(Boolean).join(" ");
  return (
    <_rootTag ref={ref as React.Ref<never>} {..._omit(props.root as Record<string, unknown> | undefined, ["as", "className", "style", "children"])} className={rootClasses} style={{ ...props.root?.style, ...props.style }}>
      {props.root?.children !== undefined ? props.root.children : (<>
        <_headerTag {..._omit(props.header as Record<string, unknown> | undefined, ["as", "className", "children"])} className={["_pc_RoomDoodleCard_div_901be1bf_0", props.header?.className].filter(Boolean).join(" ")}>
          {props.header?.children !== undefined ? props.header.children : (<>
            <span className="_pc_RoomDoodleCard_span_6f0e1a55_0">
              {props.title}
            </span>
            <span className="_pc_RoomDoodleCard_span_a262ac54_0">
              {props.meta}
            </span>
          </>)}
        </_headerTag>
        <_previewTag {..._omit(props.preview as Record<string, unknown> | undefined, ["as", "className", "children"])} className={["_pc_RoomDoodleCard_div_250e0ec2_0", props.preview?.className].filter(Boolean).join(" ")}>
          {props.preview?.children !== undefined ? props.preview.children : (<>
            {props.children}
          </>)}
        </_previewTag>
      </>)}
    </_rootTag>
  );
});

export type RoomDoodleCardProps = BaseRoomDoodleCardProps;
export const RoomDoodleCard = React.memo(_RoomDoodleCard);

export type BaseCanvasDoodleToolbarProps = {
  root?: { as?: React.ElementType; className?: string; [dataAttr: `data-${string}`]: string | number | boolean | undefined } & React.HTMLAttributes<HTMLElement>;
  className?: string;
  style?: React.CSSProperties;
  $$scopeClassName?: string;
  children?: React.ReactNode;
};

const _CanvasDoodleToolbar = React.forwardRef<HTMLElement, BaseCanvasDoodleToolbarProps>(function _CanvasDoodleToolbar(props, ref) {
  const _rootTag = (props.root?.as ?? "div") as React.ElementType;
  const rootClasses = ["_pc_CanvasDoodleToolbar_div_59c4cc06_0", props.$$scopeClassName, props.className, props.root?.className].filter(Boolean).join(" ");
  return (
    <_rootTag ref={ref as React.Ref<never>} {..._omit(props.root as Record<string, unknown> | undefined, ["as", "className", "style", "children"])} className={rootClasses} style={{ ...props.root?.style, ...props.style }}>
      {props.root?.children !== undefined ? props.root.children : (<>
        {props.children}
      </>)}
    </_rootTag>
  );
});

export type CanvasDoodleToolbarProps = BaseCanvasDoodleToolbarProps;
export const CanvasDoodleToolbar = React.memo(_CanvasDoodleToolbar);

