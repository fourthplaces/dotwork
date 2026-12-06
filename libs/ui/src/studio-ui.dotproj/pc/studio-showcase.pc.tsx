import React from "react";
import "./studio-showcase.pc.css";
import * as ui from "./primitives.pc.tsx";
import * as sidebar from "./left-sidebar.pc.tsx";
import * as preview from "./preview-hud.pc.tsx";
import * as rightPanel from "./right-panel.pc.tsx";
import * as chrome from "./stage-chrome.pc.tsx";
import * as modals from "./modals.pc.tsx";
import * as gallery from "./board-home.pc.tsx";
import * as room from "./chat-room.pc.tsx";
import * as insp from "./inspector-board.pc.tsx";

function _omit<T extends Record<string, unknown>>(obj: T | undefined, keys: readonly string[]): Record<string, unknown> {
if (!obj) return {};
const next: Record<string, unknown> = {};
for (const key of Object.keys(obj)) {
if (!keys.includes(key)) next[key] = obj[key];
}
return next;
}

export type BaseLeftSidebarCanvasProps = {
  card?: { as?: React.ElementType; className?: string; [dataAttr: `data-${string}`]: string | number | boolean | undefined } & React.HTMLAttributes<HTMLElement>;
  treeBody?: { as?: React.ElementType; className?: string; [dataAttr: `data-${string}`]: string | number | boolean | undefined } & React.HTMLAttributes<HTMLElement>;
  className?: string;
  style?: React.CSSProperties;
  $$scopeClassName?: string;
  children?: React.ReactNode;
};

const _LeftSidebarCanvas = React.forwardRef<HTMLElement, BaseLeftSidebarCanvasProps>(function _LeftSidebarCanvas(props, ref) {
  const _cardTag = (props.card?.as ?? "div") as React.ElementType;
  const _treeBodyTag = (props.treeBody?.as ?? "div") as React.ElementType;
  const rootClasses = ["_pc_LeftSidebarCanvas_div_15b66f13_16", props.$$scopeClassName, props.className, props.card?.className].filter(Boolean).join(" ");
  return (
    <_cardTag ref={ref as React.Ref<never>} {..._omit(props.card as Record<string, unknown> | undefined, ["as", "className", "style"])} className={rootClasses} style={{ ...props.card?.style, ...props.style }}>
      <sidebar.SidebarTabBar $$scopeClassName="_pc_inst_15b66f13_3" tabs={<><sidebar.SidebarTab $$scopeClassName="_pc_inst_15b66f13_0" active={true}>
  Layers
</sidebar.SidebarTab>
<sidebar.SidebarTab $$scopeClassName="_pc_inst_15b66f13_2" count={<><ui.BadgePill $$scopeClassName="_pc_inst_15b66f13_1">
  33
</ui.BadgePill>
</>}>
  Components
</sidebar.SidebarTab>
</>} />
      <sidebar.ComponentDrillBar $$scopeClassName="_pc_inst_15b66f13_5" action={<><ui.BadgePill $$scopeClassName="_pc_inst_15b66f13_4" tone="slot">
  + Slot
</ui.BadgePill>
</>} title={<>GlowOrb · Component
</>} />
      <_treeBodyTag {..._omit(props.treeBody as Record<string, unknown> | undefined, ["as", "className"])} className={["_pc_LeftSidebarCanvas_div_15b66f13_15", props.treeBody?.className].filter(Boolean).join(" ")}>
        <sidebar.LayerRow $$scopeClassName="_pc_inst_15b66f13_7" depth="0" kind="canvas" activeCanvas={true} badge={<><ui.BadgePill $$scopeClassName="_pc_inst_15b66f13_6" tone="active">
  Active
</ui.BadgePill>
</>} icon={<>◰
</>}>
          Zero · Brilliant Nothing
        </sidebar.LayerRow>
        <sidebar.LayerRow $$scopeClassName="_pc_inst_15b66f13_9" depth="1" kind="instance" selected={true} badge={<><ui.BadgePill $$scopeClassName="_pc_inst_15b66f13_8" tone="slot">
  1 slot
</ui.BadgePill>
</>} icon={<>◇
</>}>
          stillness_ripples
        </sidebar.LayerRow>
        <sidebar.LayerRow $$scopeClassName="_pc_inst_15b66f13_11" depth="2" kind="insert" emptySlot={true} badge={<><ui.BadgePill $$scopeClassName="_pc_inst_15b66f13_10" tone="slot">
  + Fill
</ui.BadgePill>
</>} icon={<>↳
</>}>
          children
        </sidebar.LayerRow>
        <sidebar.LayerRow $$scopeClassName="_pc_inst_15b66f13_12" depth="1" drop="inside" kind="instance" icon={<>◇
</>}>
          bindu_core
        </sidebar.LayerRow>
        <sidebar.LayerRow $$scopeClassName="_pc_inst_15b66f13_13" depth="0" kind="canvas" icon={<>◰
</>}>
          Resistance · The Figure-8
        </sidebar.LayerRow>
        <sidebar.LayerRow $$scopeClassName="_pc_inst_15b66f13_14" depth="0" kind="canvas" icon={<>◰
</>}>
          The Door · Neither Holding
        </sidebar.LayerRow>
      </_treeBodyTag>
    </_cardTag>
  );
});

export type LeftSidebarCanvasProps = BaseLeftSidebarCanvasProps;
export const LeftSidebarCanvas = React.memo(_LeftSidebarCanvas);

export type BaseRightPanelCanvasProps = {
  card?: { as?: React.ElementType; className?: string; [dataAttr: `data-${string}`]: string | number | boolean | undefined } & React.HTMLAttributes<HTMLElement>;
  formBlock?: { as?: React.ElementType; className?: string; [dataAttr: `data-${string}`]: string | number | boolean | undefined } & React.HTMLAttributes<HTMLElement>;
  formHead?: { as?: React.ElementType; className?: string; [dataAttr: `data-${string}`]: string | number | boolean | undefined } & React.HTMLAttributes<HTMLElement>;
  formTitle?: { as?: React.ElementType; className?: string; [dataAttr: `data-${string}`]: string | number | boolean | undefined } & React.HTMLAttributes<HTMLElement>;
  scopeLabel?: { as?: React.ElementType; className?: string; [dataAttr: `data-${string}`]: string | number | boolean | undefined } & React.HTMLAttributes<HTMLElement>;
  transPreview?: { as?: React.ElementType; className?: string; [dataAttr: `data-${string}`]: string | number | boolean | undefined } & React.HTMLAttributes<HTMLElement>;
  className?: string;
  style?: React.CSSProperties;
  $$scopeClassName?: string;
  children?: React.ReactNode;
};

