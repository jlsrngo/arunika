use crate::paths::arunika_data_dir;
pub use arunika_contracts::SessionStoreData;
use serde_json::Value;
use std::cell::Cell;
use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex, OnceLock};
use tokio::sync::broadcast;

thread_local! {
    static IN_WITH_STORE: Cell<bool> = const { Cell::new(false) };
    static QUEUED_IN_WITH_STORE: Cell<bool> = const { Cell::new(false) };
}

struct WithStoreScopeGuard {
    prev_in: bool,
    prev_queued: bool,
}

impl WithStoreScopeGuard {
    fn enter() -> Self {
        let prev_in = IN_WITH_STORE.replace(true);
        let prev_queued = QUEUED_IN_WITH_STORE.replace(false);
        Self {
            prev_in,
            prev_queued,
        }
    }

    fn take_queued(&self) -> bool {
        QUEUED_IN_WITH_STORE.replace(false)
    }
}

impl Drop for WithStoreScopeGuard {
    fn drop(&mut self) {
        IN_WITH_STORE.set(self.prev_in);
        QUEUED_IN_WITH_STORE.set(self.prev_queued);
    }
}

const MAX_STORE_FILE_BYTES: usize = 5 * 1024 * 1024;
const MAX_INLINE_DATA_URI_BYTES: usize = 128 * 1024;

fn strip_oversized_data_uris_in_value(val: &mut Value) -> usize {
    match val {
        Value::String(s) if s.starts_with("data:") && s.len() > MAX_INLINE_DATA_URI_BYTES => {
            let removed = s.len();
            s.clear();
            removed
        }
        Value::Array(arr) => arr.iter_mut().map(strip_oversized_data_uris_in_value).sum(),
        Value::Object(map) => {
            let mut removed = 0usize;
            for v in map.values_mut() {
                removed += strip_oversized_data_uris_in_value(v);
            }
            if removed > 0 && map.contains_key("uri") {
                map.insert("inlineOmitted".to_string(), Value::Bool(true));
                map.insert("omittedBytes".to_string(), serde_json::json!(removed));
            }
            removed
        }
        _ => 0,
    }
}

fn sanitize_oversized_data_uris_in_store(store: &mut SessionStoreData) -> usize {
    let mut removed = 0usize;
    for msgs in store.messages.values_mut() {
        for m in msgs.iter_mut() {
            removed += strip_oversized_data_uris_in_value(m);
        }
    }
    removed
}

fn flush_snapshot_to_path(p: &PathBuf, mut snapshot: SessionStoreData) -> bool {
    let Ok(mut raw) = serde_json::to_string(&snapshot) else {
        return false;
    };
    if raw.len() > MAX_STORE_FILE_BYTES {
        let stripped = sanitize_oversized_data_uris_in_store(&mut snapshot);
        if stripped > 0 {
            arunika_contracts::paths::log_engine(
                "store",
                &format!(
                    "Stripped {} bytes of inline data URIs before saving sessions store",
                    stripped
                ),
            );
            let Ok(next_raw) = serde_json::to_string(&snapshot) else {
                return false;
            };
            raw = next_raw;
        }
    }
    if raw.len() > MAX_STORE_FILE_BYTES {
        arunika_contracts::paths::log_engine(
            "store",
            &format!(
                "Refused to write sessions store exceeding {} bytes (got {} bytes)",
                MAX_STORE_FILE_BYTES,
                raw.len()
            ),
        );
        return false;
    }
    if let Some(parent) = p.parent() {
        let _ = std::fs::create_dir_all(parent);
    }
    let mut tmp_name = p.file_name().unwrap_or_default().to_os_string();
    tmp_name.push(".tmp");
    let tmp_path = p.with_file_name(tmp_name);
    let mut bak_name = p.file_name().unwrap_or_default().to_os_string();
    bak_name.push(".bak");
    let bak_path = p.with_file_name(bak_name);

    if std::fs::write(&tmp_path, raw.as_bytes()).is_ok() {
        if p.exists() {
            let _ = std::fs::copy(p, &bak_path);
        }
        if std::fs::rename(&tmp_path, p).is_err() {
            let _ = std::fs::write(p, raw.as_bytes());
            let _ = std::fs::remove_file(&tmp_path);
        }
        return true;
    }
    false
}

pub struct EngineSessionState {
    store: Mutex<Option<SessionStoreData>>,
    store_path: Option<PathBuf>,
    pending_save: Mutex<Option<(u64, SessionStoreData)>>,
    write_lock: Mutex<()>,
    next_save_version: AtomicU64,
    flushed_version: AtomicU64,
    active_runs: Mutex<HashMap<String, bool>>,
    event_tx: broadcast::Sender<Value>,
}

