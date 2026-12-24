//! Durable, crash-recoverable host-disk publisher backed by `shared/rust/durable` (`sqlite`).
//!
//! Replaces hand-rolled `disk-tx/pending.json` 2PC staging with an idempotent, journaled
//! `durable::Engine` persisted in SQLite WAL:
//! - Rejects any path traversal or symlink escape outside `canonical_project_root`.
//! - Writes files via atomic temp file + `sync_all()` + `rename()` in the destination directory.
//! - Uses deterministic UUIDv5 idempotency keys per `(workspace_id, batch_id)` so replay after
//!   a crash mid-publish converges cleanly to the exact committed bytes!

use std::collections::BTreeMap;
use std::fs::{self, OpenOptions};
use std::io::Write;
use std::path::{Component, Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;

use clock::Clock;
use dotwork_workspace_core::{sha256_hex, HostDiskState, WorkspacePath};
use durable::{durable as durable_builder, sqlite_store, Ctx, Engine, Event, Key, Outcome, Status};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

use crate::error::StoreError;

/// Fixed UUIDv5 namespace for deterministic idempotent host-publish keys.
const PUBLISH_KEY_NS: Uuid = Uuid::from_bytes([
    0x64, 0x6f, 0x74, 0x77, 0x6f, 0x72, 0x6b, 0x2d, 0x70, 0x75, 0x62, 0x6c, 0x69, 0x73, 0x68, 0x31,
]);

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "op", rename_all = "camelCase")]
pub enum HostPublishOp {
    Write {
        workspace_path: WorkspacePath,
        rel_host_path: String,
        bytes: Vec<u8>,
        sha256: String,
        /// Exact prior host-file SHA-256 captured at commit time (`None` = file expected absent).
        /// Enforced during outbox delivery/recovery so a newer external developer edit made while
        /// the daemon was crashed is NEVER silently overwritten (kills C6 audit P0-10!).
        #[serde(default, skip_serializing_if = "Option::is_none")]
        expected_prior_sha256: Option<String>,
    },
    Delete {
        workspace_path: WorkspacePath,
        rel_host_path: String,
        /// Exact prior host-file SHA-256 captured at commit time (`None` = file expected absent).
        #[serde(default, skip_serializing_if = "Option::is_none")]
        expected_prior_sha256: Option<String>,
    },
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PublishHostBatchEvent {
    pub batch_id: String,
    pub ops: Vec<HostPublishOp>,
}

impl Event for PublishHostBatchEvent {
    const NAME: &'static str = "dotwork.workspace.publish_host_batch.v1";
}

#[derive(Clone)]
pub struct PublisherDeps {
    canonical_root: Arc<PathBuf>,
}

/// Safely resolve `rel_host_path` inside `canonical_root`, rejecting `..`, absolute paths, and
/// symlinks at every path segment (both existing parents and leaf).
pub fn resolve_safe_host_path(
    canonical_root: &Path,
    rel_host_path: &str,
) -> Result<PathBuf, StoreError> {
    let trimmed = rel_host_path.trim().replace('\\', "/");
    if trimmed.is_empty() || trimmed.starts_with('/') {
        return Err(StoreError::PathEscape {
            path: rel_host_path.to_string(),
            root: canonical_root.to_path_buf(),
        });
    }
    let rel = Path::new(&trimmed);
    let mut cur = canonical_root.to_path_buf();
    for comp in rel.components() {
        match comp {
            Component::Normal(seg) => {
                cur.push(seg);
                if let Ok(meta) = fs::symlink_metadata(&cur) {
                    if meta.file_type().is_symlink() {
                        return Err(StoreError::PathEscape {
                            path: rel_host_path.to_string(),
                            root: canonical_root.to_path_buf(),
                        });
                    }
                }
            }
            _ => {
                return Err(StoreError::PathEscape {
                    path: rel_host_path.to_string(),
                    root: canonical_root.to_path_buf(),
                });
            }
        }
    }
    if !cur.starts_with(canonical_root) {
        return Err(StoreError::PathEscape {
            path: rel_host_path.to_string(),
            root: canonical_root.to_path_buf(),
        });
    }
    Ok(cur)
}

fn atomic_write_file(dst: &Path, bytes: &[u8]) -> Result<(), std::io::Error> {
    let parent = dst.parent().ok_or_else(|| {
        std::io::Error::new(std::io::ErrorKind::InvalidInput, "destination has no parent")
    })?;
    fs::create_dir_all(parent)?;
    let tmp_name = format!(
        ".dotwork-tmp-{}-{}",
        std::process::id(),
        Uuid::new_v4().simple()
    );
    let tmp_path = parent.join(tmp_name);
    {
        let mut f = OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&tmp_path)?;
        f.write_all(bytes)?;
        f.sync_all()?;
    }
    if let Err(e) = fs::rename(&tmp_path, dst) {
        let _ = fs::remove_file(&tmp_path);
        return Err(e);
    }
    #[cfg(unix)]
    if let Ok(dir_f) = fs::File::open(parent) {
        let _ = dir_f.sync_all();
    }
    Ok(())
}

