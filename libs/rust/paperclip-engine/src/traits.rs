//! Common Rust trait and registry for Paperclip rendering engines.

use std::collections::BTreeMap;

use paperclip::{html_target_schema, lower_html_css, PcGraph, TargetSchema, TargetSchemaRegistry};

use crate::generic::lower_generic_json;
use crate::html_diff::build_html_rendered_tree;
use crate::protocol::{html_capabilities, EngineCapabilities, EngineCompileOutput};

/// Trait implemented by every first-party or custom Rust Paperclip target engine
/// (`html`, `dotwork/skin`, `dotwork/brushwork`, etc.).
pub trait PaperclipTargetEngine: Send + Sync {
    fn target_id(&self) -> &str;
    fn schema(&self) -> TargetSchema;
    fn capabilities(&self) -> EngineCapabilities;
    fn compile(&self, graph: &PcGraph) -> Result<EngineCompileOutput, String>;
}

/// Built-in HTML / CSS / React target engine.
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

/// Unified server/CLI/WASM registry of Paperclip target engines + JSON-only custom schemas.
pub struct EngineRegistry {
    engines: BTreeMap<String, Box<dyn PaperclipTargetEngine>>,
    json_schemas: BTreeMap<String, TargetSchema>,
}

impl Default for EngineRegistry {
    fn default() -> Self {
        Self::builtin()
    }
}

impl EngineRegistry {
    pub fn builtin() -> Self {
        let mut reg = Self {
            engines: BTreeMap::new(),
            json_schemas: BTreeMap::new(),
        };
        reg.register(Box::new(HtmlTargetEngine));
        reg
    }

    pub fn register(&mut self, engine: Box<dyn PaperclipTargetEngine>) {
        let id = engine.target_id().to_string();
        self.json_schemas.remove(&id);
        self.engines.insert(id, engine);
    }

    /// Register a zero-Rust custom renderer via its [`TargetSchema`] JSON; graphs targeting it
    /// compile through [`lower_generic_json`].
    pub fn register_json_schema(&mut self, json: &str) -> Result<(), String> {
        let schema: TargetSchema =
            serde_json::from_str(json).map_err(|e| format!("invalid TargetSchema JSON: {e}"))?;
        self.json_schemas.insert(schema.id.clone(), schema);
        Ok(())
    }

    pub fn capabilities_list(&self) -> Vec<EngineCapabilities> {
        let mut out: Vec<EngineCapabilities> = self
            .engines
            .values()
            .map(|e| e.capabilities())
            .collect();
        for schema in self.json_schemas.values() {
            out.push(EngineCapabilities {
                target_id: schema.id.clone(),
                label: schema.label.clone(),
                supports_node_rects: true,
                supports_computed_props: true,
                supports_variants: true,
                supports_multi_surface: true,
                ..EngineCapabilities::default()
            });
        }
        out
    }

    pub fn schema_registry(&self) -> TargetSchemaRegistry {
        let mut reg = TargetSchemaRegistry::default();
        for engine in self.engines.values() {
            reg.register(engine.schema());
        }
        for schema in self.json_schemas.values() {
            reg.register(schema.clone());
        }
        reg
    }

    /// Compile any `.pc` graph using its matching registered engine, falling back to
    /// [`lower_generic_json`] for custom/JSON-registered targets.
    pub fn compile(&self, graph: &PcGraph) -> Result<EngineCompileOutput, String> {
        let doc = graph.entry_doc()?;
        let target = doc.effective_target();
        if let Some(engine) = self.engines.get(target) {
            engine.compile(graph)
        } else {
            lower_generic_json(graph)
        }
    }
}
