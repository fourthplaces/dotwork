//! Canonical `binding.evidence.v1` JSON emitter matching `docs/binding-evidence-v1.md` 1:1.

use serde::{Deserialize, Serialize};

use crate::resolve::{MountedInstanceEvidence, ResolvedEdge, ResolvedMount};
use crate::sha256::sha256_hex;

pub const BINDING_EVIDENCE_SCHEMA: &str = "binding.evidence.v1";
pub const BINDING_EVIDENCE_PRODUCER: &str = "paperclip-mount";

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ProvenanceInput {
    pub path: String,
    pub sha256: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ProvenanceBlock {
    pub inputs: Vec<ProvenanceInput>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub outputs: Vec<ProvenanceInput>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct BindingEvidenceV1 {
    pub schema: String,
    pub producer: String,
    /// Owning root `.pcm` path (also hashed inside `provenance.inputs`), matching `ui.manifest.v1`'s
    /// `source` field so `provenance.inputs` stays a pure flat `{ path, sha256 }` list across all schemas.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub source: String,
    pub component: String,
    pub target: String,
    pub complete: bool,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub pcm_components: Vec<String>,
    pub provenance: ProvenanceBlock,
    pub mounted_instances: Vec<MountedInstanceEvidence>,
    pub edges: Vec<ResolvedEdge>,
}

impl ProvenanceInput {
    pub fn from_bytes(path: impl Into<String>, bytes: &[u8]) -> Self {
        Self {
            path: path.into(),
            sha256: format!("sha256:{}", sha256_hex(bytes)),
        }
    }
}

/// Emits a canonical `binding.evidence.v1` document for one resolved root mount.
/// `pub(crate)` so external callers cannot forge `complete: true` without hashing raw bytes via
/// `compile_pcm_verified`.
pub(crate) fn emit_binding_evidence_v1(
    source: impl Into<String>,
    mount: &ResolvedMount,
    target: &str,
    pcm_components: Vec<String>,
    provenance_inputs: Vec<ProvenanceInput>,
    manifests_provenance_complete: bool,
) -> BindingEvidenceV1 {
    BindingEvidenceV1 {
        schema: BINDING_EVIDENCE_SCHEMA.to_string(),
        producer: BINDING_EVIDENCE_PRODUCER.to_string(),
        source: source.into(),
        component: mount.component.clone(),
        target: target.to_string(),
        complete: mount.manifest_verified && manifests_provenance_complete,
        pcm_components,
        provenance: ProvenanceBlock {
            inputs: provenance_inputs,
            outputs: Vec::new(),
        },
        mounted_instances: mount.mounted_instances.clone(),
        edges: mount.edges.clone(),
    }
}

pub fn render_binding_evidence_json(evidence: &BindingEvidenceV1) -> Result<String, String> {
    serde_json::to_string_pretty(evidence)
        .map(|s| format!("{s}\n"))
        .map_err(|e| format!("failed to serialize binding.evidence.v1: {e}"))
}