const _RightPanelCanvas = React.forwardRef<HTMLElement, BaseRightPanelCanvasProps>(function _RightPanelCanvas(props, ref) {
  const _cardTag = (props.card?.as ?? "div") as React.ElementType;
  const _formBlockTag = (props.formBlock?.as ?? "div") as React.ElementType;
  const _formHeadTag = (props.formHead?.as ?? "div") as React.ElementType;
  const _formTitleTag = (props.formTitle?.as ?? "span") as React.ElementType;
  const _scopeLabelTag = (props.scopeLabel?.as ?? "span") as React.ElementType;
  const _transPreviewTag = (props.transPreview?.as ?? "div") as React.ElementType;
  const rootClasses = ["_pc_RightPanelCanvas_div_383f6c7c_22", props.$$scopeClassName, props.className, props.card?.className].filter(Boolean).join(" ");
  return (
    <_cardTag ref={ref as React.Ref<never>} {..._omit(props.card as Record<string, unknown> | undefined, ["as", "className", "style"])} className={rootClasses} style={{ ...props.card?.style, ...props.style }}>
      <rightPanel.PanelTabsHead $$scopeClassName="_pc_inst_383f6c7c_3" actions={<><ui.BadgePill $$scopeClassName="_pc_inst_383f6c7c_2" tone="active">
  Live
</ui.BadgePill>
</>} tabs={<><rightPanel.PanelUnderlineTab $$scopeClassName="_pc_inst_383f6c7c_0" active={true}>
  Design
</rightPanel.PanelUnderlineTab>
<rightPanel.PanelUnderlineTab $$scopeClassName="_pc_inst_383f6c7c_1">
  Chat
</rightPanel.PanelUnderlineTab>
</>} />
      <rightPanel.ScopeSubhead $$scopeClassName="_pc_inst_383f6c7c_6">
        <ui.BadgePill $$scopeClassName="_pc_inst_383f6c7c_4" tone="component">
          GlowOrb
        </ui.BadgePill>
        <_scopeLabelTag {..._omit(props.scopeLabel as Record<string, unknown> | undefined, ["as", "className"])} className={["_pc_RightPanelCanvas_span_383f6c7c_5", props.scopeLabel?.className].filter(Boolean).join(" ")}>
          Selected Component
        </_scopeLabelTag>
      </rightPanel.ScopeSubhead>
      <_formBlockTag {..._omit(props.formBlock as Record<string, unknown> | undefined, ["as", "className"])} className={["_pc_RightPanelCanvas_div_383f6c7c_14", props.formBlock?.className].filter(Boolean).join(" ")}>
        <_formHeadTag {..._omit(props.formHead as Record<string, unknown> | undefined, ["as", "className"])} className={["_pc_RightPanelCanvas_div_383f6c7c_9", props.formHead?.className].filter(Boolean).join(" ")}>
          <_formTitleTag {..._omit(props.formTitle as Record<string, unknown> | undefined, ["as", "className"])} className={["_pc_RightPanelCanvas_span_383f6c7c_7", props.formTitle?.className].filter(Boolean).join(" ")}>
            Form
          </_formTitleTag>
          <ui.BadgePill $$scopeClassName="_pc_inst_383f6c7c_8">
            3 states
          </ui.BadgePill>
        </_formHeadTag>
        <rightPanel.SegmentedPillGroup $$scopeClassName="_pc_inst_383f6c7c_13">
          <rightPanel.SegmentedPillBtn $$scopeClassName="_pc_inst_383f6c7c_10" active={true}>
            Perched
          </rightPanel.SegmentedPillBtn>
          <rightPanel.SegmentedPillBtn $$scopeClassName="_pc_inst_383f6c7c_11">
            Gliding
          </rightPanel.SegmentedPillBtn>
          <rightPanel.SegmentedPillBtn $$scopeClassName="_pc_inst_383f6c7c_12">
            Lifting
          </rightPanel.SegmentedPillBtn>
        </rightPanel.SegmentedPillGroup>
      </_formBlockTag>
      <rightPanel.CollapsibleSection $$scopeClassName="_pc_inst_383f6c7c_20" open={true} body={<><_transPreviewTag {..._omit(props.transPreview as Record<string, unknown> | undefined, ["as", "className"])} className={["_pc_RightPanelCanvas_div_383f6c7c_19", props.transPreview?.className].filter(Boolean).join(" ")}>
  <rightPanel.SegmentedPillGroup $$scopeClassName="_pc_inst_383f6c7c_18">
    <rightPanel.SegmentedPillBtn $$scopeClassName="_pc_inst_383f6c7c_15" active={true}>
      Spring
    </rightPanel.SegmentedPillBtn>
    <rightPanel.SegmentedPillBtn $$scopeClassName="_pc_inst_383f6c7c_16">
      Ease
    </rightPanel.SegmentedPillBtn>
    <rightPanel.SegmentedPillBtn $$scopeClassName="_pc_inst_383f6c7c_17">
      Instant
    </rightPanel.SegmentedPillBtn>
  </rightPanel.SegmentedPillGroup>
</_transPreviewTag>
</>} chevron={<>▾
</>} summary={<>Spring · 0.42s
</>} title={<>Transition
</>} />
      <rightPanel.CollapsibleSection $$scopeClassName="_pc_inst_383f6c7c_21" inherited={true} chevron={<>▸
</>} summary={<>Inherit Base
</>} title={<>Variants
</>} />
    </_cardTag>
  );
});

export type RightPanelCanvasProps = BaseRightPanelCanvasProps;
export const RightPanelCanvas = React.memo(_RightPanelCanvas);

