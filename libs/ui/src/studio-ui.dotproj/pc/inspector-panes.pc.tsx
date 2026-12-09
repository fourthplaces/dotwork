import React from "react";
import "./tokens.pc.css";
import "./inspector-panes.pc.css";
import * as kit from "./inspector-controls.pc.tsx";

function _omit<T extends Record<string, unknown>>(obj: T | undefined, keys: readonly string[]): Record<string, unknown> {
if (!obj) return {};
const next: Record<string, unknown> = {};
for (const key of Object.keys(obj)) {
if (!keys.includes(key)) next[key] = obj[key];
}
return next;
}

export type BaseInspectorLegoKitCanvasProps = {
  angleBox?: { as?: React.ElementType; className?: string; [dataAttr: `data-${string}`]: string | number | boolean | undefined } & React.HTMLAttributes<HTMLElement>;
  card?: { as?: React.ElementType; className?: string; [dataAttr: `data-${string}`]: string | number | boolean | undefined } & React.HTMLAttributes<HTMLElement>;
  header?: { as?: React.ElementType; className?: string; [dataAttr: `data-${string}`]: string | number | boolean | undefined } & React.HTMLAttributes<HTMLElement>;
  heading?: { as?: React.ElementType; className?: string; [dataAttr: `data-${string}`]: string | number | boolean | undefined } & React.HTMLAttributes<HTMLElement>;
  className?: string;
  style?: React.CSSProperties;
  $$scopeClassName?: string;
  children?: React.ReactNode;
};

