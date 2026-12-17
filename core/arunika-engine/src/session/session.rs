use crate::paths::arunika_data_dir;
pub use arunika_contracts::SessionStoreData;
use serde_json::Value;
use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::{Arc, Mutex, OnceLock};
use tokio::sync::broadcast;

pub struct EngineSessionState {
    store: Mutex<SessionStoreData>,
    store_path: Option<PathBuf>,
    active_runs: Mutex<HashMap<String, bool>>,
    event_tx: broadcast::Sender<Value>,
}

impl EngineSessionState {
    pub fn with_store_file(path: PathBuf) -> Self {
        let initial = load_store_from(&path);
        let (event_tx, _) = broadcast::channel(512);
        Self {
            store: Mutex::new(initial),
            store_path: Some(path),
            active_runs: Mutex::new(HashMap::new()),
            event_tx,
        }
    }

    pub fn in_memory() -> Self {
        let (event_tx, _) = broadcast::channel(512);
        Self {
            store: Mutex::new(SessionStoreData::default()),
            store_path: None,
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
        let mut guard = self.store.lock().unwrap_or_else(|e| e.into_inner());
        f(&mut guard)
    }

    pub fn save_store(&self, store: &SessionStoreData) {
        if let Some(ref p) = self.store_path {
            if let Ok(raw) = serde_json::to_string(store) {
                let _ = std::fs::write(p, raw);
            }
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
            if !parsed.sessions.is_empty() || !parsed.messages.is_empty() {
                return parsed;
            }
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

