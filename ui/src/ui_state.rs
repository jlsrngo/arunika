use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

pub fn state_file_path(file_name: &str) -> Option<PathBuf> {
    if let Ok(local) = std::env::var("LOCALAPPDATA") {
        let trimmed = local.trim();
        if !trimmed.is_empty() {
            return Some(PathBuf::from(trimmed).join("arunika").join(file_name));
        }
    }
    if let Ok(xdg) = std::env::var("XDG_CONFIG_HOME") {
        let trimmed = xdg.trim();
        if !trimmed.is_empty() {
            return Some(PathBuf::from(trimmed).join("arunika").join(file_name));
        }
    }
    if let Ok(home) = std::env::var("HOME") {
        let trimmed = home.trim();
        if !trimmed.is_empty() {
            return Some(
                PathBuf::from(trimmed)
                    .join(".config")
                    .join("arunika")
                    .join(file_name),
            );
        }
    }
    None
}

fn read_workspace_file(path: &Path) -> Option<String> {
    let raw = std::fs::read_to_string(path).ok()?;
    let trimmed = raw.trim();
    if trimmed.is_empty() || !Path::new(trimmed).is_dir() {
        return None;
    }
    Some(trimmed.to_string())
}

fn write_workspace_file(path: &Path, root: Option<&str>) {
    let trimmed = root.map(str::trim).filter(|s| !s.is_empty());
    match trimmed {
        Some(dir) if Path::new(dir).is_dir() => {
            if let Some(parent) = path.parent() {
                let _ = std::fs::create_dir_all(parent);
            }
            let _ = std::fs::write(path, dir);
        }
        Some(_) => {}
        None => {
            let _ = std::fs::remove_file(path);
        }
    }
}

#[cfg(not(test))]
pub fn load_last_workspace() -> Option<String> {
    let path = state_file_path("ui-workspace")?;
    read_workspace_file(&path)
}

#[cfg(test)]
pub fn load_last_workspace() -> Option<String> {
    None
}

#[cfg(not(test))]
pub fn save_last_workspace(root: Option<&str>) {
    let Some(path) = state_file_path("ui-workspace") else {
        return;
    };
    write_workspace_file(&path, root);
}

#[cfg(test)]
pub fn save_last_workspace(root: Option<&str>) {
    let _ = root;
}

fn read_shortcuts_file(path: &Path) -> BTreeMap<String, String> {
    let Ok(raw) = std::fs::read_to_string(path) else {
        return BTreeMap::new();
    };
    let Ok(map) = serde_json::from_str::<BTreeMap<String, String>>(&raw) else {
        return BTreeMap::new();
    };
    map.into_iter()
        .filter_map(|(k, v)| {
            let k = k.trim();
            let v = v.trim();
            if k.is_empty() || v.is_empty() {
                None
            } else {
                Some((k.to_string(), v.to_ascii_lowercase()))
            }
        })
        .collect()
}

fn write_shortcuts_file(path: &Path, overrides: &BTreeMap<String, String>) {
    if overrides.is_empty() {
        let _ = std::fs::remove_file(path);
        return;
    }
    if let Some(parent) = path.parent() {
        let _ = std::fs::create_dir_all(parent);
    }
    if let Ok(body) = serde_json::to_string_pretty(overrides) {
        let _ = std::fs::write(path, body);
    }
}

#[cfg(not(test))]
pub fn load_shortcuts() -> BTreeMap<String, String> {
    let Some(path) = state_file_path("ui-shortcuts.json") else {
        return BTreeMap::new();
    };
    read_shortcuts_file(&path)
}

#[cfg(test)]
pub fn load_shortcuts() -> BTreeMap<String, String> {
    BTreeMap::new()
}

#[cfg(not(test))]
pub fn save_shortcuts(overrides: &BTreeMap<String, String>) {
    let Some(path) = state_file_path("ui-shortcuts.json") else {
        return;
    };
    write_shortcuts_file(&path, overrides);
}

#[cfg(test)]
pub fn save_shortcuts(overrides: &BTreeMap<String, String>) {
    let _ = overrides;
}

pub fn format_shortcut_binding(
    key: &str,
    control: bool,
    alt: bool,
    shift: bool,
    platform: bool,
) -> Option<String> {
    let k = key.trim().to_ascii_lowercase();
    if k.is_empty() {
        return None;
    }
    if matches!(
        k.as_str(),
        "control"
            | "ctrl"
            | "alt"
            | "shift"
            | "platform"
            | "meta"
            | "super"
            | "function"
            | "fn"
            | "capslock"
            | "numlock"
            | "scrolllock"
    ) {
        return None;
    }
    let mut parts = Vec::with_capacity(5);
    if control {
        parts.push("ctrl");
    }
    if alt {
        parts.push("alt");
    }
    if shift {
        parts.push("shift");
    }
    if platform {
        parts.push("cmd");
    }
    parts.push(k.as_str());
    Some(parts.join("-"))
}

