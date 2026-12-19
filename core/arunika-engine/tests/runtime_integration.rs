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
                    props.is_some_and(|p| p.contains_key(r_str)),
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
                    props.is_some_and(|p| p.contains_key(r_str)),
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

#[tokio::test]
async fn test_isolated_permissions_questions_events_and_session_crud() {
    let rt_a = EngineRuntime::in_memory();
    let rt_b = EngineRuntime::in_memory();
    let mut rx_a = rt_a.session_state.event_sender().subscribe();
    let mut rx_b = rt_b.session_state.event_sender().subscribe();

    let router_a = build_router_with_runtime(rt_a.clone());
    let router_b = build_router_with_runtime(rt_b.clone());

    let create_resp = router_a
        .clone()
        .oneshot(
            Request::builder()
                .method("POST")
                .uri("/api/session")
                .header("Content-Type", "application/json")
                .body(Body::from(r#"{"title":"Isolated Session"}"#))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(create_resp.status(), StatusCode::OK);
    let evt_a = tokio::time::timeout(std::time::Duration::from_millis(200), rx_a.recv())
        .await
        .expect("runtime A receives event")
        .expect("broadcast ok");
    assert_eq!(evt_a["type"], "session.created");
    assert!(
        tokio::time::timeout(std::time::Duration::from_millis(30), rx_b.recv())
            .await
            .is_err()
    );

    let list_b = router_b
        .clone()
        .oneshot(
            Request::builder()
                .method("GET")
                .uri("/api/session")
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    let list_b_bytes = axum::body::to_bytes(list_b.into_body(), 64 * 1024)
        .await
        .unwrap();
    let list_b_json: Value = serde_json::from_slice(&list_b_bytes).unwrap();
    assert_eq!(list_b_json["data"].as_array().unwrap().len(), 0);

    let rt_a_perm = rt_a.clone();
    let perm_task = tokio::spawn(async move {
        rt_a_perm
            .llm
            .host()
            .ask_permission("ses_p1", "bash", vec!["echo hi".to_string()], json!({}), "")
            .await
    });

    tokio::time::sleep(std::time::Duration::from_millis(25)).await;
    let list_perm_b = router_b
        .clone()
        .oneshot(
            Request::builder()
                .method("GET")
                .uri("/api/permission")
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    let perm_b_json: Value = serde_json::from_slice(
        &axum::body::to_bytes(list_perm_b.into_body(), 64 * 1024)
            .await
            .unwrap(),
    )
    .unwrap();
    assert_eq!(perm_b_json["data"].as_array().unwrap().len(), 0);

    let list_perm_a = router_a
        .clone()
        .oneshot(
            Request::builder()
                .method("GET")
                .uri("/api/permission")
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    let perm_a_json: Value = serde_json::from_slice(
        &axum::body::to_bytes(list_perm_a.into_body(), 64 * 1024)
            .await
            .unwrap(),
    )
    .unwrap();
    let perm_id = perm_a_json["data"][0]["id"].as_str().unwrap().to_string();

    let _wrong_reply = router_b
        .clone()
        .oneshot(
            Request::builder()
                .method("POST")
                .uri(format!("/api/permission/{}/reply", perm_id))
                .header("Content-Type", "application/json")
                .body(Body::from(r#"{"reply":"always"}"#))
                .unwrap(),
        )
        .await
        .unwrap();
    tokio::time::sleep(std::time::Duration::from_millis(15)).await;
    assert_eq!(rt_a.permissions.list_pending().len(), 1);

    let right_reply = router_a
        .clone()
        .oneshot(
            Request::builder()
                .method("POST")
                .uri(format!("/api/permission/{}/reply", perm_id))
                .header("Content-Type", "application/json")
                .body(Body::from(r#"{"reply":"always"}"#))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(right_reply.status(), StatusCode::OK);
    assert!(perm_task.await.unwrap().is_ok());

    let eval_a = rt_a.permissions.evaluate_for_session_with_config(
        &rt_a.session_state,
        "ses_p1",
        &[],
        &[],
        "bash",
        "echo hi",
    );
    let eval_b = rt_b.permissions.evaluate_for_session_with_config(
        &rt_b.session_state,
        "ses_p1",
        &[],
        &[],
        "bash",
        "echo hi",
    );
    assert_eq!(eval_a, "allow");
    assert_eq!(eval_b, "ask");

    let rt_a_q = rt_a.clone();
    let q_task = tokio::spawn(async move {
        rt_a_q
            .questions
            .ask_question(
                rt_a_q.events.as_ref(),
                "ses_q1",
                "msg_q1",
                "call_q1",
                vec![json!({ "question": "Proceed?" })],
                "",
            )
            .await
    });

    tokio::time::sleep(std::time::Duration::from_millis(25)).await;
    assert_eq!(rt_b.questions.list_all().len(), 0);
    let q_id = rt_a.questions.list_all()[0]["id"].as_str().unwrap().to_string();

    let _wrong_q = router_b
        .oneshot(
            Request::builder()
                .method("POST")
                .uri(format!("/api/question/{}/reply", q_id))
                .header("Content-Type", "application/json")
                .body(Body::from(r#"{"answers":[["Yes"]]}"#))
                .unwrap(),
        )
        .await
        .unwrap();
    tokio::time::sleep(std::time::Duration::from_millis(15)).await;
    assert_eq!(rt_a.questions.list_all().len(), 1);

    let reject_a = router_a
        .oneshot(
            Request::builder()
                .method("POST")
                .uri(format!("/api/question/{}/reject", q_id))
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(reject_a.status(), StatusCode::OK);
    let q_out = q_task.await.unwrap();
    assert_eq!(q_out["rejected"], json!(true));
    assert!(rt_a.questions.list_all().is_empty());
}

#[tokio::test]
async fn test_abort_cascades_parent_to_child_subagents_per_runtime() {
    let rt_a = EngineRuntime::in_memory();
    let rt_b = EngineRuntime::in_memory();

    rt_a.session_state.with_store(|s| {
        s.sessions.insert(
            "ses_tree_parent".to_string(),
            json!({ "id": "ses_tree_parent", "activeSubagents": ["ses_tree_child"] }),
        );
        s.sessions.insert(
            "ses_tree_child".to_string(),
            json!({ "id": "ses_tree_child", "parentID": "ses_tree_parent" }),
        );
    });
    rt_b.session_state.with_store(|s| {
        s.sessions.insert(
            "ses_tree_child".to_string(),
            json!({ "id": "ses_tree_child" }),
        );
    });

    rt_a.session_state.set_active_run("ses_tree_parent", true);
    rt_a.session_state.set_active_run("ses_tree_child", true);
    rt_b.session_state.set_active_run("ses_tree_child", true);

    let router_a = build_router_with_runtime(rt_a.clone());
    let resp = router_a
        .oneshot(
            Request::builder()
                .method("POST")
                .uri("/api/session/ses_tree_parent/abort")
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(resp.status(), StatusCode::OK);

    assert!(!rt_a.session_state.is_active_run("ses_tree_parent"));
    assert!(!rt_a.session_state.is_active_run("ses_tree_child"));
    assert!(rt_b.session_state.is_active_run("ses_tree_child"));
}

#[tokio::test]
async fn test_session_without_workspace_rejects_read_write_bash_with_workspace_not_set() {
    arunika_engine::clear_active_workspace_root();
    let rt = EngineRuntime::in_memory();
    let session = rt.create_session(arunika_engine::api::CreateSessionOptions::default());
    let sid = session["id"].as_str().expect("session id").to_string();
    let dir = session["directory"].as_str().expect("session directory").to_string();
    assert_eq!(dir, "");

    let cwd = std::env::current_dir().expect("cwd");
    let scratch_marker = cwd.join(".arunika").join("scratch");
    let had_scratch = scratch_marker.exists();
    let unwanted_file = cwd.join("should_not_exist_no_ws.txt");
    let _ = std::fs::remove_file(&unwanted_file);

    for (tool, args) in [
        ("read", json!({ "filePath": "Cargo.toml" })),
        ("write", json!({ "filePath": "should_not_exist_no_ws.txt", "content": "nope" })),
        ("bash", json!({ "command": "echo should_not_run > should_not_exist_no_ws.txt" })),
    ] {
        let out = tokio::time::timeout(
            std::time::Duration::from_secs(5),
            rt.tools.execute(
                ToolExecutionContext {
                    session_id: sid.clone(),
                    assistant_msg_id: "msg_no_ws".to_string(),
                    call_id: tool.to_string(),
                    workspace_dir: dir.clone(),
                },
                tool,
                &args,
            ),
        )
        .await
        .expect("tool call must not hang without workspace");
        assert_eq!(
            out["error"].as_str(),
            Some("workspace_not_set"),
            "tool {tool} returned unexpected output: {out}"
        );
    }

    assert!(!unwanted_file.exists(), "must not create file in cwd without workspace");
    if !had_scratch {
        assert!(!scratch_marker.exists(), "must not create .arunika/scratch in cwd");
    }
}

#[tokio::test]
async fn test_absolute_write_outside_workspace_creates_no_baseline_and_succeeds() {
    arunika_engine::clear_active_workspace_root();
    let rt = EngineRuntime::in_memory();
    let cwd = std::env::current_dir().expect("cwd");
    let cwd_baseline = cwd.join(".arunika").join("baseline");
    let had_cwd_baseline = cwd_baseline.exists();

    let temp_dir = std::env::temp_dir().join(format!(
        "arunika_abs_write_{}",
        arunika_engine::paths::now_ms()
    ));
    let _ = std::fs::remove_dir_all(&temp_dir);
    std::fs::create_dir_all(&temp_dir).expect("create temp dir");
    let target_file = temp_dir.join("outside.txt");
    let payload = json!({
        "filePath": target_file.to_string_lossy().to_string(),
        "content": "hello absolute outside write"
    });

    let router = build_router_with_runtime(rt);
    let resp = router
        .oneshot(
            Request::builder()
                .method("POST")
                .uri("/api/desktop/write-file")
                .header("Content-Type", "application/json")
                .body(Body::from(payload.to_string()))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(resp.status(), StatusCode::OK);
    let bytes = axum::body::to_bytes(resp.into_body(), 16 * 1024)
        .await
        .unwrap();
    let body: Value = serde_json::from_slice(&bytes).expect("json body");
    assert_eq!(body["success"], json!(true));
    assert_eq!(
        std::fs::read_to_string(&target_file).expect("read written file"),
        "hello absolute outside write"
    );
    assert!(!temp_dir.join(".arunika").join("baseline").exists());
    assert!(!temp_dir.join(".arunika").exists());
    if !had_cwd_baseline {
        assert!(!cwd_baseline.exists());
    }

    let _ = std::fs::remove_dir_all(&temp_dir);
}