export type BaseStageChromeCanvasProps = {
  card?: { as?: React.ElementType; className?: string; [dataAttr: `data-${string}`]: string | number | boolean | undefined } & React.HTMLAttributes<HTMLElement>;
  chromeHeader?: { as?: React.ElementType; className?: string; [dataAttr: `data-${string}`]: string | number | boolean | undefined } & React.HTMLAttributes<HTMLElement>;
  chromeRight?: { as?: React.ElementType; className?: string; [dataAttr: `data-${string}`]: string | number | boolean | undefined } & React.HTMLAttributes<HTMLElement>;
  previewRow?: { as?: React.ElementType; className?: string; [dataAttr: `data-${string}`]: string | number | boolean | undefined } & React.HTMLAttributes<HTMLElement>;
  sectionTitle?: { as?: React.ElementType; className?: string; [dataAttr: `data-${string}`]: string | number | boolean | undefined } & React.HTMLAttributes<HTMLElement>;
  className?: string;
  style?: React.CSSProperties;
  $$scopeClassName?: string;
  children?: React.ReactNode;
};

const _StageChromeCanvas = React.forwardRef<HTMLElement, BaseStageChromeCanvasProps>(function _StageChromeCanvas(props, ref) {
  const _cardTag = (props.card?.as ?? "div") as React.ElementType;
  const _chromeHeaderTag = (props.chromeHeader?.as ?? "div") as React.ElementType;
  const _chromeRightTag = (props.chromeRight?.as ?? "div") as React.ElementType;
  const _previewRowTag = (props.previewRow?.as ?? "div") as React.ElementType;
  const _sectionTitleTag = (props.sectionTitle?.as ?? "span") as React.ElementType;
  const rootClasses = ["_pc_StageChromeCanvas_div_2679f21a_29", props.$$scopeClassName, props.className, props.card?.className].filter(Boolean).join(" ");
  return (
    <_cardTag ref={ref as React.Ref<never>} {..._omit(props.card as Record<string, unknown> | undefined, ["as", "className", "style"])} className={rootClasses} style={{ ...props.card?.style, ...props.style }}>
      <_chromeHeaderTag {..._omit(props.chromeHeader as Record<string, unknown> | undefined, ["as", "className"])} className={["_pc_StageChromeCanvas_div_2679f21a_7", props.chromeHeader?.className].filter(Boolean).join(" ")}>
        <_sectionTitleTag {..._omit(props.sectionTitle as Record<string, unknown> | undefined, ["as", "className"])} className={["_pc_StageChromeCanvas_span_2679f21a_0", props.sectionTitle?.className].filter(Boolean).join(" ")}>
          Stage Chrome · Modes, Lint &amp; Presence
        </_sectionTitleTag>
        <_chromeRightTag {..._omit(props.chromeRight as Record<string, unknown> | undefined, ["as", "className"])} className={["_pc_StageChromeCanvas_div_2679f21a_6", props.chromeRight?.className].filter(Boolean).join(" ")}>
          <room.GlobalModePill $$scopeClassName="_pc_inst_2679f21a_1">
            Light
          </room.GlobalModePill>
          <room.DiagnosticsBadge $$scopeClassName="_pc_inst_2679f21a_2" clean={true}>
            0 issues
          </room.DiagnosticsBadge>
          <room.PresenceCluster $$scopeClassName="_pc_inst_2679f21a_5">
            <room.PresenceAvatar $$scopeClassName="_pc_inst_2679f21a_3" self={true}>
              You
            </room.PresenceAvatar>
            <room.PresenceAvatar $$scopeClassName="_pc_inst_2679f21a_4" agent={true} following={true}>
              AG
            </room.PresenceAvatar>
          </room.PresenceCluster>
        </_chromeRightTag>
      </_chromeHeaderTag>
      <chrome.PipelinePillBar $$scopeClassName="_pc_inst_2679f21a_12">
        <chrome.PipelineStageBtn $$scopeClassName="_pc_inst_2679f21a_8">
          Doodle
        </chrome.PipelineStageBtn>
        <chrome.PipelineStageBtn $$scopeClassName="_pc_inst_2679f21a_9">
          Study
        </chrome.PipelineStageBtn>
        <chrome.PipelineStageBtn $$scopeClassName="_pc_inst_2679f21a_10">
          Layers · 4
        </chrome.PipelineStageBtn>
        <chrome.PipelineStageBtn $$scopeClassName="_pc_inst_2679f21a_11" active={true}>
          Canvas
        </chrome.PipelineStageBtn>
      </chrome.PipelinePillBar>
      <chrome.StageToolbarPill $$scopeClassName="_pc_inst_2679f21a_23">
        <chrome.StageToolBtn $$scopeClassName="_pc_inst_2679f21a_13" active={true}>
          ▶
        </chrome.StageToolBtn>
        <chrome.StageToolBtn $$scopeClassName="_pc_inst_2679f21a_14">
          ↺
        </chrome.StageToolBtn>
        <chrome.StageToolSep $$scopeClassName="_pc_inst_2679f21a_15" />
        <chrome.StageToolBtn $$scopeClassName="_pc_inst_2679f21a_16">
          ⬚
        </chrome.StageToolBtn>
        <chrome.StageToolBtn $$scopeClassName="_pc_inst_2679f21a_17">
          ✎
        </chrome.StageToolBtn>
        <chrome.StageToolSep $$scopeClassName="_pc_inst_2679f21a_18" />
        <chrome.StageToolBtn $$scopeClassName="_pc_inst_2679f21a_19" compact={true}>
          −
        </chrome.StageToolBtn>
        <chrome.StageToolBtn $$scopeClassName="_pc_inst_2679f21a_20" compact={true}>
          +
        </chrome.StageToolBtn>
        <chrome.StageToolSep $$scopeClassName="_pc_inst_2679f21a_21" />
        <preview.PreviewLaunchBtn $$scopeClassName="_pc_inst_2679f21a_22">
          Preview
        </preview.PreviewLaunchBtn>
      </chrome.StageToolbarPill>
      <_previewRowTag {..._omit(props.previewRow as Record<string, unknown> | undefined, ["as", "className"])} className={["_pc_StageChromeCanvas_div_2679f21a_28", props.previewRow?.className].filter(Boolean).join(" ")}>
        <preview.PreviewCanvasTrigger $$scopeClassName="_pc_inst_2679f21a_25" index={<><ui.BadgePill $$scopeClassName="_pc_inst_2679f21a_24">
  2/6
</ui.BadgePill>
</>} label={<>Resistance · The Figure-8
</>} />
        <preview.PreviewViewportGroup $$scopeClassName="_pc_inst_2679f21a_26" />
        <preview.PreviewExitBtn $$scopeClassName="_pc_inst_2679f21a_27">
          Edit · Esc
        </preview.PreviewExitBtn>
      </_previewRowTag>
    </_cardTag>
  );
});

