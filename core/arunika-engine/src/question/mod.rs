use axum::{
    extract::Path as AxumPath,
    response::{IntoResponse, Response},
    routing::{get, post},
    Extension, Json, Router,
};
use arunika_contracts::EventSink;
use serde_json::{json, Value};
use std::collections::HashMap;
use std::sync::{Arc, Mutex, OnceLock};
use tokio::sync::oneshot;

use crate::host::EngineEventSink;
use crate::paths::gen_id;

pub struct PendingQuestion {
    pub id: String,
    pub session_id: String,
    pub directory: String,
    pub questions: Vec<Value>,
    pub tool: Value,
    pub reply_tx: Option<oneshot::Sender<Option<Vec<Vec<String>>>>>,
}

pub struct EngineQuestionState {
    pending: Mutex<HashMap<String, PendingQuestion>>,
}

impl Default for EngineQuestionState {
    fn default() -> Self {
        Self::new()
    }
}

impl EngineQuestionState {
    pub fn new() -> Self {
        Self {
            pending: Mutex::new(HashMap::new()),
        }
    }

    pub fn shared() -> &'static Arc<Self> {
        static SHARED: OnceLock<Arc<EngineQuestionState>> = OnceLock::new();
        SHARED.get_or_init(|| Arc::new(Self::new()))
    }

    pub fn list_all(&self) -> Vec<Value> {
        self.pending
            .lock()
            .map(|g| {
                g.values()
                    .map(|pq| {
                        json!({
                            "id": pq.id,
                            "sessionID": pq.session_id,
                            "questions": pq.questions,
                            "tool": pq.tool
                        })
                    })
                    .collect()
            })
            .unwrap_or_default()
    }

    pub fn list_session(&self, sid: &str) -> Vec<Value> {
        self.pending
            .lock()
            .map(|g| {
                g.values()
                    .filter(|pq| pq.session_id == sid)
                    .map(|pq| {
                        json!({
                            "id": pq.id,
                            "sessionID": pq.session_id,
                            "questions": pq.questions,
                            "tool": pq.tool
                        })
                    })
                    .collect()
            })
            .unwrap_or_default()
    }

    pub fn resolve_reply(
        &self,
        events: &dyn EventSink,
        req_id: &str,
        body_opt: Option<&Value>,
    ) -> bool {
        let removed = self.pending.lock().ok().and_then(|mut g| g.remove(req_id));
        if let Some(mut pq) = removed {
            if let Some(body) = body_opt {
                let answers: Vec<Vec<String>> = body
                    .get("answers")
                    .and_then(|v| serde_json::from_value(v.clone()).ok())
                    .unwrap_or_default();
                events.emit(
                    &pq.directory,
                    "question.v2.replied",
                    json!({
                        "sessionID": pq.session_id,
                        "requestID": pq.id,
                        "answers": answers
                    }),
                );
                if let Some(tx) = pq.reply_tx.take() {
                    let _ = tx.send(Some(answers));
                }
            } else {
                events.emit(
                    &pq.directory,
                    "question.v2.rejected",
                    json!({
                        "sessionID": pq.session_id,
                        "requestID": pq.id
                    }),
                );
                if let Some(tx) = pq.reply_tx.take() {
                    let _ = tx.send(None);
                }
            }
            true
        } else {
            false
        }
    }

    pub async fn ask_question(
        &self,
        events: &dyn EventSink,
        session_id: &str,
        assistant_msg_id: &str,
        call_id: &str,
        questions: Vec<Value>,
        workspace_dir: &str,
    ) -> Value {
        self.ask_question_with_timeout(
            events,
            session_id,
            assistant_msg_id,
            call_id,
            questions,
            workspace_dir,
            std::time::Duration::from_secs(600),
        )
        .await
    }

    #[allow(clippy::too_many_arguments)]
    pub async fn ask_question_with_timeout(
        &self,
        events: &dyn EventSink,
        session_id: &str,
        assistant_msg_id: &str,
        call_id: &str,
        questions: Vec<Value>,
        workspace_dir: &str,
        timeout: std::time::Duration,
    ) -> Value {
        let req_id = gen_id("req");
        let tool_val = json!({
            "callID": call_id,
            "messageID": assistant_msg_id,
            "sessionID": session_id,
            "name": "question",
            "args": { "questions": questions }
        });

        let (tx, rx) = oneshot::channel();
        if let Ok(mut g) = self.pending.lock() {
            g.insert(
                req_id.clone(),
                PendingQuestion {
                    id: req_id.clone(),
                    session_id: session_id.to_string(),
                    directory: workspace_dir.to_string(),
                    questions: questions.clone(),
                    tool: tool_val.clone(),
                    reply_tx: Some(tx),
                },
            );
        }

        events.emit(
            workspace_dir,
            "question.v2.asked",
            json!({
                "id": req_id,
                "sessionID": session_id,
                "questions": questions,
                "tool": tool_val
            }),
        );

        let ans = tokio::time::timeout(timeout, rx).await;
        if let Ok(mut g) = self.pending.lock() {
            g.remove(&req_id);
        }

        match ans {
            Ok(Ok(Some(answers))) => json!({ "answers": answers }),
            Ok(Ok(None)) => {
                json!({ "rejected": true, "message": "User declined or cancelled question." })
            }
            _ => json!({ "timed_out": true, "message": "User question timed out." }),
        }
    }
}

