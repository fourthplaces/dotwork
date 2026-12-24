//! Pure, zero-I/O canonical workspace paths, `.pc` incarnation history, `attest` receipts,
//! and revision validation shared by `dotwork-server` and `dotwork-workspace-store`.
//!
//! Enforced by Wall 15f (`scripts/check-walls.mjs`):
//! - `#![forbid(unsafe_code)]`
//! - Zero filesystem, socket, SQLite, tokio, or wall-clock I/O.

#![forbid(unsafe_code)]

pub mod paths;
pub mod receipts;

use sha2::{Digest, Sha256};

pub use paths::{
    IncarnationId, PathError, PcIncarnationHistory, PcPathConfig, PcRelPath, WorkspacePath,
    MAX_PC_REV_HISTORY,
};
pub use receipts::{
    issue_confirm_metadata_receipt, issue_prepared_keep_receipt, issue_staged_draft_receipt,
    verify_confirm_metadata_receipt, verify_prepared_keep_receipt, verify_staged_draft_receipt,
    ConfirmMetadataBasis, PreparedKeepBasis, ReceiptError, SerializedReceipt, StagedDraftBasis,
};

/// Compute lowercase hex SHA-256 of arbitrary bytes.
pub fn sha256_hex(bytes: &[u8]) -> String {
    let mut h = Sha256::new();
    h.update(bytes);
    let digest = h.finalize();
    let mut out = String::with_capacity(64);
    for b in digest {
        use std::fmt::Write as _;
        let _ = write!(&mut out, "{b:02x}");
    }
    out
}

/// Canonical `baseRev` validation shared across all entry points:
/// - `None` -> no base revision constraint
/// - `Some(0)` -> invalid (`baseRev` must be >= 1)
/// - `Some(r)` when `r > current_rev` -> invalid (future revision ahead of workspace)
/// - `Some(r)` when `1 <= r <= current_rev` -> valid
pub fn validate_base_rev(base_rev: Option<u64>, current_rev: u64) -> Result<Option<u64>, String> {
    match base_rev {
        None => Ok(None),
        Some(0) => Err("Invalid baseRev: must be >= 1.".to_string()),
        Some(r) if r > current_rev => Err(format!(
            "Invalid baseRev {r}: exceeds current workspace rev {current_rev}."
        )),
        Some(r) => Ok(Some(r)),
    }
}
