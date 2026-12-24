//! Per-incarnation single-emitter ordered outbox (`Arc<OutboxDispatcher>`) & safe replay cursor
//! (Contract 4.3, Gates A17, B17, F1c).
//!
//! Invariants:
//! 1. BOTH Coordinator Phase 7 AND transitional Phase 4 `SessionStore::emit()` enqueue through
//!    this ONE `OutboxDispatcher` mutex (atomically allocating monotonic `durable_seq` + appending
//!    to the ordered `durable_log` and `pending_events` queue).
//! 2. `drain()` runs STRICTLY AFTER releasing `SessionWriteGuard` (draining frames in strictly
//!    ascending `durable_seq` order — zero lock-held sends, zero sequence overtaking!).
//! 3. `close_session` clones `Arc<OutboxDispatcher>` BEFORE removing the `Session` from the map,
//!    enqueues `session_closed` + `Invalidation::SessionClosed`, retires the incarnation, and
//!    drains cleanly after removal.
//! 4. `OutboxWakeGuard` ensures any `Invalidation::RefChanged` enqueued during Phase 0.5 sibling
//!    hydration wakes `OutboxDispatcher` upon guard drop EVEN IF Phase 1 rejects the triggering
//!    request (Gate F1c).

use std::collections::VecDeque;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;

use dotwork_workspace_core::{Invalidation, ReplayCursor};
use parking_lot::Mutex;
use serde_json::{json, Value};
use tokio::sync::broadcast;

use crate::channel::MAX_DURABLE_REPLAY_EVENTS;
use crate::sessions::SessionEvent;

struct OutboxInner {
    next_durable_seq: u64,
    durable_log: VecDeque<SessionEvent>,
    pending_events: VecDeque<SessionEvent>,
    pending_invalidations: Vec<Invalidation>,
    retired: bool,
}

/// Result of checking a client [`ReplayCursor`] against this incarnation's [`OutboxDispatcher`].
#[derive(Debug, Clone)]
pub enum ReplayOutcome {
    Events {
        current_durable_seq: u64,
        missed: Vec<SessionEvent>,
    },
    ResyncRequired {
        current_durable_seq: u64,
        reason: String,
    },
}

/// Single ordered durable emitter bound to one `(authority_instance_id, session_id, workspace_incarnation)`.
pub struct OutboxDispatcher {
    authority_instance_id: String,
    session_id: String,
    workspace_incarnation: u64,
    inner: Mutex<OutboxInner>,
    /// Serializes post-lock broadcast drains so two threads draining concurrently NEVER emit
    /// higher `durable_seq` before lower `durable_seq` (Gate A17!).
    drain_mu: Mutex<()>,
    events_tx: broadcast::Sender<SessionEvent>,
    invalidations_tx: broadcast::Sender<Invalidation>,
}

impl std::fmt::Debug for OutboxDispatcher {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let g = self.inner.lock();
        f.debug_struct("OutboxDispatcher")
            .field("authority_instance_id", &self.authority_instance_id)
            .field("session_id", &self.session_id)
            .field("workspace_incarnation", &self.workspace_incarnation)
            .field("next_durable_seq", &g.next_durable_seq)
            .field("pending_events", &g.pending_events.len())
            .field("pending_invalidations", &g.pending_invalidations.len())
            .field("retired", &g.retired)
            .finish()
    }
}

impl OutboxDispatcher {
    pub fn new(
        authority_instance_id: String,
        session_id: String,
        workspace_incarnation: u64,
        events_tx: broadcast::Sender<SessionEvent>,
    ) -> Self {
        let (invalidations_tx, _) = broadcast::channel(256);
        Self {
            authority_instance_id,
            session_id,
            workspace_incarnation,
            inner: Mutex::new(OutboxInner {
                next_durable_seq: 0,
                durable_log: VecDeque::new(),
                pending_events: VecDeque::new(),
                pending_invalidations: Vec::new(),
                retired: false,
            }),
            drain_mu: Mutex::new(()),
            events_tx,
            invalidations_tx,
        }
    }

    pub fn authority_instance_id(&self) -> &str {
        &self.authority_instance_id
    }

    pub fn workspace_incarnation(&self) -> u64 {
        self.workspace_incarnation
    }

    pub fn current_durable_seq(&self) -> u64 {
        self.inner.lock().next_durable_seq
    }

    pub fn is_retired(&self) -> bool {
        self.inner.lock().retired
    }

    pub fn subscribe_invalidations(&self) -> broadcast::Receiver<Invalidation> {
        self.invalidations_tx.subscribe()
    }

    /// Atomically allocate the next monotonic `durable_seq`, record in `durable_log`, and push
    /// onto `pending_events` WITHOUT performing any broadcast send (safe to call under
    /// `SessionWriteGuard` in Phase 7!). Call [`Self::drain`] AFTER dropping `SessionWriteGuard`.
    pub fn enqueue_event(&self, event_type: &str, rev: u64, payload: Value) -> SessionEvent {
        let mut g = self.inner.lock();
        g.next_durable_seq = g.next_durable_seq.saturating_add(1);
        let seq = g.next_durable_seq;
        let ev = SessionEvent {
            seq,
            session_id: self.session_id.clone(),
            event_type: event_type.to_string(),
            rev,
            payload,
            ephemeral: false,
        };
        g.durable_log.push_back(ev.clone());
        while g.durable_log.len() > MAX_DURABLE_REPLAY_EVENTS {
            g.durable_log.pop_front();
        }
        g.pending_events.push_back(ev.clone());
        ev
    }

    /// Enqueue a typed [`Invalidation`] to be broadcast when [`Self::drain`] runs post-lock.
    pub fn enqueue_invalidation(&self, inv: Invalidation) {
        self.inner.lock().pending_invalidations.push(inv);
    }

