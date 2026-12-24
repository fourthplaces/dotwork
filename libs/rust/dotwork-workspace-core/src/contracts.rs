//! Pure, zero-I/O domain contracts shared across `dotwork-workspace-core`,
//! `dotwork-workspace-store`, and `dotwork-server`.
//!
//! Contains plain data types and pure reachability traits (zero `std::fs`, zero `SystemTime`,
//! zero `paperclip`, zero `dotwork-server` dependencies — strictly Wall 15f compliant).

use std::collections::{BTreeMap, BTreeSet};
use std::path::PathBuf;

use serde::{Deserialize, Serialize};
use serde_json::Value;

/// Initial `main_rev` for a newly opened workspace (1-based).
pub const INITIAL_MAIN_REV: u64 = 1;
/// Initial `epoch` for a newly opened workspace (`sessions/mod.rs:2994`, `multiplayer_live_stress.rs:379`).
pub const INITIAL_EPOCH: u64 = 1;
/// Initial `retained_rev_floor` for a newly opened workspace.
pub const INITIAL_RETAINED_REV_FLOOR: u64 = 0;

/// Physical backing layout of a workspace, preserving independent namespace roots
/// (`code_root_dir`, `engines_root_dir`, `pc_allowed_dirs`) across project types.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "camelCase")]
pub enum WorkspaceBacking {
    ProjectDir {
        project_root: PathBuf,
        manifest_path: PathBuf,
        pc_allowed_dirs: Vec<PathBuf>,
        code_root_dir: Option<PathBuf>,
        engines_root_dir: Option<PathBuf>,
        persist_dir: PathBuf,
        allowed_roots: Vec<PathBuf>,
    },
    SinglePcFile {
        entry_file: PathBuf,
        common_pc_root: PathBuf,
        code_root_dir: Option<PathBuf>,
        engines_root_dir: Option<PathBuf>,
        persist_dir: PathBuf,
        allowed_roots: Vec<PathBuf>,
    },
    PackedDotprojArchive {
        archive_path: PathBuf,
        persist_dir: PathBuf,
    },
    InlineBase64Archive {
        persist_dir: Option<PathBuf>,
    },
    MemoryOnly,
}

impl WorkspaceBacking {
    pub fn persist_dir(&self) -> Option<&PathBuf> {
        match self {
            Self::ProjectDir { persist_dir, .. }
            | Self::SinglePcFile { persist_dir, .. }
            | Self::PackedDotprojArchive { persist_dir, .. } => Some(persist_dir),
            Self::InlineBase64Archive { persist_dir } => persist_dir.as_ref(),
            Self::MemoryOnly => None,
        }
    }

    pub fn is_archive(&self) -> bool {
        matches!(
            self,
            Self::PackedDotprojArchive { .. } | Self::InlineBase64Archive { .. }
        )
    }
}

/// Typed per-path disk freshness expectation emitted by every host-writing planner.
/// Unmatched non-overwrite expectations produce a terminal `ExternalDiskDrift` rejection
/// (never silently refreshed and retried!).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "camelCase")]
pub enum DiskExpectation {
    /// Default Take/Navigate guard: locked disk SHA (or `"__MISSING__"`) must match baseline.
    Baseline(String),
    /// Qualifying full-graph merge guard (`live_draft.rs:4380–4412`): accepts disk matching
    /// EITHER the Take baseline OR the `main` head used in the merge.
    MergedAgainst {
        baseline_sha: String,
        main_head_sha: String,
    },
    /// Cooperating 3-way disk merge guard (`channel_ops/disk.rs:698–705`): matches the
    /// just-observed external disk content.
    ObservedInput(String),
    /// Explicit `allowDiskOverwrite == true` (`live_draft.rs:4365`): permits overwriting
    /// drifted bytes WHILE capturing the locked before-image for Undo restoration.
    ExplicitOverwrite,
}

impl DiskExpectation {
    /// Returns true if the locked on-disk fingerprint (`"__MISSING__"` or SHA-256 hex) satisfies
    /// this expectation.
    pub fn is_satisfied_by(&self, locked_disk_fp: &str) -> bool {
        match self {
            Self::Baseline(expected) | Self::ObservedInput(expected) => expected == locked_disk_fp,
            Self::MergedAgainst {
                baseline_sha,
                main_head_sha,
            } => baseline_sha == locked_disk_fp || main_head_sha == locked_disk_fp,
            Self::ExplicitOverwrite => true,
        }
    }
}