impl EngineSessionState {
    pub fn with_store_file(path: PathBuf) -> Self {
        let (event_tx, _) = broadcast::channel(512);
        Self {
            store: Mutex::new(None),
            store_path: Some(path),
            pending_save: Mutex::new(None),
            write_lock: Mutex::new(()),
            next_save_version: AtomicU64::new(0),
            flushed_version: AtomicU64::new(0),
            active_runs: Mutex::new(HashMap::new()),
            event_tx,
        }
    }

    pub fn in_memory() -> Self {
        let (event_tx, _) = broadcast::channel(512);
        Self {
            store: Mutex::new(Some(SessionStoreData::default())),
            store_path: None,
            pending_save: Mutex::new(None),
            write_lock: Mutex::new(()),
            next_save_version: AtomicU64::new(0),
            flushed_version: AtomicU64::new(0),
            active_runs: Mutex::new(HashMap::new()),
            event_tx,
        }
    }

    pub fn shared() -> &'static Arc<Self> {
        static SHARED: OnceLock<Arc<EngineSessionState>> = OnceLock::new();
        SHARED.get_or_init(|| Arc::new(Self::with_store_file(store_file_path())))
    }

    pub fn with_store<F, R>(&self, f: F) -> R
    where
        F: FnOnce(&mut SessionStoreData) -> R,
    {
        let wait_start = std::time::Instant::now();
        let mut guard = self.store.lock().unwrap_or_else(|e| e.into_inner());
        let wait_ms = wait_start.elapsed().as_secs_f64() * 1000.0;
        let hold_start = std::time::Instant::now();
        if guard.is_none() {
            let loaded = match &self.store_path {
                Some(p) => load_store_from(p),
                None => SessionStoreData::default(),
            };
            *guard = Some(loaded);
        }
        let scope = WithStoreScopeGuard::enter();
        let result = f(guard.as_mut().expect("store initialized"));
        let should_flush = scope.take_queued();
        drop(scope);
        let hold_ms = hold_start.elapsed().as_secs_f64() * 1000.0;
        drop(guard);
        arunika_contracts::perf::record_metric("engine.with_store.lock_wait", wait_ms, None);
        arunika_contracts::perf::record_metric("engine.with_store.lock_hold", hold_ms, None);
        if should_flush {
            self.flush_pending_save();
        }
        result
    }

    pub fn save_store(&self, store: &SessionStoreData) {
        if self.store_path.is_none() {
            return;
        }
        let version = self.next_save_version.fetch_add(1, Ordering::SeqCst) + 1;
        let snapshot = store.clone();
        if let Ok(mut pending) = self.pending_save.lock() {
            let replace = pending.as_ref().map(|(v, _)| version > *v).unwrap_or(true);
            if replace {
                *pending = Some((version, snapshot));
            }
        }
        if IN_WITH_STORE.get() {
            QUEUED_IN_WITH_STORE.set(true);
        } else {
            self.flush_pending_save();
        }
    }

    fn flush_pending_save(&self) {
        let Some(ref p) = self.store_path else {
            return;
        };
        let _write_guard = self.write_lock.lock().unwrap_or_else(|e| e.into_inner());
        loop {
            let next = {
                let mut pending = self.pending_save.lock().unwrap_or_else(|e| e.into_inner());
                pending.take()
            };
            let Some((version, snapshot)) = next else {
                break;
            };
            if version <= self.flushed_version.load(Ordering::SeqCst) {
                continue;
            }
            arunika_contracts::perf::timed("engine.save_store", || {
                let _ = flush_snapshot_to_path(p, snapshot);
            });
            self.flushed_version.fetch_max(version, Ordering::SeqCst);
        }
    }

    pub fn set_active_run(&self, session_id: &str, running: bool) {
        if let Ok(mut guard) = self.active_runs.lock() {
            if running {
                guard.insert(session_id.to_string(), true);
            } else {
                guard.remove(session_id);
            }
        }
    }

    pub fn is_active_run(&self, session_id: &str) -> bool {
        self.active_runs
            .lock()
            .ok()
            .map(|g| g.get(session_id).copied().unwrap_or(false))
            .unwrap_or(false)
    }

    pub fn active_run_ids(&self) -> Vec<String> {
        self.active_runs
            .lock()
            .ok()
            .map(|g| g.iter().filter(|(_, &v)| v).map(|(k, _)| k.clone()).collect())
            .unwrap_or_default()
    }

    #[cfg(test)]
    pub fn flushed_save_version(&self) -> u64 {
        self.flushed_version.load(Ordering::SeqCst)
    }

    pub fn session_ancestor_ids(&self, session_id: &str) -> Vec<String> {
        self.with_store(|store| {
            let mut ancestors = Vec::new();
            let mut cur = session_id.to_string();
            for _ in 0..8 {
                let Some(pid) = store
                    .sessions
                    .get(&cur)
                    .and_then(|s| s.get("parentID"))
                    .and_then(|v| v.as_str())
                    .map(|s| s.to_string())
                else {
                    break;
                };
                if pid.is_empty() || ancestors.contains(&pid) {
                    break;
                }
                ancestors.push(pid.clone());
                cur = pid;
            }
            ancestors
        })
    }

    pub fn event_sender(&self) -> &broadcast::Sender<Value> {
        &self.event_tx
    }
}