    /// Convenience for single-emitter transitional `SessionStore::emit()` callers invoked AFTER
    /// releasing `SessionWriteGuard`: atomically enqueues and immediately drains in strict seq order.
    pub fn enqueue_and_drain(&self, event_type: &str, rev: u64, payload: Value) -> SessionEvent {
        let ev = self.enqueue_event(event_type, rev, payload);
        let _ = self.drain();
        ev
    }

    /// Drain all pending durable events and invalidations strictly in ascending `durable_seq`
    /// order. MUST be called strictly AFTER releasing `SessionWriteGuard`!
    pub fn drain(&self) -> (usize, Vec<Invalidation>) {
        let _drain_guard = self.drain_mu.lock();
        let (events, invs) = {
            let mut g = self.inner.lock();
            let evs: Vec<SessionEvent> = g.pending_events.drain(..).collect();
            let invs: Vec<Invalidation> = std::mem::take(&mut g.pending_invalidations);
            (evs, invs)
        };
        let count = events.len();
        for ev in events {
            let _ = self.events_tx.send(ev);
        }
        for inv in &invs {
            let _ = self.invalidations_tx.send(inv.clone());
        }
        (count, invs)
    }

    /// Mark this incarnation retired, enqueue `session_closed` + `Invalidation::SessionClosed`,
    /// and drain strictly after `Session` removal so `session_closed` always arrives strictly
    /// AFTER all prior durable frames!
    pub fn retire_with_session_closed(&self) -> SessionEvent {
        let ev = {
            let mut g = self.inner.lock();
            g.retired = true;
            g.next_durable_seq = g.next_durable_seq.saturating_add(1);
            let seq = g.next_durable_seq;
            let ev = SessionEvent {
                seq,
                session_id: self.session_id.clone(),
                event_type: "session_closed".to_string(),
                rev: 0,
                payload: json!({
                    "sessionId": self.session_id,
                    "incarnation": self.workspace_incarnation,
                    "authorityInstanceId": self.authority_instance_id,
                }),
                ephemeral: false,
            };
            g.durable_log.push_back(ev.clone());
            while g.durable_log.len() > MAX_DURABLE_REPLAY_EVENTS {
                g.durable_log.pop_front();
            }
            g.pending_events.push_back(ev.clone());
            g.pending_invalidations.push(Invalidation::SessionClosed);
            ev
        };
        let _ = self.drain();
        ev
    }

    /// Read-only access to the ordered `durable_log` and current `durable_seq`.
    pub fn with_durable_log<R>(&self, f: impl FnOnce(&VecDeque<SessionEvent>, u64) -> R) -> R {
        let g = self.inner.lock();
        let cur = g.durable_log.back().map(|e| e.seq).unwrap_or(g.next_durable_seq);
        f(&g.durable_log, cur)
    }

    /// Gate B17: Validate a full [`ReplayCursor`] against this incarnation and return either the
    /// exact contiguous missed durable events or `ReplayOutcome::ResyncRequired`.
    pub fn replay_with_cursor(
        &self,
        cursor: &ReplayCursor,
        current_epoch: u64,
        expected_audience_hash: &str,
        expected_topic_scope: &std::collections::BTreeSet<String>,
    ) -> ReplayOutcome {
        let g = self.inner.lock();
        let current_seq = g.next_durable_seq;
        let oldest_available = g.durable_log.front().map(|e| e.seq);
        let evicted = oldest_available
            .is_some_and(|oldest| cursor.durable_seq > 0 && cursor.durable_seq + 1 < oldest);
        let topic_mismatch =
            !expected_topic_scope.is_empty() && &cursor.topic_scope != expected_topic_scope;
        if evicted
            || topic_mismatch
            || cursor.requires_resync(
                &self.authority_instance_id,
                self.workspace_incarnation,
                current_seq,
                current_epoch,
                expected_audience_hash,
            )
        {
            return ReplayOutcome::ResyncRequired {
                current_durable_seq: current_seq,
                reason: "replay cursor mismatched authority, incarnation, epoch, audience, topic, or durable sequence bounds".to_string(),
            };
        }
        let missed: Vec<SessionEvent> = g
            .durable_log
            .iter()
            .filter(|ev| ev.seq > cursor.durable_seq)
            .cloned()
            .collect();
        ReplayOutcome::Events {
            current_durable_seq: current_seq,
            missed,
        }
    }
}

/// RAII guard declared BEFORE acquiring `SessionWriteGuard` so that on scope exit (AFTER
/// `SessionWriteGuard` drops!) it wakes `OutboxDispatcher` whenever Phase 0.5 grafted Takes or
/// Phase 7 enqueued events — EVEN IF Phase 1 subsequently rejects the triggering request (Gate F1c)!
pub struct OutboxWakeGuard {
    outbox: Option<Arc<OutboxDispatcher>>,
    needs_wake: AtomicBool,
}

impl OutboxWakeGuard {
    pub fn new(outbox: Option<Arc<OutboxDispatcher>>) -> Self {
        Self {
            outbox,
            needs_wake: AtomicBool::new(false),
        }
    }

    pub fn bind(&mut self, outbox: Arc<OutboxDispatcher>) {
        self.outbox = Some(outbox);
    }

    pub fn mark_wake(&self) {
        self.needs_wake.store(true, Ordering::Release);
    }
}

impl Drop for OutboxWakeGuard {
    fn drop(&mut self) {
        if self.needs_wake.load(Ordering::Acquire) {
            if let Some(ref outbox) = self.outbox {
                let _ = outbox.drain();
            }
        }
    }
}
