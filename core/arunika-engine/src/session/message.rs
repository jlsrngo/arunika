use crate::paths::{gen_id, now_ms};
use serde_json::{json, Value};
use tokio::sync::broadcast;

#[allow(unused_imports)]
pub use crate::question::{resolve_question_reply, PendingQuestion, PENDING_QUESTIONS};

pub fn get_event_sender() -> broadcast::Sender<Value> {
    crate::session::session::EngineSessionState::shared()
        .event_sender()
        .clone()
}

pub fn emit_event_on(
    tx: &broadcast::Sender<Value>,
    directory: &str,
    event_type: &str,
    properties: Value,
) {
    let id = gen_id("evt");
    let now = now_ms();
    let mut payload = json!({
        "id": id,
        "type": event_type,
        "time": now,
        "directory": directory,
        "properties": properties.clone(),
        "data": properties.clone(),
        "payload": {
            "id": id,
            "type": event_type,
            "time": now,
            "properties": properties.clone(),
            "data": properties.clone(),
        }
    });
    if let Some(obj) = properties.as_object() {
        if let Some(map) = payload.as_object_mut() {
            for (k, v) in obj {
                map.insert(k.clone(), v.clone());
            }
        }
    }
    if let Some(normalized) = super::event_normalizer::normalize_engine_event(&payload, "") {
        if let Some(map) = payload.as_object_mut() {
            map.insert("_ui".to_string(), normalized.clone());
            if let Some(inner) = map.get_mut("payload").and_then(|v| v.as_object_mut()) {
                inner.insert("_ui".to_string(), normalized);
            }
        }
    }
    let _ = tx.send(payload);
}

pub fn emit_event(directory: &str, event_type: &str, properties: Value) {
    emit_event_on(
        crate::session::session::EngineSessionState::shared().event_sender(),
        directory,
        event_type,
        properties,
    );
}
