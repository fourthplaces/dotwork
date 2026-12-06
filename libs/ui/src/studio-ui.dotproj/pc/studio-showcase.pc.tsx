import React from "react";
import "./studio-showcase.pc.css";
import * as ui from "./primitives.pc.tsx";
import * as sidebar from "./left-sidebar.pc.tsx";
import * as preview from "./preview-hud.pc.tsx";

function _omit<T extends Record<string, unknown>>(obj: T | undefined, keys: readonly string[]): Record<string, unknown> {
if (!obj) return {};
const next: Record<string, unknown> = {};
for (const key of Object.keys(obj)) {
if (!keys.includes(key)) next[key] = obj[key];
}
return next;
}

export type BaseStudioShowcaseProps = {
  contextMenuSection?: { as?: React.ElementType; className?: string; [dataAttr: `data-${string}`]: string | number | boolean | undefined } & React.HTMLAttributes<HTMLElement>;
  grid?: { as?: React.ElementType; className?: string; [dataAttr: `data-${string}`]: string | number | boolean | undefined } & React.HTMLAttributes<HTMLElement>;
  header?: { as?: React.ElementType; className?: string; [dataAttr: `data-${string}`]: string | number | boolean | undefined } & React.HTMLAttributes<HTMLElement>;
  hudInlineWrap?: { as?: React.ElementType; className?: string; [dataAttr: `data-${string}`]: string | number | boolean | undefined } & React.HTMLAttributes<HTMLElement>;
  leftPanelCard?: { as?: React.ElementType; className?: string; [dataAttr: `data-${string}`]: string | number | boolean | undefined } & React.HTMLAttributes<HTMLElement>;
  previewLabel?: { as?: React.ElementType; className?: string; [dataAttr: `data-${string}`]: string | number | boolean | undefined } & React.HTMLAttributes<HTMLElement>;
  previewSection?: { as?: React.ElementType; className?: string; [dataAttr: `data-${string}`]: string | number | boolean | undefined } & React.HTMLAttributes<HTMLElement>;
  rightColumn?: { as?: React.ElementType; className?: string; [dataAttr: `data-${string}`]: string | number | boolean | undefined } & React.HTMLAttributes<HTMLElement>;
  stage?: { as?: React.ElementType; className?: string; [dataAttr: `data-${string}`]: string | number | boolean | undefined } & React.HTMLAttributes<HTMLElement>;
  swatchRow?: { as?: React.ElementType; className?: string; [dataAttr: `data-${string}`]: string | number | boolean | undefined } & React.HTMLAttributes<HTMLElement>;
  title?: { as?: React.ElementType; className?: string; [dataAttr: `data-${string}`]: string | number | boolean | undefined } & React.HTMLAttributes<HTMLElement>;
  tokensLabel?: { as?: React.ElementType; className?: string; [dataAttr: `data-${string}`]: string | number | boolean | undefined } & React.HTMLAttributes<HTMLElement>;
  tokensSection?: { as?: React.ElementType; className?: string; [dataAttr: `data-${string}`]: string | number | boolean | undefined } & React.HTMLAttributes<HTMLElement>;
  treeBody?: { as?: React.ElementType; className?: string; [dataAttr: `data-${string}`]: string | number | boolean | undefined } & React.HTMLAttributes<HTMLElement>;
  className?: string;
  style?: React.CSSProperties;
  $$scopeClassName?: string;
  children?: React.ReactNode;
};

