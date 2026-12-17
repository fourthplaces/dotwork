//! [`PaperclipTargetEngine`] implementation for `target html`.

use std::sync::Arc;

use paperclip::{NoopAssetResolver, PcGraph, TargetSchema, TargetStyleModel};
use paperclip::engine::{
    ClockModel, ComponentPreviewPolicy, EngineCapabilities, EngineCompileContext,
    EngineCompileOutput, EngineCompositionCapabilities, EngineInteractionCapabilities,
    EngineModeSpec, EngineSurfaceKind, EngineTypedPayload, PaperclipTargetEngine,
};

use crate::css::{lower_html_css_with_options, HtmlLowerOptions};
use crate::diff::build_html_rendered_tree;
use crate::schema::html_target_schema;

pub fn html_capabilities() -> EngineCapabilities {
    EngineCapabilities {
        target_id: "html".to_string(),
        label: "HTML / CSS / React".to_string(),
        category_label: Some("HTML".to_string()),
        plural_label: Some("HTML".to_string()),
        surface_kind: EngineSurfaceKind::Dom,
        default_entry_file: Some("card.pc".to_string()),
        default_element_tag: Some("div".to_string()),
        clock_model: ClockModel::Static,
        modes: vec![
            EngineModeSpec {
                id: "design".to_string(),
                label: "Design".to_string(),
                pointer: "studio".to_string(),
                clock: "paused".to_string(),
            },
            EngineModeSpec {
                id: "preview".to_string(),
                label: "Preview".to_string(),
                pointer: "content".to_string(),
                clock: "running".to_string(),
            },
        ],
        interaction: Some(EngineInteractionCapabilities {
            hit_test: true,
            drill_in: true,
            geometry_cadence: "on-layout".to_string(),
            measurements: vec![
                "insets".to_string(),
                "spacing".to_string(),
                "distance".to_string(),
            ],
            drop_placements: vec![
                "inside".to_string(),
                "before".to_string(),
                "after".to_string(),
            ],
        }),
        composition: Some(EngineCompositionCapabilities {
            mountable: true,
            accepts_child_targets: Vec::new(),
            intrinsic_aspect: None,
        }),
        preview_policy: Some(ComponentPreviewPolicy {
            poster: "static".to_string(),
            poster_time: None,
            settle_steps: None,
            cost: "cheap".to_string(),
        }),
        supports_node_rects: true,
        supports_computed_props: true,
        supports_variants: true,
        supports_timeline: false,
        supports_scenes: false,
        supports_drivers: true,
        supports_cues: false,
        supports_roll_sweep: false,
        supports_cutout: false,
        supports_multi_surface: true,
        supports_child_mounts: true,
        supports_bundle_export: true,
    }
}

#[derive(Debug, Default)]
pub struct HtmlTargetEngine;

impl PaperclipTargetEngine for HtmlTargetEngine {
    fn target_id(&self) -> &str {
        "html"
    }

    fn schema(&self) -> TargetSchema {
        html_target_schema()
    }

    fn capabilities(&self) -> EngineCapabilities {
        html_capabilities()
    }

    fn style_model(&self) -> Option<Arc<dyn TargetStyleModel>> {
        Some(Arc::new(crate::style_model::HtmlStyleModel))
    }

    fn compile(&self, graph: &PcGraph) -> Result<EngineCompileOutput, String> {
        let opts = HtmlLowerOptions {
            preview_mode: true,
            ..HtmlLowerOptions::default()
        };
        let out = lower_html_css_with_options(graph, &opts)?;
        let nodes = build_html_rendered_tree(&out);
        let payload = serde_json::to_value(&out)
            .map_err(|e| format!("serialize HtmlCssOutput payload: {e}"))?;
        Ok(EngineCompileOutput {
            target_id: "html".to_string(),
            capabilities: self.capabilities(),
            nodes,
            payload,
            mounted_artifacts: std::collections::BTreeMap::new(),
            typed_payload: EngineTypedPayload::new(out),
        })
    }

    fn compile_with_context(
        &self,
        graph: &PcGraph,
        ctx: &EngineCompileContext<'_>,
    ) -> Result<EngineCompileOutput, String> {
        let noop = NoopAssetResolver;
        let opts = HtmlLowerOptions {
            asset_resolver: ctx.asset_resolver.unwrap_or(&noop),
            extra_fonts: ctx.extra_fonts,
            global_styles: ctx.global_styles,
            preview_mode: true,
            ..HtmlLowerOptions::default()
        };
        let out = lower_html_css_with_options(graph, &opts)?;
        let nodes = build_html_rendered_tree(&out);
        let payload = serde_json::to_value(&out)
            .map_err(|e| format!("serialize HtmlCssOutput payload: {e}"))?;
        Ok(EngineCompileOutput {
            target_id: "html".to_string(),
            capabilities: self.capabilities(),
            nodes,
            payload,
            mounted_artifacts: std::collections::BTreeMap::new(),
            typed_payload: EngineTypedPayload::new(out),
        })
    }
}
