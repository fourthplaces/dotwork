//! Unforgeable, basis-checked receipts built on `shared/rust/attest`.
//!
//! Replaces hand-rolled `base_rev` / `expected_beat_id` / `raw_tree_hash` string checks with
//! cryptographically canonicalized [`attest::Attestation`] tokens:
//! - [`StagedDraftReceipt`] binds a staged exploration to the exact workspace, base `rev`,
//!   canonical `.pc` target paths paired with their exact `Option<IncarnationId>` at stage time,
//!   and the full touched path set. Any deletion or delete+recreate incarnation drift is rejected
//!   automatically by [`attest::Stored::into_current`].
//! - [`PreparedKeepReceipt`] binds a Take's prepare → keep handoff to the exact `ref_name`,
//!   `draft_beat_id`, **effective** review tree SHA-256 (matching manifest + confirm + keep),
//!   current `main` tree SHA-256, unresolved conflict count, and pending deletes.
//! - [`ConfirmMetadataReceipt`] binds metadata conflict confirmation to the exact `ref_name`,
//!   `draft_beat_id`, effective review tree SHA-256, and resolved conflict paths.

use std::collections::{BTreeMap, BTreeSet};

use attest::{
    crate_name, Answer, Attestation, CrateName, Function, Question, Rejection, Stored, Versioned,
};
use serde::{Deserialize, Serialize};
use thiserror::Error;

use crate::paths::{IncarnationId, PcRelPath, WorkspacePath};
use crate::provenance::sha256_hex;

const CRATE: CrateName = crate_name!();

#[derive(Debug, Error, Clone, PartialEq, Eq)]
pub enum ReceiptError {
    #[error("attestation error: {0}")]
    Attest(String),
    #[error("receipt is stale or mismatched: {0}")]
    Stale(String),
    #[error("corrupt receipt JSON: {0}")]
    CorruptJson(String),
}

/// Canonical question capturing the exact basis of a staged exploration draft.
#[derive(Debug, Clone, PartialEq, Eq, Question)]
#[question(kind = "dotwork.workspace.staged_draft.v1", output = String)]
pub struct StagedDraftBasis {
    pub workspace_id: String,
    pub proposal_id: String,
    pub base_rev: u64,
    pub touched_paths: BTreeSet<String>,
    /// Live target `.pc` paths -> exact `Option<u64>` incarnation ID (`None` = absent on `main`).
    /// Held as `Versioned` state so any target creation, deletion, or delete+recreate incarnation
    /// bump produces a `Rejection::BasisChanged` with exact diff!
    #[question(state)]
    pub pc_incarnations: Versioned<BTreeMap<String, Option<u64>>>,
}

impl StagedDraftBasis {
    pub fn new(
        workspace_id: impl Into<String>,
        proposal_id: impl Into<String>,
        base_rev: u64,
        touched_paths: impl IntoIterator<Item = WorkspacePath>,
        pc_incarnations: BTreeMap<PcRelPath, Option<IncarnationId>>,
    ) -> Result<Self, ReceiptError> {
        let touched: BTreeSet<String> = touched_paths.into_iter().map(|p| p.into_string()).collect();
        let raw_inc: BTreeMap<String, Option<u64>> = pc_incarnations
            .into_iter()
            .map(|(k, v)| (k.into_string(), v.map(|id| id.0)))
            .collect();
        let state_digest = hash_incarnations(&raw_inc);
        let versioned = Versioned::new("pc-incarnations", state_digest, raw_inc)
            .map_err(|e| ReceiptError::Attest(e.to_string()))?;
        Ok(Self {
            workspace_id: workspace_id.into(),
            proposal_id: proposal_id.into(),
            base_rev,
            touched_paths: touched,
            pc_incarnations: versioned,
        })
    }
}

fn hash_incarnations(map: &BTreeMap<String, Option<u64>>) -> String {
    let mut buf = String::new();
    for (k, v) in map {
        buf.push_str(k);
        buf.push('=');
        match v {
            Some(id) => buf.push_str(&id.to_string()),
            None => buf.push_str("absent"),
        }
        buf.push('\n');
    }
    sha256_hex(buf.as_bytes())
}

/// Canonical question capturing the exact basis of a prepared Take Keep handoff.
#[derive(Debug, Clone, PartialEq, Eq, Question)]
#[question(kind = "dotwork.workspace.prepared_keep.v1", output = String)]
pub struct PreparedKeepBasis {
    pub workspace_id: String,
    pub ref_name: String,
    pub draft_beat_id: String,
    #[question(state)]
    pub effective_review_sha256: Versioned<String>,
    #[question(state)]
    pub main_tree_sha256: Versioned<String>,
    #[question(state)]
    pub unresolved_conflict_count: Versioned<u64>,
    #[question(state)]
    pub pending_deletes: Versioned<BTreeSet<String>>,
}