const _InspectorLegoKitCanvas = React.forwardRef<HTMLElement, BaseInspectorLegoKitCanvasProps>(function _InspectorLegoKitCanvas(props, ref) {
  const _angleBoxTag = (props.angleBox?.as ?? "div") as React.ElementType;
  const _cardTag = (props.card?.as ?? "div") as React.ElementType;
  const _headerTag = (props.header?.as ?? "div") as React.ElementType;
  const _headingTag = (props.heading?.as ?? "span") as React.ElementType;
  const rootClasses = ["_pc_InspectorLegoKitCanvas_div_439b8a61_0", props.$$scopeClassName, props.className, props.card?.className].filter(Boolean).join(" ");
  return (
    <_cardTag ref={ref as React.Ref<never>} {..._omit(props.card as Record<string, unknown> | undefined, ["as", "className", "style", "children"])} className={rootClasses} style={{ ...props.card?.style, ...props.style }}>
      {props.card?.children !== undefined ? props.card.children : (<>
        <_headerTag {..._omit(props.header as Record<string, unknown> | undefined, ["as", "className", "children"])} className={["_pc_InspectorLegoKitCanvas_div_c838d4e2_0", props.header?.className].filter(Boolean).join(" ")}>
          {props.header?.children !== undefined ? props.header.children : (<>
            <_headingTag {..._omit(props.heading as Record<string, unknown> | undefined, ["as", "className", "children"])} className={["_pc_InspectorLegoKitCanvas_span_fe091329_0", props.heading?.className].filter(Boolean).join(" ")}>
              {props.heading?.children !== undefined ? props.heading.children : (<>
                Lego Control Kit
              </>)}
            </_headingTag>
            <kit.InspectorProvenanceChip $$scopeClassName="_pc_inst_0fd193de_0" kind="token" label={<>inspector-controls.pc
</>} />
          </>)}
        </_headerTag>
        <kit.InspectorSection $$scopeClassName="_pc_inst_943f5231_0" meta={<>scrub + sweet zone
</>} title={<>Sliders &amp; Provenance
</>}>
          <kit.InspectorRow $$scopeClassName="_pc_inst_24ea2e91_0" overridden={true}>
            <kit.InspectorRowHeader $$scopeClassName="_pc_inst_c0ee7ca5_0" left={<><kit.InspectorLockBtn $$scopeClassName="_pc_inst_ee64149c_0" locked={true}>
  🔒
</kit.InspectorLockBtn>
<kit.InspectorLabel $$scopeClassName="_pc_inst_cb6aa26b_0" locked={true} scrub={true}>
  Mark Size
</kit.InspectorLabel>
<kit.InspectorProvenanceChip $$scopeClassName="_pc_inst_243285ea_0" kind="override" label={<>override ↺
</>} />
</>} right={<><kit.InspectorValue $$scopeClassName="_pc_inst_0f886a80_0" resettable={true}>
  2.40×
</kit.InspectorValue>
</>} />
            <kit.InspectorSlider $$scopeClassName="_pc_inst_a9709811_0" />
          </kit.InspectorRow>
          <kit.InspectorRow $$scopeClassName="_pc_inst_24ea2e91_1" tokenized={true}>
            <kit.InspectorRowHeader $$scopeClassName="_pc_inst_f901e9b2_0" left={<><kit.InspectorLabel $$scopeClassName="_pc_inst_6fca14db_0" scrub={true}>
  Border Radius
</kit.InspectorLabel>
<kit.InspectorProvenanceChip $$scopeClassName="_pc_inst_c6a1cbfa_0" kind="token" label={<>theme.radiusMd
</>} />
</>} right={<><kit.InspectorValue $$scopeClassName="_pc_inst_ad328a30_0">
  8px
</kit.InspectorValue>
</>} />
            <kit.InspectorSlider $$scopeClassName="_pc_inst_0c60c944_0" />
          </kit.InspectorRow>
        </kit.InspectorSection>
        <kit.InspectorSection $$scopeClassName="_pc_inst_943f5231_1" meta={<>vec2 · quad · deg
</>} title={<>Paired Numbers, Quads &amp; Angles
</>}>
          <kit.InspectorPairedGrid $$scopeClassName="_pc_inst_c32dce87_0" columns="two">
            <kit.InspectorNumberBox $$scopeClassName="_pc_inst_3179f141_0" prefix={<>X
</>} unit={<>px
</>} />
            <kit.InspectorNumberBox $$scopeClassName="_pc_inst_3179f141_1" focused={true} prefix={<>Y
</>} unit={<>px
</>} />
          </kit.InspectorPairedGrid>
          <kit.InspectorPairedGrid $$scopeClassName="_pc_inst_c32dce87_1" columns="four">
            <kit.InspectorNumberBox $$scopeClassName="_pc_inst_3f38d0b2_0" prefix={<>T
</>} unit={<>
</>} />
            <kit.InspectorNumberBox $$scopeClassName="_pc_inst_3f38d0b2_1" prefix={<>R
</>} unit={<>
</>} />
            <kit.InspectorNumberBox $$scopeClassName="_pc_inst_3f38d0b2_2" prefix={<>B
</>} unit={<>
</>} />
            <kit.InspectorNumberBox $$scopeClassName="_pc_inst_3f38d0b2_3" prefix={<>L
</>} unit={<>
</>} />
          </kit.InspectorPairedGrid>
          <kit.InspectorRow $$scopeClassName="_pc_inst_b67e317e_0" layout="inline">
            <kit.InspectorLabel $$scopeClassName="_pc_inst_329f35b8_0">
              Flow Angle
            </kit.InspectorLabel>
            <_angleBoxTag {..._omit(props.angleBox as Record<string, unknown> | undefined, ["as", "className", "children"])} className={["_pc_InspectorLegoKitCanvas_div_340d3553_0", props.angleBox?.className].filter(Boolean).join(" ")}>
              {props.angleBox?.children !== undefined ? props.angleBox.children : (<>
                <kit.InspectorAngleField $$scopeClassName="_pc_inst_e684d47e_0" input={<><kit.InspectorNumberBox $$scopeClassName="_pc_inst_51398246_0" prefix={<>°
</>} unit={<>deg
</>} />
</>} />
              </>)}
            </_angleBoxTag>
          </kit.InspectorRow>
        </kit.InspectorSection>
        <kit.InspectorSection $$scopeClassName="_pc_inst_943f5231_2" meta={<>pills + tokens
</>} title={<>Choice, Toggle &amp; Color
</>}>
          <kit.InspectorSegmented $$scopeClassName="_pc_inst_e7c3769b_0">
            <kit.InspectorSegmentedOption $$scopeClassName="_pc_inst_ae17d448_0" active={true}>
              Row
            </kit.InspectorSegmentedOption>
            <kit.InspectorSegmentedOption $$scopeClassName="_pc_inst_ae17d448_1">
              Column
            </kit.InspectorSegmentedOption>
            <kit.InspectorSegmentedOption $$scopeClassName="_pc_inst_ae17d448_2">
              Grid
            </kit.InspectorSegmentedOption>
          </kit.InspectorSegmented>
          <kit.InspectorRow $$scopeClassName="_pc_inst_b8a8e18f_0" layout="inline">
            <kit.InspectorLabel $$scopeClassName="_pc_inst_983cc34c_0">
              Preserve Volume
            </kit.InspectorLabel>
            <kit.InspectorToggle $$scopeClassName="_pc_inst_29029b0e_0" on={true} />
          </kit.InspectorRow>
          <kit.InspectorRow $$scopeClassName="_pc_inst_b8a8e18f_1">
            <kit.InspectorRowHeader $$scopeClassName="_pc_inst_ff605e18_0" left={<><kit.InspectorLabel $$scopeClassName="_pc_inst_31ee64e4_0">
  Accent Ink
</kit.InspectorLabel>
<kit.InspectorProvenanceChip $$scopeClassName="_pc_inst_74b4cacb_0" kind="token" label={<>slotBlue
</>} />
</>} right={<><kit.InspectorColorChip $$scopeClassName="_pc_inst_6eeec01b_0" hex={<>#6095FF
</>} />
</>} />
            <kit.InspectorSwatchGrid $$scopeClassName="_pc_inst_53546e5b_0">
              <kit.InspectorSwatchBtn $$scopeClassName="_pc_inst_1707eb3c_0" active={true} />
              <kit.InspectorSwatchBtn $$scopeClassName="_pc_inst_1707eb3c_1" />
              <kit.InspectorSwatchBtn $$scopeClassName="_pc_inst_1707eb3c_2" />
              <kit.InspectorSwatchBtn $$scopeClassName="_pc_inst_1707eb3c_3" />
              <kit.InspectorSwatchBtn $$scopeClassName="_pc_inst_1707eb3c_4" />
              <kit.InspectorSwatchBtn $$scopeClassName="_pc_inst_1707eb3c_5" />
            </kit.InspectorSwatchGrid>
          </kit.InspectorRow>
          <kit.InspectorSeedRow $$scopeClassName="_pc_inst_31759b94_0" input={<><kit.InspectorTextInput $$scopeClassName="_pc_inst_3ec93f26_0" mono={true} />
</>} reroll={<><kit.InspectorMicroBtn $$scopeClassName="_pc_inst_9607e3d5_0" square={true}>
  ↻
</kit.InspectorMicroBtn>
</>} />
          <kit.InspectorActionBtn $$scopeClassName="_pc_inst_ce439f11_0" accent={true}>
            Roll New Variation
          </kit.InspectorActionBtn>
        </kit.InspectorSection>
      </>)}
    </_cardTag>
  );
});

