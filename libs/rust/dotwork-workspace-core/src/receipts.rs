//! Unforgeable, basis-checked staged-draft receipts built on `shared/rust/attest`.
//!
//! [`StagedDraftBasis`] binds a staged exploration to the exact workspace, base `rev`,
//! full touched workspace path set (`.pc`, `code/*`, and `assets/*`), and live `.pc`
//! target paths paired with their exact `Option<IncarnationId>` at stage time. Any deletion
//! or delete+recreate incarnation drift is rejected automatically by [`attest::Stored::into_current`].

use std::collections::{BTreeMap, BTreeSet};

use attest::{
    crate_name, Answer, Attestation, CrateName, Function, Question, Rejection, Stored, Versioned,
};
use serde::{Deserialize, Serialize};
use thiserror::Error;

use crate::paths::{IncarnationId, PcRelPath, WorkspacePath};
use crate::sha256_hex;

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

/// Serialized receipt wire envelope carried in session staging state.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SerializedReceipt {
    pub receipt_json: String,
    pub digest: String,
}

fn staged_draft_attestor() -> Result<Function<StagedDraftBasis, String>, ReceiptError> {
    Function::new(CRATE, "staged-draft-receipt", "1", |q: &StagedDraftBasis| {
        let summary = format!(
            "staged:{}:{}:{}:{}:{}",
            q.workspace_id,
            q.proposal_id,
            q.base_rev,
            q.touched_paths.len(),
            hash_incarnations(q.pc_incarnations.value())
        );
        Answer::Given(sha256_hex(summary.as_bytes()))
    })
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
