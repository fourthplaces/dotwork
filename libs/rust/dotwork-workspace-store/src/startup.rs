//! Two-level startup disposition & classification types (`open_session` ONLY — Contract 3.2).
//!
//! Strictly separates:
//! 1. `OpenResult::Rejected(RecoveryFailure)` -> `open_session` returns `Err` when crash recovery
//!    encounters corrupt priors, post-crash IDE edits, or failed CAS/journal dir fsync (Gate B2).
//! 2. `OpenResult::Opened { disposition, payload }` -> `open_session` returns `Ok` with one of
//!    four explicit dispositions (`FreshNoHead`, `CorruptStore`, `ResumedExact`,
//!    `ReconstructedOfflineDisk`).

/// Fatal crash-recovery failure that rejects `open_session` fail-closed.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RecoveryFailure {
    pub message: String,
}

impl RecoveryFailure {
    pub fn new(message: impl Into<String>) -> Self {
        Self {
            message: message.into(),
        }
    }
}

/// Explicit startup state installed by `open_session` (NEVER run during Phase 0.5 hydration!).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum StartupDisposition {
    /// No `head.json` and no pending journal; `observed_cas_gen = None` (eligible for Phase 0.5).
    FreshNoHead,
    /// Host files are intact, but persisted CAS `head.json` or reachable objects are corrupt/missing.
    /// `open_session` succeeds, while BOTH draft/CAS writes AND non-`main` ref/manifest/history
    /// reads fail closed returning `error`.
    CorruptStore { error: String },
    /// Valid `head.json` whose `main` tree is semantically equivalent to the fresh disk snapshot
    /// for ANY `undo_stack.len() >= 1` (including stage-only Take workspaces!).
    ResumedExact { generation: u64 },
    /// Valid `head.json`, but disk diverged offline -> fresh `main` root at `persisted.main_rev + 1`
    /// with surviving Takes grafted while preserving `RefVisibility`, `BeatVisibility`, owner,
    /// author, label, and notes (Gate F1b).
    ReconstructedOfflineDisk {
        persisted_generation: u64,
        grafted_take_refs: Vec<String>,
    },
}

/// Two-level startup result returned by the `open_session`-only classifier.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum OpenResult<T> {
    Rejected(RecoveryFailure),
    Opened {
        disposition: StartupDisposition,
        payload: T,
    },
}
