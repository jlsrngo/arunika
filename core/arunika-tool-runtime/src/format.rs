use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::HashMap;
use std::path::Path;
use std::process::Command;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct FormatterStatus {
    pub name: String,
    pub extensions: Vec<String>,
    pub enabled: bool,
}

#[derive(Debug, Clone)]
struct FormatterEntry {
    name: String,
    command: Vec<String>,
    extensions: Vec<String>,
    environment: HashMap<String, String>,
}

struct BuiltinSpec {
    name: &'static str,
    bin: &'static str,
    args: &'static [&'static str],
    extensions: &'static [&'static str],
}

const BUILTIN_FORMATTERS: &[BuiltinSpec] = &[
    BuiltinSpec {
        name: "rustfmt",
        bin: "rustfmt",
        args: &["--edition", "2021"],
        extensions: &[".rs"],
    },
    BuiltinSpec {
        name: "prettier",
        bin: "prettier",
        args: &["--write"],
        extensions: &[".ts", ".tsx", ".js", ".jsx", ".json", ".md", ".css"],
    },
    BuiltinSpec {
        name: "gofmt",
        bin: "gofmt",
        args: &["-w"],
        extensions: &[".go"],
    },
    BuiltinSpec {
        name: "ruff",
        bin: "ruff",
        args: &["format"],
        extensions: &[".py"],
    },
];

pub fn command_exists(bin: &str) -> bool {
    let trimmed = bin.trim();
    if trimmed.is_empty() {
        return false;
    }
    let checker = if cfg!(windows) { "where" } else { "which" };
    let mut cmd = Command::new(checker);
    cmd.arg(trimmed);
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(0x08000000);
    }
    cmd.output().map(|o| o.status.success()).unwrap_or(false)
}

fn read_formatter_config(workspace_dir: &str) -> Option<Value> {
    if workspace_dir.trim().is_empty() {
        return None;
    }
    let root = Path::new(workspace_dir);
    let candidates = [
        root.join("opencode.json"),
        root.join(".opencode").join("opencode.json"),
        root.join("arunika.json"),
        root.join(".arunika").join("arunika.json"),
    ];
    let mut found = None;
    for p in candidates {
        if let Ok(raw) = std::fs::read_to_string(&p) {
            if let Ok(val) = serde_json::from_str::<Value>(&raw) {
                if let Some(f) = val.get("formatter") {
                    found = Some(f.clone());
                }
            }
        }
    }
    found
}

fn resolve_formatters(workspace_dir: &str) -> Vec<FormatterEntry> {
    let cfg = read_formatter_config(workspace_dir);
    if matches!(cfg, Some(Value::Bool(false))) {
        return Vec::new();
    }

    let mut map: HashMap<String, FormatterEntry> = HashMap::new();
    for spec in BUILTIN_FORMATTERS {
        let mut command = vec![spec.bin.to_string()];
        command.extend(spec.args.iter().map(|s| (*s).to_string()));
        command.push("$FILE".to_string());
        map.insert(
            spec.name.to_string(),
            FormatterEntry {
                name: spec.name.to_string(),
                command,
                extensions: spec.extensions.iter().map(|s| (*s).to_string()).collect(),
                environment: HashMap::new(),
            },
        );
    }

    if let Some(Value::Object(overrides)) = cfg {
        let ruff_or_uv_disabled = overrides
            .get("ruff")
            .and_then(|v| v.get("disabled"))
            .and_then(|v| v.as_bool())
            .unwrap_or(false)
            || overrides
                .get("uv")
                .and_then(|v| v.get("disabled"))
                .and_then(|v| v.as_bool())
                .unwrap_or(false);
        if ruff_or_uv_disabled {
            map.remove("ruff");
            map.remove("uv");
        }

        for (name, item) in overrides {
            if (name == "ruff" || name == "uv") && ruff_or_uv_disabled {
                continue;
            }
            if item.get("disabled").and_then(|v| v.as_bool()) == Some(true) {
                map.remove(&name);
                continue;
            }
            let existing = map.get(&name).cloned();
            let command: Vec<String> = item
                .get("command")
                .and_then(|v| v.as_array())
                .map(|arr| {
                    arr.iter()
                        .filter_map(|v| v.as_str().map(|s| s.to_string()))
                        .collect()
                })
                .filter(|v: &Vec<String>| !v.is_empty())
                .or_else(|| existing.as_ref().map(|e| e.command.clone()))
                .unwrap_or_default();
            if command.is_empty() {
                continue;
            }
            let extensions: Vec<String> = item
                .get("extensions")
                .and_then(|v| v.as_array())
                .map(|arr| {
                    arr.iter()
                        .filter_map(|v| v.as_str().map(|s| s.to_string()))
                        .collect()
                })
                .or_else(|| existing.as_ref().map(|e| e.extensions.clone()))
                .unwrap_or_default();
            let mut environment = existing
                .as_ref()
                .map(|e| e.environment.clone())
                .unwrap_or_default();
            if let Some(env_map) = item.get("environment").and_then(|v| v.as_object()) {
                for (k, v) in env_map {
                    if let Some(s) = v.as_str() {
                        environment.insert(k.clone(), s.to_string());
                    }
                }
            }
            map.insert(
                name.clone(),
                FormatterEntry {
                    name,
                    command,
                    extensions,
                    environment,
                },
            );
        }
    }

    let mut entries: Vec<FormatterEntry> = map.into_values().collect();
    entries.sort_by(|a, b| a.name.cmp(&b.name));
    entries
}