impl PreparedKeepBasis {
    pub fn new(
        workspace_id: impl Into<String>,
        ref_name: impl Into<String>,
        draft_beat_id: impl Into<String>,
        effective_review_sha256: impl Into<String>,
        main_tree_sha256: impl Into<String>,
        unresolved_conflict_count: u64,
        pending_deletes: BTreeSet<String>,
    ) -> Result<Self, ReceiptError> {
        let draft_beat_id = draft_beat_id.into();
        if draft_beat_id.trim().is_empty() {
            return Err(ReceiptError::Stale(
                "prepared keep basis requires non-empty draft_beat_id".to_string(),
            ));
        }
        let eff = effective_review_sha256.into();
        let main = main_tree_sha256.into();
        let del_hash = sha256_hex(
            pending_deletes
                .iter()
                .cloned()
                .collect::<Vec<_>>()
                .join("\n")
                .as_bytes(),
        );
        Ok(Self {
            workspace_id: workspace_id.into(),
            ref_name: ref_name.into(),
            draft_beat_id,
            effective_review_sha256: Versioned::new("effective-review", eff.clone(), eff)
                .map_err(|e| ReceiptError::Attest(e.to_string()))?,
            main_tree_sha256: Versioned::new("main-tree", main.clone(), main)
                .map_err(|e| ReceiptError::Attest(e.to_string()))?,
            unresolved_conflict_count: Versioned::new(
                "unresolved-conflicts",
                unresolved_conflict_count.to_string(),
                unresolved_conflict_count,
            )
            .map_err(|e| ReceiptError::Attest(e.to_string()))?,
            pending_deletes: Versioned::new("pending-deletes", del_hash, pending_deletes)
                .map_err(|e| ReceiptError::Attest(e.to_string()))?,
        })
    }
}

/// Canonical question capturing the exact basis of a metadata conflict confirmation.
#[derive(Debug, Clone, PartialEq, Eq, Question)]
#[question(kind = "dotwork.workspace.confirm_metadata.v1", output = String)]
pub struct ConfirmMetadataBasis {
    pub workspace_id: String,
    pub ref_name: String,
    pub draft_beat_id: String,
    pub resolve_paths: BTreeSet<String>,
    #[question(state)]
    pub effective_review_sha256: Versioned<String>,
}

impl ConfirmMetadataBasis {
    pub fn new(
        workspace_id: impl Into<String>,
        ref_name: impl Into<String>,
        draft_beat_id: impl Into<String>,
        effective_review_sha256: impl Into<String>,
        resolve_paths: BTreeSet<String>,
    ) -> Result<Self, ReceiptError> {
        let draft_beat_id = draft_beat_id.into();
        if draft_beat_id.trim().is_empty() {
            return Err(ReceiptError::Stale(
                "confirm metadata basis requires non-empty draft_beat_id".to_string(),
            ));
        }
        let eff = effective_review_sha256.into();
        Ok(Self {
            workspace_id: workspace_id.into(),
            ref_name: ref_name.into(),
            draft_beat_id,
            resolve_paths,
            effective_review_sha256: Versioned::new("effective-review", eff.clone(), eff)
                .map_err(|e| ReceiptError::Attest(e.to_string()))?,
        })
    }
}

/// Serialized receipt wire envelope persisted in SQLite or returned across HTTP/MCP boundaries.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SerializedReceipt {
    pub receipt_json: String,
    pub digest: String,
}

fn staged_draft_attestor() -> Result<Function<StagedDraftBasis, String>, ReceiptError> {
    Function::new(CRATE, "staged-draft-receipt", "1", |q: &StagedDraftBasis| {
        let summary = format!(
            "staged:{}:{}:{}:{}",
            q.workspace_id,
            q.proposal_id,
            q.base_rev,
            hash_incarnations(q.pc_incarnations.value())
        );
        Answer::Given(sha256_hex(summary.as_bytes()))
    })
    .map_err(|e| ReceiptError::Attest(e.to_string()))
}

fn prepared_keep_attestor() -> Result<Function<PreparedKeepBasis, String>, ReceiptError> {
    Function::new(CRATE, "prepared-keep-receipt", "1", |q: &PreparedKeepBasis| {
        if *q.unresolved_conflict_count.value() > 0 {
            return Answer::Declined {
                detail: format!(
                    "take `{}` still has {} unresolved metadata conflict(s)",
                    q.ref_name,
                    q.unresolved_conflict_count.value()
                ),
            };
        }
        let del_hash = sha256_hex(
            q.pending_deletes
                .value()
                .iter()
                .cloned()
                .collect::<Vec<_>>()
                .join("\n")
                .as_bytes(),
        );
        let summary = format!(
            "keep:{}:{}:{}:{}:{}:{}",
            q.workspace_id,
            q.ref_name,
            q.draft_beat_id,
            q.effective_review_sha256.value(),
            q.main_tree_sha256.value(),
            del_hash,
        );
        Answer::Given(sha256_hex(summary.as_bytes()))
    })
    .map_err(|e| ReceiptError::Attest(e.to_string()))
}

