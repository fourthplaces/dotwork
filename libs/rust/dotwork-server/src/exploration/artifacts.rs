//! Scoped, content-addressed artifact store for isolated creative exploration.
//!
//! Strictly quarantined from live project `sources/*`, `assets/*`, and production exports.
//! Enforces workspace boundaries so one workspace can never read another workspace's private
//! candidate artifacts or checkpoints. Supports optional durable disk CAS persistence with
//! SHA-256 integrity verification on cold read so server restarts never lose candidate assets.

use std::collections::HashMap;
use std::path::PathBuf;

use parking_lot::RwLock;
use serde::{Deserialize, Serialize};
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

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct StoredArtifactMeta {
    workspace_id: String,
    digest: String,
    filename: String,
    media_type: String,
    role: ArtifactRole,
    format: String,
    format_version: u32,
    requires: Vec<String>,
}

fn sanitize_path_segment(raw: &str) -> String {
    let clean: String = raw
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '.') {
                c
            } else {
                '_'
            }
        })
        .collect();
    if clean.is_empty() || clean == "." || clean == ".." {
        "default".to_string()
    } else {
        clean
    }
}

/// Thread-safe, workspace-isolated content-addressed artifact store with optional disk CAS backing.
#[derive(Debug, Default)]
pub struct ExplorationArtifactStore {
    entries: RwLock<HashMap<(String, String), StoredArtifact>>,
    persist_root: RwLock<Option<PathBuf>>,
}

impl ExplorationArtifactStore {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn with_persist_root(root: PathBuf) -> Self {
        Self {
            entries: RwLock::new(HashMap::new()),
            persist_root: RwLock::new(Some(root)),
        }
    }

    pub fn set_persist_root(&self, root: Option<PathBuf>) {
        *self.persist_root.write() = root;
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

        let stored = StoredArtifact {
            workspace_id: workspace_id.to_string(),
            digest: digest.clone(),
            filename: filename.to_string(),
            media_type: media_type.to_string(),
            role,
            format: format.to_string(),
            format_version,
            requires: requires.clone(),
            bytes: bytes.to_vec(),
        };

        if let Some(root) = self.persist_root.read().clone() {
            let dir = root.join("blobs").join(sanitize_path_segment(workspace_id));
            if std::fs::create_dir_all(&dir).is_ok() {
                let bin_path = dir.join(format!("{digest}.bin"));
                let meta_path = dir.join(format!("{digest}.meta.json"));
                if !bin_path.exists() {
                    let tmp_bin = dir.join(format!("{digest}.bin.tmp"));
                    if std::fs::write(&tmp_bin, bytes).is_ok() {
                        let _ = std::fs::rename(&tmp_bin, &bin_path);
                    }
                }
                if !meta_path.exists() {
                    let meta = StoredArtifactMeta {
                        workspace_id: workspace_id.to_string(),
                        digest: digest.clone(),
                        filename: filename.to_string(),
                        media_type: media_type.to_string(),
                        role,
                        format: format.to_string(),
                        format_version,
                        requires,
                    };
                    if let Ok(meta_bytes) = serde_json::to_vec(&meta) {
                        let tmp_meta = dir.join(format!("{digest}.meta.json.tmp"));
                        if std::fs::write(&tmp_meta, &meta_bytes).is_ok() {
                            let _ = std::fs::rename(&tmp_meta, &meta_path);
                        }
                    }
                }
            }
        }

        let mut guard = self.entries.write();
        guard.entry(key).or_insert(stored);
        artifact_ref
    }

    pub fn get(&self, workspace_id: &str, digest: &str) -> Option<StoredArtifact> {
        if let Some(hit) = self
            .entries
            .read()
            .get(&(workspace_id.to_string(), digest.to_string()))
            .cloned()
        {
            return Some(hit);
        }

        // Cold restart fallback: hydrate from disk CAS & verify SHA-256 digest!
        let root = self.persist_root.read().clone()?;
        let safe_digest = sanitize_path_segment(digest);
        let dir = root.join("blobs").join(sanitize_path_segment(workspace_id));
        let bin_path = dir.join(format!("{safe_digest}.bin"));
        let meta_path = dir.join(format!("{safe_digest}.meta.json"));
        let bytes = std::fs::read(&bin_path).ok()?;
        if Self::compute_digest(&bytes) != digest {
            return None;
        }
        let meta_bytes = std::fs::read(&meta_path).ok()?;
        let meta: StoredArtifactMeta = serde_json::from_slice(&meta_bytes).ok()?;
        if meta.workspace_id != workspace_id || meta.digest != digest {
            return None;
        }
        let hydrated = StoredArtifact {
            workspace_id: meta.workspace_id,
            digest: meta.digest,
            filename: meta.filename,
            media_type: meta.media_type,
            role: meta.role,
            format: meta.format,
            format_version: meta.format_version,
            requires: meta.requires,
            bytes,
        };
        self.entries
            .write()
            .insert((workspace_id.to_string(), digest.to_string()), hydrated.clone());
        Some(hydrated)
    }

    pub fn len_for_workspace(&self, workspace_id: &str) -> usize {
        self.entries
            .read()
            .keys()
            .filter(|(ws, _)| ws == workspace_id)
            .count()
    }
}
