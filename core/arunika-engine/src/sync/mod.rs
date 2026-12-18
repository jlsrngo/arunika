use axum::{
    extract::Query,
    response::{IntoResponse, Response},
    routing::get,
    Json, Router,
};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::collections::{HashMap, VecDeque};
use std::sync::{Mutex, OnceLock};

const MAX_SYNC_EVENTS: usize = 1000;

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct SyncEvent {
    pub id: String,
    pub seq: u64,
    #[serde(rename = "type")]
    pub event_type: String,
    pub aggregate_id: String,
    pub timestamp: u64,
    pub data: Value,
}

#[derive(Default)]
pub struct SyncLog {
    next_seq: u64,
    events: VecDeque<SyncEvent>,
}

impl SyncLog {
    pub fn append(&mut self, event_type: &str, aggregate_id: &str, data: Value) -> SyncEvent {
        self.next_seq += 1;
        let evt = SyncEvent {
            id: crate::paths::gen_id("syn"),
            seq: self.next_seq,
            event_type: event_type.to_string(),
            aggregate_id: aggregate_id.to_string(),
            timestamp: crate::paths::now_ms(),
            data,
        };
        if self.events.len() >= MAX_SYNC_EVENTS {
            self.events.pop_front();
        }
        self.events.push_back(evt.clone());
        evt
    }

    pub fn since(&self, seq: u64) -> Vec<SyncEvent> {
        self.events
            .iter()
            .filter(|e| e.seq > seq)
            .cloned()
            .collect()
    }

    pub fn latest_seq(&self) -> u64 {
        self.next_seq
    }
}

static GLOBAL_SYNC_LOG: OnceLock<Mutex<SyncLog>> = OnceLock::new();

pub fn global_sync_log() -> &'static Mutex<SyncLog> {
    GLOBAL_SYNC_LOG.get_or_init(|| Mutex::new(SyncLog::default()))
}

pub fn record_sync_event(event_type: &str, aggregate_id: &str, data: Value) -> SyncEvent {
    let mut guard = global_sync_log().lock().unwrap_or_else(|e| e.into_inner());
    guard.append(event_type, aggregate_id, data)
}

pub fn list_sync_events_since(since: u64) -> (Vec<SyncEvent>, u64) {
    let guard = global_sync_log().lock().unwrap_or_else(|e| e.into_inner());
    (guard.since(since), guard.latest_seq())
}

async fn handle_sync_events(Query(q): Query<HashMap<String, String>>) -> Response {
    let since = q
        .get("since")
        .and_then(|s| s.parse::<u64>().ok())
        .unwrap_or(0);
    let (events, latest_seq) = list_sync_events_since(since);
    Json(json!({
        "events": events,
        "latestSeq": latest_seq
    }))
    .into_response()
}

pub fn router() -> Router {
    Router::new()
        .route("/api/sync/events", get(handle_sync_events))
        .route("/sync/events", get(handle_sync_events))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_sync_event_append_and_replay_since() {
        let mut log = SyncLog::default();
        let e1 = log.append("session.created", "ses_1", json!({ "title": "A" }));
        let e2 = log.append("session.updated", "ses_1", json!({ "title": "B" }));
        assert_eq!(e1.seq, 1);
        assert_eq!(e2.seq, 2);
        assert_eq!(log.latest_seq(), 2);
        assert_eq!(log.since(0).len(), 2);
        let after_1 = log.since(1);
        assert_eq!(after_1.len(), 1);
        assert_eq!(after_1[0].id, e2.id);
    }
}
