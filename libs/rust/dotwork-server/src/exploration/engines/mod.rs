//! Built-in and schema-driven [`CreativeEngine`] implementations.
//!
//! Each engine is completely encapsulated behind `describe` + `explore` and communicates
//! strictly through [`crate::exploration::HostCapabilities`].

pub mod brushwork;
pub mod brushwork_hero;
pub mod html;
pub mod remote;
pub mod schema_agent;

use std::sync::Arc;

pub use brushwork::BrushworkCreativeEngine;
pub use html::{extract_pc_structural_signature, HtmlCreativeEngine};
pub use remote::{RemoteCreativeEngine, RemoteInlineArtifact, RemoteWorkerFrame};
pub use schema_agent::SchemaAgentCreativeEngine;

use super::service::CreativeEngineRegistry;

/// Register all default built-in creative engines (`dotwork/brushwork`, `html`).
/// Custom engines (`custom/lottie`, `engines/<name>/schema.json`, remote workers) register
/// dynamically into the exact same [`CreativeEngineRegistry`] with zero core changes.
pub fn register_default_creative_engines(registry: &CreativeEngineRegistry) {
    registry.register(Arc::new(BrushworkCreativeEngine::new()));
    registry.register(Arc::new(HtmlCreativeEngine::new()));
}
