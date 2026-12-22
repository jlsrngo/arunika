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

    fn arunika_now_ms() -> u128 {
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_nanos())
            .unwrap_or(0)
    }
}
