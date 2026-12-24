//! Organ 3 (`dotwork-server::mutation`): Single Transaction Coordinator spine.
//!
//! - Phase 1: [`materialize::MaterializedPlanInputs`] (zero hidden fs/time I/O in pure planners).
//! - Phase 4: [`installed::InstalledWorkspace`], [`coordinator::ensure_hydrated`], and
//!   [`coordinator::execute_keep_take`] (`KeepTakePlan` vertical slice).
//! - Phase 5: Remaining 12 planner families + deletion of legacy funnels, `disk_tx.rs`, and the
//!   temporary escape hatch behind Wall 29.

pub mod coordinator;
pub mod installed;
pub mod materialize;

pub use coordinator::{execute_keep_take, ensure_hydrated, HydrationOutcome, KeepTakePlan};
pub use installed::{AdmissionEnvelope, CollaborationDelta, InstalledWorkspace};
pub use materialize::{
    DeterministicIdAlloc, DualCodeExistence, MaterializedPlanInputs, NeedsMaterialization,
    PathExistenceSnapshot,
};
