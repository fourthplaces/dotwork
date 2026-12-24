//! Organ 4 (`dotwork-server::projection`): Authorized read projections, single-emitter ordered
//! outbox, and unified deadline timer.

pub mod deadline_timer;
pub mod graph_view;
pub mod outbox;
pub mod surfaces;

pub use deadline_timer::{DeadlineInputs, DeadlineSweepReport};
pub use graph_view::ReaderAuthorizedGraphView;
pub use outbox::{OutboxDispatcher, OutboxWakeGuard, ReplayOutcome};
pub use surfaces::{
    PUBLIC_AUDIENCE_KEY, ProjectionSurface, SessionProjection, cache_control_for_artifact,
};