const _StudioShowcase = React.forwardRef<HTMLElement, BaseStudioShowcaseProps>(function _StudioShowcase(props, ref) {
  const _contextMenuSectionTag = (props.contextMenuSection?.as ?? "div") as React.ElementType;
  const _gridTag = (props.grid?.as ?? "div") as React.ElementType;
  const _headerTag = (props.header?.as ?? "div") as React.ElementType;
  const _hudInlineWrapTag = (props.hudInlineWrap?.as ?? "div") as React.ElementType;
  const _leftPanelCardTag = (props.leftPanelCard?.as ?? "div") as React.ElementType;
  const _previewLabelTag = (props.previewLabel?.as ?? "span") as React.ElementType;
  const _previewSectionTag = (props.previewSection?.as ?? "div") as React.ElementType;
  const _rightColumnTag = (props.rightColumn?.as ?? "div") as React.ElementType;
  const _stageTag = (props.stage?.as ?? "div") as React.ElementType;
  const _swatchRowTag = (props.swatchRow?.as ?? "div") as React.ElementType;
  const _titleTag = (props.title?.as ?? "span") as React.ElementType;
  const _tokensLabelTag = (props.tokensLabel?.as ?? "span") as React.ElementType;
  const _tokensSectionTag = (props.tokensSection?.as ?? "div") as React.ElementType;
  const _treeBodyTag = (props.treeBody?.as ?? "div") as React.ElementType;
  const rootClasses = ["_pc_StudioShowcase_div_4d9bb6c8_176", props.$$scopeClassName, props.className, props.stage?.className].filter(Boolean).join(" ");
  return (
    <_stageTag ref={ref as React.Ref<never>} {..._omit(props.stage as Record<string, unknown> | undefined, ["as", "className", "style"])} className={rootClasses} style={{ ...props.stage?.style, ...props.style }}>
      <_headerTag {..._omit(props.header as Record<string, unknown> | undefined, ["as", "className"])} className={["_pc_StudioShowcase_div_4d9bb6c8_28", props.header?.className].filter(Boolean).join(" ")}>
        <_titleTag {..._omit(props.title as Record<string, unknown> | undefined, ["as", "className"])} className={["_pc_StudioShowcase_span_4d9bb6c8_25", props.title?.className].filter(Boolean).join(" ")}>
          Dotwork Studio UI · 100% Paperclip Self-Hosted
        </_titleTag>
        <ui.BadgePill $$scopeClassName="_pc_inst_4d9bb6c8_27" tone="active">
          Live MCP Streamed
        </ui.BadgePill>
      </_headerTag>
      <_gridTag {..._omit(props.grid as Record<string, unknown> | undefined, ["as", "className"])} className={["_pc_StudioShowcase_div_4d9bb6c8_175", props.grid?.className].filter(Boolean).join(" ")}>
        <_leftPanelCardTag {..._omit(props.leftPanelCard as Record<string, unknown> | undefined, ["as", "className"])} className={["_pc_StudioShowcase_div_4d9bb6c8_83", props.leftPanelCard?.className].filter(Boolean).join(" ")}>
          <sidebar.SidebarTabBar $$scopeClassName="_pc_inst_4d9bb6c8_49" tabs={<><sidebar.SidebarTab $$scopeClassName="_pc_inst_4d9bb6c8_42" active={true}>
  Layers
</sidebar.SidebarTab>
<sidebar.SidebarTab $$scopeClassName="_pc_inst_4d9bb6c8_47" count={<><ui.BadgePill $$scopeClassName="_pc_inst_4d9bb6c8_45">
  33
</ui.BadgePill>
</>}>
  Components
</sidebar.SidebarTab>
</>} />
          <sidebar.ComponentDrillBar $$scopeClassName="_pc_inst_4d9bb6c8_55" action={<><ui.BadgePill $$scopeClassName="_pc_inst_4d9bb6c8_53" tone="slot">
  + Slot
</ui.BadgePill>
</>} title={<>GlowOrb · Component
</>} />
          <_treeBodyTag {..._omit(props.treeBody as Record<string, unknown> | undefined, ["as", "className"])} className={["_pc_StudioShowcase_div_4d9bb6c8_82", props.treeBody?.className].filter(Boolean).join(" ")}>
            <sidebar.LayerRow $$scopeClassName="_pc_inst_4d9bb6c8_65" depth="0" kind="canvas" activeCanvas={true} badge={<><ui.BadgePill $$scopeClassName="_pc_inst_4d9bb6c8_63" tone="active">
  Active
</ui.BadgePill>
</>}>
              Zero · Brilliant Nothing
            </sidebar.LayerRow>
            <sidebar.LayerRow $$scopeClassName="_pc_inst_4d9bb6c8_70" depth="1" kind="instance" selected={true} badge={<><ui.BadgePill $$scopeClassName="_pc_inst_4d9bb6c8_68" tone="slot">
  1 slot
</ui.BadgePill>
</>}>
              stillness_ripples
            </sidebar.LayerRow>
            <sidebar.LayerRow $$scopeClassName="_pc_inst_4d9bb6c8_75" depth="2" kind="insert" emptySlot={true} badge={<><ui.BadgePill $$scopeClassName="_pc_inst_4d9bb6c8_73" tone="slot">
  + Fill
</ui.BadgePill>
</>}>
              children
            </sidebar.LayerRow>
            <sidebar.LayerRow $$scopeClassName="_pc_inst_4d9bb6c8_77" depth="1" drop="inside" kind="instance">
              bindu_core
            </sidebar.LayerRow>
            <sidebar.LayerRow $$scopeClassName="_pc_inst_4d9bb6c8_79" depth="0" kind="canvas">
              Resistance · The Figure-8
            </sidebar.LayerRow>
            <sidebar.LayerRow $$scopeClassName="_pc_inst_4d9bb6c8_81" depth="0" kind="canvas">
              The Door · Neither Holding
            </sidebar.LayerRow>
          </_treeBodyTag>
        </_leftPanelCardTag>
        <_rightColumnTag {..._omit(props.rightColumn as Record<string, unknown> | undefined, ["as", "className"])} className={["_pc_StudioShowcase_div_4d9bb6c8_174", props.rightColumn?.className].filter(Boolean).join(" ")}>
          <_previewSectionTag {..._omit(props.previewSection as Record<string, unknown> | undefined, ["as", "className"])} className={["_pc_StudioShowcase_div_4d9bb6c8_121", props.previewSection?.className].filter(Boolean).join(" ")}>
            <_previewLabelTag {..._omit(props.previewLabel as Record<string, unknown> | undefined, ["as", "className"])} className={["_pc_StudioShowcase_span_4d9bb6c8_103", props.previewLabel?.className].filter(Boolean).join(" ")}>
              Universal Interactive Preview HUD (⌘P)
            </_previewLabelTag>
            <_hudInlineWrapTag {..._omit(props.hudInlineWrap as Record<string, unknown> | undefined, ["as", "className"])} className={["_pc_StudioShowcase_div_4d9bb6c8_120", props.hudInlineWrap?.className].filter(Boolean).join(" ")}>
              <preview.PreviewLaunchBtn $$scopeClassName="_pc_inst_4d9bb6c8_110">
                Preview
              </preview.PreviewLaunchBtn>
              <preview.PreviewCanvasTrigger $$scopeClassName="_pc_inst_4d9bb6c8_116" index={<><ui.BadgePill $$scopeClassName="_pc_inst_4d9bb6c8_112">
  2/6
</ui.BadgePill>
</>} label={<>Resistance · The Figure-8
</>} />
              <preview.PreviewViewportGroup $$scopeClassName="_pc_inst_4d9bb6c8_117" />
              <preview.PreviewExitBtn $$scopeClassName="_pc_inst_4d9bb6c8_119">
                Edit · Esc
              </preview.PreviewExitBtn>
            </_hudInlineWrapTag>
          </_previewSectionTag>
          <_tokensSectionTag {..._omit(props.tokensSection as Record<string, unknown> | undefined, ["as", "className"])} className={["_pc_StudioShowcase_div_4d9bb6c8_149", props.tokensSection?.className].filter(Boolean).join(" ")}>
            <_tokensLabelTag {..._omit(props.tokensLabel as Record<string, unknown> | undefined, ["as", "className"])} className={["_pc_StudioShowcase_span_4d9bb6c8_135", props.tokensLabel?.className].filter(Boolean).join(" ")}>
              Shared Paperclip Tokens (tokens.pc · target any)
            </_tokensLabelTag>
            <_swatchRowTag {..._omit(props.swatchRow as Record<string, unknown> | undefined, ["as", "className"])} className={["_pc_StudioShowcase_div_4d9bb6c8_148", props.swatchRow?.className].filter(Boolean).join(" ")}>
              <ui.BadgePill $$scopeClassName="_pc_inst_4d9bb6c8_141" tone="component">
                componentInk
              </ui.BadgePill>
              <ui.BadgePill $$scopeClassName="_pc_inst_4d9bb6c8_143" tone="slot">
                slotBlue
              </ui.BadgePill>
              <ui.BadgePill $$scopeClassName="_pc_inst_4d9bb6c8_145" tone="active">
                canvasGreen
              </ui.BadgePill>
              <ui.BadgePill $$scopeClassName="_pc_inst_4d9bb6c8_147">
                monochrome Geist
              </ui.BadgePill>
            </_swatchRowTag>
          </_tokensSectionTag>
          <_contextMenuSectionTag {..._omit(props.contextMenuSection as Record<string, unknown> | undefined, ["as", "className"])} className={["_pc_StudioShowcase_div_4d9bb6c8_173", props.contextMenuSection?.className].filter(Boolean).join(" ")}>
            <ui.MenuHeading $$scopeClassName="_pc_inst_4d9bb6c8_160">
              Layer Actions
            </ui.MenuHeading>
            <ui.MenuRow $$scopeClassName="_pc_inst_4d9bb6c8_165" meta={<><ui.BadgePill $$scopeClassName="_pc_inst_4d9bb6c8_163">
  ⌥⌘K
</ui.BadgePill>
</>}>
              Create Component
            </ui.MenuRow>
            <ui.MenuRow $$scopeClassName="_pc_inst_4d9bb6c8_167">
              Convert to Slot
            </ui.MenuRow>
            <ui.MenuRow $$scopeClassName="_pc_inst_4d9bb6c8_169">
              Edit Main Component
            </ui.MenuRow>
            <ui.MenuDivider $$scopeClassName="_pc_inst_4d9bb6c8_170" />
            <ui.MenuRow $$scopeClassName="_pc_inst_4d9bb6c8_172" danger={true}>
              Delete Layer
            </ui.MenuRow>
          </_contextMenuSectionTag>
        </_rightColumnTag>
      </_gridTag>
    </_stageTag>
  );
});

export type StudioShowcaseProps = BaseStudioShowcaseProps;
export const StudioShowcase = React.memo(_StudioShowcase);