export type StageChromeCanvasProps = BaseStageChromeCanvasProps;
export const StageChromeCanvas = React.memo(_StageChromeCanvas);

export type BasePrimitivesCanvasProps = {
  card?: { as?: React.ElementType; className?: string; [dataAttr: `data-${string}`]: string | number | boolean | undefined } & React.HTMLAttributes<HTMLElement>;
  menuBox?: { as?: React.ElementType; className?: string; [dataAttr: `data-${string}`]: string | number | boolean | undefined } & React.HTMLAttributes<HTMLElement>;
  swatchWrap?: { as?: React.ElementType; className?: string; [dataAttr: `data-${string}`]: string | number | boolean | undefined } & React.HTMLAttributes<HTMLElement>;
  tokLabel?: { as?: React.ElementType; className?: string; [dataAttr: `data-${string}`]: string | number | boolean | undefined } & React.HTMLAttributes<HTMLElement>;
  tokenColumn?: { as?: React.ElementType; className?: string; [dataAttr: `data-${string}`]: string | number | boolean | undefined } & React.HTMLAttributes<HTMLElement>;
  className?: string;
  style?: React.CSSProperties;
  $$scopeClassName?: string;
  children?: React.ReactNode;
};

const _PrimitivesCanvas = React.forwardRef<HTMLElement, BasePrimitivesCanvasProps>(function _PrimitivesCanvas(props, ref) {
  const _cardTag = (props.card?.as ?? "div") as React.ElementType;
  const _menuBoxTag = (props.menuBox?.as ?? "div") as React.ElementType;
  const _swatchWrapTag = (props.swatchWrap?.as ?? "div") as React.ElementType;
  const _tokLabelTag = (props.tokLabel?.as ?? "span") as React.ElementType;
  const _tokenColumnTag = (props.tokenColumn?.as ?? "div") as React.ElementType;
  const rootClasses = ["_pc_PrimitivesCanvas_div_dddcf24e_14", props.$$scopeClassName, props.className, props.card?.className].filter(Boolean).join(" ");
  return (
    <_cardTag ref={ref as React.Ref<never>} {..._omit(props.card as Record<string, unknown> | undefined, ["as", "className", "style"])} className={rootClasses} style={{ ...props.card?.style, ...props.style }}>
      <_menuBoxTag {..._omit(props.menuBox as Record<string, unknown> | undefined, ["as", "className"])} className={["_pc_PrimitivesCanvas_div_dddcf24e_6", props.menuBox?.className].filter(Boolean).join(" ")}>
        <ui.MenuHeading $$scopeClassName="_pc_inst_dddcf24e_0">
          Layer Actions
        </ui.MenuHeading>
        <ui.MenuRow $$scopeClassName="_pc_inst_dddcf24e_2" meta={<><ui.BadgePill $$scopeClassName="_pc_inst_dddcf24e_1">
  ⌥⌘K
</ui.BadgePill>
</>}>
          Create Component
        </ui.MenuRow>
        <ui.MenuRow $$scopeClassName="_pc_inst_dddcf24e_3">
          Convert to Slot
        </ui.MenuRow>
        <ui.MenuDivider $$scopeClassName="_pc_inst_dddcf24e_4" />
        <ui.MenuRow $$scopeClassName="_pc_inst_dddcf24e_5" danger={true}>
          Delete Layer
        </ui.MenuRow>
      </_menuBoxTag>
      <_tokenColumnTag {..._omit(props.tokenColumn as Record<string, unknown> | undefined, ["as", "className"])} className={["_pc_PrimitivesCanvas_div_dddcf24e_13", props.tokenColumn?.className].filter(Boolean).join(" ")}>
        <_tokLabelTag {..._omit(props.tokLabel as Record<string, unknown> | undefined, ["as", "className"])} className={["_pc_PrimitivesCanvas_span_dddcf24e_7", props.tokLabel?.className].filter(Boolean).join(" ")}>
          Tokens · tokens.pc
        </_tokLabelTag>
        <_swatchWrapTag {..._omit(props.swatchWrap as Record<string, unknown> | undefined, ["as", "className"])} className={["_pc_PrimitivesCanvas_div_dddcf24e_12", props.swatchWrap?.className].filter(Boolean).join(" ")}>
          <ui.BadgePill $$scopeClassName="_pc_inst_dddcf24e_8" tone="component">
            componentInk
          </ui.BadgePill>
          <ui.BadgePill $$scopeClassName="_pc_inst_dddcf24e_9" tone="slot">
            slotBlue
          </ui.BadgePill>
          <ui.BadgePill $$scopeClassName="_pc_inst_dddcf24e_10" tone="active">
            canvasGreen
          </ui.BadgePill>
          <ui.BadgePill $$scopeClassName="_pc_inst_dddcf24e_11">
            monochrome Geist
          </ui.BadgePill>
        </_swatchWrapTag>
      </_tokenColumnTag>
    </_cardTag>
  );
});

export type PrimitivesCanvasProps = BasePrimitivesCanvasProps;
export const PrimitivesCanvas = React.memo(_PrimitivesCanvas);