export type InspectorLegoKitCanvasProps = BaseInspectorLegoKitCanvasProps;
export const InspectorLegoKitCanvas = React.memo(_InspectorLegoKitCanvas);

export type BaseBrushworkPropertiesCanvasProps = {
  blendSeg?: { as?: React.ElementType; className?: string; [dataAttr: `data-${string}`]: string | number | boolean | undefined } & React.HTMLAttributes<HTMLElement>;
  card?: { as?: React.ElementType; className?: string; [dataAttr: `data-${string}`]: string | number | boolean | undefined } & React.HTMLAttributes<HTMLElement>;
  header?: { as?: React.ElementType; className?: string; [dataAttr: `data-${string}`]: string | number | boolean | undefined } & React.HTMLAttributes<HTMLElement>;
  heading?: { as?: React.ElementType; className?: string; [dataAttr: `data-${string}`]: string | number | boolean | undefined } & React.HTMLAttributes<HTMLElement>;
  className?: string;
  style?: React.CSSProperties;
  $$scopeClassName?: string;
  children?: React.ReactNode;
};

const _BrushworkPropertiesCanvas = React.forwardRef<HTMLElement, BaseBrushworkPropertiesCanvasProps>(function _BrushworkPropertiesCanvas(props, ref) {
  const _blendSegTag = (props.blendSeg?.as ?? "div") as React.ElementType;
  const _cardTag = (props.card?.as ?? "div") as React.ElementType;
  const _headerTag = (props.header?.as ?? "div") as React.ElementType;
  const _headingTag = (props.heading?.as ?? "span") as React.ElementType;
  const rootClasses = ["_pc_BrushworkPropertiesCanvas_div_d54e125d_0", props.$$scopeClassName, props.className, props.card?.className].filter(Boolean).join(" ");
  return (
    <_cardTag ref={ref as React.Ref<never>} {..._omit(props.card as Record<string, unknown> | undefined, ["as", "className", "style", "children"])} className={rootClasses} style={{ ...props.card?.style, ...props.style }}>
      {props.card?.children !== undefined ? props.card.children : (<>
        <_headerTag {..._omit(props.header as Record<string, unknown> | undefined, ["as", "className", "children"])} className={["_pc_BrushworkPropertiesCanvas_div_3a30e724_0", props.header?.className].filter(Boolean).join(" ")}>
          {props.header?.children !== undefined ? props.header.children : (<>
            <_headingTag {..._omit(props.heading as Record<string, unknown> | undefined, ["as", "className", "children"])} className={["_pc_BrushworkPropertiesCanvas_span_942be829_0", props.heading?.className].filter(Boolean).join(" ")}>
              {props.heading?.children !== undefined ? props.heading.children : (<>
                Brushwork · Properties
              </>)}
            </_headingTag>
            <kit.InspectorProvenanceChip $$scopeClassName="_pc_inst_8ca84ade_0" kind="inherited" label={<>particle
</>} />
          </>)}
        </_headerTag>
        <kit.InspectorSection $$scopeClassName="_pc_inst_05323ae3_0" meta={<>brushed
</>} title={<>Look
</>}>
          <kit.InspectorPillGroup $$scopeClassName="_pc_inst_adb8cb40_0">
            <kit.InspectorPill $$scopeClassName="_pc_inst_66f1d9cb_0" active={true}>
              Brushed
            </kit.InspectorPill>
            <kit.InspectorPill $$scopeClassName="_pc_inst_66f1d9cb_1">
              Impasto
            </kit.InspectorPill>
            <kit.InspectorPill $$scopeClassName="_pc_inst_66f1d9cb_2">
              Sumi-e
            </kit.InspectorPill>
            <kit.InspectorPill $$scopeClassName="_pc_inst_66f1d9cb_3">
              Oil on Linen
            </kit.InspectorPill>
          </kit.InspectorPillGroup>
          <kit.InspectorRow $$scopeClassName="_pc_inst_3b4a19c2_0" layout="inline">
            <kit.InspectorLabel $$scopeClassName="_pc_inst_92afbebd_0">
              Blend
            </kit.InspectorLabel>
            <_blendSegTag {..._omit(props.blendSeg as Record<string, unknown> | undefined, ["as", "className", "children"])} className={["_pc_BrushworkPropertiesCanvas_div_aa3e0e7e_0", props.blendSeg?.className].filter(Boolean).join(" ")}>
              {props.blendSeg?.children !== undefined ? props.blendSeg.children : (<>
                <kit.InspectorSegmented $$scopeClassName="_pc_inst_b56abc7c_0">
                  <kit.InspectorSegmentedOption $$scopeClassName="_pc_inst_e5c2f590_0" active={true}>
                    Paint
                  </kit.InspectorSegmentedOption>
                  <kit.InspectorSegmentedOption $$scopeClassName="_pc_inst_e5c2f590_1">
                    Light
                  </kit.InspectorSegmentedOption>
                  <kit.InspectorSegmentedOption $$scopeClassName="_pc_inst_e5c2f590_2">
                    Ink
                  </kit.InspectorSegmentedOption>
                </kit.InspectorSegmented>
              </>)}
            </_blendSegTag>
          </kit.InspectorRow>
          <kit.InspectorRow $$scopeClassName="_pc_inst_3b4a19c2_1">
            <kit.InspectorRowHeader $$scopeClassName="_pc_inst_9840d7ad_0" left={<><kit.InspectorLabel $$scopeClassName="_pc_inst_c6d4ac5f_0">
  Background
</kit.InspectorLabel>
</>} right={<><kit.InspectorColorChip $$scopeClassName="_pc_inst_ba4324dc_0" hex={<>#0B0C0F
</>} />
</>} />
            <kit.InspectorSwatchGrid $$scopeClassName="_pc_inst_90785700_0">
              <kit.InspectorSwatchBtn $$scopeClassName="_pc_inst_56822a02_0" active={true} />
              <kit.InspectorSwatchBtn $$scopeClassName="_pc_inst_56822a02_1" />
              <kit.InspectorSwatchBtn $$scopeClassName="_pc_inst_56822a02_2" />
              <kit.InspectorSwatchBtn $$scopeClassName="_pc_inst_56822a02_3" />
              <kit.InspectorSwatchBtn $$scopeClassName="_pc_inst_56822a02_4" />
            </kit.InspectorSwatchGrid>
          </kit.InspectorRow>
        </kit.InspectorSection>
        <kit.InspectorSection $$scopeClassName="_pc_inst_05323ae3_1" meta={<>5 dials
</>} title={<>Oil Paint &amp; Impasto
</>}>
          <kit.InspectorRow $$scopeClassName="_pc_inst_e051b315_0">
            <kit.InspectorRowHeader $$scopeClassName="_pc_inst_5eb6bcb0_0" left={<><kit.InspectorLabel $$scopeClassName="_pc_inst_c55f5cba_0" scrub={true}>
  Matted Paint
</kit.InspectorLabel>
</>} right={<><kit.InspectorValue $$scopeClassName="_pc_inst_f52a55a5_0" resettable={true}>
  0.65
</kit.InspectorValue>
</>} />
            <kit.InspectorSlider $$scopeClassName="_pc_inst_68aceabe_0" />
          </kit.InspectorRow>
          <kit.InspectorRow $$scopeClassName="_pc_inst_e051b315_1" overridden={true}>
            <kit.InspectorRowHeader $$scopeClassName="_pc_inst_8663153b_0" left={<><kit.InspectorLockBtn $$scopeClassName="_pc_inst_ad844c0d_0" locked={true}>
  🔒
</kit.InspectorLockBtn>
<kit.InspectorLabel $$scopeClassName="_pc_inst_afe0d4fe_0" locked={true} scrub={true}>
  Impasto Relief
</kit.InspectorLabel>
</>} right={<><kit.InspectorValue $$scopeClassName="_pc_inst_2a35c3d1_0" resettable={true}>
  0.84
</kit.InspectorValue>
</>} />
            <kit.InspectorSlider $$scopeClassName="_pc_inst_923f4953_0" />
          </kit.InspectorRow>
          <kit.InspectorRow $$scopeClassName="_pc_inst_e051b315_2" layout="inline">
            <kit.InspectorLabel $$scopeClassName="_pc_inst_05b06985_0">
              Deckled Frame
            </kit.InspectorLabel>
            <kit.InspectorToggle $$scopeClassName="_pc_inst_fe2efabd_0" on={true} />
          </kit.InspectorRow>
        </kit.InspectorSection>
        <kit.InspectorSection $$scopeClassName="_pc_inst_05323ae3_2" meta={<>8 dials
</>} title={<>Brush
</>}>
          <kit.InspectorRow $$scopeClassName="_pc_inst_eaf57560_0">
            <kit.InspectorRowHeader $$scopeClassName="_pc_inst_4e309380_0" left={<><kit.InspectorLabel $$scopeClassName="_pc_inst_dc7923f5_0" scrub={true}>
  Stroke Width
</kit.InspectorLabel>
</>} right={<><kit.InspectorValue $$scopeClassName="_pc_inst_d5d1fdf2_0" resettable={true}>
  2.4
</kit.InspectorValue>
</>} />
            <kit.InspectorSlider $$scopeClassName="_pc_inst_c8d3bace_0" />
          </kit.InspectorRow>
          <kit.InspectorPairedGrid $$scopeClassName="_pc_inst_fb9c0555_0" columns="two">
            <kit.InspectorNumberBox $$scopeClassName="_pc_inst_e47bd4df_0" prefix={<>Br
</>} unit={<>cnt
</>} />
            <kit.InspectorNumberBox $$scopeClassName="_pc_inst_e47bd4df_1" prefix={<>Dry
</>} unit={<>%
</>} />
          </kit.InspectorPairedGrid>
          <kit.InspectorRow $$scopeClassName="_pc_inst_eaf57560_1">
            <kit.InspectorRowHeader $$scopeClassName="_pc_inst_73c252cb_0" left={<><kit.InspectorLabel $$scopeClassName="_pc_inst_9ca7ba61_0" scrub={true}>
  Stroke Bend
</kit.InspectorLabel>
</>} right={<><kit.InspectorValue $$scopeClassName="_pc_inst_4d3f28b6_0">
  0.28
</kit.InspectorValue>
</>} />
            <kit.InspectorSlider $$scopeClassName="_pc_inst_1453cfe3_0" />
          </kit.InspectorRow>
        </kit.InspectorSection>
        <kit.InspectorSection $$scopeClassName="_pc_inst_05323ae3_3" meta={<>5 dials
</>} title={<>Light &amp; Trail
</>}>
          <kit.InspectorRow $$scopeClassName="_pc_inst_dc2f6a93_0">
            <kit.InspectorRowHeader $$scopeClassName="_pc_inst_4ee5b5dc_0" left={<><kit.InspectorLabel $$scopeClassName="_pc_inst_bb3cc794_0" scrub={true}>
  Glow
</kit.InspectorLabel>
</>} right={<><kit.InspectorValue $$scopeClassName="_pc_inst_bc50c29f_0">
  0.45
</kit.InspectorValue>
</>} />
            <kit.InspectorSlider $$scopeClassName="_pc_inst_1f43de32_0" />
          </kit.InspectorRow>
          <kit.InspectorRow $$scopeClassName="_pc_inst_dc2f6a93_1">
            <kit.InspectorRowHeader $$scopeClassName="_pc_inst_52089d57_0" left={<><kit.InspectorLabel $$scopeClassName="_pc_inst_69bbee92_0" scrub={true}>
  Trail Persistence
</kit.InspectorLabel>
</>} right={<><kit.InspectorValue $$scopeClassName="_pc_inst_12ddd14d_0">
  0.62
</kit.InspectorValue>
</>} />
            <kit.InspectorSlider $$scopeClassName="_pc_inst_c9b60a07_0" />
          </kit.InspectorRow>
        </kit.InspectorSection>
      </>)}
    </_cardTag>
  );
});