/// Content-addressed slot asset reference preserving MIME type alongside CAS SHA-256.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SlotAssetRef {
    pub media_type: String,
    pub sha256: String,
}

/// Durable, UID-keyed design catalog entry stored inside [`DesignMembership::Explicit`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DesignMemberRef {
    pub uid: String,
    pub id: String,
    pub name: String,
    pub file: String,
    pub asset_sha256: String,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub slot_assets: BTreeMap<String, SlotAssetRef>,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub authored_drivers: BTreeMap<String, Value>,
}

/// Versioned design catalog membership inside `ProjectMetaState`.
///
/// `LegacyUnspecified` is skipped during serialization so v1 `TreeSnapshot::compute_hash()`
/// digests remain 100% byte-identical! `Explicit` is minted ONLY on explicit design-catalog
/// writes (`DesignCatalogPlan`).
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "camelCase")]
pub enum DesignMembership {
    #[default]
    LegacyUnspecified,
    Explicit {
        members: Vec<DesignMemberRef>,
    },
}

impl DesignMembership {
    pub fn is_legacy(&self) -> bool {
        matches!(self, Self::LegacyUnspecified)
    }

    pub fn collect_blob_hashes(&self, out: &mut BTreeSet<String>) {
        if let Self::Explicit { members } = self {
            for m in members {
                if !m.asset_sha256.is_empty() {
                    out.insert(m.asset_sha256.clone());
                }
                for slot in m.slot_assets.values() {
                    if !slot.sha256.is_empty() {
                        out.insert(slot.sha256.clone());
                    }
                }
            }
        }
    }
}

/// Explicit status when resolving a historical design reference.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "status", rename_all = "camelCase")]
pub enum DesignAssetStatus {
    Resolved { uid: String, asset_sha256: String },
    UnavailableLegacyAsset { design_id: String },
}

/// Beat-keyed companion file provenance stored inside `PersistedDraftMeta::companion_states`
/// (NEVER inside `TreeSnapshot`, avoiding tree-hash drift after Phase 3 receipts!).
///
/// `Absent` is omitted from persisted maps so ordinary `.pc` Keeps without companions stay v1.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "state", rename_all = "camelCase")]
pub enum CompanionFileState {
    Absent,
    Generated {
        content_sha256: String,
        source_fingerprint: String,
    },
    ExternallyModified {
        observed_sha256: String,
    },
    IntentionallyRemoved,
}

impl CompanionFileState {
    pub fn is_absent(&self) -> bool {
        matches!(self, Self::Absent)
    }

    pub fn generated_blob_sha(&self) -> Option<&str> {
        match self {
            Self::Generated { content_sha256, .. } if !content_sha256.is_empty() => {
                Some(content_sha256.as_str())
            }
            _ => None,
        }
    }
}

/// Persisted visibility scope for a history ref (`refsV2`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "camelCase")]
pub enum RefVisibility {
    Public,
    ActorPrivate {
        owner: String,
    },
    SessionScoped {
        owner: String,
        channel_session_id: String,
    },
    /// Ownerless legacy v1 `explore/*` refs: hidden from all ordinary readers
    /// (visible only to `TrustedLocalCaller` / explicit admin inspection).
    SystemHidden,
}

impl Default for RefVisibility {
    fn default() -> Self {
        Self::Public
    }
}

impl RefVisibility {
    pub fn is_public(&self) -> bool {
        matches!(self, Self::Public)
    }
}

/// Structural v2 ref entry written under `head.json`'s `"refsV2"` key (omitting legacy `"refs"`
/// so older `f46bbeb4` binaries fail closed instead of stripping visibility fields).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RefEntryV2 {
    pub beat_id: String,
    pub visibility: RefVisibility,
}

/// Persisted visibility scope for an individual history beat.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "camelCase")]
pub enum BeatVisibility {
    Public,
    ActorPrivate {
        owner: String,
    },
    SessionScoped {
        owner: String,
        channel_session_id: String,
    },
    SystemHidden,
}

