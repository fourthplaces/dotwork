//! Universal History Engine — strictly layered, zero-duplication, single-responsibility modules:
//!
//! 1. [`store`]   — Pure zero-I/O Merkle DAG `GraphHistoryStore`, `TreeView`, Takes & GC.
//! 2. [`persist`] — Git-clean local disk persistence (`blobs/`, `trees/`, `journal.jsonl`, `head.json`).
//! 3. [`element`] — Element-Scoped Time Machine beat filtering & ephemeral `Fork` splicing.
//! 4. [`tape`]    — Content-addressed `HtmlCompileCache`, bidirectional `PatchTapeWindow` & spotlights.
//! 5. [`compose`] — Two-phase `prepare_commit`, multi-Take `prepare_composition`, `$0` overlap radar
//!                  & opt-in contextual blast-radius inspection.
//! 6. [`repair`]  — Bounded Stage-3 AI post-cleanup (in-memory only, max 2 passes, lock-first guardrails).

pub mod compose;
pub mod element;
pub mod git_adapter;
pub mod persist;
pub mod repair;
pub mod store;
pub mod tape;

pub use compose::*;
pub use element::*;
pub use git_adapter::{
    detect_git_repo, load_git_history_into_store, GitHistoryImportReport, GitHistoryOptions,
};
pub use repair::{
    CommitRepairProposal, CommitRepairProvider, CommitRepairRequest, MAX_AUTO_REPAIR_PASSES,
};
pub use store::*;
pub use tape::*;
