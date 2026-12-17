use arunika_contracts::{LlmHostContext, ToolExecutionContext, ToolExecutor};
use arunika_engine::bridge::schema::{normalize_openai_schema, sanitize_gemini_schema};
use arunika_engine::host::{EngineEventSink, EngineLlmHost, EngineToolHost};
use arunika_engine::session::session::EngineSessionState;
use arunika_engine::{build_router_with_runtime, EngineRuntime};
use arunika_tool_runtime::{build_tool_definitions, ToolRuntime};
use axum::body::Body;
use axum::http::{Request, StatusCode};
use serde_json::{json, Value};
use std::sync::Arc;
use tower::ServiceExt;

fn assert_valid_schema_recursive(val: &Value, path: &str) {
    if let Some(obj) = val.as_object() {
        for forbidden in &["$schema", "additionalProperties", "title", "default"] {
            if obj.contains_key(*forbidden) && path != "root" && !path.ends_with(".properties") {
                panic!("Schema at '{}' contains forbidden keyword '{}'", path, forbidden);
            }
        }

        if let Some(req) = obj.get("required").and_then(|v| v.as_array()) {
            let props = obj.get("properties").and_then(|v| v.as_object());
            for r in req {
                let r_str = r.as_str().expect("required item must be a string");
                assert!(
                    props.map_or(false, |p| p.contains_key(r_str)),
                    "Schema at '{}' has required property '{}' not found in properties!",
                    path,
                    r_str
                );
            }
        }

        for (k, v) in obj {
            let next_path = format!("{}.{}", path, k);
            assert_valid_schema_recursive(v, &next_path);
        }
    } else if let Some(arr) = val.as_array() {
        for (idx, item) in arr.iter().enumerate() {
            let next_path = format!("{}[{}]", path, idx);
            assert_valid_schema_recursive(item, &next_path);
        }
    }
}

#[test]
fn test_all_registered_tools_produce_valid_gemini_and_openai_schemas() {
    let defs = build_tool_definitions();
    assert!(!defs.is_empty(), "Tool definitions must not be empty");

    for (idx, tool) in defs.iter().enumerate() {
        let fn_obj = tool.get("function").unwrap_or(tool);
        let name = fn_obj.get("name").and_then(|v| v.as_str()).unwrap_or("unknown");
        let raw_params = fn_obj
            .get("parameters")
            .cloned()
            .unwrap_or_else(|| json!({ "type": "object", "properties": {} }));

        let gemini_params = sanitize_gemini_schema(&raw_params);
        assert_valid_schema_recursive(&gemini_params, &format!("gemini.tools[{}]:{}", idx, name));

        let openai_params = normalize_openai_schema(&raw_params);
        if let Some(req) = openai_params.get("required").and_then(|v| v.as_array()) {
            let props = openai_params.get("properties").and_then(|v| v.as_object());
            for r in req {
                let r_str = r.as_str().unwrap();
                assert!(
                    props.map_or(false, |p| p.contains_key(r_str)),
                    "OpenAI schema for tool '{}' has required '{}' not in properties",
                    name,
                    r_str
                );
            }
        }
    }
}

#[tokio::test]
async fn test_runtime_wiring_and_tool_executor_contract() {
    arunika_engine::ensure_runtime_registered();

    let runtime = ToolRuntime::new(Arc::new(EngineToolHost::default()));
    assert!(!runtime.tool_definitions().is_empty());

    let repaired = runtime
        .repair_tool_args("```json\n{\"pattern\": \"*.xlsx\",}\n```")
        .expect("JSON repair should succeed");
    assert_eq!(repaired["pattern"], "*.xlsx");

    let (bounded, truncated) = runtime.bound_output("read", "ok");
    assert_eq!(bounded, "ok");
    assert!(!truncated);

    let temp_ws = std::env::temp_dir().join("arunika_runtime_integration_ws");
    let _ = std::fs::create_dir_all(&temp_ws);
    let out = runtime
        .execute(
            ToolExecutionContext {
                session_id: "int_test".to_string(),
                assistant_msg_id: "msg_1".to_string(),
                call_id: "call_1".to_string(),
                workspace_dir: temp_ws.to_string_lossy().to_string(),
            },
            "glob",
            &json!({ "pattern": "*" }),
        )
        .await;
    assert!(out.get("error").is_none(), "glob should succeed: {}", out);
    let _ = std::fs::remove_dir_all(&temp_ws);
}

#[tokio::test]
async fn test_isolated_host_and_tool_contract_delegation() {
    let tool_rt: Arc<dyn ToolExecutor> = Arc::new(ToolRuntime::new(Arc::new(EngineToolHost::default())));
    let state_a = Arc::new(EngineSessionState::in_memory());
    let state_b = Arc::new(EngineSessionState::in_memory());
    let host_a = EngineLlmHost::new(Arc::new(EngineEventSink::default()), tool_rt.clone(), state_a);
    let host_b = EngineLlmHost::new(Arc::new(EngineEventSink::default()), tool_rt, state_b);

    host_a.set_active_run("ses_iso_1", true);
    assert!(host_a.is_active_run("ses_iso_1"));
    assert!(!host_b.is_active_run("ses_iso_1"));

    host_a.with_session_store(&mut |s| {
        s.sessions.insert("ses_iso_1".to_string(), json!({ "id": "ses_iso_1" }));
    });
    let mut found_in_b = false;
    host_b.with_session_store(&mut |s| {
        found_in_b = s.sessions.contains_key("ses_iso_1");
    });
    assert!(!found_in_b);
}

#[tokio::test]
async fn test_isolated_routers_and_abort_lifecycle() {
    let rt_a = EngineRuntime::in_memory();
    let rt_b = EngineRuntime::in_memory();
    rt_a.session_state.set_active_run("ses_iso_router_a", true);
    rt_b.session_state.set_active_run("ses_iso_router_b", true);

    let router_a = build_router_with_runtime(rt_a.clone());
    let router_b = build_router_with_runtime(rt_b.clone());

    let resp_a = router_a
        .clone()
        .oneshot(
            Request::builder()
                .method("GET")
                .uri("/api/session/active")
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(resp_a.status(), StatusCode::OK);
    let body_a = axum::body::to_bytes(resp_a.into_body(), 64 * 1024)
        .await
        .unwrap();
    let json_a: Value = serde_json::from_slice(&body_a).unwrap();
    assert!(json_a["data"].get("ses_iso_router_a").is_some());
    assert!(json_a["data"].get("ses_iso_router_b").is_none());

    let abort_resp = router_b
        .clone()
        .oneshot(
            Request::builder()
                .method("POST")
                .uri("/api/session/ses_iso_router_a/abort")
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(abort_resp.status(), StatusCode::OK);
    assert!(rt_a.session_state.is_active_run("ses_iso_router_a"));

    let abort_a_resp = router_a
        .oneshot(
            Request::builder()
                .method("POST")
                .uri("/api/session/ses_iso_router_a/abort")
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(abort_a_resp.status(), StatusCode::OK);
    assert!(!rt_a.session_state.is_active_run("ses_iso_router_a"));
    assert!(rt_b.session_state.is_active_run("ses_iso_router_b"));
}
