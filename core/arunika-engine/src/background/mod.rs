use crate::paths::{gen_id, normalize_workspace_path, now_ms};
use futures_util::FutureExt;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::collections::HashMap;
use std::future::Future;
use std::pin::Pin;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;
use tokio::sync::watch;
use tokio::task::AbortHandle;

pub type BoxJobFuture = Pin<Box<dyn Future<Output = Result<String, String>> + Send + 'static>>;
pub type PromoteCallback = Box<dyn FnOnce(JobInfo) + Send + 'static>;

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum JobStatus {
    Running,
    Completed,
    Error,
    Cancelled,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct JobInfo {
    pub id: String,
    #[serde(rename = "type")]
    pub kind: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub title: Option<String>,
    pub status: JobStatus,
    pub started_at: u64,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub completed_at: Option<u64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub output: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub error: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub metadata: Option<Value>,
}

pub struct StartInput {
    pub id: Option<String>,
    pub kind: String,
    pub title: Option<String>,
    pub metadata: Option<Value>,
    pub on_promote: Option<PromoteCallback>,
    pub run: BoxJobFuture,
}

pub struct ExtendInput {
    pub id: String,
    pub run: BoxJobFuture,
}

pub struct WaitInput {
    pub id: String,
    pub timeout: Option<Duration>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct WaitResult {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub info: Option<JobInfo>,
    pub timed_out: bool,
}

struct JobSignals {
    done: watch::Sender<Option<JobInfo>>,
    promoted: watch::Sender<Option<JobInfo>>,
    tail: watch::Sender<u64>,
}

impl JobSignals {
    fn new() -> Self {
        Self {
            done: watch::channel(None).0,
            promoted: watch::channel(None).0,
            tail: watch::channel(0).0,
        }
    }
}

struct ActiveJob {
    info: JobInfo,
    signals: Arc<JobSignals>,
    token: u64,
    pending: usize,
    next_seq: u64,
    latest_output: Option<(u64, String)>,
    on_promote: Option<PromoteCallback>,
    aborts: Vec<AbortHandle>,
}

#[derive(Clone)]
pub struct EngineBackgroundState {
    jobs: Arc<Mutex<HashMap<String, HashMap<String, ActiveJob>>>>,
}

impl Default for EngineBackgroundState {
    fn default() -> Self {
        Self::new()
    }
}

static JOB_TOKEN: AtomicU64 = AtomicU64::new(1);

fn next_token() -> u64 {
    JOB_TOKEN.fetch_add(1, Ordering::Relaxed)
}

fn workspace_key(workspace_dir: &str) -> String {
    normalize_workspace_path(workspace_dir)
}

fn is_background(info: &JobInfo) -> bool {
    info.metadata
        .as_ref()
        .and_then(|m| m.get("background"))
        .and_then(|v| v.as_bool())
        .unwrap_or(false)
}

fn mark_background(info: &mut JobInfo) {
    match info.metadata.as_mut() {
        Some(Value::Object(map)) => {
            map.insert("background".to_string(), Value::Bool(true));
        }
        _ => {
            info.metadata = Some(json!({ "background": true }));
        }
    }
}

async fn wait_done(rx: &mut watch::Receiver<Option<JobInfo>>) -> Option<JobInfo> {
    loop {
        if let Some(info) = rx.borrow_and_update().clone() {
            return Some(info);
        }
        if rx.changed().await.is_err() {
            return rx.borrow().clone();
        }
    }
}

async fn wait_promoted_or_done(
    promoted: &mut watch::Receiver<Option<JobInfo>>,
    done: &mut watch::Receiver<Option<JobInfo>>,
) -> Option<JobInfo> {
    loop {
        if let Some(info) = promoted.borrow_and_update().clone() {
            return Some(info);
        }
        if done.borrow_and_update().is_some() {
            return None;
        }
        tokio::select! {
            res = promoted.changed() => {
                if res.is_err() {
                    return None;
                }
            }
            res = done.changed() => {
                if res.is_err() {
                    return None;
                }
            }
        }
    }
}

fn spawn_segment(
    state: EngineBackgroundState,
    key: String,
    id: String,
    token: u64,
    seq: u64,
    signals: Arc<JobSignals>,
    wait_previous: bool,
    run: BoxJobFuture,
) -> AbortHandle {
    let signals_task = signals.clone();
    let state_task = state.clone();
    let handle = tokio::spawn(async move {
        if wait_previous {
            let mut tail_rx = signals_task.tail.subscribe();
            loop {
                if *tail_rx.borrow_and_update() >= seq {
                    break;
                }
                if tail_rx.changed().await.is_err() {
                    break;
                }
            }
        }
        let outcome = std::panic::AssertUnwindSafe(run)
            .catch_unwind()
            .await
            .unwrap_or_else(|_| Err("Background job panicked".to_string()));
        signals_task.tail.send_modify(|value| {
            if *value < seq + 1 {
                *value = seq + 1;
            }
        });
        state_task.settle(&key, &id, token, seq, outcome);
    });
    handle.abort_handle()
}

impl EngineBackgroundState {
    pub fn new() -> Self {
        Self {
            jobs: Arc::new(Mutex::new(HashMap::new())),
        }
    }

    fn lock_jobs(&self) -> std::sync::MutexGuard<'_, HashMap<String, HashMap<String, ActiveJob>>> {
        self.jobs.lock().unwrap_or_else(|e| e.into_inner())
    }

    pub fn list(&self, workspace_dir: &str) -> Vec<JobInfo> {
        let key = workspace_key(workspace_dir);
        let guard = self.lock_jobs();
        let mut infos: Vec<JobInfo> = guard
            .get(&key)
            .map(|ws| ws.values().map(|job| job.info.clone()).collect())
            .unwrap_or_default();
        infos.sort_by(|a, b| a.started_at.cmp(&b.started_at).then_with(|| a.id.cmp(&b.id)));
        infos
    }

    pub fn get(&self, workspace_dir: &str, id: &str) -> Option<JobInfo> {
        let key = workspace_key(workspace_dir);
        let guard = self.lock_jobs();
        guard
            .get(&key)
            .and_then(|ws| ws.get(id))
            .map(|job| job.info.clone())
    }

    pub fn start(&self, workspace_dir: &str, input: StartInput) -> JobInfo {
        let key = workspace_key(workspace_dir);
        let id = input.id.unwrap_or_else(|| gen_id("job"));
        let mut guard = self.lock_jobs();
        let ws = guard.entry(key.clone()).or_default();
        if let Some(existing) = ws.get(&id) {
            if existing.info.status == JobStatus::Running {
                return existing.info.clone();
            }
        }
        let token = next_token();
        let signals = Arc::new(JobSignals::new());
        let info = JobInfo {
            id: id.clone(),
            kind: input.kind,
            title: input.title,
            status: JobStatus::Running,
            started_at: now_ms(),
            completed_at: None,
            output: None,
            error: None,
            metadata: input.metadata,
        };
        let job = ActiveJob {
            info: info.clone(),
            signals: signals.clone(),
            token,
            pending: 1,
            next_seq: 1,
            latest_output: None,
            on_promote: input.on_promote,
            aborts: Vec::new(),
        };
        ws.insert(id.clone(), job);
        let abort = spawn_segment(
            self.clone(),
            key,
            id.clone(),
            token,
            0,
            signals,
            false,
            input.run,
        );
        if let Some(job) = ws.get_mut(&id) {
            if job.token == token && job.info.status == JobStatus::Running {
                job.aborts.push(abort);
            } else {
                abort.abort();
            }
        }
        info
    }

    pub fn extend(&self, workspace_dir: &str, input: ExtendInput) -> bool {
        let key = workspace_key(workspace_dir);
        let mut guard = self.lock_jobs();
        let Some(job) = guard
            .get_mut(&key)
            .and_then(|ws| ws.get_mut(&input.id))
        else {
            return false;
        };
        if job.info.status != JobStatus::Running {
            return false;
        }
        let token = job.token;
        let seq = job.next_seq;
        job.next_seq += 1;
        job.pending += 1;
        let signals = job.signals.clone();
        let abort = spawn_segment(
            self.clone(),
            key,
            input.id,
            token,
            seq,
            signals,
            true,
            input.run,
        );
        job.aborts.push(abort);
        true
    }

    fn settle(
        &self,
        key: &str,
        id: &str,
        token: u64,
        seq: u64,
        outcome: Result<String, String>,
    ) {
        let mut guard = self.lock_jobs();
        let Some(job) = guard.get_mut(key).and_then(|ws| ws.get_mut(id)) else {
            return;
        };
        if job.token != token || job.info.status != JobStatus::Running {
            return;
        }
        if let Ok(text) = &outcome {
            let newer = job
                .latest_output
                .as_ref()
                .map(|(s, _)| seq > *s)
                .unwrap_or(true);
            if newer {
                job.latest_output = Some((seq, text.clone()));
            }
        }
        if outcome.is_ok() && job.pending > 1 {
            job.pending -= 1;
            return;
        }
        job.pending = 0;
        job.info.status = if outcome.is_ok() {
            JobStatus::Completed
        } else {
            JobStatus::Error
        };
        job.info.completed_at = Some(now_ms());
        if let Some((_, text)) = job.latest_output.take() {
            job.info.output = Some(text);
        }
        if let Err(err) = outcome {
            job.info.error = Some(err);
        }
        job.on_promote = None;
        let snapshot = job.info.clone();
        let signals = job.signals.clone();
        drop(guard);
        signals.done.send_replace(Some(snapshot));
    }

    pub async fn wait(&self, workspace_dir: &str, input: WaitInput) -> WaitResult {
        let key = workspace_key(workspace_dir);
        let mut rx = {
            let guard = self.lock_jobs();
            let Some(job) = guard.get(&key).and_then(|ws| ws.get(&input.id)) else {
                return WaitResult {
                    info: None,
                    timed_out: false,
                };
            };
            if job.info.status != JobStatus::Running {
                return WaitResult {
                    info: Some(job.info.clone()),
                    timed_out: false,
                };
            }
            job.signals.done.subscribe()
        };
        if let Some(timeout) = input.timeout {
            if timeout.is_zero() {
                return WaitResult {
                    info: self.get(workspace_dir, &input.id),
                    timed_out: true,
                };
            }
            match tokio::time::timeout(timeout, wait_done(&mut rx)).await {
                Ok(Some(info)) => WaitResult {
                    info: Some(info),
                    timed_out: false,
                },
                Ok(None) => WaitResult {
                    info: self.get(workspace_dir, &input.id),
                    timed_out: false,
                },
                Err(_) => WaitResult {
                    info: self.get(workspace_dir, &input.id),
                    timed_out: true,
                },
            }
        } else {
            let info = wait_done(&mut rx)
                .await
                .or_else(|| self.get(workspace_dir, &input.id));
            WaitResult {
                info,
                timed_out: false,
            }
        }
    }

    pub fn promote(&self, workspace_dir: &str, id: &str) -> Option<JobInfo> {
        let key = workspace_key(workspace_dir);
        let (snapshot, on_promote, signals) = {
            let mut guard = self.lock_jobs();
            let job = guard.get_mut(&key)?.get_mut(id)?;
            if job.info.status != JobStatus::Running {
                return None;
            }
            if is_background(&job.info) {
                return Some(job.info.clone());
            }
            mark_background(&mut job.info);
            let snapshot = job.info.clone();
            let on_promote = job.on_promote.take();
            (snapshot, on_promote, job.signals.clone())
        };
        signals.promoted.send_replace(Some(snapshot.clone()));
        if let Some(callback) = on_promote {
            callback(snapshot.clone());
        }
        Some(snapshot)
    }

    pub async fn wait_for_promotion(&self, workspace_dir: &str, id: &str) -> Option<JobInfo> {
        let key = workspace_key(workspace_dir);
        let (mut promoted_rx, mut done_rx) = {
            let guard = self.lock_jobs();
            let job = guard.get(&key)?.get(id)?;
            if job.info.status != JobStatus::Running {
                return None;
            }
            if is_background(&job.info) {
                return Some(job.info.clone());
            }
            (
                job.signals.promoted.subscribe(),
                job.signals.done.subscribe(),
            )
        };
        wait_promoted_or_done(&mut promoted_rx, &mut done_rx).await
    }

    pub fn cancel(&self, workspace_dir: &str, id: &str) -> Option<JobInfo> {
        let key = workspace_key(workspace_dir);
        let (snapshot, signals, aborts) = {
            let mut guard = self.lock_jobs();
            let job = guard.get_mut(&key)?.get_mut(id)?;
            if job.info.status != JobStatus::Running {
                return Some(job.info.clone());
            }
            job.info.status = JobStatus::Cancelled;
            job.info.completed_at = Some(now_ms());
            job.pending = 0;
            job.on_promote = None;
            let snapshot = job.info.clone();
            let signals = job.signals.clone();
            let aborts = std::mem::take(&mut job.aborts);
            (snapshot, signals, aborts)
        };
        for abort in aborts {
            abort.abort();
        }
        signals.done.send_replace(Some(snapshot.clone()));
        Some(snapshot)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::AtomicUsize;
    use std::sync::Mutex as StdMutex;

    #[tokio::test]
    async fn test_start_wait_duplicate_list_and_json_shape() {
        let state = EngineBackgroundState::new();
        let ws = "ws_main";
        let job = state.start(
            ws,
            StartInput {
                id: Some("job_a".into()),
                kind: "test".into(),
                title: Some("First".into()),
                metadata: Some(json!({ "step": 1 })),
                on_promote: None,
                run: Box::pin(async {
                    tokio::time::sleep(Duration::from_millis(20)).await;
                    Ok("done".to_string())
                }),
            },
        );
        assert_eq!(job.status, JobStatus::Running);
        let serialized = serde_json::to_value(&job).unwrap();
        assert_eq!(serialized["type"], "test");
        assert_eq!(serialized["started_at"], job.started_at);

        let duplicate = state.start(
            ws,
            StartInput {
                id: Some("job_a".into()),
                kind: "other".into(),
                title: None,
                metadata: None,
                on_promote: None,
                run: Box::pin(async { Ok("other".to_string()) }),
            },
        );
        assert_eq!(duplicate.kind, "test");

        let immediate = state
            .wait(
                ws,
                WaitInput {
                    id: "job_a".into(),
                    timeout: Some(Duration::ZERO),
                },
            )
            .await;
        assert!(immediate.timed_out);
        assert_eq!(immediate.info.unwrap().status, JobStatus::Running);

        let waited = state
            .wait(
                ws,
                WaitInput {
                    id: "job_a".into(),
                    timeout: None,
                },
            )
            .await;
        assert!(!waited.timed_out);
        let info = waited.info.unwrap();
        assert_eq!(info.status, JobStatus::Completed);
        assert_eq!(info.output.as_deref(), Some("done"));
        assert!(info.completed_at.is_some());

        let listed = state.list(ws);
        assert_eq!(listed.len(), 1);
        assert_eq!(listed[0].id, "job_a");
        assert_eq!(listed[0].metadata, Some(json!({ "step": 1 })));

        let missing = state
            .wait(
                ws,
                WaitInput {
                    id: "missing".into(),
                    timeout: None,
                },
            )
            .await;
        assert!(!missing.timed_out);
        assert!(missing.info.is_none());
        assert!(state.list("ws_other").is_empty());
    }

    #[tokio::test]
    async fn test_extend_orders_runs_and_keeps_latest_output() {
        let state = EngineBackgroundState::new();
        let ws = "ws_chain";
        let gate = Arc::new(tokio::sync::Notify::new());
        let seen = Arc::new(StdMutex::new(Vec::<String>::new()));
        let gate1 = gate.clone();
        let seen1 = seen.clone();
        let first = state.start(
            ws,
            StartInput {
                id: Some("job_chain".into()),
                kind: "test".into(),
                title: None,
                metadata: None,
                on_promote: None,
                run: Box::pin(async move {
                    gate1.notified().await;
                    seen1.lock().unwrap_or_else(|e| e.into_inner()).push("first".to_string());
                    Ok("first-output".to_string())
                }),
            },
        );
        assert_eq!(first.id, "job_chain");
        let seen2 = seen.clone();
        assert!(state.extend(
            ws,
            ExtendInput {
                id: "job_chain".into(),
                run: Box::pin(async move {
                    seen2.lock().unwrap_or_else(|e| e.into_inner()).push("second".to_string());
                    Ok("second-output".to_string())
                }),
            },
        ));
        assert_eq!(
            state.get(ws, "job_chain").unwrap().status,
            JobStatus::Running
        );
        gate.notify_one();
        let waited = state
            .wait(
                ws,
                WaitInput {
                    id: "job_chain".into(),
                    timeout: Some(Duration::from_secs(2)),
                },
            )
            .await;
        assert!(!waited.timed_out);
        let info = waited.info.unwrap();
        assert_eq!(info.status, JobStatus::Completed);
        assert_eq!(info.output.as_deref(), Some("second-output"));
        assert_eq!(
            *seen.lock().unwrap_or_else(|e| e.into_inner()),
            vec!["first".to_string(), "second".to_string()]
        );
        assert!(!state.extend(
            ws,
            ExtendInput {
                id: "job_chain".into(),
                run: Box::pin(async { Ok("late".to_string()) }),
            },
        ));
    }

    #[tokio::test]
    async fn test_error_cancel_promote_and_isolation() {
        let state = EngineBackgroundState::new();
        let ws = "ws_ops";
        let err_job = state.start(
            ws,
            StartInput {
                id: Some("job_err".into()),
                kind: "test".into(),
                title: None,
                metadata: None,
                on_promote: None,
                run: Box::pin(async { Err("boom".to_string()) }),
            },
        );
        let err_waited = state
            .wait(
                ws,
                WaitInput {
                    id: err_job.id,
                    timeout: None,
                },
            )
            .await
            .info
            .unwrap();
        assert_eq!(err_waited.status, JobStatus::Error);
        assert_eq!(err_waited.error.as_deref(), Some("boom"));
        assert!(err_waited.output.is_none());

        let cancelled_job = state.start(
            ws,
            StartInput {
                id: Some("job_cancel".into()),
                kind: "test".into(),
                title: None,
                metadata: None,
                on_promote: None,
                run: Box::pin(async {
                    std::future::pending::<Result<String, String>>().await
                }),
            },
        );
        assert_eq!(cancelled_job.status, JobStatus::Running);
        let cancelled = state.cancel(ws, &cancelled_job.id).unwrap();
        assert_eq!(cancelled.status, JobStatus::Cancelled);
        assert!(cancelled.completed_at.is_some());
        let cancelled_wait = state
            .wait(
                ws,
                WaitInput {
                    id: cancelled_job.id.clone(),
                    timeout: Some(Duration::from_millis(50)),
                },
            )
            .await;
        assert!(!cancelled_wait.timed_out);
        assert_eq!(cancelled_wait.info.unwrap().status, JobStatus::Cancelled);
        assert_eq!(
            state.cancel(ws, &cancelled_job.id).unwrap().status,
            JobStatus::Cancelled
        );
        assert!(state.cancel(ws, "missing").is_none());

        let promoted_count = Arc::new(AtomicUsize::new(0));
        let pc = promoted_count.clone();
        let bg = state.start(
            ws,
            StartInput {
                id: Some("job_promote".into()),
                kind: "test".into(),
                title: Some("Background".into()),
                metadata: Some(json!({ "parent": "ses_1" })),
                on_promote: Some(Box::new(move |_info| {
                    pc.fetch_add(1, Ordering::SeqCst);
                })),
                run: Box::pin(async {
                    std::future::pending::<Result<String, String>>().await
                }),
            },
        );
        let bg_id = bg.id.clone();
        let promo_waiter = {
            let st = state.clone();
            let id = bg_id.clone();
            tokio::spawn(async move { st.wait_for_promotion("ws_ops", &id).await })
        };
        let promoted = state.promote(ws, &bg.id).unwrap();
        assert_eq!(promoted.metadata.as_ref().unwrap()["background"], true);
        assert_eq!(promoted.metadata.as_ref().unwrap()["parent"], "ses_1");
        let waited_promo = promo_waiter.await.unwrap().unwrap();
        assert_eq!(waited_promo.metadata.unwrap()["background"], true);
        assert_eq!(promoted_count.load(Ordering::SeqCst), 1);
        let promoted_again = state.promote(ws, &bg.id).unwrap();
        assert_eq!(promoted_again.status, JobStatus::Running);
        assert_eq!(promoted_count.load(Ordering::SeqCst), 1);
        assert!(state
            .wait(
                ws,
                WaitInput {
                    id: bg.id.clone(),
                    timeout: Some(Duration::from_millis(20)),
                },
            )
            .await
            .timed_out);
        assert_eq!(
            state.cancel(ws, &bg.id).unwrap().status,
            JobStatus::Cancelled
        );
        assert!(state.wait_for_promotion(ws, "job_promote").await.is_none());

        let quick = state.start(
            ws,
            StartInput {
                id: Some("job_quick".into()),
                kind: "test".into(),
                title: None,
                metadata: None,
                on_promote: None,
                run: Box::pin(async { Ok("quick".to_string()) }),
            },
        );
        assert_eq!(quick.id, "job_quick");
        let quick_done = state
            .wait(
                ws,
                WaitInput {
                    id: "job_quick".into(),
                    timeout: None,
                },
            )
            .await;
        assert_eq!(quick_done.info.unwrap().status, JobStatus::Completed);
        assert!(state.wait_for_promotion(ws, "job_quick").await.is_none());

        let other_ws = "ws_other_bg";
        let other = state.start(
            other_ws,
            StartInput {
                id: Some("job_promote".into()),
                kind: "other".into(),
                title: None,
                metadata: None,
                on_promote: None,
                run: Box::pin(async {
                    std::future::pending::<Result<String, String>>().await
                }),
            },
        );
        assert_eq!(other.kind, "other");
        assert_eq!(state.list(ws).len(), 4);
        assert_eq!(state.list(other_ws).len(), 1);
        assert_eq!(
            state.get(other_ws, "job_promote").unwrap().kind,
            "other"
        );
        state.cancel(other_ws, "job_promote");
    }
}
