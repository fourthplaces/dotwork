//! [`PaperclipTargetEngine`] implementations for Dotwork's two first-party rendering engines:
//! `dotwork/skin` (GPU WGSL shader skins) and `dotwork/brushwork` (painterly particle books).

use paperclip::{PcGraph, TargetSchema};
use paperclip_engine::{
    ClockModel, EngineCapabilities, EngineCompileOutput, EngineRegistry, PaperclipTargetEngine,
    RenderedNode,
};
use paperclip_html::{HtmlTargetEngine, MountCodegen};

use crate::book::lower_book;
use crate::schema::{brushwork_target_schema, skin_target_schema};
use crate::skin::lower_skin;

pub fn skin_capabilities() -> EngineCapabilities {
    EngineCapabilities {
        target_id: "dotwork/skin".to_string(),
        label: "Dotwork GPU Skin".to_string(),
        clock_model: ClockModel::Scrubbable,
        supports_node_rects: true,
        supports_computed_props: true,
        supports_variants: true,
        supports_timeline: true,
        supports_scenes: false,
        supports_drivers: true,
        supports_cues: true,
        supports_roll_sweep: true,
        supports_cutout: true,
        supports_multi_surface: true,
        supports_child_mounts: false,
        supports_bundle_export: true,
    }
}

pub fn brushwork_capabilities() -> EngineCapabilities {
    EngineCapabilities {
        target_id: "dotwork/brushwork".to_string(),
        label: "Dotwork Brushwork".to_string(),
        clock_model: ClockModel::Simulation,
        supports_node_rects: true,
        supports_computed_props: true,
        supports_variants: true,
        supports_timeline: true,
        supports_scenes: true,
        supports_drivers: true,
        supports_cues: true,
        supports_roll_sweep: false,
        supports_cutout: true,
        supports_multi_surface: false,
        supports_child_mounts: false,
        supports_bundle_export: true,
    }
}

#[derive(Debug, Default)]
pub struct SkinTargetEngine;

impl PaperclipTargetEngine for SkinTargetEngine {
    fn target_id(&self) -> &str {
        "dotwork/skin"
    }

    fn schema(&self) -> TargetSchema {
        skin_target_schema()
    }

    fn capabilities(&self) -> EngineCapabilities {
        skin_capabilities()
    }

    fn compile(&self, graph: &PcGraph) -> Result<EngineCompileOutput, String> {
        let skin = lower_skin(graph, None)?;
        let nodes = skin
            .layers
            .iter()
            .map(|layer| RenderedNode {
                id: format!("layer:{}", layer.id),
                source_id: layer.id.clone(),
                instance_id: None,
                label: layer.label.clone().unwrap_or_else(|| layer.id.clone()),
                kind: "skin:layer".to_string(),
                mount_target: None,
                children: Vec::new(),
            })
            .collect();
        let payload = serde_json::to_value(&skin)
            .map_err(|e| format!("serialize dotwork/skin payload: {e}"))?;
        Ok(EngineCompileOutput {
            target_id: "dotwork/skin".to_string(),
            capabilities: self.capabilities(),
            nodes,
            payload,
        })
    }
}

#[derive(Debug, Default)]
pub struct BrushworkTargetEngine;

impl PaperclipTargetEngine for BrushworkTargetEngine {
    fn target_id(&self) -> &str {
        "dotwork/brushwork"
    }

    fn schema(&self) -> TargetSchema {
        brushwork_target_schema()
    }

    fn capabilities(&self) -> EngineCapabilities {
        brushwork_capabilities()
    }

    fn compile(&self, graph: &PcGraph) -> Result<EngineCompileOutput, String> {
        let book = lower_book(graph, None)?;
        let nodes = book
            .entities
            .keys()
            .map(|id| RenderedNode {
                id: format!("entity:{id}"),
                source_id: id.to_string(),
                instance_id: None,
                label: id.to_string(),
                kind: "brushwork:entity".to_string(),
                mount_target: None,
                children: Vec::new(),
            })
            .collect();
        let payload = serde_json::to_value(&book)
            .map_err(|e| format!("serialize dotwork/brushwork payload: {e}"))?;
        Ok(EngineCompileOutput {
            target_id: "dotwork/brushwork".to_string(),
            capabilities: self.capabilities(),
            nodes,
            payload,
        })
    }
}

/// Dotwork React/HTML mount codegen mapping cross-target mounts to `<DotworkCanvas />`.
pub fn dotwork_mount_codegen() -> MountCodegen {
    MountCodegen {
        react_import: "@dotwork/player/react".to_string(),
        react_component: "DotworkCanvas".to_string(),
        html_tag: "dotwork-canvas".to_string(),
    }
}

/// Build an [`EngineRegistry`] populated with `html`, `dotwork/skin`, and `dotwork/brushwork`.
pub fn dotwork_engine_registry() -> EngineRegistry {
    let mut reg = EngineRegistry::new();
    reg.register(Box::new(HtmlTargetEngine));
    reg.register(Box::new(SkinTargetEngine));
    reg.register(Box::new(BrushworkTargetEngine));
    reg
}