pub fn store_file_path() -> PathBuf {
    arunika_data_dir().join("sessions-store.json")
}

pub fn load_store_from(p: &PathBuf) -> SessionStoreData {
    if let Ok(raw) = std::fs::read_to_string(p) {
        if let Ok(parsed) = serde_json::from_str::<SessionStoreData>(&raw) {
            return parsed;
        }
    }
    let mut bak_name = p.file_name().unwrap_or_default().to_os_string();
    bak_name.push(".bak");
    let bak_path = p.with_file_name(bak_name);
    if let Ok(raw) = std::fs::read_to_string(&bak_path) {
        if let Ok(parsed) = serde_json::from_str::<SessionStoreData>(&raw) {
            return parsed;
        }
    }
    let db_path = arunika_data_dir().join("Arunika-local.db");
    if db_path.exists() {
        let _ = std::process::Command::new("bun")
            .arg("scripts/migrate-sqlite-to-json.cjs")
            .output();
        if let Ok(raw) = std::fs::read_to_string(p) {
            if let Ok(parsed) = serde_json::from_str::<SessionStoreData>(&raw) {
                if !parsed.sessions.is_empty() || !parsed.messages.is_empty() {
                    return parsed;
                }
            }
        }
    }
    SessionStoreData::default()
}

pub fn load_store() -> SessionStoreData {
    load_store_from(&store_file_path())
}

pub fn save_store(store: &SessionStoreData) {
    EngineSessionState::shared().save_store(store);
}

pub fn with_store<F, R>(f: F) -> R
where
    F: FnOnce(&mut SessionStoreData) -> R,
{
    EngineSessionState::shared().with_store(f)
}

pub fn set_active_run(session_id: &str, running: bool) {
    EngineSessionState::shared().set_active_run(session_id, running);
}

pub fn is_active_run(session_id: &str) -> bool {
    EngineSessionState::shared().is_active_run(session_id)
}

pub fn active_run_ids() -> Vec<String> {
    EngineSessionState::shared().active_run_ids()
}

