//! What changed, to everyone listening: one [`Hub`] per server, fed by the studio thread (after a
//! mutation, after a file changed on disk) and read by every SSE stream and WebSocket.
//!
//! Events are JSON objects, numbered in the order they were published (`seq`), sent as one compact
//! line each. A subscriber that falls more than [`CAPACITY`] events behind skips ahead (it should
//! read the snapshot again).

use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

use serde_json::Value;
use tokio::sync::broadcast;

/// Events kept for a slow subscriber.
pub const CAPACITY: usize = 1024;

/// A subscriber's end: `recv().await` in async code, `try_recv()` (or `blocking_recv()`) elsewhere.
pub type Subscription = broadcast::Receiver<Arc<str>>;

struct HubState {
    /// `None` once the server is shutting down: every subscriber's stream ends.
    sender: Option<broadcast::Sender<Arc<str>>>,
    seq: u64,
}

/// The event fan-out. Clones share one hub.
#[derive(Clone)]
pub struct Hub(Arc<Mutex<HubState>>);

impl Default for Hub {
    fn default() -> Hub {
        Hub::new()
    }
}

impl Hub {
    pub fn new() -> Hub {
        let (sender, _) = broadcast::channel(CAPACITY);
        Hub(Arc::new(Mutex::new(HubState { sender: Some(sender), seq: 0 })))
    }

    fn state(&self) -> MutexGuard<'_, HubState> {
        self.0.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// A new subscriber, hearing every event published from now on. After [`Hub::close`] it hears
    /// nothing and its stream ends at once.
    pub fn subscribe(&self) -> Subscription {
        match &self.state().sender {
            Some(sender) => sender.subscribe(),
            None => broadcast::channel(1).1,
        }
    }

    /// Numbers an event (`seq`) and sends it to every subscriber. Returns its number.
    pub fn publish(&self, mut event: Value) -> u64 {
        let mut state = self.state();
        state.seq += 1;
        let seq = state.seq;
        if let Value::Object(fields) = &mut event {
            fields.insert("seq".to_string(), Value::from(seq));
        }
        if let Some(sender) = &state.sender {
            // No subscribers is fine: nobody is listening yet.
            let _ = sender.send(Arc::from(event.to_string()));
        }
        seq
    }

    /// How many subscribers are listening.
    pub fn subscribers(&self) -> usize {
        self.state().sender.as_ref().map_or(0, |sender| sender.receiver_count())
    }

    /// Ends every subscriber's stream (shutting down).
    pub fn close(&self) {
        self.state().sender = None;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    use tokio::sync::broadcast::error::TryRecvError;

    #[test]
    fn events_are_numbered_and_end_when_the_hub_closes() {
        let hub = Hub::new();
        assert_eq!(hub.publish(json!({ "type": "changed" })), 1, "nobody listening is fine");
        let mut first = hub.subscribe();
        assert_eq!(hub.subscribers(), 1);
        hub.publish(json!({ "type": "changed", "command": "dials.set" }));
        let event: Value = serde_json::from_str(&first.try_recv().unwrap()).unwrap();
        assert_eq!(event, json!({ "type": "changed", "command": "dials.set", "seq": 2 }));
        hub.close();
        assert!(matches!(first.try_recv(), Err(TryRecvError::Closed)));
        assert!(matches!(hub.subscribe().try_recv(), Err(TryRecvError::Closed)));
        assert_eq!(hub.subscribers(), 0);
    }
}