export type BrushworkPropertiesCanvasProps = BaseBrushworkPropertiesCanvasProps;
export const BrushworkPropertiesCanvas = React.memo(_BrushworkPropertiesCanvas);

export type BaseRenderModulePropertiesCanvasProps = {
  card?: { as?: React.ElementType; className?: string; [dataAttr: `data-${string}`]: string | number | boolean | undefined } & React.HTMLAttributes<HTMLElement>;
  feelSeg?: { as?: React.ElementType; className?: string; [dataAttr: `data-${string}`]: string | number | boolean | undefined } & React.HTMLAttributes<HTMLElement>;
  header?: { as?: React.ElementType; className?: string; [dataAttr: `data-${string}`]: string | number | boolean | undefined } & React.HTMLAttributes<HTMLElement>;
  heading?: { as?: React.ElementType; className?: string; [dataAttr: `data-${string}`]: string | number | boolean | undefined } & React.HTMLAttributes<HTMLElement>;
  className?: string;
  style?: React.CSSProperties;
  $$scopeClassName?: string;
  children?: React.ReactNode;
};

const _RenderModulePropertiesCanvas = React.forwardRef<HTMLElement, BaseRenderModulePropertiesCanvasProps>(function _RenderModulePropertiesCanvas(props, ref) {
  const _cardTag = (props.card?.as ?? "div") as React.ElementType;
  const _feelSegTag = (props.feelSeg?.as ?? "div") as React.ElementType;
  const _headerTag = (props.header?.as ?? "div") as React.ElementType;
  const _headingTag = (props.heading?.as ?? "span") as React.ElementType;
  const rootClasses = ["_pc_RenderModulePropertiesCanvas_div_cdd4d46c_0", props.$$scopeClassName, props.className, props.card?.className].filter(Boolean).join(" ");
  return (
    <_cardTag ref={ref as React.Ref<never>} {..._omit(props.card as Record<string, unknown> | undefined, ["as", "className", "style", "children"])} className={rootClasses} style={{ ...props.card?.style, ...props.style }}>
      {props.card?.children !== undefined ? props.card.children : (<>
        <_headerTag {..._omit(props.header as Record<string, unknown> | undefined, ["as", "className", "children"])} className={["_pc_RenderModulePropertiesCanvas_div_56ef7a75_0", props.header?.className].filter(Boolean).join(" ")}>
          {props.header?.children !== undefined ? props.header.children : (<>
            <_headingTag {..._omit(props.heading as Record<string, unknown> | undefined, ["as", "className", "children"])} className={["_pc_RenderModulePropertiesCanvas_span_dd0dd0cb_0", props.heading?.className].filter(Boolean).join(" ")}>
              {props.heading?.children !== undefined ? props.heading.children : (<>
                Currents · Shader Skin
              </>)}
            </_headingTag>
            <kit.InspectorProvenanceChip $$scopeClassName="_pc_inst_09833328_0" kind="token" label={<>WGSL
</>} />
          </>)}
        </_headerTag>
        <kit.InspectorSection $$scopeClassName="_pc_inst_1481c0d2_0" meta={<>3 cues
</>} title={<>States &amp; Motion Feel
</>}>
          <kit.InspectorSegmented $$scopeClassName="_pc_inst_4b66911c_0">
            <kit.InspectorSegmentedOption $$scopeClassName="_pc_inst_dde2f7c5_0" active={true}>
              Idle
            </kit.InspectorSegmentedOption>
            <kit.InspectorSegmentedOption $$scopeClassName="_pc_inst_dde2f7c5_1">
              Active
            </kit.InspectorSegmentedOption>
            <kit.InspectorSegmentedOption $$scopeClassName="_pc_inst_dde2f7c5_2">
              Peak
            </kit.InspectorSegmentedOption>
          </kit.InspectorSegmented>
          <kit.InspectorRow $$scopeClassName="_pc_inst_ffcff208_0" layout="inline">
            <kit.InspectorLabel $$scopeClassName="_pc_inst_b4d5a7a3_0">
              Motion Feel
            </kit.InspectorLabel>
            <_feelSegTag {..._omit(props.feelSeg as Record<string, unknown> | undefined, ["as", "className", "children"])} className={["_pc_RenderModulePropertiesCanvas_div_049eabf9_0", props.feelSeg?.className].filter(Boolean).join(" ")}>
              {props.feelSeg?.children !== undefined ? props.feelSeg.children : (<>
                <kit.InspectorSegmented $$scopeClassName="_pc_inst_f36e2e13_0">
                  <kit.InspectorSegmentedOption $$scopeClassName="_pc_inst_59350fff_0" active={true}>
                    Calm
                  </kit.InspectorSegmentedOption>
                  <kit.InspectorSegmentedOption $$scopeClassName="_pc_inst_59350fff_1">
                    Crisp
                  </kit.InspectorSegmentedOption>
                </kit.InspectorSegmented>
              </>)}
            </_feelSegTag>
          </kit.InspectorRow>
        </kit.InspectorSection>
        <kit.InspectorSection $$scopeClassName="_pc_inst_1481c0d2_1" meta={<>slot
</>} title={<>Source Media
</>}>
          <kit.InspectorRow $$scopeClassName="_pc_inst_45eb30fb_0">
            <kit.InspectorRowHeader $$scopeClassName="_pc_inst_c1aba75f_0" left={<><kit.InspectorLabel $$scopeClassName="_pc_inst_ae436a88_0">
  Displacement Map
</kit.InspectorLabel>
</>} right={<><kit.InspectorMicroBtn $$scopeClassName="_pc_inst_45e5c5c2_0">
  Upload…
</kit.InspectorMicroBtn>
</>} />
            <kit.InspectorPillGroup $$scopeClassName="_pc_inst_c8f892d4_0">
              <kit.InspectorPill $$scopeClassName="_pc_inst_4704213b_0" active={true}>
                Ocean
              </kit.InspectorPill>
              <kit.InspectorPill $$scopeClassName="_pc_inst_4704213b_1">
                Silk
              </kit.InspectorPill>
              <kit.InspectorPill $$scopeClassName="_pc_inst_4704213b_2">
                Prism
              </kit.InspectorPill>
              <kit.InspectorPill $$scopeClassName="_pc_inst_4704213b_3">
                Dunes
              </kit.InspectorPill>
            </kit.InspectorPillGroup>
          </kit.InspectorRow>
        </kit.InspectorSection>
        <kit.InspectorSection $$scopeClassName="_pc_inst_1481c0d2_2" meta={<>60 fps
</>} title={<>Shader Dials
</>}>
          <kit.InspectorRow $$scopeClassName="_pc_inst_df526a2a_0" overridden={true}>
            <kit.InspectorRowHeader $$scopeClassName="_pc_inst_a2b3a212_0" left={<><kit.InspectorLockBtn $$scopeClassName="_pc_inst_3d6c270c_0" locked={true}>
  🔒
</kit.InspectorLockBtn>
<kit.InspectorLabel $$scopeClassName="_pc_inst_a9bdc7fb_0" locked={true} scrub={true}>
  Wave Velocity
</kit.InspectorLabel>
</>} right={<><kit.InspectorValue $$scopeClassName="_pc_inst_cdd98850_0" resettable={true}>
  1.25
</kit.InspectorValue>
</>} />
            <kit.InspectorSlider $$scopeClassName="_pc_inst_be550764_0" />
          </kit.InspectorRow>
          <kit.InspectorRow $$scopeClassName="_pc_inst_df526a2a_1">
            <kit.InspectorRowHeader $$scopeClassName="_pc_inst_a3710e05_0" left={<><kit.InspectorLabel $$scopeClassName="_pc_inst_3034a072_0" scrub={true}>
  Chromatic Split
</kit.InspectorLabel>
</>} right={<><kit.InspectorValue $$scopeClassName="_pc_inst_d958162d_0">
  0.18
</kit.InspectorValue>
</>} />
            <kit.InspectorSlider $$scopeClassName="_pc_inst_eff5f131_0" />
          </kit.InspectorRow>
          <kit.InspectorRow $$scopeClassName="_pc_inst_df526a2a_2">
            <kit.InspectorRowHeader $$scopeClassName="_pc_inst_ebf5bee0_0" left={<><kit.InspectorLabel $$scopeClassName="_pc_inst_e2a6d41f_0" scrub={true}>
  Grain Texture
</kit.InspectorLabel>
</>} right={<><kit.InspectorValue $$scopeClassName="_pc_inst_afd61e7c_0">
  0.09
</kit.InspectorValue>
</>} />
            <kit.InspectorSlider $$scopeClassName="_pc_inst_f0f5bcee_0" />
          </kit.InspectorRow>
          <kit.InspectorRow $$scopeClassName="_pc_inst_df526a2a_3" layout="inline">
            <kit.InspectorLabel $$scopeClassName="_pc_inst_b7661fb4_0">
              Calm Mode
            </kit.InspectorLabel>
            <kit.InspectorToggle $$scopeClassName="_pc_inst_9f4542c6_0" />
          </kit.InspectorRow>
        </kit.InspectorSection>
        <kit.InspectorSection $$scopeClassName="_pc_inst_1481c0d2_3" meta={<>tokens
</>} title={<>Color Roles &amp; Seed
</>}>
          <kit.InspectorRow $$scopeClassName="_pc_inst_39ad297d_0">
            <kit.InspectorRowHeader $$scopeClassName="_pc_inst_b7527255_0" left={<><kit.InspectorLabel $$scopeClassName="_pc_inst_a719dc31_0">
  Surface Field
</kit.InspectorLabel>
<kit.InspectorProvenanceChip $$scopeClassName="_pc_inst_65a9a6bc_0" kind="token" label={<>theme.bg
</>} />
</>} right={<><kit.InspectorColorChip $$scopeClassName="_pc_inst_124fc1b6_0" hex={<>#0A0A0D
</>} />
</>} />
            <kit.InspectorSwatchGrid $$scopeClassName="_pc_inst_bf0fbe38_0">
              <kit.InspectorSwatchBtn $$scopeClassName="_pc_inst_a6bf548c_0" active={true} />
              <kit.InspectorSwatchBtn $$scopeClassName="_pc_inst_a6bf548c_1" />
              <kit.InspectorSwatchBtn $$scopeClassName="_pc_inst_a6bf548c_2" />
              <kit.InspectorSwatchBtn $$scopeClassName="_pc_inst_a6bf548c_3" />
              <kit.InspectorSwatchBtn $$scopeClassName="_pc_inst_a6bf548c_4" />
            </kit.InspectorSwatchGrid>
          </kit.InspectorRow>
          <kit.InspectorSeedRow $$scopeClassName="_pc_inst_3a41ceae_0" input={<><kit.InspectorTextInput $$scopeClassName="_pc_inst_16eddde3_0" mono={true} />
</>} reroll={<><kit.InspectorMicroBtn $$scopeClassName="_pc_inst_8f30416e_0" square={true}>
  ↻
</kit.InspectorMicroBtn>
</>} />
          <kit.InspectorActionBtn $$scopeClassName="_pc_inst_0800ecc7_0">
            Stage 3 Variations
          </kit.InspectorActionBtn>
        </kit.InspectorSection>
      </>)}
    </_cardTag>
  );
});