fn confirm_metadata_attestor() -> Result<Function<ConfirmMetadataBasis, String>, ReceiptError> {
    Function::new(
        CRATE,
        "confirm-metadata-receipt",
        "1",
        |q: &ConfirmMetadataBasis| {
            let summary = format!(
                "confirm:{}:{}:{}:{}:{}",
                q.workspace_id,
                q.ref_name,
                q.draft_beat_id,
                q.effective_review_sha256.value(),
                q.resolve_paths.len(),
            );
            Answer::Given(sha256_hex(summary.as_bytes()))
        },
    )
    .map_err(|e| ReceiptError::Attest(e.to_string()))
}

/// Issue a fresh unforgeable [`SerializedReceipt`] for a staged draft.
pub fn issue_staged_draft_receipt(
    basis: &StagedDraftBasis,
) -> Result<SerializedReceipt, ReceiptError> {
    let f = staged_draft_attestor()?;
    let att = f
        .ask(basis)
        .map_err(|e| ReceiptError::Attest(e.to_string()))?;
    encode_attestation(&att)
}

/// Verify a stored staged-draft receipt against the live workspace basis.
/// Fails closed on any `base_rev`, touched-path, or target `.pc` incarnation drift!
pub fn verify_staged_draft_receipt(
    receipt: &SerializedReceipt,
    current_basis: &StagedDraftBasis,
) -> Result<Attestation<StagedDraftBasis, String>, ReceiptError> {
    let f = staged_draft_attestor()?;
    decode_and_verify(&f, receipt, current_basis)
}

/// Issue a fresh unforgeable [`SerializedReceipt`] for a prepared Take Keep.
/// If unresolved conflicts remain, the attestation records `Answer::Declined` and
/// [`verify_prepared_keep_receipt`] rejects keeping until resolved!
pub fn issue_prepared_keep_receipt(
    basis: &PreparedKeepBasis,
) -> Result<SerializedReceipt, ReceiptError> {
    let f = prepared_keep_attestor()?;
    let att = f
        .ask(basis)
        .map_err(|e| ReceiptError::Attest(e.to_string()))?;
    encode_attestation(&att)
}

/// Verify a stored prepared-keep receipt against the live Take & `main` basis.
/// Rejects if the receipt was declined (unresolved conflicts), if `draft_beat_id` moved,
/// if `effective_review_sha256` moved, if `main` moved, or if pending deletes changed!
pub fn verify_prepared_keep_receipt(
    receipt: &SerializedReceipt,
    current_basis: &PreparedKeepBasis,
) -> Result<Attestation<PreparedKeepBasis, String>, ReceiptError> {
    let f = prepared_keep_attestor()?;
    let att = decode_and_verify(&f, receipt, current_basis)?;
    if let Answer::Declined { detail } = att.answer() {
        return Err(ReceiptError::Stale(detail.clone()));
    }
    Ok(att)
}

/// Issue a fresh unforgeable [`SerializedReceipt`] for metadata conflict confirmation.
pub fn issue_confirm_metadata_receipt(
    basis: &ConfirmMetadataBasis,
) -> Result<SerializedReceipt, ReceiptError> {
    let f = confirm_metadata_attestor()?;
    let att = f
        .ask(basis)
        .map_err(|e| ReceiptError::Attest(e.to_string()))?;
    encode_attestation(&att)
}

/// Verify a stored metadata confirmation receipt against the live Take basis.
pub fn verify_confirm_metadata_receipt(
    receipt: &SerializedReceipt,
    current_basis: &ConfirmMetadataBasis,
) -> Result<Attestation<ConfirmMetadataBasis, String>, ReceiptError> {
    let f = confirm_metadata_attestor()?;
    decode_and_verify(&f, receipt, current_basis)
}

fn encode_attestation<Q: Question<Output = String>>(
    att: &Attestation<Q, String>,
) -> Result<SerializedReceipt, ReceiptError> {
    let receipt_json =
        serde_json::to_string(att).map_err(|e| ReceiptError::CorruptJson(e.to_string()))?;
    let digest = att.answer_digest().to_string();
    Ok(SerializedReceipt {
        receipt_json,
        digest,
    })
}

fn decode_and_verify<Q: Question<Output = String>>(
    func: &Function<Q, String>,
    receipt: &SerializedReceipt,
    current_basis: &Q,
) -> Result<Attestation<Q, String>, ReceiptError> {
    let stored: Stored<String> = serde_json::from_str(&receipt.receipt_json)
        .map_err(|e| ReceiptError::CorruptJson(e.to_string()))?;
    match stored.into_current(func, current_basis) {
        Ok(current) => {
            if current.answer_digest().to_string() != receipt.digest {
                return Err(ReceiptError::Stale(
                    "receipt digest does not match verified attestation".to_string(),
                ));
            }
            Ok(current)
        }
        Err(rej) => Err(ReceiptError::Stale(format_rejection(&rej))),
    }
}

fn format_rejection(rej: &Rejection<String>) -> String {
    match rej {
        Rejection::AttestorChanged(_) => "receipt attestor version changed".to_string(),
        Rejection::DifferentQuestion(_) => {
            "receipt question does not match live target (beat, ref, workspace, or paths changed)"
                .to_string()
        }
        Rejection::BasisChanged { .. } => format!("receipt basis drifted: {rej}"),
    }
}