export type BaseHomeGalleryCanvasProps = {
  brand?: { as?: React.ElementType; className?: string; [dataAttr: `data-${string}`]: string | number | boolean | undefined } & React.HTMLAttributes<HTMLElement>;
  card?: { as?: React.ElementType; className?: string; [dataAttr: `data-${string}`]: string | number | boolean | undefined } & React.HTMLAttributes<HTMLElement>;
  cardsRow?: { as?: React.ElementType; className?: string; [dataAttr: `data-${string}`]: string | number | boolean | undefined } & React.HTMLAttributes<HTMLElement>;
  topActions?: { as?: React.ElementType; className?: string; [dataAttr: `data-${string}`]: string | number | boolean | undefined } & React.HTMLAttributes<HTMLElement>;
  topBar?: { as?: React.ElementType; className?: string; [dataAttr: `data-${string}`]: string | number | boolean | undefined } & React.HTMLAttributes<HTMLElement>;
  className?: string;
  style?: React.CSSProperties;
  $$scopeClassName?: string;
  children?: React.ReactNode;
};

const _HomeGalleryCanvas = React.forwardRef<HTMLElement, BaseHomeGalleryCanvasProps>(function _HomeGalleryCanvas(props, ref) {
  const _brandTag = (props.brand?.as ?? "span") as React.ElementType;
  const _cardTag = (props.card?.as ?? "div") as React.ElementType;
  const _cardsRowTag = (props.cardsRow?.as ?? "div") as React.ElementType;
  const _topActionsTag = (props.topActions?.as ?? "div") as React.ElementType;
  const _topBarTag = (props.topBar?.as ?? "div") as React.ElementType;
  const rootClasses = ["_pc_HomeGalleryCanvas_div_b9270c6f_17", props.$$scopeClassName, props.className, props.card?.className].filter(Boolean).join(" ");
  return (
    <_cardTag ref={ref as React.Ref<never>} {..._omit(props.card as Record<string, unknown> | undefined, ["as", "className", "style"])} className={rootClasses} style={{ ...props.card?.style, ...props.style }}>
      <_topBarTag {..._omit(props.topBar as Record<string, unknown> | undefined, ["as", "className"])} className={["_pc_HomeGalleryCanvas_div_b9270c6f_8", props.topBar?.className].filter(Boolean).join(" ")}>
        <_brandTag {..._omit(props.brand as Record<string, unknown> | undefined, ["as", "className"])} className={["_pc_HomeGalleryCanvas_span_b9270c6f_0", props.brand?.className].filter(Boolean).join(" ")}>
          Dotwork · Workspace Gallery
        </_brandTag>
        <_topActionsTag {..._omit(props.topActions as Record<string, unknown> | undefined, ["as", "className"])} className={["_pc_HomeGalleryCanvas_div_b9270c6f_7", props.topActions?.className].filter(Boolean).join(" ")}>
          <gallery.FilterPillGroup $$scopeClassName="_pc_inst_b9270c6f_5">
            <gallery.FilterPillBtn $$scopeClassName="_pc_inst_b9270c6f_1" active={true}>
              All
            </gallery.FilterPillBtn>
            <gallery.FilterPillBtn $$scopeClassName="_pc_inst_b9270c6f_2">
              Boards
            </gallery.FilterPillBtn>
            <gallery.FilterPillBtn $$scopeClassName="_pc_inst_b9270c6f_3">
              HTML
            </gallery.FilterPillBtn>
            <gallery.FilterPillBtn $$scopeClassName="_pc_inst_b9270c6f_4">
              Skins
            </gallery.FilterPillBtn>
          </gallery.FilterPillGroup>
          <modals.PillButton $$scopeClassName="_pc_inst_b9270c6f_6" tone="primary">
            + New
          </modals.PillButton>
        </_topActionsTag>
      </_topBarTag>
      <_cardsRowTag {..._omit(props.cardsRow as Record<string, unknown> | undefined, ["as", "className"])} className={["_pc_HomeGalleryCanvas_div_b9270c6f_16", props.cardsRow?.className].filter(Boolean).join(" ")}>
        <gallery.ProjectCard $$scopeClassName="_pc_inst_b9270c6f_12" badge={<><ui.BadgePill $$scopeClassName="_pc_inst_b9270c6f_9" tone="active">
  HTML
</ui.BadgePill>
</>} subtitle={<>Self-hosted Paperclip design system
</>} tags={<><ui.BadgePill $$scopeClassName="_pc_inst_b9270c6f_10" tone="component">
  8 artboards
</ui.BadgePill>
<ui.BadgePill $$scopeClassName="_pc_inst_b9270c6f_11" tone="slot">
  pc-react
</ui.BadgePill>
</>} title={<>Dotwork Studio UI
</>} />
        <gallery.ProjectCard $$scopeClassName="_pc_inst_b9270c6f_15" opening={true} badge={<><ui.BadgePill $$scopeClassName="_pc_inst_b9270c6f_13" tone="component">
  WGSL
</ui.BadgePill>
</>} subtitle={<>Write-once WebGPU / Metal shader
</>} tags={<><ui.BadgePill $$scopeClassName="_pc_inst_b9270c6f_14">
  60 fps
</ui.BadgePill>
</>} title={<>Currents · Shader Skin
</>} />
      </_cardsRowTag>
    </_cardTag>
  );
});

export type HomeGalleryCanvasProps = BaseHomeGalleryCanvasProps;
export const HomeGalleryCanvas = React.memo(_HomeGalleryCanvas);

export type BaseModalDialogCanvasProps = {
  actionBar?: { as?: React.ElementType; className?: string; [dataAttr: `data-${string}`]: string | number | boolean | undefined } & React.HTMLAttributes<HTMLElement>;
  circleBtns?: { as?: React.ElementType; className?: string; [dataAttr: `data-${string}`]: string | number | boolean | undefined } & React.HTMLAttributes<HTMLElement>;
  pillBtns?: { as?: React.ElementType; className?: string; [dataAttr: `data-${string}`]: string | number | boolean | undefined } & React.HTMLAttributes<HTMLElement>;
  wrap?: { as?: React.ElementType; className?: string; [dataAttr: `data-${string}`]: string | number | boolean | undefined } & React.HTMLAttributes<HTMLElement>;
  className?: string;
  style?: React.CSSProperties;
  $$scopeClassName?: string;
  children?: React.ReactNode;
};

