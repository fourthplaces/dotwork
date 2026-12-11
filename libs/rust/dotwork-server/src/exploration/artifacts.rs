//! Scoped, content-addressed artifact store for isolated creative exploration.
//!
//! Strictly quarantined from live project `sources/*`, `assets/*`, and production exports.
//! Enforces workspace boundaries so one workspace can never read another workspace's private
//! candidate artifacts or checkpoints.

use std::collections::HashMap;

use parking_lot::RwLock;
use sha2::{Digest, Sha256};

use super::protocol::{ArtifactRef, ArtifactRole};

#[derive(Debug, Clone)]
pub struct StoredArtifact {
    pub workspace_id: String,
    pub digest: String,
    pub filename: String,
    pub media_type: String,
    pub role: ArtifactRole,
    pub format: String,
    pub format_version: u32,
    pub requires: Vec<String>,
    pub bytes: Vec<u8>,
}

/// Thread-safe, workspace-isolated content-addressed artifact store.
#[derive(Debug, Default)]
pub struct ExplorationArtifactStore {
    entries: RwLock<HashMap<(String, String), StoredArtifact>>,
}

impl ExplorationArtifactStore {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn compute_digest(bytes: &[u8]) -> String {
        let mut hasher = Sha256::new();
        hasher.update(bytes);
        let out = hasher.finalize();
        let mut hex = String::with_capacity(64);
        for b in out {
            use std::fmt::Write as _;
            let _ = write!(&mut hex, "{b:02x}");
        }
        hex
    }

    #[allow(clippy::too_many_arguments)]
    pub fn put(
        &self,
        workspace_id: &str,
        bytes: &[u8],
        filename: &str,
        media_type: &str,
        role: ArtifactRole,
        format: &str,
        format_version: u32,
        requires: Vec<String>,
    ) -> ArtifactRef {
        let digest = Self::compute_digest(bytes);
        let key = (workspace_id.to_string(), digest.clone());
        let artifact_ref = ArtifactRef {
            digest: digest.clone(),
            media_type: media_type.to_string(),
            byte_length: bytes.len(),
            role,
            format: format.to_string(),
            format_version,
            requires: requires.clone(),
        };
        let mut guard = self.entries.write();
        guard.entry(key).or_insert_with(|| StoredArtifact {
            workspace_id: workspace_id.to_string(),
            digest,
            filename: filename.to_string(),
            media_type: media_type.to_string(),
            role,
            format: format.to_string(),
            format_version,
            requires,
            bytes: bytes.to_vec(),
        });
        artifact_ref
    }

    pub fn get(&self, workspace_id: &str, digest: &str) -> Option<StoredArtifact> {
        self.entries
            .read()
            .get(&(workspace_id.to_string(), digest.to_string()))
            .cloned()
    }

    pub fn len_for_workspace(&self, workspace_id: &str) -> usize {
        self.entries
            .read()
            .keys()
            .filter(|(ws, _)| ws == workspace_id)
            .count()
    }
}
