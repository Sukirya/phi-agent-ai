use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex};

use serde::{Deserialize, Serialize};
use serde_json::Value;

use super::ports::{ClockPort, IdPort, JournalPort, LogPort};

pub const EVENT_SCHEMA_VERSION: u32 = 1;

pub trait EventSink: Send + Sync {
    fn on_event(&self, record: &EventRecord);
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct EventRecord {
    pub event_id: String,
    pub schema_version: u32,
    pub seq: u64,
    pub aggregate_id: String,
    pub aggregate_version: u64,
    pub ts: String,
    pub producer: String,
    pub payload: Value,
}

pub struct EventBus {
    journal: Arc<dyn JournalPort>,
    clock: Arc<dyn ClockPort>,
    ids: Arc<dyn IdPort>,
    log: Arc<dyn LogPort>,
    sinks: Mutex<Vec<Arc<dyn EventSink>>>,
    versions: Mutex<HashMap<String, u64>>,
    publish_lock: Mutex<()>,
    read_only: AtomicBool,
    seq: AtomicU64,
}

impl EventBus {
    pub fn new(
        journal: Arc<dyn JournalPort>,
        clock: Arc<dyn ClockPort>,
        ids: Arc<dyn IdPort>,
        log: Arc<dyn LogPort>,
    ) -> Self {
        Self {
            journal,
            clock,
            ids,
            log,
            sinks: Mutex::new(Vec::new()),
            versions: Mutex::new(HashMap::new()),
            publish_lock: Mutex::new(()),
            read_only: AtomicBool::new(false),
            seq: AtomicU64::new(0),
        }
    }

    pub fn set_read_only(&self) {
        self.read_only.store(true, Ordering::SeqCst);
    }

    pub fn subscribe(&self, sink: Arc<dyn EventSink>) {
        self.sinks.lock().unwrap().push(sink);
    }

    pub fn log(&self) -> &Arc<dyn LogPort> {
        &self.log
    }

    pub fn publish<T: Serialize>(
        &self,
        aggregate_id: &str,
        producer: &str,
        event: &T,
    ) -> Result<EventRecord, String> {
        let payload = serde_json::to_value(event).map_err(|e| e.to_string())?;
        self.append_raw(aggregate_id, producer, payload)
    }

    pub fn append_raw(
        &self,
        aggregate_id: &str,
        producer: &str,
        payload: Value,
    ) -> Result<EventRecord, String> {
        if self.read_only.load(Ordering::SeqCst) {
            return Err("event bus is read-only".to_string());
        }
        let _publish_guard = self.publish_lock.lock().unwrap();
        let (aggregate_version, seq) = {
            let versions = self.versions.lock().unwrap();
            let version = versions.get(aggregate_id).copied().unwrap_or(0) + 1;
            let seq = self.seq.load(Ordering::SeqCst) + 1;
            (version, seq)
        };

        let record = EventRecord {
            event_id: self.ids.new_id("evt"),
            schema_version: EVENT_SCHEMA_VERSION,
            seq,
            aggregate_id: aggregate_id.to_string(),
            aggregate_version,
            ts: self.clock.now_rfc3339(),
            producer: producer.to_string(),
            payload,
        };

        let line = serde_json::to_string(&record).map_err(|e| e.to_string())?;
        if let Err(e) = self.journal.append(&line) {
            self.log.error(&format!("journal append failed: {e}"));
            return Err(format!("journal append failed: {e}"));
        }

        self.versions
            .lock()
            .unwrap()
            .insert(aggregate_id.to_string(), aggregate_version);
        self.seq.store(seq, Ordering::SeqCst);

        let sinks = self.sinks.lock().unwrap().clone();
        for sink in sinks {
            sink.on_event(&record);
        }
        Ok(record)
    }

    pub fn current_seq(&self) -> u64 {
        self.seq.load(Ordering::SeqCst)
    }

    pub fn records_since(&self, after: u64) -> Result<Vec<EventRecord>, String> {
        let lines = self.journal.read_all()?;
        let total = lines.len();
        let mut records = Vec::new();
        for (index, line) in lines.into_iter().enumerate() {
            match serde_json::from_str::<EventRecord>(&line) {
                Ok(record) => {
                    if record.seq > after {
                        records.push(record);
                    }
                }
                Err(e) if index + 1 == total => {
                    self.log.warn(&format!(
                        "skipping unreadable journal tail (line {}): {e}",
                        index + 1
                    ));
                }
                Err(e) => {
                    return Err(format!("journal line {} is unreadable: {e}", index + 1));
                }
            }
        }
        Ok(records)
    }

