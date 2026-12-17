pub mod agent;
pub mod agent_turn;
pub mod command;
pub mod compaction;
pub mod doom_loop;
pub mod instructions;
pub mod memory;
pub mod model;
pub mod prompt;
pub mod retry;
pub mod summary;
pub mod title;

pub use model::{default_model_ref, handle_abort, handle_switch_model};
pub use prompt::{handle_prompt, run_session_prompt_sync};
pub use summary::handle_summarize;
pub use title::{derive_session_title, is_emoji_char};

use arunika_contracts::SessionStoreData;
use serde_json::Value;

pub(crate) fn emit_event(directory: &str, event_type: &str, properties: Value) {
    crate::global_host().event_sink().emit(directory, event_type, properties);
}

pub(crate) fn with_store<F, R>(f: F) -> R
where
    F: FnOnce(&mut SessionStoreData) -> R,
{
    let mut f_opt = Some(f);
    let mut res: Option<R> = None;
    crate::global_host().with_session_store(&mut |store| {
        if let Some(func) = f_opt.take() {
            res = Some(func(store));
        }
    });
    res.expect("with_session_store must invoke callback once")
}

pub(crate) fn save_store(store: &SessionStoreData) {
    crate::global_host().save_session_store(store);
}

pub fn session_ancestor_ids(session_id: &str) -> Vec<String> {
    with_store(|store| {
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

pub(crate) fn set_active_run(session_id: &str, running: bool) {
    crate::global_host().set_active_run(session_id, running);
}
