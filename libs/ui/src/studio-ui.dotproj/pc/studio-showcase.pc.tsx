import React from "react";
import "./studio-showcase.pc.css";
import * as ui from "./primitives.pc.tsx";
import * as sidebar from "./left-sidebar.pc.tsx";
import * as preview from "./preview-hud.pc.tsx";
import * as rightPanel from "./right-panel.pc.tsx";
import * as chrome from "./stage-chrome.pc.tsx";
import * as modals from "./modals.pc.tsx";
import * as gallery from "./board-home.pc.tsx";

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
  const rootClasses = ["_pc_LeftSidebarCanvas_div_4d9bb6c8_73", props.$$scopeClassName, props.className, props.card?.className].filter(Boolean).join(" ");
  return (
    <_cardTag ref={ref as React.Ref<never>} {..._omit(props.card as Record<string, unknown> | undefined, ["as", "className", "style"])} className={rootClasses} style={{ ...props.card?.style, ...props.style }}>
      <sidebar.SidebarTabBar $$scopeClassName="_pc_inst_4d9bb6c8_27" tabs={<><sidebar.SidebarTab $$scopeClassName="_pc_inst_4d9bb6c8_20" active={true}>
  Layers
</sidebar.SidebarTab>
<sidebar.SidebarTab $$scopeClassName="_pc_inst_4d9bb6c8_25" count={<><ui.BadgePill $$scopeClassName="_pc_inst_4d9bb6c8_23">
  33
</ui.BadgePill>
</>}>
  Components
</sidebar.SidebarTab>
</>} />
      <sidebar.ComponentDrillBar $$scopeClassName="_pc_inst_4d9bb6c8_33" action={<><ui.BadgePill $$scopeClassName="_pc_inst_4d9bb6c8_31" tone="slot">
  + Slot
</ui.BadgePill>
</>} title={<>GlowOrb · Component
</>} />
      <_treeBodyTag {..._omit(props.treeBody as Record<string, unknown> | undefined, ["as", "className"])} className={["_pc_LeftSidebarCanvas_div_4d9bb6c8_72", props.treeBody?.className].filter(Boolean).join(" ")}>
        <sidebar.LayerRow $$scopeClassName="_pc_inst_4d9bb6c8_45" depth="0" kind="canvas" activeCanvas={true} badge={<><ui.BadgePill $$scopeClassName="_pc_inst_4d9bb6c8_43" tone="active">
  Active
</ui.BadgePill>
</>} icon={<>◰
</>}>
          Zero · Brilliant Nothing
        </sidebar.LayerRow>
        <sidebar.LayerRow $$scopeClassName="_pc_inst_4d9bb6c8_52" depth="1" kind="instance" selected={true} badge={<><ui.BadgePill $$scopeClassName="_pc_inst_4d9bb6c8_50" tone="slot">
  1 slot
</ui.BadgePill>
</>} icon={<>◇
</>}>
          stillness_ripples
        </sidebar.LayerRow>
        <sidebar.LayerRow $$scopeClassName="_pc_inst_4d9bb6c8_59" depth="2" kind="insert" emptySlot={true} badge={<><ui.BadgePill $$scopeClassName="_pc_inst_4d9bb6c8_57" tone="slot">
  + Fill
</ui.BadgePill>
</>} icon={<>↳
</>}>
          children
        </sidebar.LayerRow>
        <sidebar.LayerRow $$scopeClassName="_pc_inst_4d9bb6c8_63" depth="1" drop="inside" kind="instance" icon={<>◇
</>}>
          bindu_core
        </sidebar.LayerRow>
        <sidebar.LayerRow $$scopeClassName="_pc_inst_4d9bb6c8_67" depth="0" kind="canvas" icon={<>◰
</>}>
          Resistance · The Figure-8
        </sidebar.LayerRow>
        <sidebar.LayerRow $$scopeClassName="_pc_inst_4d9bb6c8_71" depth="0" kind="canvas" icon={<>◰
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
  const rootClasses = ["_pc_RightPanelCanvas_div_4d9bb6c8_156", props.$$scopeClassName, props.className, props.card?.className].filter(Boolean).join(" ");
  return (
    <_cardTag ref={ref as React.Ref<never>} {..._omit(props.card as Record<string, unknown> | undefined, ["as", "className", "style"])} className={rootClasses} style={{ ...props.card?.style, ...props.style }}>
      <rightPanel.PanelTabsHead $$scopeClassName="_pc_inst_4d9bb6c8_92" actions={<><ui.BadgePill $$scopeClassName="_pc_inst_4d9bb6c8_90" tone="active">
  Live
</ui.BadgePill>
</>} tabs={<><rightPanel.PanelUnderlineTab $$scopeClassName="_pc_inst_4d9bb6c8_85" active={true}>
  Design
</rightPanel.PanelUnderlineTab>
<rightPanel.PanelUnderlineTab $$scopeClassName="_pc_inst_4d9bb6c8_87">
  Chat
</rightPanel.PanelUnderlineTab>
</>} />
      <rightPanel.ScopeSubhead $$scopeClassName="_pc_inst_4d9bb6c8_100">
        <ui.BadgePill $$scopeClassName="_pc_inst_4d9bb6c8_94" tone="component">
          GlowOrb
        </ui.BadgePill>
        <_scopeLabelTag {..._omit(props.scopeLabel as Record<string, unknown> | undefined, ["as", "className"])} className={["_pc_RightPanelCanvas_span_4d9bb6c8_99", props.scopeLabel?.className].filter(Boolean).join(" ")}>
          Selected Component
        </_scopeLabelTag>
      </rightPanel.ScopeSubhead>
      <_formBlockTag {..._omit(props.formBlock as Record<string, unknown> | undefined, ["as", "className"])} className={["_pc_RightPanelCanvas_div_4d9bb6c8_127", props.formBlock?.className].filter(Boolean).join(" ")}>
        <_formHeadTag {..._omit(props.formHead as Record<string, unknown> | undefined, ["as", "className"])} className={["_pc_RightPanelCanvas_div_4d9bb6c8_119", props.formHead?.className].filter(Boolean).join(" ")}>
          <_formTitleTag {..._omit(props.formTitle as Record<string, unknown> | undefined, ["as", "className"])} className={["_pc_RightPanelCanvas_span_4d9bb6c8_116", props.formTitle?.className].filter(Boolean).join(" ")}>
            Form
          </_formTitleTag>
          <ui.BadgePill $$scopeClassName="_pc_inst_4d9bb6c8_118">
            3 states
          </ui.BadgePill>
        </_formHeadTag>
        <rightPanel.SegmentedPillGroup $$scopeClassName="_pc_inst_4d9bb6c8_126">
          <rightPanel.SegmentedPillBtn $$scopeClassName="_pc_inst_4d9bb6c8_121" active={true}>
            Perched
          </rightPanel.SegmentedPillBtn>
          <rightPanel.SegmentedPillBtn $$scopeClassName="_pc_inst_4d9bb6c8_123">
            Gliding
          </rightPanel.SegmentedPillBtn>
          <rightPanel.SegmentedPillBtn $$scopeClassName="_pc_inst_4d9bb6c8_125">
            Lifting
          </rightPanel.SegmentedPillBtn>
        </rightPanel.SegmentedPillGroup>
      </_formBlockTag>
      <rightPanel.CollapsibleSection $$scopeClassName="_pc_inst_4d9bb6c8_148" open={true} body={<><_transPreviewTag {..._omit(props.transPreview as Record<string, unknown> | undefined, ["as", "className"])} className={["_pc_RightPanelCanvas_div_4d9bb6c8_146", props.transPreview?.className].filter(Boolean).join(" ")}>
  <rightPanel.SegmentedPillGroup $$scopeClassName="_pc_inst_4d9bb6c8_145">
    <rightPanel.SegmentedPillBtn $$scopeClassName="_pc_inst_4d9bb6c8_140" active={true}>
      Spring
    </rightPanel.SegmentedPillBtn>
    <rightPanel.SegmentedPillBtn $$scopeClassName="_pc_inst_4d9bb6c8_142">
      Ease
    </rightPanel.SegmentedPillBtn>
    <rightPanel.SegmentedPillBtn $$scopeClassName="_pc_inst_4d9bb6c8_144">
      Instant
    </rightPanel.SegmentedPillBtn>
  </rightPanel.SegmentedPillGroup>
</_transPreviewTag>
</>} chevron={<>▾
</>} summary={<>Spring · 0.42s
</>} title={<>Transition
</>} />
      <rightPanel.CollapsibleSection $$scopeClassName="_pc_inst_4d9bb6c8_155" inherited={true} chevron={<>▸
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
  const rootClasses = ["_pc_StageChromeCanvas_div_4d9bb6c8_219", props.$$scopeClassName, props.className, props.card?.className].filter(Boolean).join(" ");
  return (
    <_cardTag ref={ref as React.Ref<never>} {..._omit(props.card as Record<string, unknown> | undefined, ["as", "className", "style"])} className={rootClasses} style={{ ...props.card?.style, ...props.style }}>
      <_sectionTitleTag {..._omit(props.sectionTitle as Record<string, unknown> | undefined, ["as", "className"])} className={["_pc_StageChromeCanvas_span_4d9bb6c8_176", props.sectionTitle?.className].filter(Boolean).join(" ")}>
        Stage Chrome · Pipeline, Toolbar &amp; Preview HUD
      </_sectionTitleTag>
      <chrome.PipelinePillBar $$scopeClassName="_pc_inst_4d9bb6c8_185">
        <chrome.PipelineStageBtn $$scopeClassName="_pc_inst_4d9bb6c8_178">
          Doodle
        </chrome.PipelineStageBtn>
        <chrome.PipelineStageBtn $$scopeClassName="_pc_inst_4d9bb6c8_180">
          Study
        </chrome.PipelineStageBtn>
        <chrome.PipelineStageBtn $$scopeClassName="_pc_inst_4d9bb6c8_182">
          Layers · 4
        </chrome.PipelineStageBtn>
        <chrome.PipelineStageBtn $$scopeClassName="_pc_inst_4d9bb6c8_184" active={true}>
          Canvas
        </chrome.PipelineStageBtn>
      </chrome.PipelinePillBar>
      <chrome.StageToolbarPill $$scopeClassName="_pc_inst_4d9bb6c8_203">
        <chrome.StageToolBtn $$scopeClassName="_pc_inst_4d9bb6c8_187" active={true}>
          ▶
        </chrome.StageToolBtn>
        <chrome.StageToolBtn $$scopeClassName="_pc_inst_4d9bb6c8_189">
          ↺
        </chrome.StageToolBtn>
        <chrome.StageToolSep $$scopeClassName="_pc_inst_4d9bb6c8_190" />
        <chrome.StageToolBtn $$scopeClassName="_pc_inst_4d9bb6c8_192">
          ⬚
        </chrome.StageToolBtn>
        <chrome.StageToolBtn $$scopeClassName="_pc_inst_4d9bb6c8_194">
          ✎
        </chrome.StageToolBtn>
        <chrome.StageToolSep $$scopeClassName="_pc_inst_4d9bb6c8_195" />
        <chrome.StageToolBtn $$scopeClassName="_pc_inst_4d9bb6c8_197" compact={true}>
          −
        </chrome.StageToolBtn>
        <chrome.StageToolBtn $$scopeClassName="_pc_inst_4d9bb6c8_199" compact={true}>
          +
        </chrome.StageToolBtn>
        <chrome.StageToolSep $$scopeClassName="_pc_inst_4d9bb6c8_200" />
        <preview.PreviewLaunchBtn $$scopeClassName="_pc_inst_4d9bb6c8_202">
          Preview
        </preview.PreviewLaunchBtn>
      </chrome.StageToolbarPill>
      <_previewRowTag {..._omit(props.previewRow as Record<string, unknown> | undefined, ["as", "className"])} className={["_pc_StageChromeCanvas_div_4d9bb6c8_218", props.previewRow?.className].filter(Boolean).join(" ")}>
        <preview.PreviewCanvasTrigger $$scopeClassName="_pc_inst_4d9bb6c8_214" index={<><ui.BadgePill $$scopeClassName="_pc_inst_4d9bb6c8_210">
  2/6
</ui.BadgePill>
</>} label={<>Resistance · The Figure-8
</>} />
        <preview.PreviewViewportGroup $$scopeClassName="_pc_inst_4d9bb6c8_215" />
        <preview.PreviewExitBtn $$scopeClassName="_pc_inst_4d9bb6c8_217">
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
  const rootClasses = ["_pc_PrimitivesCanvas_div_4d9bb6c8_280", props.$$scopeClassName, props.className, props.card?.className].filter(Boolean).join(" ");
  return (
    <_cardTag ref={ref as React.Ref<never>} {..._omit(props.card as Record<string, unknown> | undefined, ["as", "className", "style"])} className={rootClasses} style={{ ...props.card?.style, ...props.style }}>
      <_menuBoxTag {..._omit(props.menuBox as Record<string, unknown> | undefined, ["as", "className"])} className={["_pc_PrimitivesCanvas_div_4d9bb6c8_254", props.menuBox?.className].filter(Boolean).join(" ")}>
        <ui.MenuHeading $$scopeClassName="_pc_inst_4d9bb6c8_243">
          Layer Actions
        </ui.MenuHeading>
        <ui.MenuRow $$scopeClassName="_pc_inst_4d9bb6c8_248" meta={<><ui.BadgePill $$scopeClassName="_pc_inst_4d9bb6c8_246">
  ⌥⌘K
</ui.BadgePill>
</>}>
          Create Component
        </ui.MenuRow>
        <ui.MenuRow $$scopeClassName="_pc_inst_4d9bb6c8_250">
          Convert to Slot
        </ui.MenuRow>
        <ui.MenuDivider $$scopeClassName="_pc_inst_4d9bb6c8_251" />
        <ui.MenuRow $$scopeClassName="_pc_inst_4d9bb6c8_253" danger={true}>
          Delete Layer
        </ui.MenuRow>
      </_menuBoxTag>
      <_tokenColumnTag {..._omit(props.tokenColumn as Record<string, unknown> | undefined, ["as", "className"])} className={["_pc_PrimitivesCanvas_div_4d9bb6c8_279", props.tokenColumn?.className].filter(Boolean).join(" ")}>
        <_tokLabelTag {..._omit(props.tokLabel as Record<string, unknown> | undefined, ["as", "className"])} className={["_pc_PrimitivesCanvas_span_4d9bb6c8_265", props.tokLabel?.className].filter(Boolean).join(" ")}>
          Tokens · tokens.pc
        </_tokLabelTag>
        <_swatchWrapTag {..._omit(props.swatchWrap as Record<string, unknown> | undefined, ["as", "className"])} className={["_pc_PrimitivesCanvas_div_4d9bb6c8_278", props.swatchWrap?.className].filter(Boolean).join(" ")}>
          <ui.BadgePill $$scopeClassName="_pc_inst_4d9bb6c8_271" tone="component">
            componentInk
          </ui.BadgePill>
          <ui.BadgePill $$scopeClassName="_pc_inst_4d9bb6c8_273" tone="slot">
            slotBlue
          </ui.BadgePill>
          <ui.BadgePill $$scopeClassName="_pc_inst_4d9bb6c8_275" tone="active">
            canvasGreen
          </ui.BadgePill>
          <ui.BadgePill $$scopeClassName="_pc_inst_4d9bb6c8_277">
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
  const rootClasses = ["_pc_HomeGalleryCanvas_div_4d9bb6c8_352", props.$$scopeClassName, props.className, props.card?.className].filter(Boolean).join(" ");
  return (
    <_cardTag ref={ref as React.Ref<never>} {..._omit(props.card as Record<string, unknown> | undefined, ["as", "className", "style"])} className={rootClasses} style={{ ...props.card?.style, ...props.style }}>
      <_topBarTag {..._omit(props.topBar as Record<string, unknown> | undefined, ["as", "className"])} className={["_pc_HomeGalleryCanvas_div_4d9bb6c8_322", props.topBar?.className].filter(Boolean).join(" ")}>
        <_brandTag {..._omit(props.brand as Record<string, unknown> | undefined, ["as", "className"])} className={["_pc_HomeGalleryCanvas_span_4d9bb6c8_305", props.brand?.className].filter(Boolean).join(" ")}>
          Dotwork · Workspace Gallery
        </_brandTag>
        <_topActionsTag {..._omit(props.topActions as Record<string, unknown> | undefined, ["as", "className"])} className={["_pc_HomeGalleryCanvas_div_4d9bb6c8_321", props.topActions?.className].filter(Boolean).join(" ")}>
          <gallery.FilterPillGroup $$scopeClassName="_pc_inst_4d9bb6c8_318">
            <gallery.FilterPillBtn $$scopeClassName="_pc_inst_4d9bb6c8_311" active={true}>
              All
            </gallery.FilterPillBtn>
            <gallery.FilterPillBtn $$scopeClassName="_pc_inst_4d9bb6c8_313">
              Boards
            </gallery.FilterPillBtn>
            <gallery.FilterPillBtn $$scopeClassName="_pc_inst_4d9bb6c8_315">
              HTML
            </gallery.FilterPillBtn>
            <gallery.FilterPillBtn $$scopeClassName="_pc_inst_4d9bb6c8_317">
              Skins
            </gallery.FilterPillBtn>
          </gallery.FilterPillGroup>
          <modals.PillButton $$scopeClassName="_pc_inst_4d9bb6c8_320" tone="primary">
            + New
          </modals.PillButton>
        </_topActionsTag>
      </_topBarTag>
      <_cardsRowTag {..._omit(props.cardsRow as Record<string, unknown> | undefined, ["as", "className"])} className={["_pc_HomeGalleryCanvas_div_4d9bb6c8_351", props.cardsRow?.className].filter(Boolean).join(" ")}>
        <gallery.ProjectCard $$scopeClassName="_pc_inst_4d9bb6c8_339" badge={<><ui.BadgePill $$scopeClassName="_pc_inst_4d9bb6c8_328" tone="active">
  HTML
</ui.BadgePill>
</>} subtitle={<>Self-hosted Paperclip design system
</>} tags={<><ui.BadgePill $$scopeClassName="_pc_inst_4d9bb6c8_335" tone="component">
  6 artboards
</ui.BadgePill>
<ui.BadgePill $$scopeClassName="_pc_inst_4d9bb6c8_337" tone="slot">
  pc-react
</ui.BadgePill>
</>} title={<>Dotwork Studio UI
</>} />
        <gallery.ProjectCard $$scopeClassName="_pc_inst_4d9bb6c8_350" opening={true} badge={<><ui.BadgePill $$scopeClassName="_pc_inst_4d9bb6c8_341" tone="component">
  WGSL
</ui.BadgePill>
</>} subtitle={<>Write-once WebGPU / Metal shader
</>} tags={<><ui.BadgePill $$scopeClassName="_pc_inst_4d9bb6c8_348">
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
  const rootClasses = ["_pc_ModalDialogCanvas_div_4d9bb6c8_408", props.$$scopeClassName, props.className, props.wrap?.className].filter(Boolean).join(" ");
  return (
    <_wrapTag ref={ref as React.Ref<never>} {..._omit(props.wrap as Record<string, unknown> | undefined, ["as", "className", "style"])} className={rootClasses} style={{ ...props.wrap?.style, ...props.style }}>
      <modals.ModalCard $$scopeClassName="_pc_inst_4d9bb6c8_407" closeAction={<><modals.PillButton $$scopeClassName="_pc_inst_4d9bb6c8_360">
  Close
</modals.PillButton>
</>} title={<>Keyboard Shortcuts &amp; Actions
</>}>
        <modals.ShortcutRow $$scopeClassName="_pc_inst_4d9bb6c8_366" label={<>Interactive Preview Mode
</>} shortcut={<>⌘P
</>} />
        <modals.ShortcutRow $$scopeClassName="_pc_inst_4d9bb6c8_373" label={<>Create Component
</>} shortcut={<>⌥⌘K
</>} when={<>Canvas
</>} />
        <modals.ShortcutRow $$scopeClassName="_pc_inst_4d9bb6c8_378" contextual={true} label={<>Zoom to Fit
</>} shortcut={<>⌘0
</>} />
        <_actionBarTag {..._omit(props.actionBar as Record<string, unknown> | undefined, ["as", "className"])} className={["_pc_ModalDialogCanvas_div_4d9bb6c8_406", props.actionBar?.className].filter(Boolean).join(" ")}>
          <_circleBtnsTag {..._omit(props.circleBtns as Record<string, unknown> | undefined, ["as", "className"])} className={["_pc_ModalDialogCanvas_div_4d9bb6c8_396", props.circleBtns?.className].filter(Boolean).join(" ")}>
            <modals.IconCircleBtn $$scopeClassName="_pc_inst_4d9bb6c8_391" size="sm">
              ⌘
            </modals.IconCircleBtn>
            <modals.IconCircleBtn $$scopeClassName="_pc_inst_4d9bb6c8_393" size="sm" active={true}>
              ▶
            </modals.IconCircleBtn>
            <modals.IconCircleBtn $$scopeClassName="_pc_inst_4d9bb6c8_395" size="sm" tone="ivory">
              +
            </modals.IconCircleBtn>
          </_circleBtnsTag>
          <_pillBtnsTag {..._omit(props.pillBtns as Record<string, unknown> | undefined, ["as", "className"])} className={["_pc_ModalDialogCanvas_div_4d9bb6c8_405", props.pillBtns?.className].filter(Boolean).join(" ")}>
            <modals.PillButton $$scopeClassName="_pc_inst_4d9bb6c8_402">
              Cancel
            </modals.PillButton>
            <modals.PillButton $$scopeClassName="_pc_inst_4d9bb6c8_404" tone="primary">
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