pub fn router() -> Router {
    Router::new()
        .route("/api/question", get(handle_question_list_all))
        .route("/question", get(handle_question_list_all))
        .route("/api/session/:id/question", get(handle_question_list_session))
        .route("/session/:id/question", get(handle_question_list_session))
        .route(
            "/api/session/:id/question/:reqId/reply",
            post(handle_question_reply_session),
        )
        .route(
            "/session/:id/question/:reqId/reply",
            post(handle_question_reply_session),
        )
        .route(
            "/api/question/:reqId/reply",
            post(handle_question_reply_global),
        )
        .route("/question/:reqId/reply", post(handle_question_reply_global))
        .route(
            "/api/session/:id/question/:reqId/reject",
            post(handle_question_reject_session),
        )
        .route(
            "/session/:id/question/:reqId/reject",
            post(handle_question_reject_session),
        )
        .route(
            "/api/question/:reqId/reject",
            post(handle_question_reject_global),
        )
        .route("/question/:reqId/reject", post(handle_question_reject_global))
}

pub fn resolve_question_reply(req_id: &str, body_opt: Option<&Value>) -> Response {
    EngineQuestionState::shared().resolve_reply(&EngineEventSink::default(), req_id, body_opt);
    Json(json!(true)).into_response()
}

pub async fn ask_question(
    session_id: &str,
    assistant_msg_id: &str,
    call_id: &str,
    questions: Vec<Value>,
    workspace_dir: &str,
) -> Value {
    EngineQuestionState::shared()
        .ask_question(
            &EngineEventSink::default(),
            session_id,
            assistant_msg_id,
            call_id,
            questions,
            workspace_dir,
        )
        .await
}

async fn handle_question_list_all(rt: Option<Extension<Arc<crate::EngineRuntime>>>) -> Response {
    let list = match rt {
        Some(Extension(r)) => r.questions.list_all(),
        None => EngineQuestionState::shared().list_all(),
    };
    Json(json!({ "data": list })).into_response()
}

async fn handle_question_list_session(
    rt: Option<Extension<Arc<crate::EngineRuntime>>>,
    AxumPath(sid): AxumPath<String>,
) -> Response {
    let list = match rt {
        Some(Extension(r)) => r.questions.list_session(&sid),
        None => EngineQuestionState::shared().list_session(&sid),
    };
    Json(json!({ "data": list })).into_response()
}

async fn handle_question_reply_session(
    rt: Option<Extension<Arc<crate::EngineRuntime>>>,
    AxumPath((_sid, req_id)): AxumPath<(String, String)>,
    Json(body): Json<Value>,
) -> Response {
    handle_question_reply_global(rt, AxumPath(req_id), Json(body)).await
}

async fn handle_question_reply_global(
    rt: Option<Extension<Arc<crate::EngineRuntime>>>,
    AxumPath(req_id): AxumPath<String>,
    Json(body): Json<Value>,
) -> Response {
    match rt {
        Some(Extension(r)) => {
            r.questions.resolve_reply(r.events.as_ref(), &req_id, Some(&body));
        }
        None => {
            EngineQuestionState::shared().resolve_reply(
                &EngineEventSink::default(),
                &req_id,
                Some(&body),
            );
        }
    }
    Json(json!(true)).into_response()
}

async fn handle_question_reject_session(
    rt: Option<Extension<Arc<crate::EngineRuntime>>>,
    AxumPath((_sid, req_id)): AxumPath<(String, String)>,
) -> Response {
    handle_question_reject_global(rt, AxumPath(req_id)).await
}

async fn handle_question_reject_global(
    rt: Option<Extension<Arc<crate::EngineRuntime>>>,
    AxumPath(req_id): AxumPath<String>,
) -> Response {
    match rt {
        Some(Extension(r)) => {
            r.questions.resolve_reply(r.events.as_ref(), &req_id, None);
        }
        None => {
            EngineQuestionState::shared().resolve_reply(&EngineEventSink::default(), &req_id, None);
        }
    }
    Json(json!(true)).into_response()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn test_question_state_isolates_and_cleans_up_timeouts() {
        let state_a = EngineQuestionState::new();
        let state_b = EngineQuestionState::new();
        let sink = EngineEventSink::default();

        let resp = state_a
            .ask_question_with_timeout(
                &sink,
                "ses_q1",
                "msg_1",
                "call_1",
                vec![json!({ "question": "Pick one?" })],
                "",
                std::time::Duration::from_millis(15),
            )
            .await;
        assert_eq!(resp["timed_out"], json!(true));
        assert!(state_a.list_all().is_empty());
        assert!(state_b.list_all().is_empty());
    }
}
