//! [`PaperclipTargetEngine`] implementation for `target html`.

use paperclip::{PcGraph, TargetSchema};
use paperclip_engine::{
    ClockModel, EngineCapabilities, EngineCompileOutput, EngineSurfaceKind, PaperclipTargetEngine,
};

use crate::css::lower_html_css;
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
        clock_model: ClockModel::Static,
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

    fn compile(&self, graph: &PcGraph) -> Result<EngineCompileOutput, String> {
        let out = lower_html_css(graph)?;
        let nodes = build_html_rendered_tree(&out);
        let payload = serde_json::to_value(&out)
            .map_err(|e| format!("serialize HtmlCssOutput payload: {e}"))?;
        Ok(EngineCompileOutput {
            target_id: "html".to_string(),
            capabilities: self.capabilities(),
            nodes,
            payload,
        })
    }
}