#[durable::handler(name = "dotwork.host_disk_apply", max_attempts = 5)]
async fn apply_host_publish_batch(
    event: Arc<PublishHostBatchEvent>,
    ctx: Ctx<PublisherDeps>,
) -> Result<(), durable::Failure> {
    let root = ctx.deps.canonical_root.clone();
    for op in &event.ops {
        match op {
            HostPublishOp::Write {
                rel_host_path,
                bytes,
                sha256,
                expected_prior_sha256,
                ..
            } => {
                let actual = sha256_hex(bytes);
                if &actual != sha256 {
                    return Err(durable::Failure::permanent(format!(
                        "publish payload hash mismatch for {rel_host_path}"
                    )));
                }
                let dst = resolve_safe_host_path(&root, rel_host_path)
                    .map_err(|e| durable::Failure::permanent(e.to_string()))?;
                // C6 audit (`P0-10`): Guard against overwriting newer external edits during crash
                // recovery while remaining 100% idempotent when replaying already-applied bytes!
                let current_hash = match fs::read(&dst) {
                    Ok(cur) => Some(sha256_hex(&cur)),
                    Err(e) if e.kind() == std::io::ErrorKind::NotFound => None,
                    Err(e) => return Err(durable::Failure::retryable(e.to_string())),
                };
                if current_hash.as_deref() == Some(sha256.as_str()) {
                    // Already converged to the exact committed bytes (idempotent replay).
                    continue;
                }
                if current_hash != *expected_prior_sha256 {
                    return Err(durable::Failure::permanent(format!(
                        "refusing outbox clobber for `{rel_host_path}`: host disk changed externally since commit"
                    )));
                }
                atomic_write_file(&dst, bytes)
                    .map_err(|e| durable::Failure::retryable(e.to_string()))?;
            }
            HostPublishOp::Delete {
                rel_host_path,
                expected_prior_sha256,
                ..
            } => {
                let dst = resolve_safe_host_path(&root, rel_host_path)
                    .map_err(|e| durable::Failure::permanent(e.to_string()))?;
                let current_hash = match fs::read(&dst) {
                    Ok(cur) => Some(sha256_hex(&cur)),
                    Err(e) if e.kind() == std::io::ErrorKind::NotFound => None,
                    Err(e) => return Err(durable::Failure::retryable(e.to_string())),
                };
                if current_hash.is_none() {
                    // Already deleted (idempotent replay).
                    continue;
                }
                if current_hash != *expected_prior_sha256 {
                    return Err(durable::Failure::permanent(format!(
                        "refusing outbox delete for `{rel_host_path}`: host disk changed externally since commit"
                    )));
                }
                match fs::remove_file(&dst) {
                    Ok(()) => {}
                    Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
                    Err(e) => return Err(durable::Failure::retryable(e.to_string())),
                }
            }
        }
    }
    Ok(())
}

/// Snapshot of pre-publish and post-publish [`HostDiskState`] for beat provenance recording
/// (covering BOTH `.pc` and non-`.pc` files uniformly!).
#[derive(Debug, Clone)]
pub struct HostPublishReport {
    pub prev_disk_images: BTreeMap<WorkspacePath, HostDiskState>,
    pub written_images: BTreeMap<WorkspacePath, HostDiskState>,
}

/// Crash-recoverable durable host-disk publisher owning a `durable::Engine` on SQLite WAL.
pub struct HostDiskPublisher {
    canonical_root: Arc<PathBuf>,
    engine: Engine<PublisherDeps>,
}

impl HostDiskPublisher {
    /// Start the SQLite-backed `durable::Engine` at `durable_db_path`, automatically resuming any
    /// previously admitted unfinished publish batches from prior crashes!
    pub async fn start(
        canonical_root: PathBuf,
        durable_db_path: impl AsRef<Path>,
        clock: Clock,
    ) -> Result<Self, StoreError> {
        if let Some(parent) = durable_db_path.as_ref().parent() {
            fs::create_dir_all(parent)?;
        }
        let store = sqlite_store(durable_db_path, clock)?;
        let root_arc = Arc::new(canonical_root);
        let deps = PublisherDeps {
            canonical_root: root_arc.clone(),
        };
        let engine = durable_builder(store, deps)
            .deployment("dotwork-workspace-store-v1")
            .concurrency(1)
            .handle(apply_host_publish_batch)
            .start()
            .await?;
        Ok(Self {
            canonical_root: root_arc,
            engine,
        })
    }

