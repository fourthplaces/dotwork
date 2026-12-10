//! Pure, target-agnostic `@fourthplaces/machine` state core for Dotwork Studio.
//!
//! Architecture:
//! - [`state::DotworkState`]: domain-owned slices (`workspace`, `canvas`, `selection`, `stage`,
//!   `session`, `designer`, `modals`). Each slice is mutated ONLY by its owning domain reducer.
//! - [`events::DotworkEvent`]: single union of past-tense fact events across all domains.
//! - [`reducer::reduce`]: pure deterministic root reducer (selection -> workspace -> canvas ->
//!   stage -> session -> designer -> modals) with undo/redo snapshots.
//! - [`machine::Machine`]: FIFO queued dispatcher (eliminating GPUI re-entrancy panics) +
//!   pluggable [`machine::Engine`] side-effect subscribers + 60fps [`machine::StageTelemetry`]
//!   side-channel kept outside the main state tree.
//! - [`selectors`]: pure view-model projections for dumb `.pc`-compiled UI components.

#![forbid(unsafe_code)]

pub mod events;
pub mod look;
pub mod machine;
pub mod reducer;
pub mod selectors;
pub mod state;

pub use events::*;
pub use look::{DialKind, DialModel, LookModel, StateLayerModel, StationModel};
pub use machine::{Engine, Machine, StageTelemetry};
pub use state::*;
