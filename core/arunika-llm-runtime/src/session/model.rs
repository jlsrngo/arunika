
use crate::provider::read_arunika_config;
use crate::LlmRuntime;
use arunika_contracts::paths::now_ms;
use axum::{
    extract::Path as AxumPath,
    http::StatusCode,
    response::{IntoResponse, Response},
    Json,
};
use serde_json::{json, Value};

pub fn default_model_ref_with(rt: &LlmRuntime) -> Value {
    let recent_model = rt.with_store(|store| {
        let mut list: Vec<&Value> = store.sessions.values().collect();
        list.sort_by_key(|s| s.pointer("/time/updated").and_then(|v| v.as_u64()).unwrap_or(0));
        list.last().and_then(|s| s.get("model")).cloned()
    });

    if let Some(m) = recent_model {
        if let (Some(pid), Some(mid)) = (
            m.get("providerID").and_then(|v| v.as_str()),
            m.get("id").and_then(|v| v.as_str()),
        ) {
            if !pid.is_empty() && !mid.is_empty() {
                return json!({
                    "providerID": pid,
                    "id": mid
                });
            }
        }
    }

    let cfg = read_arunika_config();
    let model_str = cfg
        .pointer("/provider/antigravity/options/defaultModel")
        .or_else(|| cfg.get("defaultModel"))
        .and_then(|v| v.as_str())
        .unwrap_or("gemini-3.8-flash-low");
    json!({
        "providerID": "antigravity",
        "id": model_str
    })
}

pub async fn handle_switch_model_with(
    rt: &LlmRuntime,
    AxumPath(id): AxumPath<String>,
    Json(body): Json<Value>,
) -> Response {
    let model = body.get("model").cloned().unwrap_or_else(|| body.clone());
    let updated = rt.with_store(|store| {
        if let Some(s) = store.sessions.get_mut(&id) {
            s["model"] = model.clone();
            s["time"]["updated"] = json!(now_ms());
            let cloned = s.clone();
            rt.save_store(store);
            Some(cloned)
        } else {
            None
        }
    });
    if let Some(s) = updated {
        Json(json!({ "data": s, "ok": true })).into_response()
    } else {
        (
            StatusCode::NOT_FOUND,
            Json(json!({ "error": "Session not found" })),
        )
            .into_response()
    }
}

pub async fn handle_abort_with(rt: &LlmRuntime, AxumPath(id): AxumPath<String>) -> Response {
    rt.set_active_run(&id, false);
    Json(json!({ "data": { "aborted": true } })).into_response()
}

