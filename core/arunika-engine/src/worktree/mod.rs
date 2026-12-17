use axum::{
    extract::Query,
    http::HeaderMap,
    response::{IntoResponse, Response},
    routing::{get, post},
    Json, Router,
};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::collections::HashMap;
use std::path::Path;
use std::process::Command;

use crate::paths::{arunika_data_dir, normalize_workspace_path, now_ms};
use crate::session::message::emit_event;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct WorktreeInfo {
    pub name: String,
    pub branch: Option<String>,
    pub directory: String,
}

fn run_git(dir: &Path, args: &[&str]) -> Result<String, String> {
    let mut cmd = Command::new("git");
    cmd.args(args).current_dir(dir);
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(0x08000000);
    }
    let out = cmd
        .output()
        .map_err(|e| format!("Failed to execute git: {}", e))?;
    if !out.status.success() {
        let stderr = String::from_utf8_lossy(&out.stderr).trim().to_string();
        let stdout = String::from_utf8_lossy(&out.stdout).trim().to_string();
        return Err(if stderr.is_empty() { stdout } else { stderr });
    }
    Ok(String::from_utf8_lossy(&out.stdout).trim().to_string())
}

fn sanitize_slug(raw: &str) -> String {
    let cleaned: String = raw
        .trim()
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || c == '-' || c == '_' {
                c
            } else {
                '-'
            }
        })
        .collect();
    let trimmed = cleaned.trim_matches('-');
    if trimmed.is_empty() {
        format!("wt-{}", now_ms())
    } else {
        trimmed.to_string()
    }
}

pub fn list_worktrees(repo_dir: &str) -> Result<Vec<String>, String> {
    let root = Path::new(repo_dir);
    let out = run_git(root, &["worktree", "list", "--porcelain"])?;
    let mut dirs = Vec::new();
    for line in out.lines() {
        if let Some(p) = line.strip_prefix("worktree ") {
            dirs.push(p.trim().replace('\\', "/"));
        }
    }
    Ok(dirs)
}

pub fn create_worktree(repo_dir: &str, name: Option<&str>) -> Result<WorktreeInfo, String> {
    let root = Path::new(repo_dir);
    let _ = run_git(root, &["rev-parse", "--git-dir"])
        .map_err(|_| "Not a git repository".to_string())?;

    let slug = sanitize_slug(name.unwrap_or(""));
    let branch = format!("arunika/{}", slug);
    let wt_base = arunika_data_dir().join("worktree");
    let _ = std::fs::create_dir_all(&wt_base);
    let wt_dir = wt_base.join(&slug);
    let wt_dir_str = wt_dir.to_string_lossy().replace('\\', "/");

    run_git(
        root,
        &["worktree", "add", "-b", &branch, &wt_dir_str],
    )?;

    emit_event(
        repo_dir,
        "worktree.ready",
        json!({
            "name": slug,
            "branch": branch,
            "directory": wt_dir_str
        }),
    );

    Ok(WorktreeInfo {
        name: slug,
        branch: Some(branch),
        directory: wt_dir_str,
    })
}

pub fn remove_worktree(repo_dir: &str, directory: &str) -> Result<bool, String> {
    let root = Path::new(repo_dir);
    let norm = directory.replace('\\', "/");
    let porcelain = run_git(root, &["worktree", "list", "--porcelain"])?;
    let mut target_branch: Option<String> = None;
    let mut in_target = false;
    for line in porcelain.lines() {
        if let Some(p) = line.strip_prefix("worktree ") {
            in_target = p.trim().replace('\\', "/").eq_ignore_ascii_case(&norm);
        } else if in_target {
            if let Some(b) = line.strip_prefix("branch refs/heads/") {
                target_branch = Some(b.trim().to_string());
            }
        }
    }

    run_git(root, &["worktree", "remove", "--force", &norm])?;
    if let Some(b) = target_branch {
        let _ = run_git(root, &["branch", "-D", &b]);
    }
    Ok(true)
}

pub fn reset_worktree(directory: &str) -> Result<bool, String> {
    let wt = Path::new(directory);
    run_git(wt, &["reset", "--hard", "HEAD"])?;
    run_git(wt, &["clean", "-fd"])?;
    Ok(true)
}

fn extract_workspace_dir(q: &HashMap<String, String>, headers: &HeaderMap) -> String {
    let raw = headers
        .get("x-arunika-directory")
        .or_else(|| headers.get("x-opencode-directory"))
        .and_then(|v| v.to_str().ok())
        .or_else(|| q.get("directory").map(|s| s.as_str()))
        .unwrap_or(".");
    normalize_workspace_path(raw)
}

