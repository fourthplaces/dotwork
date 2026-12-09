import React from "react";
import "./tokens.pc.css";
import "./studio-workspace.pc.css";
import * as ui from "./primitives.pc.tsx";
import * as sidebar from "./left-sidebar.pc.tsx";
import * as rightPanel from "./right-panel.pc.tsx";
import * as chrome from "./stage-chrome.pc.tsx";
import * as room from "./chat-room.pc.tsx";
import * as insp from "./inspector-board.pc.tsx";
import * as preview from "./preview-hud.pc.tsx";

function _omit<T extends Record<string, unknown>>(obj: T | undefined, keys: readonly string[]): Record<string, unknown> {
if (!obj) return {};
const next: Record<string, unknown> = {};
for (const key of Object.keys(obj)) {
if (!keys.includes(key)) next[key] = obj[key];
}
return next;
}

export type BaseStudioWorkspaceProps = {
  previewMode?: boolean;
  bottomDock?: React.ReactNode;
  leftPanel?: React.ReactNode;
  overlays?: React.ReactNode;
  rightPanel?: React.ReactNode;
  stage?: React.ReactNode;
  topBar?: React.ReactNode;
  bottomChrome?: { as?: React.ElementType; className?: string; [dataAttr: `data-${string}`]: string | number | boolean | undefined } & React.HTMLAttributes<HTMLElement>;
  canvasMock?: { as?: React.ElementType; className?: string; [dataAttr: `data-${string}`]: string | number | boolean | undefined } & React.HTMLAttributes<HTMLElement>;
  centerHud?: { as?: React.ElementType; className?: string; [dataAttr: `data-${string}`]: string | number | boolean | undefined } & React.HTMLAttributes<HTMLElement>;
  hudLayer?: { as?: React.ElementType; className?: string; [dataAttr: `data-${string}`]: string | number | boolean | undefined } & React.HTMLAttributes<HTMLElement>;
  inspectorPreview?: { as?: React.ElementType; className?: string; [dataAttr: `data-${string}`]: string | number | boolean | undefined } & React.HTMLAttributes<HTMLElement>;
  mockHeader?: { as?: React.ElementType; className?: string; [dataAttr: `data-${string}`]: string | number | boolean | undefined } & React.HTMLAttributes<HTMLElement>;
  mockHero?: { as?: React.ElementType; className?: string; [dataAttr: `data-${string}`]: string | number | boolean | undefined } & React.HTMLAttributes<HTMLElement>;
  mockTitle?: { as?: React.ElementType; className?: string; [dataAttr: `data-${string}`]: string | number | boolean | undefined } & React.HTMLAttributes<HTMLElement>;
  root?: { as?: React.ElementType; className?: string; [dataAttr: `data-${string}`]: string | number | boolean | undefined } & React.HTMLAttributes<HTMLElement>;
  stageLayer?: { as?: React.ElementType; className?: string; [dataAttr: `data-${string}`]: string | number | boolean | undefined } & React.HTMLAttributes<HTMLElement>;
  topChrome?: { as?: React.ElementType; className?: string; [dataAttr: `data-${string}`]: string | number | boolean | undefined } & React.HTMLAttributes<HTMLElement>;
  className?: string;
  style?: React.CSSProperties;
  $$scopeClassName?: string;
  children?: React.ReactNode;
};