impl Default for BeatVisibility {
    fn default() -> Self {
        Self::Public
    }
}

impl BeatVisibility {
    pub fn is_public(&self) -> bool {
        matches!(self, Self::Public)
    }
}

/// Disclosure policy on BOTH `parent_id` (`parent_disclosure`) AND each `merge_parents` edge.
/// Unauthorized readers NEVER traverse `PrivateProvenance` edges and NEVER observe private
/// parent beat IDs, hop counts, or `ops[].before` / `meta_before` / `authored_meta_before`!
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "camelCase")]
pub enum EdgeDisclosure {
    PublicAncestry,
    PrivateProvenance { owner: String },
    SystemHiddenProvenance,
}

impl Default for EdgeDisclosure {
    fn default() -> Self {
        Self::PublicAncestry
    }
}

impl EdgeDisclosure {
    pub fn is_public(&self) -> bool {
        matches!(self, Self::PublicAncestry)
    }

    /// Combine two edge disclosures along a collapsed compaction path, inheriting the most
    /// restrictive disclosure so compaction can never downgrade private provenance to public!
    pub fn most_restrictive(a: &Self, b: &Self) -> Self {
        match (a, b) {
            (Self::SystemHiddenProvenance, _) | (_, Self::SystemHiddenProvenance) => {
                Self::SystemHiddenProvenance
            }
            (Self::PrivateProvenance { owner }, _) | (_, Self::PrivateProvenance { owner }) => {
                Self::PrivateProvenance {
                    owner: owner.clone(),
                }
            }
            (Self::PublicAncestry, Self::PublicAncestry) => Self::PublicAncestry,
        }
    }
}

/// Strict allowlist public step descriptor (replaces raw `_ => params.clone()` passthrough).
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PublicStepDto {
    pub op_kind: String,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub touched_paths: Vec<String>,
}

/// Private audit record attached ONLY for the originating actor (never serialized into public
/// history beats, public room logs, or public manifests).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PrivateAuditAttachment {
    pub owner_principal_id: String,
    pub source_proposal_id: String,
    pub original_label: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub rationale: Option<String>,
}

/// Planning-time declassification bundle produced whenever a private proposal, private Take,
/// or private exploration candidate is applied or promoted.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DeclassifiedDescriptions {
    pub public_summary: String,
    pub public_tx_group_id: String,
    pub public_step_meta: PublicStepDto,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub actor_audit: Option<PrivateAuditAttachment>,
}

/// Authoritative Bucket 1 counters matching the Counter & Identity Transition Matrix.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AuthoritativeCounters {
    pub main_rev: u64,
    pub epoch: u64,
    pub persisted_draft_generation: u64,
    pub persisted_drafts_hydrated: bool,
    pub persisted_draft_head_exists: bool,
    pub persisted_draft_needs_full_rewrite: bool,
}

impl Default for AuthoritativeCounters {
    fn default() -> Self {
        Self {
            main_rev: INITIAL_MAIN_REV,
            epoch: INITIAL_EPOCH,
            persisted_draft_generation: 0,
            persisted_drafts_hydrated: false,
            persisted_draft_head_exists: false,
            persisted_draft_needs_full_rewrite: false,
        }
    }
}

/// Pure reachability trait implemented by `TreeSnapshot`, `HistoryBeat`, and `GraphHistoryStore`
/// inside `dotwork-server::history_engine` without creating a reverse dependency on `dotwork-server`.
pub trait ReachableBlobs {
    fn collect_reachable_blobs(&self, out: &mut BTreeSet<String>);

    fn reachable_blobs(&self) -> BTreeSet<String> {
        let mut out = BTreeSet::new();
        self.collect_reachable_blobs(&mut out);
        out
    }
}

/// Pure reader-authorized reachability trait for filtering blobs/beats by `ReaderContext`.
pub trait AuthorizedReachability {
    fn collect_authorized_blobs(
        &self,
        reader: &crate::auth::ReaderContext,
        out: &mut BTreeSet<String>,
    );

    fn is_blob_authorized(&self, reader: &crate::auth::ReaderContext, sha256: &str) -> bool {
        let mut allowed = BTreeSet::new();
        self.collect_authorized_blobs(reader, &mut allowed);
        allowed.contains(sha256)
    }
}