const _ModalDialogCanvas = React.forwardRef<HTMLElement, BaseModalDialogCanvasProps>(function _ModalDialogCanvas(props, ref) {
  const _actionBarTag = (props.actionBar?.as ?? "div") as React.ElementType;
  const _circleBtnsTag = (props.circleBtns?.as ?? "div") as React.ElementType;
  const _pillBtnsTag = (props.pillBtns?.as ?? "div") as React.ElementType;
  const _wrapTag = (props.wrap?.as ?? "div") as React.ElementType;
  const rootClasses = ["_pc_ModalDialogCanvas_div_b03e2c6d_13", props.$$scopeClassName, props.className, props.wrap?.className].filter(Boolean).join(" ");
  return (
    <_wrapTag ref={ref as React.Ref<never>} {..._omit(props.wrap as Record<string, unknown> | undefined, ["as", "className", "style"])} className={rootClasses} style={{ ...props.wrap?.style, ...props.style }}>
      <modals.ModalCard $$scopeClassName="_pc_inst_b03e2c6d_12" closeAction={<><modals.PillButton $$scopeClassName="_pc_inst_b03e2c6d_0">
  Close
</modals.PillButton>
</>} title={<>Keyboard Shortcuts &amp; Actions
</>}>
        <modals.ShortcutRow $$scopeClassName="_pc_inst_b03e2c6d_1" label={<>Interactive Preview Mode
</>} shortcut={<>⌘P
</>} />
        <modals.ShortcutRow $$scopeClassName="_pc_inst_b03e2c6d_2" label={<>Create Component
</>} shortcut={<>⌥⌘K
</>} when={<>Canvas
</>} />
        <modals.ShortcutRow $$scopeClassName="_pc_inst_b03e2c6d_3" contextual={true} label={<>Zoom to Fit
</>} shortcut={<>⌘0
</>} />
        <_actionBarTag {..._omit(props.actionBar as Record<string, unknown> | undefined, ["as", "className"])} className={["_pc_ModalDialogCanvas_div_b03e2c6d_11", props.actionBar?.className].filter(Boolean).join(" ")}>
          <_circleBtnsTag {..._omit(props.circleBtns as Record<string, unknown> | undefined, ["as", "className"])} className={["_pc_ModalDialogCanvas_div_b03e2c6d_7", props.circleBtns?.className].filter(Boolean).join(" ")}>
            <modals.IconCircleBtn $$scopeClassName="_pc_inst_b03e2c6d_4" size="sm">
              ⌘
            </modals.IconCircleBtn>
            <modals.IconCircleBtn $$scopeClassName="_pc_inst_b03e2c6d_5" size="sm" active={true}>
              ▶
            </modals.IconCircleBtn>
            <modals.IconCircleBtn $$scopeClassName="_pc_inst_b03e2c6d_6" size="sm" tone="ivory">
              +
            </modals.IconCircleBtn>
          </_circleBtnsTag>
          <_pillBtnsTag {..._omit(props.pillBtns as Record<string, unknown> | undefined, ["as", "className"])} className={["_pc_ModalDialogCanvas_div_b03e2c6d_10", props.pillBtns?.className].filter(Boolean).join(" ")}>
            <modals.PillButton $$scopeClassName="_pc_inst_b03e2c6d_8">
              Cancel
            </modals.PillButton>
            <modals.PillButton $$scopeClassName="_pc_inst_b03e2c6d_9" tone="primary">
              Apply
            </modals.PillButton>
          </_pillBtnsTag>
        </_actionBarTag>
      </modals.ModalCard>
    </_wrapTag>
  );
});

export type ModalDialogCanvasProps = BaseModalDialogCanvasProps;
export const ModalDialogCanvas = React.memo(_ModalDialogCanvas);

export type BaseChatRoomCanvasProps = {
  card?: { as?: React.ElementType; className?: string; [dataAttr: `data-${string}`]: string | number | boolean | undefined } & React.HTMLAttributes<HTMLElement>;
  heading?: { as?: React.ElementType; className?: string; [dataAttr: `data-${string}`]: string | number | boolean | undefined } & React.HTMLAttributes<HTMLElement>;
  legend?: { as?: React.ElementType; className?: string; [dataAttr: `data-${string}`]: string | number | boolean | undefined } & React.HTMLAttributes<HTMLElement>;
  markers?: { as?: React.ElementType; className?: string; [dataAttr: `data-${string}`]: string | number | boolean | undefined } & React.HTMLAttributes<HTMLElement>;
  pinRow?: { as?: React.ElementType; className?: string; [dataAttr: `data-${string}`]: string | number | boolean | undefined } & React.HTMLAttributes<HTMLElement>;
  quickRow?: { as?: React.ElementType; className?: string; [dataAttr: `data-${string}`]: string | number | boolean | undefined } & React.HTMLAttributes<HTMLElement>;
  threadBody?: { as?: React.ElementType; className?: string; [dataAttr: `data-${string}`]: string | number | boolean | undefined } & React.HTMLAttributes<HTMLElement>;
  topRow?: { as?: React.ElementType; className?: string; [dataAttr: `data-${string}`]: string | number | boolean | undefined } & React.HTMLAttributes<HTMLElement>;
  className?: string;
  style?: React.CSSProperties;
  $$scopeClassName?: string;
  children?: React.ReactNode;
};

