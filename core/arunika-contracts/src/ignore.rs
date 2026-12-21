use std::path::Path;

pub const APP_INTERNAL_FILE_NAMES: &[&str] = &[
    "knowledge.json",
    "tasks.json",
    "governance.json",
    "telegram_dispatches.json",
    "graph.json",
    "graph.config.json",
    "graph-wiki.md",
    "graph_report.md",
    "graph.html",
    "arunika.json",
    "arunaki.json",
    "opencode.json",
    "pos-config.json",
    "pos-runtime.json",
    "engine-info.json",
    "bridge-info.json",
    "messaging.json",
    "accounts.json",
    "pairing.json",
    "remote-access.json",
    "automations.json",
    "trusted-plugins.json",
    "sessions-store.json",
    "mcp-auth.json",
    "local-cli-credentials.json",
];

pub struct WorkspaceIgnore {
    patterns: Vec<String>,
}

impl WorkspaceIgnore {
    pub fn load(base_dir: &Path) -> Self {
        let mut patterns = Vec::new();
        for name in [".gitignore", ".arunikaignore"] {
            let ignore_file = base_dir.join(name);
            if let Ok(raw) = std::fs::read_to_string(ignore_file) {
                for line in raw.lines() {
                    let trimmed = line.trim();
                    if trimmed.is_empty() || trimmed.starts_with('#') || trimmed.starts_with('!') {
                        continue;
                    }
                    let cleaned = trimmed
                        .trim_start_matches("./")
                        .trim_start_matches('/')
                        .trim_end_matches('/')
                        .replace('\\', "/");
                    if !cleaned.is_empty() {
                        patterns.push(cleaned);
                    }
                }
            }
        }
        Self { patterns }
    }

    pub fn is_ignored_dir_name(name: &str) -> bool {
        name.starts_with('.')
            || name.starts_with("~$")
            || matches!(
                name.to_ascii_lowercase().as_str(),
                "node_modules"
                    | "target"
                    | "dist"
                    | "build"
                    | "deps"
                    | "incremental"
                    | "__pycache__"
                    | "venv"
            )
    }

    pub fn is_ignored(&self, rel_path: &str, name: &str, is_dir: bool) -> bool {
        if is_dir && Self::is_ignored_dir_name(name) {
            return true;
        }
        let lower_name = name.to_ascii_lowercase();
        if lower_name.starts_with('.')
            || lower_name.starts_with("~$")
            || lower_name.starts_with(".~lock")
        {
            return true;
        }
        let norm = rel_path.replace('\\', "/");
        let trimmed = norm.trim_start_matches("./").trim_start_matches('/');
        let parts: Vec<&str> = trimmed.split('/').collect();
        for (i, seg) in parts.iter().enumerate() {
            let is_last = i + 1 == parts.len();
            if (!is_last || is_dir) && Self::is_ignored_dir_name(seg) {
                return true;
            }
        }
        for pat in &self.patterns {
            if let Some(suffix) = pat.strip_prefix("*.") {
                if name.ends_with(&format!(".{}", suffix)) {
                    return true;
                }
            } else if let Some(prefix) = pat.strip_suffix("/*") {
                if trimmed == prefix || trimmed.starts_with(&format!("{}/", prefix)) {
                    return true;
                }
            } else if pat.contains('/') {
                if trimmed == pat || trimmed.starts_with(&format!("{}/", pat)) {
                    return true;
                }
            } else if name == pat || trimmed == pat || trimmed.starts_with(&format!("{}/", pat)) {
                return true;
            }
        }
        false
    }
}

pub fn is_app_internal_file_name(name: &str) -> bool {
    let lower = name.to_ascii_lowercase();
    APP_INTERNAL_FILE_NAMES.iter().any(|&item| item == lower)
}

pub fn is_ignored_temp_or_internal_path(rel_path: &str) -> bool {
    let norm = rel_path.replace('\\', "/");
    let trimmed = norm.trim_start_matches("./").trim_start_matches('/');
    if trimmed.is_empty()
        || trimmed.starts_with('.')
        || trimmed.starts_with("~$")
        || trimmed.starts_with(".~lock")
        || trimmed.contains("/.")
        || trimmed.contains("/~$")
        || trimmed.contains("/.~lock")
        || trimmed.ends_with(".__new__")
    {
        return true;
    }
    let parts: Vec<&str> = trimmed.split('/').collect();
    for (i, seg) in parts.iter().enumerate() {
        let is_last = i + 1 == parts.len();
        if !is_last && WorkspaceIgnore::is_ignored_dir_name(seg) {
            return true;
        }
    }
    let fname = parts.last().copied().unwrap_or(trimmed);
    let lower_name = fname.to_ascii_lowercase();
    if lower_name.starts_with('.')
        || lower_name.starts_with("~$")
        || lower_name.starts_with(".~lock")
        || lower_name.ends_with(".__new__")
        || is_app_internal_file_name(&lower_name)
    {
        return true;
    }
    let ext = Path::new(&lower_name)
        .extension()
        .and_then(|e| e.to_str())
        .unwrap_or("");
    matches!(ext, "tmp" | "bak")
}

pub fn is_ignored_change_path(rel_path: &str) -> bool {
    if is_ignored_temp_or_internal_path(rel_path) {
        return true;
    }
    let norm = rel_path.replace('\\', "/");
    let trimmed = norm.trim_start_matches("./").trim_start_matches('/');
    for seg in trimmed.split('/') {
        if WorkspaceIgnore::is_ignored_dir_name(seg) {
            return true;
        }
    }
    let fname = Path::new(trimmed)
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or(trimmed);
    let ext = Path::new(fname)
        .extension()
        .and_then(|e| e.to_str())
        .unwrap_or("")
        .to_ascii_lowercase();
    matches!(
        ext.as_str(),
        "py" | "ps1"
            | "sh"
            | "bat"
            | "cmd"
            | "bak"
            | "tmp"
            | "exe"
            | "dll"
            | "pdb"
            | "rlib"
            | "rmeta"
            | "obj"
            | "lib"
            | "d"
            | "so"
            | "dylib"
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ignores_hidden_dirs_office_locks_temp_and_app_internal_files() {
        assert!(is_ignored_temp_or_internal_path("~$REKAP 9-2026.xlsx"));
        assert!(is_ignored_temp_or_internal_path(".~lock.memo.docx#"));
        assert!(is_ignored_temp_or_internal_path(".arunaki/arunaki.json"));
        assert!(is_ignored_temp_or_internal_path(".arunika/knowledge.json"));
        assert!(is_ignored_temp_or_internal_path("knowledge.json"));
        assert!(is_ignored_temp_or_internal_path("tasks.json"));
        assert!(is_ignored_temp_or_internal_path("governance.json"));
        assert!(is_ignored_temp_or_internal_path("telegram_dispatches.json"));
        assert!(is_ignored_temp_or_internal_path("draft.tmp"));
        assert!(is_ignored_temp_or_internal_path("backup.bak"));
        assert!(!is_ignored_temp_or_internal_path("docs/REKAP 9-2026.xlsx"));
        assert!(!is_ignored_temp_or_internal_path("src/main.py"));
        assert!(is_ignored_change_path("src/main.py"));
    }
}