pub fn session_ancestor_ids(session_id: &str) -> Vec<String> {
    EngineSessionState::shared().session_ancestor_ids(session_id)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn test_atomic_save_store_recovers_from_corrupted_primary_via_backup() {
        let dir = std::env::temp_dir().join(format!(
            "arunika_store_atomic_{}",
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        let store_path = dir.join("sessions-store.json");
        let state = EngineSessionState::with_store_file(store_path.clone());

        state.with_store(|s| {
            s.sessions.insert("ses_1".to_string(), json!({ "id": "ses_1", "v": 1 }));
            state.save_store(s);
        });
        state.with_store(|s| {
            s.sessions.insert("ses_2".to_string(), json!({ "id": "ses_2", "v": 2 }));
            state.save_store(s);
        });

        let loaded_ok = load_store_from(&store_path);
        assert!(loaded_ok.sessions.contains_key("ses_2"));

        std::fs::write(&store_path, "{ corrupted json !!!").unwrap();
        let recovered = load_store_from(&store_path);
        assert!(recovered.sessions.contains_key("ses_1"));

        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn measure_save_store_lock_contention_250_sessions() {
        let dir = std::env::temp_dir().join(format!(
            "arunika_store_bench_{}",
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        let store_path = dir.join("sessions-store.json");
        let state = Arc::new(EngineSessionState::with_store_file(store_path.clone()));
        let payload = "x".repeat(450);

        state.with_store(|s| {
            for i in 0..250usize {
                let sid = format!("ses_{:04}", i);
                s.sessions.insert(
                    sid.clone(),
                    json!({ "id": sid, "title": format!("Session {}", i), "time": { "created": i, "updated": i } }),
                );
                let mut msgs = Vec::with_capacity(10);
                for m in 0..10usize {
                    msgs.push(json!({
                        "info": { "id": format!("msg_{}_{}", i, m), "role": "assistant" },
                        "parts": [{ "type": "text", "text": payload }]
                    }));
                }
                s.messages.insert(sid, msgs);
            }
        });

        let stop = Arc::new(std::sync::atomic::AtomicBool::new(false));
        let reader_state = state.clone();
        let reader_stop = stop.clone();
        let reader = std::thread::spawn(move || {
            let mut waits_ms = Vec::new();
            while !reader_stop.load(std::sync::atomic::Ordering::Relaxed) {
                let t0 = std::time::Instant::now();
                let _ = reader_state.with_store(|s| s.sessions.len());
                waits_ms.push(t0.elapsed().as_secs_f64() * 1000.0);
                std::thread::sleep(std::time::Duration::from_millis(2));
            }
            waits_ms
        });

        let mut save_times = Vec::new();
        for iter in 0..10usize {
            let t0 = std::time::Instant::now();
            state.with_store(|s| {
                s.sessions.insert(
                    "ses_0000".to_string(),
                    json!({ "id": "ses_0000", "title": format!("Updated {}", iter) }),
                );
                state.save_store(s);
            });
            save_times.push(t0.elapsed().as_secs_f64() * 1000.0);
        }
        stop.store(true, std::sync::atomic::Ordering::Relaxed);
        let mut reader_waits = reader.join().unwrap();
        save_times.sort_by(|a, b| a.total_cmp(b));
        reader_waits.sort_by(|a, b| a.total_cmp(b));
        let sp50 = save_times[save_times.len() / 2];
        let smax = *save_times.last().unwrap_or(&0.0);
        let rp50 = reader_waits.get(reader_waits.len() / 2).copied().unwrap_or(0.0);
        let rp95 = reader_waits
            .get(((reader_waits.len().saturating_sub(1)) as f64 * 0.95) as usize)
            .copied()
            .unwrap_or(0.0);
        let rmax = reader_waits.last().copied().unwrap_or(0.0);
        println!(
            "SAVE_BENCH sessions=250 save_p50={:.2}ms save_max={:.2}ms reader_n={} reader_p50={:.2}ms reader_p95={:.2}ms reader_max={:.2}ms",
            sp50, smax, reader_waits.len(), rp50, rp95, rmax
        );
        assert!(
            reader_waits.len() >= 15,
            "concurrent reader was starved during save_store: only {} reads",
            reader_waits.len()
        );
        assert!(
            rp95 < 25.0,
            "store lock was held too long during save_store I/O: reader_p95={:.2}ms",
            rp95
        );

        let loaded = load_store_from(&store_path);
        assert_eq!(loaded.sessions.len(), 250);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn save_store_strips_oversized_data_uris_and_caps_at_5mb() {
        let dir = std::env::temp_dir().join(format!("arunika_store_cap_{}", crate::paths::now_ms()));
        let _ = std::fs::remove_dir_all(&dir);
        let store_path = dir.join("sessions-store.json");
        let state = EngineSessionState::with_store_file(store_path.clone());

        let big_uri = format!("data:image/png;base64,{}", "A".repeat(5 * 1024 * 1024));
        state.with_store(|s| {
            s.sessions.insert(
                "ses_img".to_string(),
                serde_json::json!({ "id": "ses_img", "title": "Img" }),
            );
            s.messages.insert(
                "ses_img".to_string(),
                vec![serde_json::json!({
                    "id": "m1",
                    "role": "user",
                    "files": [{ "name": "shot.png", "mime": "image/png", "uri": big_uri }]
                })],
            );
            state.save_store(s);
        });
        let len_after_uri = std::fs::metadata(&store_path).unwrap().len() as usize;
        assert!(len_after_uri < MAX_STORE_FILE_BYTES);
        let loaded = load_store_from(&store_path);
        assert_eq!(loaded.messages["ses_img"][0]["files"][0]["uri"], "");
        assert_eq!(
            loaded.messages["ses_img"][0]["files"][0]["inlineOmitted"],
            true
        );

        let refused_path = dir.join("sessions-store-refused.json");
        let mut huge = SessionStoreData::default();
        huge.messages.insert(
            "ses_txt".to_string(),
            vec![serde_json::json!({
                "id": "m2",
                "text": "X".repeat(6 * 1024 * 1024)
            })],
        );
        assert!(!flush_snapshot_to_path(&refused_path, huge));
        assert!(!refused_path.exists());

        let _ = std::fs::remove_dir_all(&dir);
    }
}

