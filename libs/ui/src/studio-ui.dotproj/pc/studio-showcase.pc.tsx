import React from "react";
import "./tokens.pc.css";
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
import * as desktop from "./desktop-chrome.pc.tsx";
import * as inspPanes from "./inspector-panes.pc.tsx";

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
  const rootClasses = ["_pc_LeftSidebarCanvas_div_eb6240c1_0", props.$$scopeClassName, props.className, props.card?.className].filter(Boolean).join(" ");
  return (
    <_cardTag ref={ref as React.Ref<never>} {..._omit(props.card as Record<string, unknown> | undefined, ["as", "className", "style", "children"])} className={rootClasses} style={{ ...props.card?.style, ...props.style }}>
      {props.card?.children !== undefined ? props.card.children : (<>
        <sidebar.SidebarTabBar $$scopeClassName="_pc_inst_a42d718a_0" tabs={<><sidebar.SidebarTab $$scopeClassName="_pc_inst_ea55caef_0" active={true}>
  Layers
</sidebar.SidebarTab>
<sidebar.SidebarTab $$scopeClassName="_pc_inst_ea55caef_1" count={<><ui.BadgePill $$scopeClassName="_pc_inst_fdd4c46c_0">
  33
</ui.BadgePill>
</>}>
  Components
</sidebar.SidebarTab>
</>} />
        <sidebar.ComponentDrillBar $$scopeClassName="_pc_inst_c0b9cc63_0" action={<><ui.BadgePill $$scopeClassName="_pc_inst_c3baee0d_0" tone="slot">
  + Slot
</ui.BadgePill>
</>} title={<>GlowOrb · Component
</>} />
        <_treeBodyTag {..._omit(props.treeBody as Record<string, unknown> | undefined, ["as", "className", "children"])} className={["_pc_LeftSidebarCanvas_div_7113d5a8_0", props.treeBody?.className].filter(Boolean).join(" ")}>
          {props.treeBody?.children !== undefined ? props.treeBody.children : (<>
            <sidebar.LayerRow $$scopeClassName="_pc_inst_a878ad19_0" depth={0} kind="canvas" activeCanvas={true} badge={<><ui.BadgePill $$scopeClassName="_pc_inst_3f3c7b8b_0" tone="active">
  Active
</ui.BadgePill>
</>} icon={<>◰
</>}>
              Zero · Brilliant Nothing
            </sidebar.LayerRow>
            <sidebar.LayerRow $$scopeClassName="_pc_inst_a878ad19_1" depth={1} kind="instance" selected={true} badge={<><ui.BadgePill $$scopeClassName="_pc_inst_63275020_0" tone="slot">
  1 slot
</ui.BadgePill>
</>} icon={<>◇
</>}>
              stillness_ripples
            </sidebar.LayerRow>
            <sidebar.LayerRow $$scopeClassName="_pc_inst_a878ad19_2" depth={2} kind="insert" emptySlot={true} badge={<><ui.BadgePill $$scopeClassName="_pc_inst_d44632dd_0" tone="slot">
  + Fill
</ui.BadgePill>
</>} icon={<>↳
</>}>
              children
            </sidebar.LayerRow>
            <sidebar.LayerRow $$scopeClassName="_pc_inst_a878ad19_3" depth={1} drop="inside" kind="instance" icon={<>◇
</>}>
              bindu_core
            </sidebar.LayerRow>
            <sidebar.LayerRow $$scopeClassName="_pc_inst_a878ad19_4" depth={0} kind="canvas" icon={<>◰
</>}>
              Resistance · The Figure-8
            </sidebar.LayerRow>
            <sidebar.LayerRow $$scopeClassName="_pc_inst_a878ad19_5" depth={0} kind="canvas" icon={<>◰
</>}>
              The Door · Neither Holding
            </sidebar.LayerRow>
          </>)}
        </_treeBodyTag>
      </>)}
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
  const rootClasses = ["_pc_RightPanelCanvas_div_10360628_0", props.$$scopeClassName, props.className, props.card?.className].filter(Boolean).join(" ");
  return (
    <_cardTag ref={ref as React.Ref<never>} {..._omit(props.card as Record<string, unknown> | undefined, ["as", "className", "style", "children"])} className={rootClasses} style={{ ...props.card?.style, ...props.style }}>
      {props.card?.children !== undefined ? props.card.children : (<>
        <rightPanel.PanelTabsHead $$scopeClassName="_pc_inst_85a8cb1e_0" actions={<><ui.BadgePill $$scopeClassName="_pc_inst_205a2a43_0" tone="active">
  Live
</ui.BadgePill>
</>} tabs={<><rightPanel.PanelUnderlineTab $$scopeClassName="_pc_inst_fca2304c_0" active={true}>
  Design
</rightPanel.PanelUnderlineTab>
<rightPanel.PanelUnderlineTab $$scopeClassName="_pc_inst_fca2304c_1">
  Chat
</rightPanel.PanelUnderlineTab>
</>} />
        <rightPanel.ScopeSubhead $$scopeClassName="_pc_inst_f8d2692e_0">
          <ui.BadgePill $$scopeClassName="_pc_inst_9918b916_0" tone="component">
            GlowOrb
          </ui.BadgePill>
          <_scopeLabelTag {..._omit(props.scopeLabel as Record<string, unknown> | undefined, ["as", "className", "children"])} className={["_pc_RightPanelCanvas_span_e30d8565_0", props.scopeLabel?.className].filter(Boolean).join(" ")}>
            {props.scopeLabel?.children !== undefined ? props.scopeLabel.children : (<>
              Selected Component
            </>)}
          </_scopeLabelTag>
        </rightPanel.ScopeSubhead>
        <_formBlockTag {..._omit(props.formBlock as Record<string, unknown> | undefined, ["as", "className", "children"])} className={["_pc_RightPanelCanvas_div_1209f11b_0", props.formBlock?.className].filter(Boolean).join(" ")}>
          {props.formBlock?.children !== undefined ? props.formBlock.children : (<>
            <_formHeadTag {..._omit(props.formHead as Record<string, unknown> | undefined, ["as", "className", "children"])} className={["_pc_RightPanelCanvas_div_6d2a7ddc_0", props.formHead?.className].filter(Boolean).join(" ")}>
              {props.formHead?.children !== undefined ? props.formHead.children : (<>
                <_formTitleTag {..._omit(props.formTitle as Record<string, unknown> | undefined, ["as", "className", "children"])} className={["_pc_RightPanelCanvas_span_1ad881f0_0", props.formTitle?.className].filter(Boolean).join(" ")}>
                  {props.formTitle?.children !== undefined ? props.formTitle.children : (<>
                    Form
                  </>)}
                </_formTitleTag>
                <ui.BadgePill $$scopeClassName="_pc_inst_55280717_0">
                  3 states
                </ui.BadgePill>
              </>)}
            </_formHeadTag>
            <rightPanel.SegmentedPillGroup $$scopeClassName="_pc_inst_2a087db8_0">
              <rightPanel.SegmentedPillBtn $$scopeClassName="_pc_inst_591bfc55_0" active={true}>
                Perched
              </rightPanel.SegmentedPillBtn>
              <rightPanel.SegmentedPillBtn $$scopeClassName="_pc_inst_591bfc55_1">
                Gliding
              </rightPanel.SegmentedPillBtn>
              <rightPanel.SegmentedPillBtn $$scopeClassName="_pc_inst_591bfc55_2">
                Lifting
              </rightPanel.SegmentedPillBtn>
            </rightPanel.SegmentedPillGroup>
          </>)}
        </_formBlockTag>
        <ui.SidebarSectionPanel $$scopeClassName="_pc_inst_1bd6c44f_0" chevron={<>▾
</>} summary={<>Spring · 0.42s
</>} title={<>Transition
</>}>
          <_transPreviewTag {..._omit(props.transPreview as Record<string, unknown> | undefined, ["as", "className", "children"])} className={["_pc_RightPanelCanvas_div_29f71dfc_0", props.transPreview?.className].filter(Boolean).join(" ")}>
            {props.transPreview?.children !== undefined ? props.transPreview.children : (<>
              <rightPanel.SegmentedPillGroup $$scopeClassName="_pc_inst_6b04a1ec_0">
                <rightPanel.SegmentedPillBtn $$scopeClassName="_pc_inst_41a44d0f_0" active={true}>
                  Spring
                </rightPanel.SegmentedPillBtn>
                <rightPanel.SegmentedPillBtn $$scopeClassName="_pc_inst_41a44d0f_1">
                  Ease
                </rightPanel.SegmentedPillBtn>
                <rightPanel.SegmentedPillBtn $$scopeClassName="_pc_inst_41a44d0f_2">
                  Instant
                </rightPanel.SegmentedPillBtn>
              </rightPanel.SegmentedPillGroup>
            </>)}
          </_transPreviewTag>
        </ui.SidebarSectionPanel>
        <ui.SidebarSectionPanel $$scopeClassName="_pc_inst_1bd6c44f_1" collapsed={true} inherited={true} chevron={<>▸
</>} summary={<>Inherit Base
</>} title={<>Variants
</>} />
      </>)}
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
  const rootClasses = ["_pc_StageChromeCanvas_div_7d832b56_0", props.$$scopeClassName, props.className, props.card?.className].filter(Boolean).join(" ");
  return (
    <_cardTag ref={ref as React.Ref<never>} {..._omit(props.card as Record<string, unknown> | undefined, ["as", "className", "style", "children"])} className={rootClasses} style={{ ...props.card?.style, ...props.style }}>
      {props.card?.children !== undefined ? props.card.children : (<>
        <_chromeHeaderTag {..._omit(props.chromeHeader as Record<string, unknown> | undefined, ["as", "className", "children"])} className={["_pc_StageChromeCanvas_div_78696488_0", props.chromeHeader?.className].filter(Boolean).join(" ")}>
          {props.chromeHeader?.children !== undefined ? props.chromeHeader.children : (<>
            <_sectionTitleTag {..._omit(props.sectionTitle as Record<string, unknown> | undefined, ["as", "className", "children"])} className={["_pc_StageChromeCanvas_span_b8d6ec17_0", props.sectionTitle?.className].filter(Boolean).join(" ")}>
              {props.sectionTitle?.children !== undefined ? props.sectionTitle.children : (<>
                Stage Chrome · Modes, Lint &amp; Presence
              </>)}
            </_sectionTitleTag>
            <_chromeRightTag {..._omit(props.chromeRight as Record<string, unknown> | undefined, ["as", "className", "children"])} className={["_pc_StageChromeCanvas_div_3513b165_0", props.chromeRight?.className].filter(Boolean).join(" ")}>
              {props.chromeRight?.children !== undefined ? props.chromeRight.children : (<>
                <room.GlobalModePill $$scopeClassName="_pc_inst_1df0de89_0">
                  Light
                </room.GlobalModePill>
                <room.DiagnosticsBadge $$scopeClassName="_pc_inst_47d5aa85_0" clean={true}>
                  0 issues
                </room.DiagnosticsBadge>
                <room.PresenceCluster $$scopeClassName="_pc_inst_20b81843_0">
                  <room.PresenceAvatar $$scopeClassName="_pc_inst_77b8edc6_0" self={true}>
                    You
                  </room.PresenceAvatar>
                  <room.PresenceAvatar $$scopeClassName="_pc_inst_77b8edc6_1" agent={true} following={true}>
                    AG
                  </room.PresenceAvatar>
                </room.PresenceCluster>
              </>)}
            </_chromeRightTag>
          </>)}
        </_chromeHeaderTag>
        <chrome.PipelinePillBar $$scopeClassName="_pc_inst_2cf6d4ed_0">
          <chrome.PipelineStageBtn $$scopeClassName="_pc_inst_7c0df937_0">
            Doodle
          </chrome.PipelineStageBtn>
          <chrome.PipelineStageBtn $$scopeClassName="_pc_inst_7c0df937_1">
            Study
          </chrome.PipelineStageBtn>
          <chrome.PipelineStageBtn $$scopeClassName="_pc_inst_7c0df937_2">
            Layers · 4
          </chrome.PipelineStageBtn>
          <chrome.PipelineStageBtn $$scopeClassName="_pc_inst_7c0df937_3" active={true}>
            Canvas
          </chrome.PipelineStageBtn>
        </chrome.PipelinePillBar>
        <chrome.StageToolbarPill $$scopeClassName="_pc_inst_a7ce22ab_0">
          <chrome.StageToolBtn $$scopeClassName="_pc_inst_5aadeb4c_0" active={true}>
            ▶
          </chrome.StageToolBtn>
          <chrome.StageToolBtn $$scopeClassName="_pc_inst_5aadeb4c_1">
            ↺
          </chrome.StageToolBtn>
          <chrome.StageToolSep $$scopeClassName="_pc_inst_0bdaade8_0" />
          <chrome.StageToolBtn $$scopeClassName="_pc_inst_5aadeb4c_2">
            💬
          </chrome.StageToolBtn>
          <chrome.StageToolBtn $$scopeClassName="_pc_inst_5aadeb4c_3">
            ✎
          </chrome.StageToolBtn>
          <chrome.StageToolSep $$scopeClassName="_pc_inst_0bdaade8_1" />
          <chrome.StageToolBtn $$scopeClassName="_pc_inst_5aadeb4c_4" compact={true}>
            −
          </chrome.StageToolBtn>
          <chrome.StageToolBtn $$scopeClassName="_pc_inst_5aadeb4c_5" compact={true}>
            +
          </chrome.StageToolBtn>
          <chrome.StageToolSep $$scopeClassName="_pc_inst_0bdaade8_2" />
          <preview.PreviewLaunchBtn $$scopeClassName="_pc_inst_1d1d5dcf_0">
            Preview
          </preview.PreviewLaunchBtn>
        </chrome.StageToolbarPill>
        <_previewRowTag {..._omit(props.previewRow as Record<string, unknown> | undefined, ["as", "className", "children"])} className={["_pc_StageChromeCanvas_div_95cbf54b_0", props.previewRow?.className].filter(Boolean).join(" ")}>
          {props.previewRow?.children !== undefined ? props.previewRow.children : (<>
            <preview.PreviewCanvasTrigger $$scopeClassName="_pc_inst_e1d00239_0" index={<><ui.BadgePill $$scopeClassName="_pc_inst_2eecbb17_0">
  2/6
</ui.BadgePill>
</>} label={<>Resistance · The Figure-8
</>} />
            <preview.PreviewViewportGroup $$scopeClassName="_pc_inst_188793a0_0" />
            <preview.PreviewExitBtn $$scopeClassName="_pc_inst_ff9f8ff9_0">
              Edit · Esc
            </preview.PreviewExitBtn>
          </>)}
        </_previewRowTag>
      </>)}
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
  const rootClasses = ["_pc_PrimitivesCanvas_div_b1e65b4a_0", props.$$scopeClassName, props.className, props.card?.className].filter(Boolean).join(" ");
  return (
    <_cardTag ref={ref as React.Ref<never>} {..._omit(props.card as Record<string, unknown> | undefined, ["as", "className", "style", "children"])} className={rootClasses} style={{ ...props.card?.style, ...props.style }}>
      {props.card?.children !== undefined ? props.card.children : (<>
        <_menuBoxTag {..._omit(props.menuBox as Record<string, unknown> | undefined, ["as", "className", "children"])} className={["_pc_PrimitivesCanvas_div_3cc86d60_0", props.menuBox?.className].filter(Boolean).join(" ")}>
          {props.menuBox?.children !== undefined ? props.menuBox.children : (<>
            <ui.MenuHeading $$scopeClassName="_pc_inst_ab595b28_0">
              Layer Actions
            </ui.MenuHeading>
            <ui.MenuRow $$scopeClassName="_pc_inst_8d6e5faa_0" meta={<><ui.BadgePill $$scopeClassName="_pc_inst_fc794c3f_0">
  ⌥⌘K
</ui.BadgePill>
</>}>
              Create Component
            </ui.MenuRow>
            <ui.MenuRow $$scopeClassName="_pc_inst_8d6e5faa_1">
              Convert to Slot
            </ui.MenuRow>
            <ui.MenuDivider $$scopeClassName="_pc_inst_03fd2643_0" />
            <ui.MenuRow $$scopeClassName="_pc_inst_8d6e5faa_2" danger={true}>
              Delete Layer
            </ui.MenuRow>
          </>)}
        </_menuBoxTag>
        <_tokenColumnTag {..._omit(props.tokenColumn as Record<string, unknown> | undefined, ["as", "className", "children"])} className={["_pc_PrimitivesCanvas_div_3ae9756f_0", props.tokenColumn?.className].filter(Boolean).join(" ")}>
          {props.tokenColumn?.children !== undefined ? props.tokenColumn.children : (<>
            <_tokLabelTag {..._omit(props.tokLabel as Record<string, unknown> | undefined, ["as", "className", "children"])} className={["_pc_PrimitivesCanvas_span_63d14649_0", props.tokLabel?.className].filter(Boolean).join(" ")}>
              {props.tokLabel?.children !== undefined ? props.tokLabel.children : (<>
                Tokens · tokens.pc
              </>)}
            </_tokLabelTag>
            <_swatchWrapTag {..._omit(props.swatchWrap as Record<string, unknown> | undefined, ["as", "className", "children"])} className={["_pc_PrimitivesCanvas_div_1a678490_0", props.swatchWrap?.className].filter(Boolean).join(" ")}>
              {props.swatchWrap?.children !== undefined ? props.swatchWrap.children : (<>
                <ui.BadgePill $$scopeClassName="_pc_inst_c06049ee_0" tone="component">
                  componentInk
                </ui.BadgePill>
                <ui.BadgePill $$scopeClassName="_pc_inst_c06049ee_1" tone="slot">
                  slotBlue
                </ui.BadgePill>
                <ui.BadgePill $$scopeClassName="_pc_inst_c06049ee_2" tone="active">
                  canvasGreen
                </ui.BadgePill>
                <ui.BadgePill $$scopeClassName="_pc_inst_c06049ee_3">
                  monochrome Geist
                </ui.BadgePill>
              </>)}
            </_swatchWrapTag>
          </>)}
        </_tokenColumnTag>
      </>)}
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
  const rootClasses = ["_pc_HomeGalleryCanvas_div_856e2a4d_0", props.$$scopeClassName, props.className, props.card?.className].filter(Boolean).join(" ");
  return (
    <_cardTag ref={ref as React.Ref<never>} {..._omit(props.card as Record<string, unknown> | undefined, ["as", "className", "style", "children"])} className={rootClasses} style={{ ...props.card?.style, ...props.style }}>
      {props.card?.children !== undefined ? props.card.children : (<>
        <_topBarTag {..._omit(props.topBar as Record<string, unknown> | undefined, ["as", "className", "children"])} className={["_pc_HomeGalleryCanvas_div_b17a6f68_0", props.topBar?.className].filter(Boolean).join(" ")}>
          {props.topBar?.children !== undefined ? props.topBar.children : (<>
            <_brandTag {..._omit(props.brand as Record<string, unknown> | undefined, ["as", "className", "children"])} className={["_pc_HomeGalleryCanvas_span_289de313_0", props.brand?.className].filter(Boolean).join(" ")}>
              {props.brand?.children !== undefined ? props.brand.children : (<>
                Dotwork · Workspace Gallery
              </>)}
            </_brandTag>
            <_topActionsTag {..._omit(props.topActions as Record<string, unknown> | undefined, ["as", "className", "children"])} className={["_pc_HomeGalleryCanvas_div_a5140a13_0", props.topActions?.className].filter(Boolean).join(" ")}>
              {props.topActions?.children !== undefined ? props.topActions.children : (<>
                <gallery.FilterPillGroup $$scopeClassName="_pc_inst_69033cab_0">
                  <gallery.FilterPillBtn $$scopeClassName="_pc_inst_d6151e93_0" active={true}>
                    All
                  </gallery.FilterPillBtn>
                  <gallery.FilterPillBtn $$scopeClassName="_pc_inst_d6151e93_1">
                    Boards
                  </gallery.FilterPillBtn>
                  <gallery.FilterPillBtn $$scopeClassName="_pc_inst_d6151e93_2">
                    HTML
                  </gallery.FilterPillBtn>
                  <gallery.FilterPillBtn $$scopeClassName="_pc_inst_d6151e93_3">
                    Skins
                  </gallery.FilterPillBtn>
                </gallery.FilterPillGroup>
                <modals.PillButton $$scopeClassName="_pc_inst_8c982aac_0" tone="primary">
                  + New
                </modals.PillButton>
              </>)}
            </_topActionsTag>
          </>)}
        </_topBarTag>
        <_cardsRowTag {..._omit(props.cardsRow as Record<string, unknown> | undefined, ["as", "className", "children"])} className={["_pc_HomeGalleryCanvas_div_488d8361_0", props.cardsRow?.className].filter(Boolean).join(" ")}>
          {props.cardsRow?.children !== undefined ? props.cardsRow.children : (<>
            <gallery.ProjectCard $$scopeClassName="_pc_inst_9b2fa7f5_0" badge={<><ui.BadgePill $$scopeClassName="_pc_inst_0447d5f2_0" tone="active">
  HTML
</ui.BadgePill>
</>} subtitle={<>Self-hosted Paperclip design system
</>} tags={<><ui.BadgePill $$scopeClassName="_pc_inst_0447d5f2_1" tone="component">
  8 artboards
</ui.BadgePill>
<ui.BadgePill $$scopeClassName="_pc_inst_0447d5f2_2" tone="slot">
  pc-react
</ui.BadgePill>
</>} title={<>Dotwork Studio UI
</>} />
            <gallery.ProjectCard $$scopeClassName="_pc_inst_9b2fa7f5_1" opening={true} badge={<><ui.BadgePill $$scopeClassName="_pc_inst_3620ce4d_0" tone="component">
  WGSL
</ui.BadgePill>
</>} subtitle={<>Write-once WebGPU / Metal shader
</>} tags={<><ui.BadgePill $$scopeClassName="_pc_inst_3620ce4d_1">
  60 fps
</ui.BadgePill>
</>} title={<>Currents · Shader Skin
</>} />
          </>)}
        </_cardsRowTag>
      </>)}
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
  const rootClasses = ["_pc_ModalDialogCanvas_div_4434c169_0", props.$$scopeClassName, props.className, props.wrap?.className].filter(Boolean).join(" ");
  return (
    <_wrapTag ref={ref as React.Ref<never>} {..._omit(props.wrap as Record<string, unknown> | undefined, ["as", "className", "style", "children"])} className={rootClasses} style={{ ...props.wrap?.style, ...props.style }}>
      {props.wrap?.children !== undefined ? props.wrap.children : (<>
        <modals.ModalCard $$scopeClassName="_pc_inst_d2ce6cf4_0" closeAction={<><modals.PillButton $$scopeClassName="_pc_inst_705e39ff_0">
  Close
</modals.PillButton>
</>} title={<>Keyboard Shortcuts &amp; Actions
</>}>
          <modals.ShortcutRow $$scopeClassName="_pc_inst_b1e2543a_0" label={<>Interactive Preview Mode
</>} shortcut={<>⌘P
</>} />
          <modals.ShortcutRow $$scopeClassName="_pc_inst_b1e2543a_1" label={<>Create Component
</>} shortcut={<>⌥⌘K
</>} when={<>Canvas
</>} />
          <modals.ShortcutRow $$scopeClassName="_pc_inst_b1e2543a_2" contextual={true} label={<>Zoom to Fit
</>} shortcut={<>⌘0
</>} />
          <_actionBarTag {..._omit(props.actionBar as Record<string, unknown> | undefined, ["as", "className", "children"])} className={["_pc_ModalDialogCanvas_div_e1a5fc37_0", props.actionBar?.className].filter(Boolean).join(" ")}>
            {props.actionBar?.children !== undefined ? props.actionBar.children : (<>
              <_circleBtnsTag {..._omit(props.circleBtns as Record<string, unknown> | undefined, ["as", "className", "children"])} className={["_pc_ModalDialogCanvas_div_37a6313a_0", props.circleBtns?.className].filter(Boolean).join(" ")}>
                {props.circleBtns?.children !== undefined ? props.circleBtns.children : (<>
                  <modals.IconCircleBtn $$scopeClassName="_pc_inst_9ca508b5_0" size="sm">
                    ⌘
                  </modals.IconCircleBtn>
                  <modals.IconCircleBtn $$scopeClassName="_pc_inst_9ca508b5_1" size="sm" active={true}>
                    ▶
                  </modals.IconCircleBtn>
                  <modals.IconCircleBtn $$scopeClassName="_pc_inst_9ca508b5_2" size="sm" tone="ivory">
                    +
                  </modals.IconCircleBtn>
                </>)}
              </_circleBtnsTag>
              <_pillBtnsTag {..._omit(props.pillBtns as Record<string, unknown> | undefined, ["as", "className", "children"])} className={["_pc_ModalDialogCanvas_div_8fa715f5_0", props.pillBtns?.className].filter(Boolean).join(" ")}>
                {props.pillBtns?.children !== undefined ? props.pillBtns.children : (<>
                  <modals.PillButton $$scopeClassName="_pc_inst_2ee7a70d_0">
                    Cancel
                  </modals.PillButton>
                  <modals.PillButton $$scopeClassName="_pc_inst_2ee7a70d_1" tone="primary">
                    Apply
                  </modals.PillButton>
                </>)}
              </_pillBtnsTag>
            </>)}
          </_actionBarTag>
        </modals.ModalCard>
      </>)}
    </_wrapTag>
  );
});

export type ModalDialogCanvasProps = BaseModalDialogCanvasProps;
export const ModalDialogCanvas = React.memo(_ModalDialogCanvas);

export type BaseChatRoomCanvasProps = {
  card?: { as?: React.ElementType; className?: string; [dataAttr: `data-${string}`]: string | number | boolean | undefined } & React.HTMLAttributes<HTMLElement>;
  composerRow?: { as?: React.ElementType; className?: string; [dataAttr: `data-${string}`]: string | number | boolean | undefined } & React.HTMLAttributes<HTMLElement>;
  draftInput?: { as?: React.ElementType; className?: string; [dataAttr: `data-${string}`]: string | number | boolean | undefined } & React.HTMLAttributes<HTMLElement>;
  heading?: { as?: React.ElementType; className?: string; [dataAttr: `data-${string}`]: string | number | boolean | undefined } & React.HTMLAttributes<HTMLElement>;
  hint?: { as?: React.ElementType; className?: string; [dataAttr: `data-${string}`]: string | number | boolean | undefined } & React.HTMLAttributes<HTMLElement>;
  legend?: { as?: React.ElementType; className?: string; [dataAttr: `data-${string}`]: string | number | boolean | undefined } & React.HTMLAttributes<HTMLElement>;
  markers?: { as?: React.ElementType; className?: string; [dataAttr: `data-${string}`]: string | number | boolean | undefined } & React.HTMLAttributes<HTMLElement>;
  pinRow?: { as?: React.ElementType; className?: string; [dataAttr: `data-${string}`]: string | number | boolean | undefined } & React.HTMLAttributes<HTMLElement>;
  quickRow?: { as?: React.ElementType; className?: string; [dataAttr: `data-${string}`]: string | number | boolean | undefined } & React.HTMLAttributes<HTMLElement>;
  threadBody?: { as?: React.ElementType; className?: string; [dataAttr: `data-${string}`]: string | number | boolean | undefined } & React.HTMLAttributes<HTMLElement>;
  threadStack?: { as?: React.ElementType; className?: string; [dataAttr: `data-${string}`]: string | number | boolean | undefined } & React.HTMLAttributes<HTMLElement>;
  topRow?: { as?: React.ElementType; className?: string; [dataAttr: `data-${string}`]: string | number | boolean | undefined } & React.HTMLAttributes<HTMLElement>;
  userNote?: { as?: React.ElementType; className?: string; [dataAttr: `data-${string}`]: string | number | boolean | undefined } & React.HTMLAttributes<HTMLElement>;
  className?: string;
  style?: React.CSSProperties;
  $$scopeClassName?: string;
  children?: React.ReactNode;
};

const _ChatRoomCanvas = React.forwardRef<HTMLElement, BaseChatRoomCanvasProps>(function _ChatRoomCanvas(props, ref) {
  const _cardTag = (props.card?.as ?? "div") as React.ElementType;
  const _composerRowTag = (props.composerRow?.as ?? "div") as React.ElementType;
  const _draftInputTag = (props.draftInput?.as ?? "div") as React.ElementType;
  const _headingTag = (props.heading?.as ?? "span") as React.ElementType;
  const _hintTag = (props.hint?.as ?? "span") as React.ElementType;
  const _legendTag = (props.legend?.as ?? "span") as React.ElementType;
  const _markersTag = (props.markers?.as ?? "div") as React.ElementType;
  const _pinRowTag = (props.pinRow?.as ?? "div") as React.ElementType;
  const _quickRowTag = (props.quickRow?.as ?? "div") as React.ElementType;
  const _threadBodyTag = (props.threadBody?.as ?? "div") as React.ElementType;
  const _threadStackTag = (props.threadStack?.as ?? "div") as React.ElementType;
  const _topRowTag = (props.topRow?.as ?? "div") as React.ElementType;
  const _userNoteTag = (props.userNote?.as ?? "div") as React.ElementType;
  const rootClasses = ["_pc_ChatRoomCanvas_div_1fc9a9a1_0", props.$$scopeClassName, props.className, props.card?.className].filter(Boolean).join(" ");
  return (
    <_cardTag ref={ref as React.Ref<never>} {..._omit(props.card as Record<string, unknown> | undefined, ["as", "className", "style", "children"])} className={rootClasses} style={{ ...props.card?.style, ...props.style }}>
      {props.card?.children !== undefined ? props.card.children : (<>
        <_topRowTag {..._omit(props.topRow as Record<string, unknown> | undefined, ["as", "className", "children"])} className={["_pc_ChatRoomCanvas_div_3ccfbd35_0", props.topRow?.className].filter(Boolean).join(" ")}>
          {props.topRow?.children !== undefined ? props.topRow.children : (<>
            <_headingTag {..._omit(props.heading as Record<string, unknown> | undefined, ["as", "className", "children"])} className={["_pc_ChatRoomCanvas_span_322920ae_0", props.heading?.className].filter(Boolean).join(" ")}>
              {props.heading?.children !== undefined ? props.heading.children : (<>
                Room Threads &amp; Pins · IBM Carbon Spacing
              </>)}
            </_headingTag>
            <ui.BadgePill $$scopeClassName="_pc_inst_0b614087_0" tone="active">
              LiveView
            </ui.BadgePill>
          </>)}
        </_topRowTag>
        <room.RoomThreadBar $$scopeClassName="_pc_inst_f155f301_0" actions={<><room.RoomActionBtn $$scopeClassName="_pc_inst_3be5615b_0" accent={true}>
  Resolve
</room.RoomActionBtn>
</>} status={<>Claimed by mcp:antigravity
</>} />
        <_threadBodyTag {..._omit(props.threadBody as Record<string, unknown> | undefined, ["as", "className", "children"])} className={["_pc_ChatRoomCanvas_div_0ae6a4b8_0", props.threadBody?.className].filter(Boolean).join(" ")}>
          {props.threadBody?.children !== undefined ? props.threadBody.children : (<>
            <room.ChatUserBubble $$scopeClassName="_pc_inst_3464c12f_0" meta={<><ui.BadgePill $$scopeClassName="_pc_inst_d3036cb8_0">
  Pin #1 · HomeGallery
</ui.BadgePill>
</>}>
              Make the gallery cards pop a bit more when hovered.
            </room.ChatUserBubble>
            <room.ChatAgentBubble $$scopeClassName="_pc_inst_259f69cd_0" replies={<><_quickRowTag {..._omit(props.quickRow as Record<string, unknown> | undefined, ["as", "className", "children"])} className={["_pc_ChatRoomCanvas_div_28bedf48_0", props.quickRow?.className].filter(Boolean).join(" ")}>
  {props.quickRow?.children !== undefined ? props.quickRow.children : (<>
    <room.QuickReplyChip $$scopeClassName="_pc_inst_0dd5d100_0">
      Resolve pin
    </room.QuickReplyChip>
    <room.QuickReplyChip $$scopeClassName="_pc_inst_0dd5d100_1">
      Stage 2 variants
    </room.QuickReplyChip>
  </>)}
</_quickRowTag>
</>} steps={<><ui.BadgePill $$scopeClassName="_pc_inst_0fb32f95_0" tone="component">
  Antigravity · dotwork_pc_mutate
</ui.BadgePill>
</>}>
              Applied IBM Carbon spacing tokens (space03–space06), widened the chat bubbles for comfortable reading, and opened up the footer rhythm.
            </room.ChatAgentBubble>
          </>)}
        </_threadBodyTag>
        <_pinRowTag {..._omit(props.pinRow as Record<string, unknown> | undefined, ["as", "className", "children"])} className={["_pc_ChatRoomCanvas_div_61a9afd9_0", props.pinRow?.className].filter(Boolean).join(" ")}>
          {props.pinRow?.children !== undefined ? props.pinRow.children : (<>
            <_markersTag {..._omit(props.markers as Record<string, unknown> | undefined, ["as", "className", "children"])} className={["_pc_ChatRoomCanvas_div_7585e40c_0", props.markers?.className].filter(Boolean).join(" ")}>
              {props.markers?.children !== undefined ? props.markers.children : (<>
                <room.CanvasPinMarker $$scopeClassName="_pc_inst_a675925a_0">
                  1
                </room.CanvasPinMarker>
                <room.CanvasPinMarker $$scopeClassName="_pc_inst_a675925a_1" claimed={true}>
                  2
                </room.CanvasPinMarker>
                <room.CanvasPinMarker $$scopeClassName="_pc_inst_a675925a_2" active={true}>
                  3
                </room.CanvasPinMarker>
                <room.CanvasPinMarker $$scopeClassName="_pc_inst_a675925a_3" orphaned={true}>
                  4
                </room.CanvasPinMarker>
              </>)}
            </_markersTag>
            <_legendTag {..._omit(props.legend as Record<string, unknown> | undefined, ["as", "className", "children"])} className={["_pc_ChatRoomCanvas_span_ff37f543_0", props.legend?.className].filter(Boolean).join(" ")}>
              {props.legend?.children !== undefined ? props.legend.children : (<>
                Open · Claimed · Active · Orphaned
              </>)}
            </_legendTag>
          </>)}
        </_pinRowTag>
        <_composerRowTag {..._omit(props.composerRow as Record<string, unknown> | undefined, ["as", "className", "children"])} className={["_pc_ChatRoomCanvas_div_aaa380c2_0", props.composerRow?.className].filter(Boolean).join(" ")}>
          {props.composerRow?.children !== undefined ? props.composerRow.children : (<>
            <room.CanvasPinComposer $$scopeClassName="_pc_inst_f8944679_0" body={<><_draftInputTag {..._omit(props.draftInput as Record<string, unknown> | undefined, ["as", "className", "children"])} className={["_pc_ChatRoomCanvas_div_83851981_0", props.draftInput?.className].filter(Boolean).join(" ")}>
  {props.draftInput?.children !== undefined ? props.draftInput.children : (<>
    Make this bubble point to the target|
  </>)}
</_draftInputTag>
</>} footer={<><_hintTag {..._omit(props.hint as Record<string, unknown> | undefined, ["as", "className", "children"])} className={["_pc_ChatRoomCanvas_span_e1a3f7d4_0", props.hint?.className].filter(Boolean).join(" ")}>
  {props.hint?.children !== undefined ? props.hint.children : (<>
    Auto-focused · Enter to pin
  </>)}
</_hintTag>
<modals.PillButton $$scopeClassName="_pc_inst_c42d1efb_0" tone="primary">
  Pin
</modals.PillButton>
</>} header={<>Pin on StageChromeCanvas · focused
</>} />
            <room.CanvasPinComposer $$scopeClassName="_pc_inst_f8944679_1" responded={true} body={<><_threadStackTag {..._omit(props.threadStack as Record<string, unknown> | undefined, ["as", "className", "children"])} className={["_pc_ChatRoomCanvas_div_7280d35d_0", props.threadStack?.className].filter(Boolean).join(" ")}>
  {props.threadStack?.children !== undefined ? props.threadStack.children : (<>
    <_userNoteTag {..._omit(props.userNote as Record<string, unknown> | undefined, ["as", "className", "children"])} className={["_pc_ChatRoomCanvas_div_30d3b4f5_0", props.userNote?.className].filter(Boolean).join(" ")}>
      {props.userNote?.children !== undefined ? props.userNote.children : (<>
        More spacing here and show an agent reply.
      </>)}
    </_userNoteTag>
    <room.CanvasPinReply $$scopeClassName="_pc_inst_32c59564_0" author={<>Antigravity
</>} status={<>Applied live
</>}>
      Opened spacing to `theme.space06` and added the pointer tail pointing right at your target.
    </room.CanvasPinReply>
  </>)}
</_threadStackTag>
</>} footer={<><room.RoomActionBtn $$scopeClassName="_pc_inst_9e837469_0">
  Reply
</room.RoomActionBtn>
<room.RoomActionBtn $$scopeClassName="_pc_inst_9e837469_1" accent={true}>
  Resolve
</room.RoomActionBtn>
</>} header={<>Pin #2 · Agent responded
</>} />
            <room.QueuedMessageTray $$scopeClassName="_pc_inst_1fa968dc_0" heading={<>Queued (2) · auto-coalesces on finish
</>}>
              <room.QueuedMessageCard $$scopeClassName="_pc_inst_ead67ec8_0" actions={<><room.RoomActionBtn $$scopeClassName="_pc_inst_fe1e84ae_0" accent={true}>
  Send now
</room.RoomActionBtn>
<room.RoomActionBtn $$scopeClassName="_pc_inst_fe1e84ae_1">
  Edit
</room.RoomActionBtn>
</>}>
                Also warm up the border contrast slightly.
              </room.QueuedMessageCard>
            </room.QueuedMessageTray>
          </>)}
        </_composerRowTag>
      </>)}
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
  const rootClasses = ["_pc_InspectorBoardCanvas_div_deda0093_0", props.$$scopeClassName, props.className, props.card?.className].filter(Boolean).join(" ");
  return (
    <_cardTag ref={ref as React.Ref<never>} {..._omit(props.card as Record<string, unknown> | undefined, ["as", "className", "style", "children"])} className={rootClasses} style={{ ...props.card?.style, ...props.style }}>
      {props.card?.children !== undefined ? props.card.children : (<>
        <_topRowTag {..._omit(props.topRow as Record<string, unknown> | undefined, ["as", "className", "children"])} className={["_pc_InspectorBoardCanvas_div_d6e44214_0", props.topRow?.className].filter(Boolean).join(" ")}>
          {props.topRow?.children !== undefined ? props.topRow.children : (<>
            <_headingTag {..._omit(props.heading as Record<string, unknown> | undefined, ["as", "className", "children"])} className={["_pc_InspectorBoardCanvas_span_51e19084_0", props.heading?.className].filter(Boolean).join(" ")}>
              {props.heading?.children !== undefined ? props.heading.children : (<>
                Inspector Dials, Board Nodes &amp; Live Activity
              </>)}
            </_headingTag>
            <ui.BadgePill $$scopeClassName="_pc_inst_6356c7e5_0" tone="component">
              IBM 2× Grid
            </ui.BadgePill>
          </>)}
        </_topRowTag>
        <_twoColTag {..._omit(props.twoCol as Record<string, unknown> | undefined, ["as", "className", "children"])} className={["_pc_InspectorBoardCanvas_div_1f7e17f1_0", props.twoCol?.className].filter(Boolean).join(" ")}>
          {props.twoCol?.children !== undefined ? props.twoCol.children : (<>
            <_dialsColTag {..._omit(props.dialsCol as Record<string, unknown> | undefined, ["as", "className", "children"])} className={["_pc_InspectorBoardCanvas_div_eee3da44_0", props.dialsCol?.className].filter(Boolean).join(" ")}>
              {props.dialsCol?.children !== undefined ? props.dialsCol.children : (<>
                <insp.InspectorControlRow $$scopeClassName="_pc_inst_d25693fe_0" overridden={true} control={<><insp.InspectorSliderBar $$scopeClassName="_pc_inst_4a0ba5b7_0" />
</>} label={<>Spring Damping
</>} value={<>0.64
</>} />
                <insp.InspectorControlRow $$scopeClassName="_pc_inst_d25693fe_1" tokenized={true} control={<><_swatchRowTag {..._omit(props.swatchRow as Record<string, unknown> | undefined, ["as", "className", "children"])} className={["_pc_InspectorBoardCanvas_div_d6b6aaa9_0", props.swatchRow?.className].filter(Boolean).join(" ")}>
  {props.swatchRow?.children !== undefined ? props.swatchRow.children : (<>
    <insp.InspectorSwatchChip $$scopeClassName="_pc_inst_98a4c4b4_0" active={true}>
      space05 · 16px
    </insp.InspectorSwatchChip>
    <insp.InspectorSwatchChip $$scopeClassName="_pc_inst_98a4c4b4_1">
      space06 · 24px
    </insp.InspectorSwatchChip>
  </>)}
</_swatchRowTag>
</>} label={<>Card Padding
</>} value={<>theme.space06
</>} />
              </>)}
            </_dialsColTag>
            <_boardColTag {..._omit(props.boardCol as Record<string, unknown> | undefined, ["as", "className", "children"])} className={["_pc_InspectorBoardCanvas_div_5029cfb5_0", props.boardCol?.className].filter(Boolean).join(" ")}>
              {props.boardCol?.children !== undefined ? props.boardCol.children : (<>
                <insp.BoardNodeCard $$scopeClassName="_pc_inst_73bf69d3_0" active={true} badge={<><ui.BadgePill $$scopeClassName="_pc_inst_c8626c51_0" tone="active">
  5.2 ms
</ui.BadgePill>
</>} footer={<>HTML Shadow DOM · pc-react
</>} subtitle={<>11 .pc files · 8 artboards · 0 diagnostics
</>} title={<>Dotwork Studio UI
</>} />
                <insp.BoardNodeCard $$scopeClassName="_pc_inst_73bf69d3_1" badge={<><ui.BadgePill $$scopeClassName="_pc_inst_f4e7deb6_0">
  WGSL
</ui.BadgePill>
</>} footer={<>60 fps · Swift 6 FFI ready
</>} subtitle={<>Write-once WebGPU / Metal shader
</>} title={<>Currents · Shader Skin
</>} />
              </>)}
            </_boardColTag>
          </>)}
        </_twoColTag>
        <_activityListTag {..._omit(props.activityList as Record<string, unknown> | undefined, ["as", "className", "children"])} className={["_pc_InspectorBoardCanvas_div_641906a8_0", props.activityList?.className].filter(Boolean).join(" ")}>
          {props.activityList?.children !== undefined ? props.activityList.children : (<>
            <insp.ActivityRow $$scopeClassName="_pc_inst_9c861f77_0" agent={true} actor={<><ui.BadgePill $$scopeClassName="_pc_inst_24498adb_0" tone="active">
  AG
</ui.BadgePill>
</>} time={<>just now
</>}>
              Upgraded all 8 artboards to IBM Carbon spacing (0 lints)
            </insp.ActivityRow>
            <insp.ActivityRow $$scopeClassName="_pc_inst_9c861f77_1" actor={<><ui.BadgePill $$scopeClassName="_pc_inst_7daeb5f0_0">
  You
</ui.BadgePill>
</>} time={<>2m ago
</>}>
              Resolved 3 live canvas comment pins on ChatRoomCanvas
            </insp.ActivityRow>
          </>)}
        </_activityListTag>
      </>)}
    </_cardTag>
  );
});

export type InspectorBoardCanvasProps = BaseInspectorBoardCanvasProps;
export const InspectorBoardCanvas = React.memo(_InspectorBoardCanvas);

export type BaseDesktopChromeCanvasProps = {
  actionRow?: { as?: React.ElementType; className?: string; [dataAttr: `data-${string}`]: string | number | boolean | undefined } & React.HTMLAttributes<HTMLElement>;
  card?: { as?: React.ElementType; className?: string; [dataAttr: `data-${string}`]: string | number | boolean | undefined } & React.HTMLAttributes<HTMLElement>;
  chromeControlsRow?: { as?: React.ElementType; className?: string; [dataAttr: `data-${string}`]: string | number | boolean | undefined } & React.HTMLAttributes<HTMLElement>;
  exportChips?: { as?: React.ElementType; className?: string; [dataAttr: `data-${string}`]: string | number | boolean | undefined } & React.HTMLAttributes<HTMLElement>;
  heading?: { as?: React.ElementType; className?: string; [dataAttr: `data-${string}`]: string | number | boolean | undefined } & React.HTMLAttributes<HTMLElement>;
  tabBarShell?: { as?: React.ElementType; className?: string; [dataAttr: `data-${string}`]: string | number | boolean | undefined } & React.HTMLAttributes<HTMLElement>;
  topRow?: { as?: React.ElementType; className?: string; [dataAttr: `data-${string}`]: string | number | boolean | undefined } & React.HTMLAttributes<HTMLElement>;
  className?: string;
  style?: React.CSSProperties;
  $$scopeClassName?: string;
  children?: React.ReactNode;
};

const _DesktopChromeCanvas = React.forwardRef<HTMLElement, BaseDesktopChromeCanvasProps>(function _DesktopChromeCanvas(props, ref) {
  const _actionRowTag = (props.actionRow?.as ?? "div") as React.ElementType;
  const _cardTag = (props.card?.as ?? "div") as React.ElementType;
  const _chromeControlsRowTag = (props.chromeControlsRow?.as ?? "div") as React.ElementType;
  const _exportChipsTag = (props.exportChips?.as ?? "div") as React.ElementType;
  const _headingTag = (props.heading?.as ?? "span") as React.ElementType;
  const _tabBarShellTag = (props.tabBarShell?.as ?? "div") as React.ElementType;
  const _topRowTag = (props.topRow?.as ?? "div") as React.ElementType;
  const rootClasses = ["_pc_DesktopChromeCanvas_div_a0f0c168_0", props.$$scopeClassName, props.className, props.card?.className].filter(Boolean).join(" ");
  return (
    <_cardTag ref={ref as React.Ref<never>} {..._omit(props.card as Record<string, unknown> | undefined, ["as", "className", "style", "children"])} className={rootClasses} style={{ ...props.card?.style, ...props.style }}>
      {props.card?.children !== undefined ? props.card.children : (<>
        <_topRowTag {..._omit(props.topRow as Record<string, unknown> | undefined, ["as", "className", "children"])} className={["_pc_DesktopChromeCanvas_div_51e89ed4_0", props.topRow?.className].filter(Boolean).join(" ")}>
          {props.topRow?.children !== undefined ? props.topRow.children : (<>
            <_headingTag {..._omit(props.heading as Record<string, unknown> | undefined, ["as", "className", "children"])} className={["_pc_DesktopChromeCanvas_span_8e9301b1_0", props.heading?.className].filter(Boolean).join(" ")}>
              {props.heading?.children !== undefined ? props.heading.children : (<>
                Desktop Window Chrome · Tabs &amp; Mode Bar
              </>)}
            </_headingTag>
            <ui.BadgePill $$scopeClassName="_pc_inst_dfb27b84_0" tone="active">
              desktop-chrome.pc
            </ui.BadgePill>
          </>)}
        </_topRowTag>
        <_tabBarShellTag {..._omit(props.tabBarShell as Record<string, unknown> | undefined, ["as", "className", "children"])} className={["_pc_DesktopChromeCanvas_div_2a16a7b9_0", props.tabBarShell?.className].filter(Boolean).join(" ")}>
          {props.tabBarShell?.children !== undefined ? props.tabBarShell.children : (<>
            <desktop.DesktopTabBar $$scopeClassName="_pc_inst_717518e0_0">
              <desktop.DesktopTab $$scopeClassName="_pc_inst_3bbf9da5_0" active={true}>
                studio-ui.dotproj
              </desktop.DesktopTab>
              <desktop.DesktopTab $$scopeClassName="_pc_inst_3bbf9da5_1" dirty={true}>
                Landing Hero ·
              </desktop.DesktopTab>
              <desktop.DesktopTab $$scopeClassName="_pc_inst_3bbf9da5_2">
                Currents Skin
              </desktop.DesktopTab>
            </desktop.DesktopTabBar>
          </>)}
        </_tabBarShellTag>
        <_chromeControlsRowTag {..._omit(props.chromeControlsRow as Record<string, unknown> | undefined, ["as", "className", "children"])} className={["_pc_DesktopChromeCanvas_div_b8e6787f_0", props.chromeControlsRow?.className].filter(Boolean).join(" ")}>
          {props.chromeControlsRow?.children !== undefined ? props.chromeControlsRow.children : (<>
            <chrome.StageModeSegmented $$scopeClassName="_pc_inst_f50bd295_0">
              <chrome.StageModeBtn $$scopeClassName="_pc_inst_a0f56246_0" active={true}>
                Design
              </chrome.StageModeBtn>
              <chrome.StageModeBtn $$scopeClassName="_pc_inst_a0f56246_1">
                Preview
              </chrome.StageModeBtn>
            </chrome.StageModeSegmented>
            <_actionRowTag {..._omit(props.actionRow as Record<string, unknown> | undefined, ["as", "className", "children"])} className={["_pc_DesktopChromeCanvas_div_bf262ea8_0", props.actionRow?.className].filter(Boolean).join(" ")}>
              {props.actionRow?.children !== undefined ? props.actionRow.children : (<>
                <desktop.DesktopActionBtn $$scopeClassName="_pc_inst_96a5e730_0">
                  File → Export… ⇧⌘E
                </desktop.DesktopActionBtn>
              </>)}
            </_actionRowTag>
          </>)}
        </_chromeControlsRowTag>
        <desktop.ExportPopoverCard $$scopeClassName="_pc_inst_0da3fa90_0">
          <_exportChipsTag {..._omit(props.exportChips as Record<string, unknown> | undefined, ["as", "className", "children"])} className={["_pc_DesktopChromeCanvas_div_700d2f52_0", props.exportChips?.className].filter(Boolean).join(" ")}>
            {props.exportChips?.children !== undefined ? props.exportChips.children : (<>
              <desktop.ExportFormatChip $$scopeClassName="_pc_inst_29b9b074_0" active={true}>
                .dotwork
              </desktop.ExportFormatChip>
              <desktop.ExportFormatChip $$scopeClassName="_pc_inst_29b9b074_1">
                Portable HTML
              </desktop.ExportFormatChip>
              <desktop.ExportFormatChip $$scopeClassName="_pc_inst_29b9b074_2">
                MOV / MP4
              </desktop.ExportFormatChip>
              <desktop.ExportFormatChip $$scopeClassName="_pc_inst_29b9b074_3">
                PNG / SVG
              </desktop.ExportFormatChip>
            </>)}
          </_exportChipsTag>
        </desktop.ExportPopoverCard>
      </>)}
    </_cardTag>
  );
});

export type DesktopChromeCanvasProps = BaseDesktopChromeCanvasProps;
export const DesktopChromeCanvas = React.memo(_DesktopChromeCanvas);

export type BaseInspectorLegoKitShowcaseProps = {
  wrap?: { as?: React.ElementType; className?: string; [dataAttr: `data-${string}`]: string | number | boolean | undefined } & React.HTMLAttributes<HTMLElement>;
  className?: string;
  style?: React.CSSProperties;
  $$scopeClassName?: string;
  children?: React.ReactNode;
};

const _InspectorLegoKitShowcase = React.forwardRef<HTMLElement, BaseInspectorLegoKitShowcaseProps>(function _InspectorLegoKitShowcase(props, ref) {
  const _wrapTag = (props.wrap?.as ?? "div") as React.ElementType;
  const rootClasses = ["_pc_InspectorLegoKitShowcase_div_316eaf33_0", props.$$scopeClassName, props.className, props.wrap?.className].filter(Boolean).join(" ");
  return (
    <_wrapTag ref={ref as React.Ref<never>} {..._omit(props.wrap as Record<string, unknown> | undefined, ["as", "className", "style", "children"])} className={rootClasses} style={{ ...props.wrap?.style, ...props.style }}>
      {props.wrap?.children !== undefined ? props.wrap.children : (<>
        <inspPanes.InspectorLegoKitCanvas $$scopeClassName="_pc_inst_c3f8ba94_0" />
      </>)}
    </_wrapTag>
  );
});

export type InspectorLegoKitShowcaseProps = BaseInspectorLegoKitShowcaseProps;
export const InspectorLegoKitShowcase = React.memo(_InspectorLegoKitShowcase);

export type BaseBrushworkPropertiesShowcaseProps = {
  wrap?: { as?: React.ElementType; className?: string; [dataAttr: `data-${string}`]: string | number | boolean | undefined } & React.HTMLAttributes<HTMLElement>;
  className?: string;
  style?: React.CSSProperties;
  $$scopeClassName?: string;
  children?: React.ReactNode;
};

const _BrushworkPropertiesShowcase = React.forwardRef<HTMLElement, BaseBrushworkPropertiesShowcaseProps>(function _BrushworkPropertiesShowcase(props, ref) {
  const _wrapTag = (props.wrap?.as ?? "div") as React.ElementType;
  const rootClasses = ["_pc_BrushworkPropertiesShowcase_div_517b7679_0", props.$$scopeClassName, props.className, props.wrap?.className].filter(Boolean).join(" ");
  return (
    <_wrapTag ref={ref as React.Ref<never>} {..._omit(props.wrap as Record<string, unknown> | undefined, ["as", "className", "style", "children"])} className={rootClasses} style={{ ...props.wrap?.style, ...props.style }}>
      {props.wrap?.children !== undefined ? props.wrap.children : (<>
        <inspPanes.BrushworkPropertiesCanvas $$scopeClassName="_pc_inst_f3fdd394_0" />
      </>)}
    </_wrapTag>
  );
});

export type BrushworkPropertiesShowcaseProps = BaseBrushworkPropertiesShowcaseProps;
export const BrushworkPropertiesShowcase = React.memo(_BrushworkPropertiesShowcase);

export type BaseRenderModulePropertiesShowcaseProps = {
  wrap?: { as?: React.ElementType; className?: string; [dataAttr: `data-${string}`]: string | number | boolean | undefined } & React.HTMLAttributes<HTMLElement>;
  className?: string;
  style?: React.CSSProperties;
  $$scopeClassName?: string;
  children?: React.ReactNode;
};

const _RenderModulePropertiesShowcase = React.forwardRef<HTMLElement, BaseRenderModulePropertiesShowcaseProps>(function _RenderModulePropertiesShowcase(props, ref) {
  const _wrapTag = (props.wrap?.as ?? "div") as React.ElementType;
  const rootClasses = ["_pc_RenderModulePropertiesShowcase_div_7b6e5866_0", props.$$scopeClassName, props.className, props.wrap?.className].filter(Boolean).join(" ");
  return (
    <_wrapTag ref={ref as React.Ref<never>} {..._omit(props.wrap as Record<string, unknown> | undefined, ["as", "className", "style", "children"])} className={rootClasses} style={{ ...props.wrap?.style, ...props.style }}>
      {props.wrap?.children !== undefined ? props.wrap.children : (<>
        <inspPanes.RenderModulePropertiesCanvas $$scopeClassName="_pc_inst_33d5cc3b_0" />
      </>)}
    </_wrapTag>
  );
});

export type RenderModulePropertiesShowcaseProps = BaseRenderModulePropertiesShowcaseProps;
export const RenderModulePropertiesShowcase = React.memo(_RenderModulePropertiesShowcase);

export type BaseHtmlPropertiesShowcaseProps = {
  wrap?: { as?: React.ElementType; className?: string; [dataAttr: `data-${string}`]: string | number | boolean | undefined } & React.HTMLAttributes<HTMLElement>;
  className?: string;
  style?: React.CSSProperties;
  $$scopeClassName?: string;
  children?: React.ReactNode;
};

const _HtmlPropertiesShowcase = React.forwardRef<HTMLElement, BaseHtmlPropertiesShowcaseProps>(function _HtmlPropertiesShowcase(props, ref) {
  const _wrapTag = (props.wrap?.as ?? "div") as React.ElementType;
  const rootClasses = ["_pc_HtmlPropertiesShowcase_div_41539357_0", props.$$scopeClassName, props.className, props.wrap?.className].filter(Boolean).join(" ");
  return (
    <_wrapTag ref={ref as React.Ref<never>} {..._omit(props.wrap as Record<string, unknown> | undefined, ["as", "className", "style", "children"])} className={rootClasses} style={{ ...props.wrap?.style, ...props.style }}>
      {props.wrap?.children !== undefined ? props.wrap.children : (<>
        <inspPanes.HtmlPropertiesCanvas $$scopeClassName="_pc_inst_edcdeb4f_0" />
      </>)}
    </_wrapTag>
  );
});

export type HtmlPropertiesShowcaseProps = BaseHtmlPropertiesShowcaseProps;
export const HtmlPropertiesShowcase = React.memo(_HtmlPropertiesShowcase);

