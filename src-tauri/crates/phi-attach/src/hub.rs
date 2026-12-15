//! Fan-out of durable events and transient model deltas to attached shells.
//!
//! The hub is registered as the node's `EventSink` and `StreamPort` at
//! composition time. Subscriptions are session-scoped; a subscriber that
//! joins mid-run first replays the journal to a high-water mark and then
//! receives live events. Events published while the replay is being read are
//! buffered per subscriber and drained afterwards, so a slow journal read
//! neither blocks publishers nor loses or reorders an event.

use std::collections::HashMap;
use std::sync::{Mutex, RwLock};

use phi_contracts::stream::{ModelStreamEvent, StreamPort};
use phi_kernel::event_bus::{EventBus, EventRecord, EventSink};

use crate::protocol::ServerFrame;
use crate::server::{Outbound, send_frame};

struct Subscription {
    session_id: String,
    out: Outbound,
    /// Live events arriving while the replay is in progress are buffered so
    /// they cannot overtake replayed records.
    buffering: bool,
    buffered: Vec<EventRecord>,
}

#[derive(Default)]
struct HubState {
    next_id: u64,
    subscriptions: HashMap<u64, Subscription>,
    /// run id to session id, learned from durable events. Transient stream
    /// deltas carry only a run id; routing them without this map would leak a
    /// session's deltas to every attached shell.
    run_sessions: HashMap<String, String>,
}

/// Event fan-out shared by the node and every attach connection.
pub struct AttachHub {
    bus: RwLock<Option<std::sync::Arc<EventBus>>>,
    state: Mutex<HubState>,
}

impl AttachHub {
    pub fn new() -> std::sync::Arc<Self> {
        std::sync::Arc::new(Self {
            bus: RwLock::new(None),
            state: Mutex::new(HubState::default()),
        })
    }

    /// Bind the bus after `compose` returned. Sinks are registered during
    /// composition, before the bus exists, so this two-phase wiring is the
    /// only order that works without giving the hub a fake journal.
    pub fn bind_bus(&self, bus: std::sync::Arc<EventBus>) {
        *self.bus.write().unwrap() = Some(bus);
    }

    /// Replay `cursor..=high_water` for the session, then deliver live events.
    /// Returns a subscription id for [`AttachHub::unsubscribe`].
    pub fn subscribe(&self, session_id: &str, cursor: u64, out: Outbound) -> Result<u64, String> {
        let bus = self
            .bus
            .read()
            .unwrap()
            .clone()
            .ok_or_else(|| "attach hub is not bound to an event bus".to_string())?;

        // Register as a buffering subscriber *before* reading the high-water
        // mark. An event published between the read and registration would
        // otherwise be neither replayed (its seq is above the mark) nor
        // delivered live (the subscriber does not exist yet).
        let subscription_id = {
            let mut state = self.state.lock().unwrap();
            let id = state.next_id;
            state.next_id += 1;
            state.subscriptions.insert(
                id,
                Subscription {
                    session_id: session_id.to_string(),
                    out: out.clone(),
                    buffering: true,
                    buffered: Vec::new(),
                },
            );
            id
        };
        let high_water = bus.current_seq();

        let records = match bus.records_since(cursor) {
            Ok(records) => records,
            Err(error) => {
                self.unsubscribe(subscription_id);
                return Err(error);
            }
        };
        for record in records {
            if record.seq > high_water {
                break;
            }
            if record.aggregate_id == session_id {
                send(&out, &ServerFrame::Event { record });
            }
        }

        let mut state = self.state.lock().unwrap();
        if let Some(subscription) = state.subscriptions.get_mut(&subscription_id) {
            let buffered = std::mem::take(&mut subscription.buffered);
            subscription.buffering = false;
            for record in buffered {
                if record.seq > high_water && record.aggregate_id == session_id {
                    send(&subscription.out, &ServerFrame::Event { record });
                }
            }
        }
        Ok(subscription_id)
    }

    pub fn unsubscribe(&self, subscription_id: u64) {
        self.state
            .lock()
            .unwrap()
            .subscriptions
            .remove(&subscription_id);
    }
}

impl EventSink for AttachHub {
    fn on_event(&self, record: &EventRecord) {
        let mut state = self.state.lock().unwrap();
        if let Some(run_id) = record.payload.get("runId").and_then(|value| value.as_str()) {
            // Terminal events end the run's stream; drop the mapping so a
            // long-lived node does not accumulate one entry per finished run.
            let terminal = matches!(
                record.payload.get("type").and_then(|value| value.as_str()),
                Some(
                    "RunSucceeded"
                        | "RunFailed"
                        | "RunAborted"
                        | "RunAwaitingReconciliation"
                        | "RunInterrupted"
                )
            );
            if terminal {
                state.run_sessions.remove(run_id);
            } else {
                state
                    .run_sessions
                    .insert(run_id.to_string(), record.aggregate_id.clone());
            }
        }
        for subscription in state.subscriptions.values_mut() {
            if subscription.session_id != record.aggregate_id {
                continue;
            }
            if subscription.buffering {
                subscription.buffered.push(record.clone());
            } else {
                send(
                    &subscription.out,
                    &ServerFrame::Event {
                        record: record.clone(),
                    },
                );
            }
        }
    }
}