    pub fn restore(&self) -> Result<Vec<EventRecord>, String> {
        let lines = self.journal.read_all()?;
        let mut records = Vec::with_capacity(lines.len());
        let mut versions: HashMap<String, u64> = HashMap::new();
        let mut max_seq = 0u64;

        let total = lines.len();
        for (index, line) in lines.into_iter().enumerate() {
            match serde_json::from_str::<EventRecord>(&line) {
                Ok(record) => {
                    if record.schema_version > EVENT_SCHEMA_VERSION {
                        self.log.error(&format!(
                            "journal event {} uses schema version {}; this build supports up to {}",
                            record.event_id, record.schema_version, EVENT_SCHEMA_VERSION
                        ));
                        return Err(format!(
                            "journal line {} was written by a newer schema (version {})",
                            index + 1,
                            record.schema_version
                        ));
                    }
                    max_seq = max_seq.max(record.seq);
                    versions.insert(record.aggregate_id.clone(), record.aggregate_version);
                    records.push(record);
                }
                Err(e) if index + 1 == total => {
                    self.log.warn(&format!(
                        "skipping unreadable journal tail (line {}): {e}",
                        index + 1
                    ));
                }
                Err(e) => {
                    return Err(format!("journal line {} is unreadable: {e}", index + 1));
                }
            }
        }

        *self.versions.lock().unwrap() = versions;
        self.seq.store(max_seq, Ordering::SeqCst);
        Ok(records)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ports::{ClockPort, IdPort, JournalPort, LogPort};
    use std::sync::atomic::{AtomicBool, AtomicUsize};

    struct MemJournal {
        lines: Mutex<Vec<String>>,
        fail_next: AtomicBool,
    }

    impl JournalPort for MemJournal {
        fn append(&self, line: &str) -> Result<(), String> {
            if self.fail_next.swap(false, Ordering::SeqCst) {
                return Err("disk full".to_string());
            }
            self.lines.lock().unwrap().push(line.to_string());
            Ok(())
        }

        fn read_all(&self) -> Result<Vec<String>, String> {
            Ok(self.lines.lock().unwrap().clone())
        }
    }

    struct StubClock;
    impl ClockPort for StubClock {
        fn now_rfc3339(&self) -> String {
            "2026-01-01T00:00:00Z".to_string()
        }
    }

    struct StubIds(AtomicUsize);
    impl IdPort for StubIds {
        fn new_id(&self, prefix: &str) -> String {
            format!("{prefix}_{}", self.0.fetch_add(1, Ordering::SeqCst))
        }
    }

    struct StubLog;
    impl LogPort for StubLog {
        fn info(&self, _msg: &str) {}
        fn warn(&self, _msg: &str) {}
        fn error(&self, _msg: &str) {}
    }

    fn bus(journal: Arc<MemJournal>) -> EventBus {
        EventBus::new(
            journal,
            Arc::new(StubClock),
            Arc::new(StubIds(AtomicUsize::new(0))),
            Arc::new(StubLog),
        )
    }

    fn record_line(seq: u64, version: u64) -> String {
        serde_json::to_string(&EventRecord {
            event_id: format!("evt_{seq}"),
            schema_version: 1,
            seq,
            aggregate_id: "sess_1".to_string(),
            aggregate_version: version,
            ts: "2026-01-01T00:00:00Z".to_string(),
            producer: "test".to_string(),
            payload: serde_json::json!({ "type": "Test" }),
        })
        .unwrap()
    }

    #[test]
    fn failed_append_does_not_consume_sequence_numbers() {
        let journal = Arc::new(MemJournal {
            lines: Mutex::new(Vec::new()),
            fail_next: AtomicBool::new(true),
        });
        let bus = bus(journal);
        assert!(
            bus.publish("sess_1", "test", &serde_json::json!({}))
                .is_err()
        );
        let record = bus
            .publish("sess_1", "test", &serde_json::json!({}))
            .unwrap();
        assert_eq!(record.seq, 1);
        assert_eq!(record.aggregate_version, 1);
    }

    #[test]
    fn restore_skips_a_torn_tail() {
        let journal = Arc::new(MemJournal {
            lines: Mutex::new(vec![record_line(1, 1), "{not json".to_string()]),
            fail_next: AtomicBool::new(false),
        });
        let bus = bus(journal);
        let records = bus.restore().unwrap();
        assert_eq!(records.len(), 1);
    }

    #[test]
    fn restore_rejects_midfile_corruption() {
        let journal = Arc::new(MemJournal {
            lines: Mutex::new(vec![
                record_line(1, 1),
                "{not json".to_string(),
                record_line(3, 3),
            ]),
            fail_next: AtomicBool::new(false),
        });
        let bus = bus(journal);
        assert!(bus.restore().is_err());
    }

    #[test]
    fn restore_rejects_newer_schema_versions() {
        let mut record: EventRecord = serde_json::from_str(&record_line(1, 1)).unwrap();
        record.schema_version = EVENT_SCHEMA_VERSION + 1;
        let journal = Arc::new(MemJournal {
            lines: Mutex::new(vec![serde_json::to_string(&record).unwrap()]),
            fail_next: AtomicBool::new(false),
        });
        let bus = bus(journal);
        let error = bus.restore().unwrap_err();
        assert!(error.contains("newer schema"), "{error}");
    }

    #[test]
    fn records_since_returns_only_later_durable_records() {
        let journal = Arc::new(MemJournal {
            lines: Mutex::new(vec![
                record_line(1, 1),
                record_line(2, 2),
                record_line(3, 3),
            ]),
            fail_next: AtomicBool::new(false),
        });
        let bus = bus(journal);
        bus.restore().unwrap();
        assert_eq!(bus.current_seq(), 3);

        let records = bus.records_since(1).unwrap();
        assert_eq!(
            records.iter().map(|record| record.seq).collect::<Vec<_>>(),
            vec![2, 3]
        );
        assert!(bus.records_since(3).unwrap().is_empty());
    }

    #[test]
    fn records_since_tolerates_a_torn_tail() {
        let journal = Arc::new(MemJournal {
            lines: Mutex::new(vec![record_line(1, 1), "{not json".to_string()]),
            fail_next: AtomicBool::new(false),
        });
        let bus = bus(journal);
        let records = bus.records_since(0).unwrap();
        assert_eq!(records.len(), 1);
    }
}
