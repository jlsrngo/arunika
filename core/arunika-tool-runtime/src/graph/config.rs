use arunika_contracts::memory::workspace_arunika_dir;
use serde::{Deserialize, Serialize};
use std::path::PathBuf;

pub const GRAPH_CONFIG_FILE_NAME: &str = "graph.config.json";
pub const DEFAULT_MAX_FILES: usize = 1000;
pub const HARD_MAX_FILES: usize = 5000;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct GraphConfig {
    #[serde(default = "default_max_files")]
    pub max_files: usize,
    #[serde(default = "default_cluster_algo")]
    pub cluster_algo: String,
    #[serde(default)]
    pub graph_semantic_enabled: bool,
}

fn default_max_files() -> usize {
    DEFAULT_MAX_FILES
}

fn default_cluster_algo() -> String {
    "auto".to_string()
}

impl Default for GraphConfig {
    fn default() -> Self {
        Self {
            max_files: DEFAULT_MAX_FILES,
            cluster_algo: default_cluster_algo(),
            graph_semantic_enabled: false,
        }
    }
}

pub fn graph_config_path(workspace_dir: &str) -> PathBuf {
    workspace_arunika_dir(workspace_dir).join(GRAPH_CONFIG_FILE_NAME)
}

pub fn load_graph_config(workspace_dir: &str) -> GraphConfig {
    if workspace_dir.trim().is_empty() {
        return GraphConfig::default();
    }
    let path = graph_config_path(workspace_dir);
    let Ok(raw) = std::fs::read_to_string(path) else {
        return GraphConfig::default();
    };
    let mut cfg: GraphConfig = serde_json::from_str(&raw).unwrap_or_default();
    cfg.max_files = cfg.max_files.clamp(1, HARD_MAX_FILES);
    cfg
}

pub fn save_graph_config(workspace_dir: &str, cfg: &GraphConfig) -> Result<PathBuf, String> {
    if workspace_dir.trim().is_empty() {
        return Err("workspace_not_set".to_string());
    }
    let path = graph_config_path(workspace_dir);
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent).map_err(|e| e.to_string())?;
    }
    let mut sanitized = cfg.clone();
    sanitized.max_files = sanitized.max_files.clamp(1, HARD_MAX_FILES);
    let text = serde_json::to_string_pretty(&sanitized).map_err(|e| e.to_string())?;
    std::fs::write(&path, text).map_err(|e| e.to_string())?;
    Ok(path)
}
