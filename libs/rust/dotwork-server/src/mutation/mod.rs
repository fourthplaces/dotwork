//! Organ 3 (`dotwork-server::mutation`): Single Transaction Coordinator spine.
//!
//! - Phase 1: [`materialize::MaterializedPlanInputs`] (zero hidden fs/time I/O in pure planners).
//! - Phase 4: [`installed::InstalledWorkspace`], [`coordinator::ensure_hydrated`], and
//!   [`coordinator::execute_keep_take`] (`KeepTakePlan` vertical slice).
//! - Phase 5: Complete 13-planner cutover ([`planners`]), `session.refresh_from_cas`,
//!   deletion of `sessions/disk_tx.rs` and the Phase 4 escape hatch, enforced by Wall 29.

pub mod coordinator;
pub mod installed;
pub mod materialize;
pub mod planners;

pub use coordinator::{ensure_hydrated, execute_keep_take, HydrationOutcome, KeepTakePlan};
pub use installed::{AdmissionEnvelope, CollaborationDelta, InstalledWorkspace};
pub use materialize::{
    DeterministicIdAlloc, DualCodeExistence, MaterializedPlanInputs, NeedsMaterialization,
    PathExistenceSnapshot,
};
pub use planners::{
    apply_design_remove_via_installed, apply_design_select_via_installed,
    apply_title_set_via_installed, execute_design_catalog_import, execute_refresh_from_cas,
    planner_inventory_complete, replay_deferred_via_reconcile_plan, write_artifact_files_locked,
    write_remote_export_checked, MutationPlannerKind,
};
