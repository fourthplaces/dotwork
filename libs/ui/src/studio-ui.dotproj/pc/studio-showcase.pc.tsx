import React from "react";
import "./studio-showcase.pc.css";
import * as ui from "./primitives.pc.tsx";
import * as sidebar from "./left-sidebar.pc.tsx";
import * as preview from "./preview-hud.pc.tsx";
import * as rightPanel from "./right-panel.pc.tsx";
import * as chrome from "./stage-chrome.pc.tsx";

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
  const rootClasses = ["_pc_LeftSidebarCanvas_div_4d9bb6c8_71", props.$$scopeClassName, props.className, props.card?.className].filter(Boolean).join(" ");
  return (
    <_cardTag ref={ref as React.Ref<never>} {..._omit(props.card as Record<string, unknown> | undefined, ["as", "className", "style"])} className={rootClasses} style={{ ...props.card?.style, ...props.style }}>
      <sidebar.SidebarTabBar $$scopeClassName="_pc_inst_4d9bb6c8_25" tabs={<><sidebar.SidebarTab $$scopeClassName="_pc_inst_4d9bb6c8_18" active={true}>
  Layers
</sidebar.SidebarTab>
<sidebar.SidebarTab $$scopeClassName="_pc_inst_4d9bb6c8_23" count={<><ui.BadgePill $$scopeClassName="_pc_inst_4d9bb6c8_21">
  33
</ui.BadgePill>
</>}>
  Components
</sidebar.SidebarTab>
</>} />
      <sidebar.ComponentDrillBar $$scopeClassName="_pc_inst_4d9bb6c8_31" action={<><ui.BadgePill $$scopeClassName="_pc_inst_4d9bb6c8_29" tone="slot">
  + Slot
</ui.BadgePill>
</>} title={<>GlowOrb · Component
</>} />
      <_treeBodyTag {..._omit(props.treeBody as Record<string, unknown> | undefined, ["as", "className"])} className={["_pc_LeftSidebarCanvas_div_4d9bb6c8_70", props.treeBody?.className].filter(Boolean).join(" ")}>
        <sidebar.LayerRow $$scopeClassName="_pc_inst_4d9bb6c8_43" depth="0" kind="canvas" activeCanvas={true} badge={<><ui.BadgePill $$scopeClassName="_pc_inst_4d9bb6c8_41" tone="active">
  Active
</ui.BadgePill>
</>} icon={<>◰
</>}>
          Zero · Brilliant Nothing
        </sidebar.LayerRow>
        <sidebar.LayerRow $$scopeClassName="_pc_inst_4d9bb6c8_50" depth="1" kind="instance" selected={true} badge={<><ui.BadgePill $$scopeClassName="_pc_inst_4d9bb6c8_48" tone="slot">
  1 slot
</ui.BadgePill>
</>} icon={<>◇
</>}>
          stillness_ripples
        </sidebar.LayerRow>
        <sidebar.LayerRow $$scopeClassName="_pc_inst_4d9bb6c8_57" depth="2" kind="insert" emptySlot={true} badge={<><ui.BadgePill $$scopeClassName="_pc_inst_4d9bb6c8_55" tone="slot">
  + Fill
</ui.BadgePill>
</>} icon={<>↳
</>}>
          children
        </sidebar.LayerRow>
        <sidebar.LayerRow $$scopeClassName="_pc_inst_4d9bb6c8_61" depth="1" drop="inside" kind="instance" icon={<>◇
</>}>
          bindu_core
        </sidebar.LayerRow>
        <sidebar.LayerRow $$scopeClassName="_pc_inst_4d9bb6c8_65" depth="0" kind="canvas" icon={<>◰
</>}>
          Resistance · The Figure-8
        </sidebar.LayerRow>
        <sidebar.LayerRow $$scopeClassName="_pc_inst_4d9bb6c8_69" depth="0" kind="canvas" icon={<>◰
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
  const rootClasses = ["_pc_RightPanelCanvas_div_4d9bb6c8_154", props.$$scopeClassName, props.className, props.card?.className].filter(Boolean).join(" ");
  return (
    <_cardTag ref={ref as React.Ref<never>} {..._omit(props.card as Record<string, unknown> | undefined, ["as", "className", "style"])} className={rootClasses} style={{ ...props.card?.style, ...props.style }}>
      <rightPanel.PanelTabsHead $$scopeClassName="_pc_inst_4d9bb6c8_90" actions={<><ui.BadgePill $$scopeClassName="_pc_inst_4d9bb6c8_88" tone="active">
  Live
</ui.BadgePill>
</>} tabs={<><rightPanel.PanelUnderlineTab $$scopeClassName="_pc_inst_4d9bb6c8_83" active={true}>
  Design
</rightPanel.PanelUnderlineTab>
<rightPanel.PanelUnderlineTab $$scopeClassName="_pc_inst_4d9bb6c8_85">
  Chat
</rightPanel.PanelUnderlineTab>
</>} />
      <rightPanel.ScopeSubhead $$scopeClassName="_pc_inst_4d9bb6c8_98">
        <ui.BadgePill $$scopeClassName="_pc_inst_4d9bb6c8_92" tone="component">
          GlowOrb
        </ui.BadgePill>
        <_scopeLabelTag {..._omit(props.scopeLabel as Record<string, unknown> | undefined, ["as", "className"])} className={["_pc_RightPanelCanvas_span_4d9bb6c8_97", props.scopeLabel?.className].filter(Boolean).join(" ")}>
          Selected Component
        </_scopeLabelTag>
      </rightPanel.ScopeSubhead>
      <_formBlockTag {..._omit(props.formBlock as Record<string, unknown> | undefined, ["as", "className"])} className={["_pc_RightPanelCanvas_div_4d9bb6c8_125", props.formBlock?.className].filter(Boolean).join(" ")}>
        <_formHeadTag {..._omit(props.formHead as Record<string, unknown> | undefined, ["as", "className"])} className={["_pc_RightPanelCanvas_div_4d9bb6c8_117", props.formHead?.className].filter(Boolean).join(" ")}>
          <_formTitleTag {..._omit(props.formTitle as Record<string, unknown> | undefined, ["as", "className"])} className={["_pc_RightPanelCanvas_span_4d9bb6c8_114", props.formTitle?.className].filter(Boolean).join(" ")}>
            Form
          </_formTitleTag>
          <ui.BadgePill $$scopeClassName="_pc_inst_4d9bb6c8_116">
            3 states
          </ui.BadgePill>
        </_formHeadTag>
        <rightPanel.SegmentedPillGroup $$scopeClassName="_pc_inst_4d9bb6c8_124">
          <rightPanel.SegmentedPillBtn $$scopeClassName="_pc_inst_4d9bb6c8_119" active={true}>
            Perched
          </rightPanel.SegmentedPillBtn>
          <rightPanel.SegmentedPillBtn $$scopeClassName="_pc_inst_4d9bb6c8_121">
            Gliding
          </rightPanel.SegmentedPillBtn>
          <rightPanel.SegmentedPillBtn $$scopeClassName="_pc_inst_4d9bb6c8_123">
            Lifting
          </rightPanel.SegmentedPillBtn>
        </rightPanel.SegmentedPillGroup>
      </_formBlockTag>
      <rightPanel.CollapsibleSection $$scopeClassName="_pc_inst_4d9bb6c8_146" open={true} body={<><_transPreviewTag {..._omit(props.transPreview as Record<string, unknown> | undefined, ["as", "className"])} className={["_pc_RightPanelCanvas_div_4d9bb6c8_144", props.transPreview?.className].filter(Boolean).join(" ")}>
  <rightPanel.SegmentedPillGroup $$scopeClassName="_pc_inst_4d9bb6c8_143">
    <rightPanel.SegmentedPillBtn $$scopeClassName="_pc_inst_4d9bb6c8_138" active={true}>
      Spring
    </rightPanel.SegmentedPillBtn>
    <rightPanel.SegmentedPillBtn $$scopeClassName="_pc_inst_4d9bb6c8_140">
      Ease
    </rightPanel.SegmentedPillBtn>
    <rightPanel.SegmentedPillBtn $$scopeClassName="_pc_inst_4d9bb6c8_142">
      Instant
    </rightPanel.SegmentedPillBtn>
  </rightPanel.SegmentedPillGroup>
</_transPreviewTag>
</>} chevron={<>▾
</>} summary={<>Spring · 0.42s
</>} title={<>Transition
</>} />
      <rightPanel.CollapsibleSection $$scopeClassName="_pc_inst_4d9bb6c8_153" inherited={true} chevron={<>▸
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
  previewRow?: { as?: React.ElementType; className?: string; [dataAttr: `data-${string}`]: string | number | boolean | undefined } & React.HTMLAttributes<HTMLElement>;
  sectionTitle?: { as?: React.ElementType; className?: string; [dataAttr: `data-${string}`]: string | number | boolean | undefined } & React.HTMLAttributes<HTMLElement>;
  className?: string;
  style?: React.CSSProperties;
  $$scopeClassName?: string;
  children?: React.ReactNode;
};

const _StageChromeCanvas = React.forwardRef<HTMLElement, BaseStageChromeCanvasProps>(function _StageChromeCanvas(props, ref) {
  const _cardTag = (props.card?.as ?? "div") as React.ElementType;
  const _previewRowTag = (props.previewRow?.as ?? "div") as React.ElementType;
  const _sectionTitleTag = (props.sectionTitle?.as ?? "span") as React.ElementType;
  const rootClasses = ["_pc_StageChromeCanvas_div_4d9bb6c8_217", props.$$scopeClassName, props.className, props.card?.className].filter(Boolean).join(" ");
  return (
    <_cardTag ref={ref as React.Ref<never>} {..._omit(props.card as Record<string, unknown> | undefined, ["as", "className", "style"])} className={rootClasses} style={{ ...props.card?.style, ...props.style }}>
      <_sectionTitleTag {..._omit(props.sectionTitle as Record<string, unknown> | undefined, ["as", "className"])} className={["_pc_StageChromeCanvas_span_4d9bb6c8_174", props.sectionTitle?.className].filter(Boolean).join(" ")}>
        Stage Chrome · Pipeline, Toolbar &amp; Preview HUD
      </_sectionTitleTag>
      <chrome.PipelinePillBar $$scopeClassName="_pc_inst_4d9bb6c8_183">
        <chrome.PipelineStageBtn $$scopeClassName="_pc_inst_4d9bb6c8_176">
          Doodle
        </chrome.PipelineStageBtn>
        <chrome.PipelineStageBtn $$scopeClassName="_pc_inst_4d9bb6c8_178">
          Study
        </chrome.PipelineStageBtn>
        <chrome.PipelineStageBtn $$scopeClassName="_pc_inst_4d9bb6c8_180">
          Layers · 4
        </chrome.PipelineStageBtn>
        <chrome.PipelineStageBtn $$scopeClassName="_pc_inst_4d9bb6c8_182" active={true}>
          Canvas
        </chrome.PipelineStageBtn>
      </chrome.PipelinePillBar>
      <chrome.StageToolbarPill $$scopeClassName="_pc_inst_4d9bb6c8_201">
        <chrome.StageToolBtn $$scopeClassName="_pc_inst_4d9bb6c8_185" active={true}>
          ▶
        </chrome.StageToolBtn>
        <chrome.StageToolBtn $$scopeClassName="_pc_inst_4d9bb6c8_187">
          ↺
        </chrome.StageToolBtn>
        <chrome.StageToolSep $$scopeClassName="_pc_inst_4d9bb6c8_188" />
        <chrome.StageToolBtn $$scopeClassName="_pc_inst_4d9bb6c8_190">
          ⬚
        </chrome.StageToolBtn>
        <chrome.StageToolBtn $$scopeClassName="_pc_inst_4d9bb6c8_192">
          ✎
        </chrome.StageToolBtn>
        <chrome.StageToolSep $$scopeClassName="_pc_inst_4d9bb6c8_193" />
        <chrome.StageToolBtn $$scopeClassName="_pc_inst_4d9bb6c8_195" compact={true}>
          −
        </chrome.StageToolBtn>
        <chrome.StageToolBtn $$scopeClassName="_pc_inst_4d9bb6c8_197" compact={true}>
          +
        </chrome.StageToolBtn>
        <chrome.StageToolSep $$scopeClassName="_pc_inst_4d9bb6c8_198" />
        <preview.PreviewLaunchBtn $$scopeClassName="_pc_inst_4d9bb6c8_200">
          Preview
        </preview.PreviewLaunchBtn>
      </chrome.StageToolbarPill>
      <_previewRowTag {..._omit(props.previewRow as Record<string, unknown> | undefined, ["as", "className"])} className={["_pc_StageChromeCanvas_div_4d9bb6c8_216", props.previewRow?.className].filter(Boolean).join(" ")}>
        <preview.PreviewCanvasTrigger $$scopeClassName="_pc_inst_4d9bb6c8_212" index={<><ui.BadgePill $$scopeClassName="_pc_inst_4d9bb6c8_208">
  2/6
</ui.BadgePill>
</>} label={<>Resistance · The Figure-8
</>} />
        <preview.PreviewViewportGroup $$scopeClassName="_pc_inst_4d9bb6c8_213" />
        <preview.PreviewExitBtn $$scopeClassName="_pc_inst_4d9bb6c8_215">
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
  const rootClasses = ["_pc_PrimitivesCanvas_div_4d9bb6c8_278", props.$$scopeClassName, props.className, props.card?.className].filter(Boolean).join(" ");
  return (
    <_cardTag ref={ref as React.Ref<never>} {..._omit(props.card as Record<string, unknown> | undefined, ["as", "className", "style"])} className={rootClasses} style={{ ...props.card?.style, ...props.style }}>
      <_menuBoxTag {..._omit(props.menuBox as Record<string, unknown> | undefined, ["as", "className"])} className={["_pc_PrimitivesCanvas_div_4d9bb6c8_252", props.menuBox?.className].filter(Boolean).join(" ")}>
        <ui.MenuHeading $$scopeClassName="_pc_inst_4d9bb6c8_241">
          Layer Actions
        </ui.MenuHeading>
        <ui.MenuRow $$scopeClassName="_pc_inst_4d9bb6c8_246" meta={<><ui.BadgePill $$scopeClassName="_pc_inst_4d9bb6c8_244">
  ⌥⌘K
</ui.BadgePill>
</>}>
          Create Component
        </ui.MenuRow>
        <ui.MenuRow $$scopeClassName="_pc_inst_4d9bb6c8_248">
          Convert to Slot
        </ui.MenuRow>
        <ui.MenuDivider $$scopeClassName="_pc_inst_4d9bb6c8_249" />
        <ui.MenuRow $$scopeClassName="_pc_inst_4d9bb6c8_251" danger={true}>
          Delete Layer
        </ui.MenuRow>
      </_menuBoxTag>
      <_tokenColumnTag {..._omit(props.tokenColumn as Record<string, unknown> | undefined, ["as", "className"])} className={["_pc_PrimitivesCanvas_div_4d9bb6c8_277", props.tokenColumn?.className].filter(Boolean).join(" ")}>
        <_tokLabelTag {..._omit(props.tokLabel as Record<string, unknown> | undefined, ["as", "className"])} className={["_pc_PrimitivesCanvas_span_4d9bb6c8_263", props.tokLabel?.className].filter(Boolean).join(" ")}>
          Tokens · tokens.pc
        </_tokLabelTag>
        <_swatchWrapTag {..._omit(props.swatchWrap as Record<string, unknown> | undefined, ["as", "className"])} className={["_pc_PrimitivesCanvas_div_4d9bb6c8_276", props.swatchWrap?.className].filter(Boolean).join(" ")}>
          <ui.BadgePill $$scopeClassName="_pc_inst_4d9bb6c8_269" tone="component">
            componentInk
          </ui.BadgePill>
          <ui.BadgePill $$scopeClassName="_pc_inst_4d9bb6c8_271" tone="slot">
            slotBlue
          </ui.BadgePill>
          <ui.BadgePill $$scopeClassName="_pc_inst_4d9bb6c8_273" tone="active">
            canvasGreen
          </ui.BadgePill>
          <ui.BadgePill $$scopeClassName="_pc_inst_4d9bb6c8_275">
            monochrome Geist
          </ui.BadgePill>
        </_swatchWrapTag>
      </_tokenColumnTag>
    </_cardTag>
  );
});

export type PrimitivesCanvasProps = BasePrimitivesCanvasProps;
export const PrimitivesCanvas = React.memo(_PrimitivesCanvas);

