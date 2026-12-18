use serde::de::DeserializeOwned;
use serde::Serialize;
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, OnceLock, RwLock};

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum StorageError {
    InvalidKey(String),
    NotFound(String),
    Io(String),
    Serialization(String),
}

impl std::fmt::Display for StorageError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            StorageError::InvalidKey(msg) => write!(f, "Invalid storage key: {}", msg),
            StorageError::NotFound(msg) => write!(f, "Resource not found: {}", msg),
            StorageError::Io(msg) => write!(f, "Storage IO error: {}", msg),
            StorageError::Serialization(msg) => write!(f, "Storage serialization error: {}", msg),
        }
    }
}

impl std::error::Error for StorageError {}

pub fn storage_dir() -> PathBuf {
    if let Ok(p) = std::env::var("ARUNIKA_STORAGE_DIR") {
        if !p.trim().is_empty() {
            return PathBuf::from(p.trim());
        }
    }
    arunika_contracts::paths::arunika_data_dir().join("storage")
}

fn validate_segment(seg: &str) -> Result<(), StorageError> {
    if seg.is_empty()
        || seg == "."
        || seg == ".."
        || seg.contains('/')
        || seg.contains('\\')
        || seg.contains('\0')
    {
        return Err(StorageError::InvalidKey(seg.to_string()));
    }
    Ok(())
}

fn key_to_path(base: &Path, key: &[&str]) -> Result<PathBuf, StorageError> {
    if key.is_empty() {
        return Err(StorageError::InvalidKey("empty key".to_string()));
    }
    let mut path = base.to_path_buf();
    for (idx, seg) in key.iter().enumerate() {
        validate_segment(seg)?;
        if idx + 1 == key.len() {
            path.push(format!("{}.json", seg));
        } else {
            path.push(seg);
        }
    }
    Ok(path)
}

fn prefix_to_dir(base: &Path, prefix: &[&str]) -> Result<PathBuf, StorageError> {
    let mut path = base.to_path_buf();
    for seg in prefix {
        validate_segment(seg)?;
        path.push(seg);
    }
    Ok(path)
}

static KEY_LOCKS: OnceLock<Mutex<HashMap<PathBuf, Arc<RwLock<()>>>>> = OnceLock::new();

fn lock_for(path: &Path) -> Arc<RwLock<()>> {
    let map = KEY_LOCKS.get_or_init(|| Mutex::new(HashMap::new()));
    let mut guard = map.lock().unwrap_or_else(|e| e.into_inner());
    guard
        .entry(path.to_path_buf())
        .or_insert_with(|| Arc::new(RwLock::new(())))
        .clone()
}

pub fn read<T: DeserializeOwned>(key: &[&str]) -> Result<T, StorageError> {
    read_in(&storage_dir(), key)
}

pub fn read_in<T: DeserializeOwned>(base: &Path, key: &[&str]) -> Result<T, StorageError> {
    let target = key_to_path(base, key)?;
    let lock = lock_for(&target);
    let _guard = lock.read().unwrap_or_else(|e| e.into_inner());
    let raw = match std::fs::read_to_string(&target) {
        Ok(s) => s,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
            return Err(StorageError::NotFound(target.display().to_string()));
        }
        Err(e) => return Err(StorageError::Io(e.to_string())),
    };
    serde_json::from_str(&raw).map_err(|e| StorageError::Serialization(e.to_string()))
}

fn write_atomic(target: &Path, body: &str) -> Result<(), StorageError> {
    if let Some(parent) = target.parent() {
        std::fs::create_dir_all(parent).map_err(|e| StorageError::Io(e.to_string()))?;
    }
    let tmp = target.with_extension(format!("json.tmp.{}", std::process::id()));
    std::fs::write(&tmp, body).map_err(|e| StorageError::Io(e.to_string()))?;
    if target.exists() {
        let _ = std::fs::remove_file(target);
    }
    std::fs::rename(&tmp, target).map_err(|e| StorageError::Io(e.to_string()))
}

pub fn write<T: Serialize>(key: &[&str], content: &T) -> Result<(), StorageError> {
    write_in(&storage_dir(), key, content)
}

