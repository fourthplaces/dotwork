//! Per-incarnation single-emitter ordered outbox (`Arc<OutboxDispatcher>`).
//!
//! Invariants:
//! 1. All durable events allocate strictly monotonic `durable_seq` under one mutex and append to
//!    the bounded `durable_log`.
//! 2. `drain()` runs STRICTLY AFTER releasing `SessionWriteGuard` (zero lock-held broadcast sends).
//! 3. `close_session` clones `Arc<OutboxDispatcher>` BEFORE removing the `Session`, enqueues
//!    `session_closed`, retires the incarnation, and drains strictly after removal.

use std::collections::VecDeque;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;

use parking_lot::Mutex;
use serde_json::{json, Value};
use tokio::sync::broadcast;

use crate::channel::MAX_DURABLE_REPLAY_EVENTS;
use crate::sessions::SessionEvent;

struct OutboxInner {
    next_durable_seq: u64,
    durable_log: VecDeque<SessionEvent>,
    pending_events: VecDeque<SessionEvent>,
    retired: bool,
}

/// Single ordered durable emitter bound to one `(authority_instance_id, session_id, workspace_incarnation)`.
pub struct OutboxDispatcher {
    authority_instance_id: String,
    session_id: String,
    workspace_incarnation: u64,
    inner: Mutex<OutboxInner>,
    /// Serializes post-lock broadcast drains so two threads draining concurrently never emit
    /// higher `durable_seq` before lower `durable_seq`.
    drain_mu: Mutex<()>,
    events_tx: broadcast::Sender<SessionEvent>,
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
        Self {
            authority_instance_id,
            session_id,
            workspace_incarnation,
            inner: Mutex::new(OutboxInner {
                next_durable_seq: 0,
                durable_log: VecDeque::new(),
                pending_events: VecDeque::new(),
                retired: false,
            }),
            drain_mu: Mutex::new(()),
            events_tx,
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

    /// Atomically allocate the next monotonic `durable_seq`, record in `durable_log`, and push
    /// onto `pending_events` WITHOUT performing any broadcast send (safe under `SessionWriteGuard`).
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

    /// Atomically enqueue and immediately drain in strict seq order (call AFTER dropping locks).
    pub fn enqueue_and_drain(&self, event_type: &str, rev: u64, payload: Value) -> SessionEvent {
        let ev = self.enqueue_event(event_type, rev, payload);
        let _ = self.drain();
        ev
    }

    /// Drain all pending durable events strictly in ascending `durable_seq` order.
    /// MUST be called strictly AFTER releasing `SessionWriteGuard`.
    pub fn drain(&self) -> usize {
        let _drain_guard = self.drain_mu.lock();
        let events: Vec<SessionEvent> = {
            let mut g = self.inner.lock();
            g.pending_events.drain(..).collect()
        };
        let count = events.len();
        for ev in events {
            let _ = self.events_tx.send(ev);
        }
        count
    }

    /// Mark this incarnation retired, enqueue `session_closed`, and drain strictly after
    /// `Session` removal so `session_closed` arrives after all prior durable frames.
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
}

/// RAII post-lock wake guard: declare BEFORE acquiring `SessionWriteGuard` so drop always runs
/// strictly AFTER releasing the session lock.
pub struct OutboxWakeGuard {
    outbox: Option<Arc<OutboxDispatcher>>,
    should_wake: AtomicBool,
}

impl OutboxWakeGuard {
    pub fn new(outbox: Option<Arc<OutboxDispatcher>>) -> Self {
        Self {
            outbox,
            should_wake: AtomicBool::new(false),
        }
    }

    pub fn bind(&mut self, outbox: Arc<OutboxDispatcher>) {
        self.outbox = Some(outbox);
    }

    pub fn mark_wake(&self) {
        self.should_wake.store(true, Ordering::Release);
    }
}

impl Drop for OutboxWakeGuard {
    fn drop(&mut self) {
        if self.should_wake.load(Ordering::Acquire) {
            if let Some(ref outbox) = self.outbox {
                let _ = outbox.drain();
            }
        }
    }
}