pub fn formatter_status(workspace_dir: &str) -> Vec<FormatterStatus> {
    resolve_formatters(workspace_dir)
        .into_iter()
        .map(|entry| {
            let enabled = entry
                .command
                .first()
                .map(|bin| command_exists(bin))
                .unwrap_or(false);
            FormatterStatus {
                name: entry.name,
                extensions: entry.extensions,
                enabled,
            }
        })
        .collect()
}

pub fn format_file(workspace_dir: &str, filepath: &str) -> Result<bool, String> {
    let path = Path::new(filepath);
    let ext = path
        .extension()
        .and_then(|e| e.to_str())
        .map(|e| format!(".{}", e.to_lowercase()))
        .unwrap_or_default();
    if ext.is_empty() {
        return Ok(false);
    }

    let mut formatted = false;
    for entry in resolve_formatters(workspace_dir) {
        if !entry.extensions.iter().any(|e| e.eq_ignore_ascii_case(&ext)) {
            continue;
        }
        let Some(bin) = entry.command.first() else {
            continue;
        };
        if !command_exists(bin) && !Path::new(bin).exists() {
            continue;
        }
        let mut has_placeholder = false;
        let mut args: Vec<String> = entry.command[1..]
            .iter()
            .map(|part| {
                if part.contains("$FILE") {
                    has_placeholder = true;
                    part.replace("$FILE", filepath)
                } else {
                    part.clone()
                }
            })
            .collect();
        if !has_placeholder {
            args.push(filepath.to_string());
        }

        let mut cmd = Command::new(bin);
        cmd.args(&args).envs(&entry.environment);
        if !workspace_dir.trim().is_empty() {
            cmd.current_dir(workspace_dir);
        }
        #[cfg(windows)]
        {
            use std::os::windows::process::CommandExt;
            cmd.creation_flags(0x08000000);
        }
        let out = cmd
            .output()
            .map_err(|e| format!("Failed to run {}: {}", entry.name, e))?;
        if !out.status.success() {
            return Err(String::from_utf8_lossy(&out.stderr).trim().to_string());
        }
        formatted = true;
    }
    Ok(formatted)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_formatter_status_lists_builtin_specs() {
        let list = formatter_status("");
        let names: Vec<&str> = list.iter().map(|s| s.name.as_str()).collect();
        assert!(names.contains(&"rustfmt"));
        assert!(names.contains(&"prettier"));
        assert!(names.contains(&"gofmt"));
        assert!(names.contains(&"ruff"));
    }

    #[test]
    fn test_formatter_config_disables_and_overrides() {
        let dir = std::env::temp_dir().join(format!(
            "arunika_fmt_cfg_{}",
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(
            dir.join("arunika.json"),
            r#"{"formatter":{"prettier":{"disabled":true},"custom":{"command":["customfmt","$FILE"],"extensions":[".xyz"]}}}"#,
        )
        .unwrap();
        let ws = dir.to_string_lossy().to_string();
        let list = formatter_status(&ws);
        assert!(!list.iter().any(|s| s.name == "prettier"));
        let custom = list.iter().find(|s| s.name == "custom").unwrap();
        assert_eq!(custom.extensions, vec![".xyz"]);

        std::fs::write(dir.join("arunika.json"), r#"{"formatter":false}"#).unwrap();
        assert!(formatter_status(&ws).is_empty());
        let _ = std::fs::remove_dir_all(dir);
    }
}