pub fn write_in<T: Serialize>(base: &Path, key: &[&str], content: &T) -> Result<(), StorageError> {
    let target = key_to_path(base, key)?;
    let body = serde_json::to_string_pretty(content)
        .map_err(|e| StorageError::Serialization(e.to_string()))?;
    let lock = lock_for(&target);
    let _guard = lock.write().unwrap_or_else(|e| e.into_inner());
    write_atomic(&target, &body)
}

pub fn update<T, F>(key: &[&str], f: F) -> Result<T, StorageError>
where
    T: DeserializeOwned + Serialize,
    F: FnOnce(&mut T),
{
    update_in(&storage_dir(), key, f)
}

pub fn update_in<T, F>(base: &Path, key: &[&str], f: F) -> Result<T, StorageError>
where
    T: DeserializeOwned + Serialize,
    F: FnOnce(&mut T),
{
    let target = key_to_path(base, key)?;
    let lock = lock_for(&target);
    let _guard = lock.write().unwrap_or_else(|e| e.into_inner());
    let raw = match std::fs::read_to_string(&target) {
        Ok(s) => s,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
            return Err(StorageError::NotFound(target.display().to_string()));
        }
        Err(e) => return Err(StorageError::Io(e.to_string())),
    };
    let mut val: T =
        serde_json::from_str(&raw).map_err(|e| StorageError::Serialization(e.to_string()))?;
    f(&mut val);
    let body = serde_json::to_string_pretty(&val)
        .map_err(|e| StorageError::Serialization(e.to_string()))?;
    write_atomic(&target, &body)?;
    Ok(val)
}

pub fn remove(key: &[&str]) -> Result<(), StorageError> {
    remove_in(&storage_dir(), key)
}

pub fn remove_in(base: &Path, key: &[&str]) -> Result<(), StorageError> {
    let target = key_to_path(base, key)?;
    let lock = lock_for(&target);
    let _guard = lock.write().unwrap_or_else(|e| e.into_inner());
    match std::fs::remove_file(&target) {
        Ok(()) => Ok(()),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(()),
        Err(e) => Err(StorageError::Io(e.to_string())),
    }
}

fn collect_keys(root: &Path, cur: &Path, out: &mut Vec<Vec<String>>) {
    let Ok(entries) = std::fs::read_dir(cur) else {
        return;
    };
    for entry in entries.flatten() {
        let p = entry.path();
        if p.is_dir() {
            collect_keys(root, &p, out);
        } else if p.extension().and_then(|e| e.to_str()) == Some("json") {
            if let Ok(rel) = p.strip_prefix(root) {
                let mut parts: Vec<String> = rel
                    .components()
                    .map(|c| c.as_os_str().to_string_lossy().to_string())
                    .collect();
                if let Some(last) = parts.last_mut() {
                    if let Some(stripped) = last.strip_suffix(".json") {
                        *last = stripped.to_string();
                    }
                }
                out.push(parts);
            }
        }
    }
}

pub fn list(prefix: &[&str]) -> Result<Vec<Vec<String>>, StorageError> {
    list_in(&storage_dir(), prefix)
}

pub fn list_in(base: &Path, prefix: &[&str]) -> Result<Vec<Vec<String>>, StorageError> {
    let dir = prefix_to_dir(base, prefix)?;
    if !dir.exists() {
        return Ok(Vec::new());
    }
    let mut keys = Vec::new();
    collect_keys(base, &dir, &mut keys);
    keys.sort();
    Ok(keys)
}

pub const CURRENT_MIGRATION_VERSION: u32 = 2;

pub fn migration_version_in(base: &Path) -> u32 {
    std::fs::read_to_string(base.join("migration"))
        .ok()
        .and_then(|s| s.trim().parse::<u32>().ok())
        .unwrap_or(0)
}

pub fn ensure_migrated() -> Result<u32, StorageError> {
    ensure_migrated_in(&storage_dir())
}