const _ChatRoomCanvas = React.forwardRef<HTMLElement, BaseChatRoomCanvasProps>(function _ChatRoomCanvas(props, ref) {
  const _cardTag = (props.card?.as ?? "div") as React.ElementType;
  const _headingTag = (props.heading?.as ?? "span") as React.ElementType;
  const _legendTag = (props.legend?.as ?? "span") as React.ElementType;
  const _markersTag = (props.markers?.as ?? "div") as React.ElementType;
  const _pinRowTag = (props.pinRow?.as ?? "div") as React.ElementType;
  const _quickRowTag = (props.quickRow?.as ?? "div") as React.ElementType;
  const _threadBodyTag = (props.threadBody?.as ?? "div") as React.ElementType;
  const _topRowTag = (props.topRow?.as ?? "div") as React.ElementType;
  const rootClasses = ["_pc_ChatRoomCanvas_div_9fdef1f3_20", props.$$scopeClassName, props.className, props.card?.className].filter(Boolean).join(" ");
  return (
    <_cardTag ref={ref as React.Ref<never>} {..._omit(props.card as Record<string, unknown> | undefined, ["as", "className", "style"])} className={rootClasses} style={{ ...props.card?.style, ...props.style }}>
      <_topRowTag {..._omit(props.topRow as Record<string, unknown> | undefined, ["as", "className"])} className={["_pc_ChatRoomCanvas_div_9fdef1f3_2", props.topRow?.className].filter(Boolean).join(" ")}>
        <_headingTag {..._omit(props.heading as Record<string, unknown> | undefined, ["as", "className"])} className={["_pc_ChatRoomCanvas_span_9fdef1f3_0", props.heading?.className].filter(Boolean).join(" ")}>
          Room Threads &amp; Pins · IBM Carbon Spacing
        </_headingTag>
        <ui.BadgePill $$scopeClassName="_pc_inst_9fdef1f3_1" tone="active">
          LiveView
        </ui.BadgePill>
      </_topRowTag>
      <room.RoomThreadBar $$scopeClassName="_pc_inst_9fdef1f3_4" actions={<><room.RoomActionBtn $$scopeClassName="_pc_inst_9fdef1f3_3" accent={true}>
  Resolve
</room.RoomActionBtn>
</>} status={<>Claimed by mcp:antigravity
</>} />
      <_threadBodyTag {..._omit(props.threadBody as Record<string, unknown> | undefined, ["as", "className"])} className={["_pc_ChatRoomCanvas_div_9fdef1f3_12", props.threadBody?.className].filter(Boolean).join(" ")}>
        <room.ChatUserBubble $$scopeClassName="_pc_inst_9fdef1f3_6" meta={<><ui.BadgePill $$scopeClassName="_pc_inst_9fdef1f3_5">
  Pin #1 · HomeGallery
</ui.BadgePill>
</>}>
          Make the gallery cards pop a bit more when hovered.
        </room.ChatUserBubble>
        <room.ChatAgentBubble $$scopeClassName="_pc_inst_9fdef1f3_11" replies={<><_quickRowTag {..._omit(props.quickRow as Record<string, unknown> | undefined, ["as", "className"])} className={["_pc_ChatRoomCanvas_div_9fdef1f3_10", props.quickRow?.className].filter(Boolean).join(" ")}>
  <room.QuickReplyChip $$scopeClassName="_pc_inst_9fdef1f3_8">
    Resolve pin
  </room.QuickReplyChip>
  <room.QuickReplyChip $$scopeClassName="_pc_inst_9fdef1f3_9">
    Stage 2 variants
  </room.QuickReplyChip>
</_quickRowTag>
</>} steps={<><ui.BadgePill $$scopeClassName="_pc_inst_9fdef1f3_7" tone="component">
  Antigravity · dotwork_pc_mutate
</ui.BadgePill>
</>}>
          Applied IBM Carbon spacing tokens (space03–space06), widened the chat bubbles for comfortable reading, and opened up the footer rhythm.
        </room.ChatAgentBubble>
      </_threadBodyTag>
      <_pinRowTag {..._omit(props.pinRow as Record<string, unknown> | undefined, ["as", "className"])} className={["_pc_ChatRoomCanvas_div_9fdef1f3_19", props.pinRow?.className].filter(Boolean).join(" ")}>
        <_markersTag {..._omit(props.markers as Record<string, unknown> | undefined, ["as", "className"])} className={["_pc_ChatRoomCanvas_div_9fdef1f3_17", props.markers?.className].filter(Boolean).join(" ")}>
          <room.CanvasPinMarker $$scopeClassName="_pc_inst_9fdef1f3_13">
            1
          </room.CanvasPinMarker>
          <room.CanvasPinMarker $$scopeClassName="_pc_inst_9fdef1f3_14" claimed={true}>
            2
          </room.CanvasPinMarker>
          <room.CanvasPinMarker $$scopeClassName="_pc_inst_9fdef1f3_15" active={true}>
            3
          </room.CanvasPinMarker>
          <room.CanvasPinMarker $$scopeClassName="_pc_inst_9fdef1f3_16" orphaned={true}>
            4
          </room.CanvasPinMarker>
        </_markersTag>
        <_legendTag {..._omit(props.legend as Record<string, unknown> | undefined, ["as", "className"])} className={["_pc_ChatRoomCanvas_span_9fdef1f3_18", props.legend?.className].filter(Boolean).join(" ")}>
          Open · Claimed · Active · Orphaned
        </_legendTag>
      </_pinRowTag>
    </_cardTag>
  );
});

export type ChatRoomCanvasProps = BaseChatRoomCanvasProps;
export const ChatRoomCanvas = React.memo(_ChatRoomCanvas);

export type BaseInspectorBoardCanvasProps = {
  activityList?: { as?: React.ElementType; className?: string; [dataAttr: `data-${string}`]: string | number | boolean | undefined } & React.HTMLAttributes<HTMLElement>;
  boardCol?: { as?: React.ElementType; className?: string; [dataAttr: `data-${string}`]: string | number | boolean | undefined } & React.HTMLAttributes<HTMLElement>;
  card?: { as?: React.ElementType; className?: string; [dataAttr: `data-${string}`]: string | number | boolean | undefined } & React.HTMLAttributes<HTMLElement>;
  dialsCol?: { as?: React.ElementType; className?: string; [dataAttr: `data-${string}`]: string | number | boolean | undefined } & React.HTMLAttributes<HTMLElement>;
  heading?: { as?: React.ElementType; className?: string; [dataAttr: `data-${string}`]: string | number | boolean | undefined } & React.HTMLAttributes<HTMLElement>;
  swatchRow?: { as?: React.ElementType; className?: string; [dataAttr: `data-${string}`]: string | number | boolean | undefined } & React.HTMLAttributes<HTMLElement>;
  topRow?: { as?: React.ElementType; className?: string; [dataAttr: `data-${string}`]: string | number | boolean | undefined } & React.HTMLAttributes<HTMLElement>;
  twoCol?: { as?: React.ElementType; className?: string; [dataAttr: `data-${string}`]: string | number | boolean | undefined } & React.HTMLAttributes<HTMLElement>;
  className?: string;
  style?: React.CSSProperties;
  $$scopeClassName?: string;
  children?: React.ReactNode;
};