async fn handle_worktree_list(
    Query(q): Query<HashMap<String, String>>,
    headers: HeaderMap,
) -> Response {
    let ws = extract_workspace_dir(&q, &headers);
    match list_worktrees(&ws) {
        Ok(list) => Json(list).into_response(),
        Err(e) => (
            axum::http::StatusCode::BAD_REQUEST,
            Json(json!({ "name": "WorktreeListFailedError", "data": { "message": e } })),
        )
            .into_response(),
    }
}

async fn handle_worktree_create(
    Query(q): Query<HashMap<String, String>>,
    headers: HeaderMap,
    body: Option<Json<Value>>,
) -> Response {
    let ws = extract_workspace_dir(&q, &headers);
    let name = body
        .as_ref()
        .and_then(|b| b.get("name"))
        .and_then(|v| v.as_str())
        .map(|s| s.to_string());
    match create_worktree(&ws, name.as_deref()) {
        Ok(info) => Json(info).into_response(),
        Err(e) => (
            axum::http::StatusCode::BAD_REQUEST,
            Json(json!({ "name": "WorktreeCreateFailedError", "data": { "message": e } })),
        )
            .into_response(),
    }
}

async fn handle_worktree_remove(
    Query(q): Query<HashMap<String, String>>,
    headers: HeaderMap,
    Json(body): Json<Value>,
) -> Response {
    let ws = extract_workspace_dir(&q, &headers);
    let dir = body.get("directory").and_then(|v| v.as_str()).unwrap_or("");
    match remove_worktree(&ws, dir) {
        Ok(ok) => Json(ok).into_response(),
        Err(e) => (
            axum::http::StatusCode::BAD_REQUEST,
            Json(json!({ "name": "WorktreeRemoveFailedError", "data": { "message": e } })),
        )
            .into_response(),
    }
}

async fn handle_worktree_reset(Json(body): Json<Value>) -> Response {
    let dir = body.get("directory").and_then(|v| v.as_str()).unwrap_or("");
    match reset_worktree(dir) {
        Ok(ok) => Json(ok).into_response(),
        Err(e) => (
            axum::http::StatusCode::BAD_REQUEST,
            Json(json!({ "name": "WorktreeResetFailedError", "data": { "message": e } })),
        )
            .into_response(),
    }
}

pub fn router() -> Router {
    Router::new()
        .route(
            "/api/experimental/worktree",
            get(handle_worktree_list)
                .post(handle_worktree_create)
                .delete(handle_worktree_remove),
        )
        .route(
            "/experimental/worktree",
            get(handle_worktree_list)
                .post(handle_worktree_create)
                .delete(handle_worktree_remove),
        )
        .route("/api/experimental/worktree/reset", post(handle_worktree_reset))
        .route("/experimental/worktree/reset", post(handle_worktree_reset))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;

    #[test]
    fn test_worktree_create_list_reset_and_remove() {
        let repo = std::env::temp_dir().join(format!("arunika_wt_repo_{}", now_ms()));
        let _ = std::fs::create_dir_all(&repo);
        run_git(&repo, &["init"]).unwrap();
        run_git(&repo, &["config", "user.email", "test@arunika.dev"]).unwrap();
        run_git(&repo, &["config", "user.name", "Arunika Test"]).unwrap();
        std::fs::write(repo.join("README.md"), "hello\n").unwrap();
        run_git(&repo, &["add", "."]).unwrap();
        run_git(&repo, &["commit", "-m", "init"]).unwrap();

        let repo_str = repo.to_string_lossy().to_string();
        let slug = format!("test-wt-{}", now_ms());
        let info = create_worktree(&repo_str, Some(&slug)).unwrap();
        assert_eq!(info.name, slug);
        assert!(PathBuf::from(&info.directory).exists());

        let list = list_worktrees(&repo_str).unwrap();
        assert!(list.iter().any(|d| d.contains(&slug)));

        std::fs::write(PathBuf::from(&info.directory).join("dirty.txt"), "dirty").unwrap();
        assert!(reset_worktree(&info.directory).unwrap());
        assert!(!PathBuf::from(&info.directory).join("dirty.txt").exists());

        assert!(remove_worktree(&repo_str, &info.directory).unwrap());
        let _ = std::fs::remove_dir_all(&repo);
    }
}