impl StreamPort for AttachHub {
    fn on_model_event(&self, event: &ModelStreamEvent) {
        let state = self.state.lock().unwrap();
        let Some(session_id) = state.run_sessions.get(&event.run_id) else {
            return;
        };
        for subscription in state.subscriptions.values() {
            if &subscription.session_id == session_id {
                send(
                    &subscription.out,
                    &ServerFrame::Stream {
                        event: event.clone(),
                    },
                );
            }
        }
    }
}

fn send(out: &Outbound, frame: &ServerFrame) {
    send_frame(out, frame);
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::Arc;

    use tokio::sync::mpsc;

    use phi_kernel::event_bus::EventBus;
    use phi_kernel::ports::{ClockPort, IdPort, JournalPort, LogPort};

    use crate::server::outbound_channel;

    struct MemJournal(Mutex<Vec<String>>);
    impl JournalPort for MemJournal {
        fn append(&self, line: &str) -> Result<(), String> {
            self.0.lock().unwrap().push(line.to_string());
            Ok(())
        }
        fn read_all(&self) -> Result<Vec<String>, String> {
            Ok(self.0.lock().unwrap().clone())
        }
    }
    struct Clock;
    impl ClockPort for Clock {
        fn now_rfc3339(&self) -> String {
            "2026-01-01T00:00:00Z".to_string()
        }
    }
    struct Ids;
    impl IdPort for Ids {
        fn new_id(&self, prefix: &str) -> String {
            format!("{prefix}_1")
        }
    }
    struct Log;
    impl LogPort for Log {
        fn info(&self, _: &str) {}
        fn warn(&self, _: &str) {}
        fn error(&self, _: &str) {}
    }

    fn bus() -> Arc<EventBus> {
        Arc::new(EventBus::new(
            Arc::new(MemJournal(Mutex::new(Vec::new()))),
            Arc::new(Clock),
            Arc::new(Ids),
            Arc::new(Log),
        ))
    }

    #[tokio::test]
    async fn subscriber_gets_replay_then_live_events() {
        let bus = bus();
        bus.publish("sess_1", "test", &serde_json::json!({"type": "A"}))
            .unwrap();
        bus.publish("sess_1", "test", &serde_json::json!({"type": "B"}))
            .unwrap();
        bus.publish("sess_2", "test", &serde_json::json!({"type": "C"}))
            .unwrap();

        let hub = AttachHub::new();
        hub.bind_bus(bus.clone());
        bus.subscribe(hub.clone());
        let (out, mut rx) = outbound_channel();
        let subscription = hub.subscribe("sess_1", 1, out).unwrap();

        // Replay starts after cursor 1, so only seq 2 arrives.
        let frame = next_frame(&mut rx).await;
        match frame {
            ServerFrame::Event { record } => assert_eq!(record.seq, 2),
            other => panic!("unexpected frame: {other:?}"),
        }

        bus.publish("sess_1", "test", &serde_json::json!({"type": "D"}))
            .unwrap();
        bus.publish("sess_2", "test", &serde_json::json!({"type": "E"}))
            .unwrap();
        match next_frame(&mut rx).await {
            ServerFrame::Event { record } => {
                assert_eq!(record.seq, 4);
                assert_eq!(record.payload["type"], "D");
            }
            other => panic!("unexpected frame: {other:?}"),
        }
        hub.unsubscribe(subscription);
        bus.publish("sess_1", "test", &serde_json::json!({"type": "F"}))
            .unwrap();
        assert!(rx.try_recv().is_err(), "unsubscribed sink stays quiet");
    }

    #[tokio::test]
    async fn stream_deltas_follow_the_owning_session_and_stop_at_terminal() {
        use phi_contracts::stream::StreamKind;

        let bus = bus();
        let hub = AttachHub::new();
        hub.bind_bus(bus.clone());
        bus.subscribe(hub.clone());
        let (out, mut rx) = outbound_channel();
        let subscription = hub.subscribe("sess_1", 0, out).unwrap();

        bus.publish(
            "sess_1",
            "test",
            &serde_json::json!({"type": "RunStarted", "runId": "run_1"}),
        )
        .unwrap();
        let _ = next_frame(&mut rx).await;

        let delta = |text: &str| ModelStreamEvent {
            run_id: "run_1".to_string(),
            call_id: "call_1".to_string(),
            index: 0,
            sequence: 1,
            kind: StreamKind::Text,
            text: text.to_string(),
            tool_use_id: None,
            tool_name: None,
        };
        hub.on_model_event(&delta("hello"));
        match next_frame(&mut rx).await {
            ServerFrame::Stream { event } => {
                assert_eq!(event.run_id, "run_1");
                assert_eq!(event.text, "hello");
            }
            other => panic!("unexpected frame: {other:?}"),
        }

        bus.publish(
            "sess_1",
            "test",
            &serde_json::json!({"type": "RunSucceeded", "runId": "run_1"}),
        )
        .unwrap();
        let _ = next_frame(&mut rx).await;
        hub.on_model_event(&delta("late"));
        assert!(
            rx.try_recv().is_err(),
            "deltas stop being routed after the run terminates"
        );
        hub.unsubscribe(subscription);
    }

    async fn next_frame(rx: &mut mpsc::UnboundedReceiver<OutboundMessage>) -> ServerFrame {
        let message = rx.recv().await.expect("frame");
        let text = message.into_text().expect("text frame");
        serde_json::from_str(text.as_str()).expect("json frame")
    }

    type OutboundMessage = tokio_tungstenite::tungstenite::Message;
}