const _StudioWorkspace = React.forwardRef<HTMLElement, BaseStudioWorkspaceProps>(function _StudioWorkspace(props, ref) {
  const _bottomChromeTag = (props.bottomChrome?.as ?? "div") as React.ElementType;
  const _canvasMockTag = (props.canvasMock?.as ?? "div") as React.ElementType;
  const _centerHudTag = (props.centerHud?.as ?? "div") as React.ElementType;
  const _hudLayerTag = (props.hudLayer?.as ?? "div") as React.ElementType;
  const _inspectorPreviewTag = (props.inspectorPreview?.as ?? "div") as React.ElementType;
  const _mockHeaderTag = (props.mockHeader?.as ?? "div") as React.ElementType;
  const _mockHeroTag = (props.mockHero?.as ?? "div") as React.ElementType;
  const _mockTitleTag = (props.mockTitle?.as ?? "span") as React.ElementType;
  const _rootTag = (props.root?.as ?? "div") as React.ElementType;
  const _stageLayerTag = (props.stageLayer?.as ?? "div") as React.ElementType;
  const _topChromeTag = (props.topChrome?.as ?? "div") as React.ElementType;
  const rootClasses = ["_pc_StudioWorkspace_div_1c528d1d_0", props.previewMode ? "v-previewMode" : "", props.$$scopeClassName, props.className, props.root?.className].filter(Boolean).join(" ");
  return (
    <_rootTag ref={ref as React.Ref<never>} {..._omit(props.root as Record<string, unknown> | undefined, ["as", "className", "style", "children"])} className={rootClasses} style={{ ...props.root?.style, ...props.style }}>
      {props.root?.children !== undefined ? props.root.children : (<>
        <_stageLayerTag {..._omit(props.stageLayer as Record<string, unknown> | undefined, ["as", "className", "children"])} className={["_pc_StudioWorkspace_div_b9ec7734_0", props.stageLayer?.className].filter(Boolean).join(" ")}>
          {props.stageLayer?.children !== undefined ? props.stageLayer.children : (<>
            {props.stage}
          </>)}
        </_stageLayerTag>
        <_hudLayerTag {..._omit(props.hudLayer as Record<string, unknown> | undefined, ["as", "className", "children"])} className={["_pc_StudioWorkspace_div_87ff4e99_0", props.hudLayer?.className].filter(Boolean).join(" ")}>
          {props.hudLayer?.children !== undefined ? props.hudLayer.children : (<>
            {props.leftPanel}
            <_centerHudTag {..._omit(props.centerHud as Record<string, unknown> | undefined, ["as", "className", "children"])} className={["_pc_StudioWorkspace_div_66603da3_0", props.centerHud?.className].filter(Boolean).join(" ")}>
              {props.centerHud?.children !== undefined ? props.centerHud.children : (<>
                <_topChromeTag {..._omit(props.topChrome as Record<string, unknown> | undefined, ["as", "className", "children"])} className={["_pc_StudioWorkspace_div_f23930e7_0", props.topChrome?.className].filter(Boolean).join(" ")}>
                  {props.topChrome?.children !== undefined ? props.topChrome.children : (<>
                    {props.topBar}
                  </>)}
                </_topChromeTag>
                <_bottomChromeTag {..._omit(props.bottomChrome as Record<string, unknown> | undefined, ["as", "className", "children"])} className={["_pc_StudioWorkspace_div_460c5dab_0", props.bottomChrome?.className].filter(Boolean).join(" ")}>
                  {props.bottomChrome?.children !== undefined ? props.bottomChrome.children : (<>
                    {props.bottomDock}
                  </>)}
                </_bottomChromeTag>
              </>)}
            </_centerHudTag>
            {props.rightPanel}
          </>)}
        </_hudLayerTag>
        {props.overlays}
      </>)}
    </_rootTag>
  );
});

export type StudioWorkspaceProps = BaseStudioWorkspaceProps;
export const StudioWorkspace = React.memo(_StudioWorkspace);

export type BaseStudioPreviewArtboardProps = {
  previewHudWrap?: { as?: React.ElementType; className?: string; [dataAttr: `data-${string}`]: string | number | boolean | undefined } & React.HTMLAttributes<HTMLElement>;
  className?: string;
  style?: React.CSSProperties;
  $$scopeClassName?: string;
  children?: React.ReactNode;
};

const _StudioPreviewArtboard = React.forwardRef<HTMLElement, BaseStudioPreviewArtboardProps>(function _StudioPreviewArtboard(props, ref) {
  const _previewHudWrapTag = (props.previewHudWrap?.as ?? "div") as React.ElementType;
  const rootClasses = ["_pc_StudioPreviewArtboard_StudioWorkspace_6cebb0ae_0", props.$$scopeClassName, props.className].filter(Boolean).join(" ");
  return (
    <StudioWorkspace $$scopeClassName="_pc_inst_6cebb0ae_0" previewMode={true} overlays={<><_previewHudWrapTag {..._omit(props.previewHudWrap as Record<string, unknown> | undefined, ["as", "className", "children"])} className={["_pc_StudioPreviewArtboard_div_d59a33c6_0", props.previewHudWrap?.className].filter(Boolean).join(" ")}>
  {props.previewHudWrap?.children !== undefined ? props.previewHudWrap.children : (<>
    <preview.PreviewHudBar $$scopeClassName="_pc_inst_c2cdf543_0">
      <preview.PreviewViewportGroup $$scopeClassName="_pc_inst_fc780880_0">
        <preview.PreviewViewportPill $$scopeClassName="_pc_inst_733d58f2_0" active={true}>
          Desktop
        </preview.PreviewViewportPill>
        <preview.PreviewViewportPill $$scopeClassName="_pc_inst_733d58f2_1">
          Mobile
        </preview.PreviewViewportPill>
      </preview.PreviewViewportGroup>
      <preview.PreviewSep $$scopeClassName="_pc_inst_98011f95_0" />
      <preview.PreviewExitBtn $$scopeClassName="_pc_inst_3c54a959_0">
        Exit Preview
      </preview.PreviewExitBtn>
    </preview.PreviewHudBar>
  </>)}
</_previewHudWrapTag>
</>} />
  );
});

export type StudioPreviewArtboardProps = BaseStudioPreviewArtboardProps;
export const StudioPreviewArtboard = React.memo(_StudioPreviewArtboard);