    /// Pre-validate EVERY path and payload hash, capture exact pre-mutation and post-mutation
    /// host disk images for ALL paths (both `.pc` and non-`.pc`), AND stamp `expected_prior_sha256`
    /// onto every `HostPublishOp` BEFORE committing the SQLite ledger + transactional outbox!
    pub fn prepare_batch(
        &self,
        ops: &mut [HostPublishOp],
    ) -> Result<HostPublishReport, StoreError> {
        let mut prev_disk_images = BTreeMap::new();
        let mut written_images = BTreeMap::new();

        for op in ops.iter_mut() {
            let (ws_path, rel_host) = match op {
                HostPublishOp::Write {
                    workspace_path,
                    rel_host_path,
                    bytes,
                    sha256,
                    ..
                } => {
                    let actual = sha256_hex(bytes);
                    if &actual != sha256 {
                        return Err(StoreError::CorruptState(format!(
                            "publish payload hash mismatch for {rel_host_path}"
                        )));
                    }
                    (workspace_path.clone(), rel_host_path.clone())
                }
                HostPublishOp::Delete {
                    workspace_path,
                    rel_host_path,
                    ..
                } => (workspace_path.clone(), rel_host_path.clone()),
            };
            let dst = resolve_safe_host_path(&self.canonical_root, &rel_host)?;
            let canonical_dst = dst.to_string_lossy().into_owned();

            let prior_hash = match fs::read(&dst) {
                Ok(existing) => {
                    let h = sha256_hex(&existing);
                    prev_disk_images.insert(
                        ws_path.clone(),
                        HostDiskState::published(&canonical_dst, existing),
                    );
                    Some(h)
                }
                Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
                    prev_disk_images.insert(
                        ws_path.clone(),
                        HostDiskState::published_deleted(&canonical_dst),
                    );
                    None
                }
                Err(e) => return Err(StoreError::Io(e)),
            };

            match op {
                HostPublishOp::Write {
                    bytes,
                    expected_prior_sha256,
                    ..
                } => {
                    *expected_prior_sha256 = prior_hash;
                    written_images.insert(
                        ws_path.clone(),
                        HostDiskState::published(&canonical_dst, bytes.clone()),
                    );
                }
                HostPublishOp::Delete {
                    expected_prior_sha256,
                    ..
                } => {
                    *expected_prior_sha256 = prior_hash;
                    written_images.insert(
                        ws_path.clone(),
                        HostDiskState::published_deleted(&canonical_dst),
                    );
                }
            }
        }

        Ok(HostPublishReport {
            prev_disk_images,
            written_images,
        })
    }

    /// Deliver an ALREADY-COMMITTED outbox batch idempotently via `durable::Engine` using a
    /// deterministic UUIDv5 key derived from `batch_id`, waiting until settled completion.
    pub async fn deliver_committed_batch(
        &self,
        batch_id: &str,
        ops: Vec<HostPublishOp>,
    ) -> Result<(), StoreError> {
        if ops.is_empty() {
            return Ok(());
        }

        let key = Key::from_uuid(Uuid::new_v5(&PUBLISH_KEY_NS, batch_id.as_bytes()));
        let receipt = self
            .engine
            .emit_with_key(
                PublishHostBatchEvent {
                    batch_id: batch_id.to_string(),
                    ops,
                },
                key,
            )
            .await?;

        // Wait until settled cleanly (fast polling since SQLite local execution completes in <5ms).
        for _ in 0..200 {
            match self.engine.status(receipt.key).await? {
                Status::Settled(Outcome::Succeeded) => {
                    return Ok(());
                }
                Status::Settled(Outcome::Failed) => {
                    return Err(StoreError::Io(std::io::Error::other(format!(
                        "durable host publish batch `{batch_id}` failed"
                    ))));
                }
                Status::Running => {
                    tokio::time::sleep(Duration::from_millis(10)).await;
                }
            }
        }
        Err(StoreError::Io(std::io::Error::new(
            std::io::ErrorKind::TimedOut,
            format!("timed out waiting for durable host publish batch `{batch_id}`"),
        )))
    }

    /// Convenience helper combining pre-validation + delivery for callers without a SQLite outbox.
    pub async fn publish_batch(
        &self,
        batch_id: &str,
        mut ops: Vec<HostPublishOp>,
    ) -> Result<HostPublishReport, StoreError> {
        let report = self.prepare_batch(&mut ops)?;
        self.deliver_committed_batch(batch_id, ops).await?;
        Ok(report)
    }
}