export type RenderModulePropertiesCanvasProps = BaseRenderModulePropertiesCanvasProps;
export const RenderModulePropertiesCanvas = React.memo(_RenderModulePropertiesCanvas);

export type BaseHtmlPropertiesCanvasProps = {
  card?: { as?: React.ElementType; className?: string; [dataAttr: `data-${string}`]: string | number | boolean | undefined } & React.HTMLAttributes<HTMLElement>;
  header?: { as?: React.ElementType; className?: string; [dataAttr: `data-${string}`]: string | number | boolean | undefined } & React.HTMLAttributes<HTMLElement>;
  heading?: { as?: React.ElementType; className?: string; [dataAttr: `data-${string}`]: string | number | boolean | undefined } & React.HTMLAttributes<HTMLElement>;
  className?: string;
  style?: React.CSSProperties;
  $$scopeClassName?: string;
  children?: React.ReactNode;
};

const _HtmlPropertiesCanvas = React.forwardRef<HTMLElement, BaseHtmlPropertiesCanvasProps>(function _HtmlPropertiesCanvas(props, ref) {
  const _cardTag = (props.card?.as ?? "div") as React.ElementType;
  const _headerTag = (props.header?.as ?? "div") as React.ElementType;
  const _headingTag = (props.heading?.as ?? "span") as React.ElementType;
  const rootClasses = ["_pc_HtmlPropertiesCanvas_div_957b3395_0", props.$$scopeClassName, props.className, props.card?.className].filter(Boolean).join(" ");
  return (
    <_cardTag ref={ref as React.Ref<never>} {..._omit(props.card as Record<string, unknown> | undefined, ["as", "className", "style", "children"])} className={rootClasses} style={{ ...props.card?.style, ...props.style }}>
      {props.card?.children !== undefined ? props.card.children : (<>
        <_headerTag {..._omit(props.header as Record<string, unknown> | undefined, ["as", "className", "children"])} className={["_pc_HtmlPropertiesCanvas_div_d380a6d9_0", props.header?.className].filter(Boolean).join(" ")}>
          {props.header?.children !== undefined ? props.header.children : (<>
            <_headingTag {..._omit(props.heading as Record<string, unknown> | undefined, ["as", "className", "children"])} className={["_pc_HtmlPropertiesCanvas_span_d0dc139e_0", props.heading?.className].filter(Boolean).join(" ")}>
              {props.heading?.children !== undefined ? props.heading.children : (<>
                div · heroCard
              </>)}
            </_headingTag>
            <kit.InspectorProvenanceChip $$scopeClassName="_pc_inst_002066db_0" kind="override" label={<>html / .pc
</>} />
          </>)}
        </_headerTag>
        <kit.InspectorSection $$scopeClassName="_pc_inst_7a89395e_0" meta={<>px
</>} title={<>Frame
</>}>
          <kit.InspectorPairedGrid $$scopeClassName="_pc_inst_3d21060f_0" columns="two">
            <kit.InspectorNumberBox $$scopeClassName="_pc_inst_edf8e2de_0" prefix={<>X
</>} unit={<>px
</>} />
            <kit.InspectorNumberBox $$scopeClassName="_pc_inst_edf8e2de_1" prefix={<>Y
</>} unit={<>px
</>} />
            <kit.InspectorNumberBox $$scopeClassName="_pc_inst_edf8e2de_2" prefix={<>W
</>} unit={<>px
</>} />
            <kit.InspectorNumberBox $$scopeClassName="_pc_inst_edf8e2de_3" prefix={<>H
</>} unit={<>px
</>} />
          </kit.InspectorPairedGrid>
        </kit.InspectorSection>
        <kit.InspectorSection $$scopeClassName="_pc_inst_7a89395e_1" meta={<>flex
</>} title={<>Layout &amp; Spacing
</>}>
          <kit.InspectorSegmented $$scopeClassName="_pc_inst_761dc5ad_0">
            <kit.InspectorSegmentedOption $$scopeClassName="_pc_inst_5f9c0e6b_0" active={true}>
              Flex →
            </kit.InspectorSegmentedOption>
            <kit.InspectorSegmentedOption $$scopeClassName="_pc_inst_5f9c0e6b_1">
              Flex ↓
            </kit.InspectorSegmentedOption>
            <kit.InspectorSegmentedOption $$scopeClassName="_pc_inst_5f9c0e6b_2">
              Grid
            </kit.InspectorSegmentedOption>
            <kit.InspectorSegmentedOption $$scopeClassName="_pc_inst_5f9c0e6b_3">
              Block
            </kit.InspectorSegmentedOption>
          </kit.InspectorSegmented>
          <kit.InspectorRow $$scopeClassName="_pc_inst_c28bdb19_0" tokenized={true}>
            <kit.InspectorRowHeader $$scopeClassName="_pc_inst_dc2bd419_0" left={<><kit.InspectorLabel $$scopeClassName="_pc_inst_070d1089_0" scrub={true}>
  Gap
</kit.InspectorLabel>
<kit.InspectorProvenanceChip $$scopeClassName="_pc_inst_d88a0e94_0" kind="token" label={<>space04
</>} />
</>} right={<><kit.InspectorValue $$scopeClassName="_pc_inst_50ebcb2e_0">
  12px
</kit.InspectorValue>
</>} />
            <kit.InspectorSlider $$scopeClassName="_pc_inst_3b769a0d_0" />
          </kit.InspectorRow>
          <kit.InspectorRow $$scopeClassName="_pc_inst_c28bdb19_1">
            <kit.InspectorLabel $$scopeClassName="_pc_inst_b5248209_0">
              Padding
            </kit.InspectorLabel>
            <kit.InspectorPairedGrid $$scopeClassName="_pc_inst_d1ef69a4_0" columns="four">
              <kit.InspectorNumberBox $$scopeClassName="_pc_inst_e93537ff_0" prefix={<>T
</>} unit={<>
</>} />
              <kit.InspectorNumberBox $$scopeClassName="_pc_inst_e93537ff_1" prefix={<>R
</>} unit={<>
</>} />
              <kit.InspectorNumberBox $$scopeClassName="_pc_inst_e93537ff_2" prefix={<>B
</>} unit={<>
</>} />
              <kit.InspectorNumberBox $$scopeClassName="_pc_inst_e93537ff_3" prefix={<>L
</>} unit={<>
</>} />
            </kit.InspectorPairedGrid>
          </kit.InspectorRow>
        </kit.InspectorSection>
        <kit.InspectorSection $$scopeClassName="_pc_inst_7a89395e_2" meta={<>Inter
</>} title={<>Typography
</>}>
          <kit.InspectorPairedGrid $$scopeClassName="_pc_inst_71341ba1_0" columns="two">
            <kit.InspectorNumberBox $$scopeClassName="_pc_inst_84a30e98_0" prefix={<>Sz
</>} unit={<>px
</>} />
            <kit.InspectorNumberBox $$scopeClassName="_pc_inst_84a30e98_1" prefix={<>Lh
</>} unit={<>
</>} />
          </kit.InspectorPairedGrid>
          <kit.InspectorSegmented $$scopeClassName="_pc_inst_1ecbad78_0">
            <kit.InspectorSegmentedOption $$scopeClassName="_pc_inst_64a12aac_0" active={true}>
              Left
            </kit.InspectorSegmentedOption>
            <kit.InspectorSegmentedOption $$scopeClassName="_pc_inst_64a12aac_1">
              Center
            </kit.InspectorSegmentedOption>
            <kit.InspectorSegmentedOption $$scopeClassName="_pc_inst_64a12aac_2">
              Right
            </kit.InspectorSegmentedOption>
          </kit.InspectorSegmented>
        </kit.InspectorSection>
        <kit.InspectorSection $$scopeClassName="_pc_inst_7a89395e_3" meta={<>2 tokens
</>} title={<>Fill, Border &amp; Declarations
</>}>
          <kit.InspectorRow $$scopeClassName="_pc_inst_57af6637_0" tokenized={true}>
            <kit.InspectorRowHeader $$scopeClassName="_pc_inst_c8bbe1a1_0" left={<><kit.InspectorLabel $$scopeClassName="_pc_inst_1f3d93b9_0">
  Background
</kit.InspectorLabel>
<kit.InspectorProvenanceChip $$scopeClassName="_pc_inst_fd6b3864_0" kind="token" label={<>surface
</>} />
</>} right={<><kit.InspectorColorChip $$scopeClassName="_pc_inst_f85e9dee_0" hex={<>#121216
</>} />
</>} />
          </kit.InspectorRow>
          <kit.InspectorRow $$scopeClassName="_pc_inst_57af6637_1" overridden={true}>
            <kit.InspectorRowHeader $$scopeClassName="_pc_inst_a751d57e_0" left={<><kit.InspectorLabel $$scopeClassName="_pc_inst_1757af02_0" scrub={true}>
  Radius
</kit.InspectorLabel>
</>} right={<><kit.InspectorValue $$scopeClassName="_pc_inst_d7f5337d_0">
  12px
</kit.InspectorValue>
</>} />
            <kit.InspectorSlider $$scopeClassName="_pc_inst_0dee3208_0" />
          </kit.InspectorRow>
          <kit.InspectorDeclRow $$scopeClassName="_pc_inst_bd71eb47_0" name={<><kit.InspectorProvenanceChip $$scopeClassName="_pc_inst_997234de_0" kind="token" label={<>border
</>} />
</>} value={<><kit.InspectorTextInput $$scopeClassName="_pc_inst_6e3a6884_0" mono={true} />
</>} />
          <kit.InspectorDeclRow $$scopeClassName="_pc_inst_bd71eb47_1" name={<><kit.InspectorProvenanceChip $$scopeClassName="_pc_inst_71b7f80b_0" kind="inherited" label={<>shadow
</>} />
</>} value={<><kit.InspectorTextInput $$scopeClassName="_pc_inst_e73fc8f3_0" mono={true} />
</>} />
        </kit.InspectorSection>
      </>)}
    </_cardTag>
  );
});

export type HtmlPropertiesCanvasProps = BaseHtmlPropertiesCanvasProps;
export const HtmlPropertiesCanvas = React.memo(_HtmlPropertiesCanvas);

