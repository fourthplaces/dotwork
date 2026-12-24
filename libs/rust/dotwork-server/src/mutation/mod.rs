//! Organ 3 (`dotwork-server::mutation`): Single Transaction Coordinator spine.
//!
//! Phase 1 lands [`materialize::MaterializedPlanInputs`] so pure planners (Phases 2–3)
//! never perform hidden `std::fs::read` (spilled blobs, Brushwork paintings) or
//! `SystemTime::now()` calls. Phases 4–5 graduate `InstalledWorkspace`, the 7-phase
//! coordinator, and all 13 planner families into this module behind Wall 29.

pub mod materialize;

pub use materialize::{
    DeterministicIdAlloc, DualCodeExistence, MaterializedPlanInputs, NeedsMaterialization,
    PathExistenceSnapshot,
};
