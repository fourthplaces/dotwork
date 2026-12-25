//! Unified deadline sweep types for expired deferred batches and idle `.pc` streams.

/// Summary of one unified deadline sweep over a session at `now_ms`.
#[derive(Debug, Clone, Default)]
pub struct DeadlineSweepReport {
    pub replayed_deferred_batches: usize,
    pub expired_streams_pruned: usize,
}
