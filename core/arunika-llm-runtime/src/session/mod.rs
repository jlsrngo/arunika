pub mod agent;
pub mod agent_turn;
pub mod command;
pub mod compaction;
pub mod doom_loop;
pub mod instruction_delta;
pub mod instructions;
pub mod memory;
pub mod model;
pub mod prompt;
pub mod retry;
pub mod summary;
pub mod title;

pub use model::{default_model_ref_with, handle_abort_with, handle_switch_model_with};
pub use prompt::{handle_prompt, run_direct_prompt, run_session_prompt_sync};
pub use summary::handle_summarize;
pub use title::{derive_session_title, is_emoji_char};

use crate::LlmRuntime;

pub fn session_ancestor_ids_in(rt: &LlmRuntime, session_id: &str) -> Vec<String> {
    rt.with_store(|store| {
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
