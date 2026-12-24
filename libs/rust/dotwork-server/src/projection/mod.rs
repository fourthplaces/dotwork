//! Organ 4 (`dotwork-server::projection`): Authorized read projections, single-emitter ordered
//! outbox, and unified deadline timer.

pub mod deadline_timer;
pub mod graph_view;
pub mod outbox;

pub use deadline_timer::{DeadlineInputs, DeadlineSweepReport};
pub use graph_view::ReaderAuthorizedGraphView;
pub use outbox::{OutboxDispatcher, OutboxWakeGuard, ReplayOutcome};
