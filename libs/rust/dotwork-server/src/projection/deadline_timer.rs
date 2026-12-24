//! Unified Deadline Timer (`min(next_lease_expiry, next_participant_expiry, next_stream_expiry,
//! next_volatile_expiry)` — Contract 4.3).
//!
//! Phase 4 bridges expired deferred batches through `sessions/coordination.rs:312`
//! (`replay_deferred_batches`) and emits typed `Invalidation`s (`LeaseExpired`, `RosterChanged`,
//! `StreamExpired`) into `OutboxDispatcher` strictly post-lock. Phase 5 flips deferred replay
//! to `ReconcilePlan`.

use dotwork_workspace_core::Invalidation;

/// Next expiration timestamps (epoch ms) across all timed subsystems of a session.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct DeadlineInputs {
    pub next_lease_expiry_ms: Option<u64>,
    pub next_participant_expiry_ms: Option<u64>,
    pub next_stream_expiry_ms: Option<u64>,
    pub next_volatile_expiry_ms: Option<u64>,
}

impl DeadlineInputs {
    /// Compute the earliest wakeup deadline across all active timed subsystems.
    pub fn next_deadline_ms(&self) -> Option<u64> {
        [
            self.next_lease_expiry_ms,
            self.next_participant_expiry_ms,
            self.next_stream_expiry_ms,
            self.next_volatile_expiry_ms,
        ]
        .into_iter()
        .flatten()
        .min()
    }
}

/// Summary of one unified deadline sweep over a session at `now_ms`.
#[derive(Debug, Clone, Default)]
pub struct DeadlineSweepReport {
    pub replayed_deferred_batches: usize,
    pub expired_streams_pruned: usize,
    pub expired_participants_evicted: usize,
    pub invalidations_emitted: Vec<Invalidation>,
}
