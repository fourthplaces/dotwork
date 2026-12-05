//! Common Rust trait and registry for Paperclip rendering engines.

use std::collections::BTreeMap;

use paperclip::{PcGraph, TargetSchema, TargetSchemaRegistry};

use crate::generic::lower_generic_json;
use crate::protocol::{EngineCapabilities, EngineCompileOutput};

/// Trait implemented by every Paperclip target output engine
/// (`paperclip-html`, `dotwork-paperclip`, or custom renderers).
pub trait PaperclipTargetEngine: Send + Sync {
    fn target_id(&self) -> &str;
    fn schema(&self) -> TargetSchema;
    fn capabilities(&self) -> EngineCapabilities;
    fn compile(&self, graph: &PcGraph) -> Result<EngineCompileOutput, String>;
}

/// Unified target-agnostic registry of Paperclip target engines + JSON-only custom schemas.
#[derive(Default)]
pub struct EngineRegistry {
    engines: BTreeMap<String, Box<dyn PaperclipTargetEngine>>,
    json_schemas: BTreeMap<String, TargetSchema>,
}

impl EngineRegistry {
    pub fn new() -> Self {
        Self::default()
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
        let mut out: Vec<EngineCapabilities> =
            self.engines.values().map(|e| e.capabilities()).collect();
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
        let mut reg = TargetSchemaRegistry::new();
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
