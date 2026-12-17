pub mod arunika;
pub mod bridge;
pub mod cred_store;
pub mod provider;
pub mod session;

use arunika_contracts::{LlmHostContext, ToolExecutor};
use std::sync::{Arc, OnceLock};

pub struct LlmRuntime {
    pub host: Arc<dyn LlmHostContext>,
    pub tools: Arc<dyn ToolExecutor>,
}

impl LlmRuntime {
    pub fn new(host: Arc<dyn LlmHostContext>, tools: Arc<dyn ToolExecutor>) -> Self {
        Self { host, tools }
    }
}

static GLOBAL_HOST: OnceLock<Arc<dyn LlmHostContext>> = OnceLock::new();
static GLOBAL_TOOLS: OnceLock<Arc<dyn ToolExecutor>> = OnceLock::new();

pub fn register_runtime(host: Arc<dyn LlmHostContext>, tools: Arc<dyn ToolExecutor>) {
    let _ = GLOBAL_HOST.set(host);
    let _ = GLOBAL_TOOLS.set(tools);
}

pub fn global_host() -> &'static dyn LlmHostContext {
    GLOBAL_HOST
        .get()
        .expect("arunika_llm_runtime::register_runtime must be called before using global_host")
        .as_ref()
}

pub fn global_tools() -> &'static dyn ToolExecutor {
    GLOBAL_TOOLS
        .get()
        .expect("arunika_llm_runtime::register_runtime must be called before using global_tools")
        .as_ref()
}