pub fn format_shortcut_display(binding: &str) -> String {
    binding
        .split('-')
        .filter(|s| !s.is_empty())
        .map(|part| match part.to_ascii_lowercase().as_str() {
            "ctrl" | "control" => "Ctrl".to_string(),
            "alt" => "Alt".to_string(),
            "shift" => "Shift".to_string(),
            "cmd" | "platform" | "meta" | "super" => "Super".to_string(),
            "escape" => "Esc".to_string(),
            "space" => "Space".to_string(),
            "enter" => "Enter".to_string(),
            "backspace" => "Backspace".to_string(),
            "delete" => "Del".to_string(),
            "tab" => "Tab".to_string(),
            "up" => "Up".to_string(),
            "down" => "Down".to_string(),
            "left" => "Left".to_string(),
            "right" => "Right".to_string(),
            other => {
                if other.starts_with('f') && other[1..].parse::<u8>().is_ok() {
                    other.to_ascii_uppercase()
                } else {
                    let mut chars = other.chars();
                    match chars.next() {
                        Some(first) => first.to_ascii_uppercase().to_string() + chars.as_str(),
                        None => String::new(),
                    }
                }
            }
        })
        .collect::<Vec<_>>()
        .join("+")
}

pub fn find_shortcut_conflict(
    target_id: &str,
    candidate: &str,
    specs: &[(&str, &str)],
    overrides: &BTreeMap<String, String>,
) -> Option<String> {
    let cand = candidate.trim().to_ascii_lowercase();
    for &(id, default_key) in specs {
        if id == target_id {
            continue;
        }
        let eff = overrides
            .get(id)
            .map(|s| s.as_str())
            .unwrap_or(default_key);
        if eff.eq_ignore_ascii_case(&cand) {
            return Some(id.to_string());
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn workspace_file_roundtrip_requires_existing_directory() {
        let base = std::env::temp_dir().join(format!(
            "arunika_ui_state_{}_{}",
            std::process::id(),
            arunika_now_ms()
        ));
        let workspace = base.join("ws");
        std::fs::create_dir_all(&workspace).expect("create temp workspace");
        let ws_str = workspace.to_string_lossy().to_string();
        let file = base.join("ui-workspace");

        write_workspace_file(&file, Some("   "));
        assert_eq!(read_workspace_file(&file), None);

        write_workspace_file(&file, Some(&ws_str));
        assert_eq!(read_workspace_file(&file), Some(ws_str.clone()));

        write_workspace_file(&file, None);
        assert_eq!(read_workspace_file(&file), None);

        write_workspace_file(&file, Some(&ws_str));
        std::fs::remove_dir_all(&workspace).expect("remove temp workspace");
        assert_eq!(read_workspace_file(&file), None);

        write_workspace_file(&file, Some(&ws_str));
        assert_eq!(read_workspace_file(&file), None);

        let _ = std::fs::remove_dir_all(&base);
    }

    #[test]
    fn shortcuts_file_roundtrip_and_helpers() {
        let base = std::env::temp_dir().join(format!(
            "arunika_ui_shortcuts_{}_{}",
            std::process::id(),
            arunika_now_ms()
        ));
        let file = base.join("ui-shortcuts.json");
        assert!(read_shortcuts_file(&file).is_empty());

        let mut map = BTreeMap::new();
        map.insert("new_session".to_string(), "ctrl-shift-n".to_string());
        write_shortcuts_file(&file, &map);
        assert_eq!(
            read_shortcuts_file(&file).get("new_session").map(|s| s.as_str()),
            Some("ctrl-shift-n")
        );

        write_shortcuts_file(&file, &BTreeMap::new());
        assert!(!file.exists());
        let _ = std::fs::remove_dir_all(&base);

        assert_eq!(format_shortcut_binding("control", true, false, false, false), None);
        assert_eq!(
            format_shortcut_binding("L", true, false, true, false),
            Some("ctrl-shift-l".to_string())
        );
        assert_eq!(format_shortcut_display("ctrl-shift-l"), "Ctrl+Shift+L");
        assert_eq!(format_shortcut_display("f11"), "F11");
        assert_eq!(format_shortcut_display("ctrl-,"), "Ctrl+,");

        let specs = [("new_session", "ctrl-n"), ("open_folder", "ctrl-o")];
        let mut overrides = BTreeMap::new();
        overrides.insert("open_folder".to_string(), "ctrl-shift-o".to_string());
        assert_eq!(
            find_shortcut_conflict("new_session", "ctrl-shift-o", &specs, &overrides),
            Some("open_folder".to_string())
        );
        assert_eq!(
            find_shortcut_conflict("open_folder", "ctrl-n", &specs, &overrides),
            Some("new_session".to_string())
        );
        assert_eq!(
            find_shortcut_conflict("new_session", "ctrl-n", &specs, &overrides),
            None
        );
    }

    fn arunika_now_ms() -> u128 {
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_nanos())
            .unwrap_or(0)
    }
}