pub fn ensure_migrated_in(base: &Path) -> Result<u32, StorageError> {
    std::fs::create_dir_all(base).map_err(|e| StorageError::Io(e.to_string()))?;
    let mut ver = migration_version_in(base);
    if ver < 1 {
        for sub in ["session", "project", "todo", "workspace"] {
            std::fs::create_dir_all(base.join(sub))
                .map_err(|e| StorageError::Io(e.to_string()))?;
        }
        let legacy_dir = base.join("sessions");
        if legacy_dir.is_dir() {
            if let Ok(entries) = std::fs::read_dir(&legacy_dir) {
                let target_dir = base.join("session").join("global");
                let _ = std::fs::create_dir_all(&target_dir);
                for entry in entries.flatten() {
                    let p = entry.path();
                    if p.extension().and_then(|e| e.to_str()) == Some("json") {
                        if let Some(name) = p.file_name() {
                            let dest = target_dir.join(name);
                            if !dest.exists() {
                                let _ = std::fs::rename(&p, &dest);
                            }
                        }
                    }
                }
            }
        }
        ver = 1;
        std::fs::write(base.join("migration"), ver.to_string())
            .map_err(|e| StorageError::Io(e.to_string()))?;
    }
    if ver < 2 {
        let keys = list_in(base, &["session"])?;
        let now = arunika_contracts::paths::now_ms();
        for key in keys {
            let refs: Vec<&str> = key.iter().map(|s| s.as_str()).collect();
            let _ = update_in(base, &refs, |v: &mut serde_json::Value| {
                if let Some(obj) = v.as_object_mut() {
                    if !obj.contains_key("updatedAt") {
                        obj.insert("updatedAt".to_string(), serde_json::json!(now));
                    }
                }
            });
        }
        ver = 2;
        std::fs::write(base.join("migration"), ver.to_string())
            .map_err(|e| StorageError::Io(e.to_string()))?;
    }
    Ok(ver)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::{json, Value};

    #[test]
    fn test_storage_crud_update_list_and_key_validation() {
        let base = std::env::temp_dir().join(format!(
            "arunika_storage_test_{}",
            arunika_contracts::paths::now_ms()
        ));
        let _ = std::fs::remove_dir_all(&base);

        assert!(matches!(
            read_in::<Value>(&base, &["session", "missing"]),
            Err(StorageError::NotFound(_))
        ));
        assert!(matches!(
            write_in(&base, &["..", "escape"], &json!({})),
            Err(StorageError::InvalidKey(_))
        ));

        write_in(&base, &["session", "proj_1", "ses_a"], &json!({ "count": 1 })).unwrap();
        write_in(&base, &["session", "proj_1", "ses_b"], &json!({ "count": 2 })).unwrap();

        let val: Value = read_in(&base, &["session", "proj_1", "ses_a"]).unwrap();
        assert_eq!(val["count"], 1);

        let updated: Value = update_in(&base, &["session", "proj_1", "ses_a"], |v: &mut Value| {
            v["count"] = json!(42);
        })
        .unwrap();
        assert_eq!(updated["count"], 42);

        let listed = list_in(&base, &["session", "proj_1"]).unwrap();
        assert_eq!(
            listed,
            vec![
                vec!["session".to_string(), "proj_1".to_string(), "ses_a".to_string()],
                vec!["session".to_string(), "proj_1".to_string(), "ses_b".to_string()],
            ]
        );

        remove_in(&base, &["session", "proj_1", "ses_a"]).unwrap();
        remove_in(&base, &["session", "proj_1", "ses_a"]).unwrap();
        assert!(matches!(
            read_in::<Value>(&base, &["session", "proj_1", "ses_a"]),
            Err(StorageError::NotFound(_))
        ));

        let _ = std::fs::remove_dir_all(&base);
    }

    #[test]
    fn test_storage_migrations_are_idempotent() {
        let base = std::env::temp_dir().join(format!(
            "arunika_storage_mig_{}",
            arunika_contracts::paths::now_ms()
        ));
        let _ = std::fs::remove_dir_all(&base);
        std::fs::create_dir_all(base.join("sessions")).unwrap();
        std::fs::write(
            base.join("sessions").join("ses_legacy.json"),
            r#"{"id":"ses_legacy"}"#,
        )
        .unwrap();

        let ver = ensure_migrated_in(&base).unwrap();
        assert_eq!(ver, CURRENT_MIGRATION_VERSION);
        assert_eq!(migration_version_in(&base), CURRENT_MIGRATION_VERSION);

        let migrated: Value = read_in(&base, &["session", "global", "ses_legacy"]).unwrap();
        assert_eq!(migrated["id"], "ses_legacy");
        assert!(migrated["updatedAt"].is_u64());

        let ver2 = ensure_migrated_in(&base).unwrap();
        assert_eq!(ver2, CURRENT_MIGRATION_VERSION);

        let _ = std::fs::remove_dir_all(&base);
    }
}
