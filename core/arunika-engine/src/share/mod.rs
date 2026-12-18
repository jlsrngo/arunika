use axum::{
    extract::Path,
    http::StatusCode,
    response::{IntoResponse, Response},
    routing::post,
    Extension, Json, Router,
};
use serde_json::json;
use std::sync::Arc;

pub fn share(_session_id: &str) -> Result<(), String> {
    Err("Session sharing has been discontinued".to_string())
}

pub fn unshare_on(rt: &crate::EngineRuntime, session_id: &str) -> Result<(), String> {
    let found = rt.session_state.with_store(|store| {
        let Some(sess) = store.sessions.get_mut(session_id) else {
            return false;
        };
        if let Some(obj) = sess.as_object_mut() {
            obj.remove("share");
        }
        rt.session_state.save_store(store);
        true
    });
    if found {
        Ok(())
    } else {
        Err(format!("Session '{}' not found", session_id))
    }
}

async fn handle_share(Path(id): Path<String>) -> Response {
    match share(&id) {
        Ok(()) => Json(json!({ "shared": true })).into_response(),
        Err(err) => (StatusCode::GONE, Json(json!({ "error": err }))).into_response(),
    }
}

async fn handle_unshare(
    Path(id): Path<String>,
    rt_opt: Option<Extension<Arc<crate::EngineRuntime>>>,
) -> Response {
    let rt = rt_opt
        .map(|Extension(r)| r)
        .unwrap_or_else(|| Arc::clone(crate::EngineRuntime::shared()));
    match unshare_on(&rt, &id) {
        Ok(()) => Json(json!({ "unshared": true })).into_response(),
        Err(err) => (StatusCode::NOT_FOUND, Json(json!({ "error": err }))).into_response(),
    }
}

pub fn router() -> Router {
    Router::new()
        .route("/api/session/:id/share", post(handle_share).delete(handle_unshare))
        .route("/session/:id/share", post(handle_share).delete(handle_unshare))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::paths::gen_id;

    #[test]
    fn test_share_discontinued_and_unshare_clears_field() {
        assert!(share("ses_1").is_err());

        let rt = crate::EngineRuntime::with_state(Arc::new(
            crate::session::session::EngineSessionState::in_memory(),
        ));
        let sid = gen_id("ses_share");
        rt.session_state.with_store(|store| {
            store.sessions.insert(
                sid.clone(),
                json!({ "id": sid, "share": { "url": "https://example.com/s/1" } }),
            );
            rt.session_state.save_store(store);
        });

        unshare_on(&rt, &sid).unwrap();
        let has_share = rt.session_state.with_store(|store| {
            store
                .sessions
                .get(&sid)
                .and_then(|s| s.get("share"))
                .is_some()
        });
        assert!(!has_share);
    }
}