const _InspectorBoardCanvas = React.forwardRef<HTMLElement, BaseInspectorBoardCanvasProps>(function _InspectorBoardCanvas(props, ref) {
  const _activityListTag = (props.activityList?.as ?? "div") as React.ElementType;
  const _boardColTag = (props.boardCol?.as ?? "div") as React.ElementType;
  const _cardTag = (props.card?.as ?? "div") as React.ElementType;
  const _dialsColTag = (props.dialsCol?.as ?? "div") as React.ElementType;
  const _headingTag = (props.heading?.as ?? "span") as React.ElementType;
  const _swatchRowTag = (props.swatchRow?.as ?? "div") as React.ElementType;
  const _topRowTag = (props.topRow?.as ?? "div") as React.ElementType;
  const _twoColTag = (props.twoCol?.as ?? "div") as React.ElementType;
  const rootClasses = ["_pc_InspectorBoardCanvas_div_6e791f3d_21", props.$$scopeClassName, props.className, props.card?.className].filter(Boolean).join(" ");
  return (
    <_cardTag ref={ref as React.Ref<never>} {..._omit(props.card as Record<string, unknown> | undefined, ["as", "className", "style"])} className={rootClasses} style={{ ...props.card?.style, ...props.style }}>
      <_topRowTag {..._omit(props.topRow as Record<string, unknown> | undefined, ["as", "className"])} className={["_pc_InspectorBoardCanvas_div_6e791f3d_2", props.topRow?.className].filter(Boolean).join(" ")}>
        <_headingTag {..._omit(props.heading as Record<string, unknown> | undefined, ["as", "className"])} className={["_pc_InspectorBoardCanvas_span_6e791f3d_0", props.heading?.className].filter(Boolean).join(" ")}>
          Inspector Dials, Board Nodes &amp; Live Activity
        </_headingTag>
        <ui.BadgePill $$scopeClassName="_pc_inst_6e791f3d_1" tone="component">
          IBM 2× Grid
        </ui.BadgePill>
      </_topRowTag>
      <_twoColTag {..._omit(props.twoCol as Record<string, unknown> | undefined, ["as", "className"])} className={["_pc_InspectorBoardCanvas_div_6e791f3d_15", props.twoCol?.className].filter(Boolean).join(" ")}>
        <_dialsColTag {..._omit(props.dialsCol as Record<string, unknown> | undefined, ["as", "className"])} className={["_pc_InspectorBoardCanvas_div_6e791f3d_9", props.dialsCol?.className].filter(Boolean).join(" ")}>
          <insp.InspectorControlRow $$scopeClassName="_pc_inst_6e791f3d_4" overridden={true} control={<><insp.InspectorSliderBar $$scopeClassName="_pc_inst_6e791f3d_3" />
</>} label={<>Spring Damping
</>} value={<>0.64
</>} />
          <insp.InspectorControlRow $$scopeClassName="_pc_inst_6e791f3d_8" tokenized={true} control={<><_swatchRowTag {..._omit(props.swatchRow as Record<string, unknown> | undefined, ["as", "className"])} className={["_pc_InspectorBoardCanvas_div_6e791f3d_7", props.swatchRow?.className].filter(Boolean).join(" ")}>
  <insp.InspectorSwatchChip $$scopeClassName="_pc_inst_6e791f3d_5" active={true}>
    space05 · 16px
  </insp.InspectorSwatchChip>
  <insp.InspectorSwatchChip $$scopeClassName="_pc_inst_6e791f3d_6">
    space06 · 24px
  </insp.InspectorSwatchChip>
</_swatchRowTag>
</>} label={<>Card Padding
</>} value={<>theme.space06
</>} />
        </_dialsColTag>
        <_boardColTag {..._omit(props.boardCol as Record<string, unknown> | undefined, ["as", "className"])} className={["_pc_InspectorBoardCanvas_div_6e791f3d_14", props.boardCol?.className].filter(Boolean).join(" ")}>
          <insp.BoardNodeCard $$scopeClassName="_pc_inst_6e791f3d_11" active={true} badge={<><ui.BadgePill $$scopeClassName="_pc_inst_6e791f3d_10" tone="active">
  5.2 ms
</ui.BadgePill>
</>} footer={<>HTML Shadow DOM · pc-react
</>} subtitle={<>11 .pc files · 8 artboards · 0 diagnostics
</>} title={<>Dotwork Studio UI
</>} />
          <insp.BoardNodeCard $$scopeClassName="_pc_inst_6e791f3d_13" badge={<><ui.BadgePill $$scopeClassName="_pc_inst_6e791f3d_12">
  WGSL
</ui.BadgePill>
</>} footer={<>60 fps · Swift 6 FFI ready
</>} subtitle={<>Write-once WebGPU / Metal shader
</>} title={<>Currents · Shader Skin
</>} />
        </_boardColTag>
      </_twoColTag>
      <_activityListTag {..._omit(props.activityList as Record<string, unknown> | undefined, ["as", "className"])} className={["_pc_InspectorBoardCanvas_div_6e791f3d_20", props.activityList?.className].filter(Boolean).join(" ")}>
        <insp.ActivityRow $$scopeClassName="_pc_inst_6e791f3d_17" agent={true} actor={<><ui.BadgePill $$scopeClassName="_pc_inst_6e791f3d_16" tone="active">
  AG
</ui.BadgePill>
</>} time={<>just now
</>}>
          Upgraded all 8 artboards to IBM Carbon spacing (0 lints)
        </insp.ActivityRow>
        <insp.ActivityRow $$scopeClassName="_pc_inst_6e791f3d_19" actor={<><ui.BadgePill $$scopeClassName="_pc_inst_6e791f3d_18">
  You
</ui.BadgePill>
</>} time={<>2m ago
</>}>
          Resolved 3 live canvas comment pins on ChatRoomCanvas
        </insp.ActivityRow>
      </_activityListTag>
    </_cardTag>
  );
});

export type InspectorBoardCanvasProps = BaseInspectorBoardCanvasProps;
export const InspectorBoardCanvas = React.memo(_InspectorBoardCanvas);

