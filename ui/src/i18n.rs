use std::path::PathBuf;

pub const LOCALE_EN: &str = "en";
pub const LOCALE_ID: &str = "id";

pub const SUPPORTED_LOCALES: &[(&str, &str)] = &[
    (LOCALE_EN, "English"),
    (LOCALE_ID, "Bahasa Indonesia"),
];

pub fn normalize_locale(raw: &str) -> &'static str {
    let trimmed = raw.trim().to_ascii_lowercase();
    if trimmed == LOCALE_ID || trimmed.starts_with("id-") || trimmed.starts_with("id_") {
        LOCALE_ID
    } else {
        LOCALE_EN
    }
}

pub fn current_locale() -> &'static str {
    let active = rust_i18n::locale();
    normalize_locale(&active)
}

pub fn is_indonesian() -> bool {
    current_locale() == LOCALE_ID
}

pub fn set_locale(locale: &str) -> &'static str {
    let normalized = normalize_locale(locale);
    rust_i18n::set_locale(normalized);
    normalized
}

fn locale_file_path() -> Option<PathBuf> {
    if let Ok(local) = std::env::var("LOCALAPPDATA") {
        let trimmed = local.trim();
        if !trimmed.is_empty() {
            return Some(PathBuf::from(trimmed).join("arunika").join("ui-locale"));
        }
    }
    if let Ok(xdg) = std::env::var("XDG_CONFIG_HOME") {
        let trimmed = xdg.trim();
        if !trimmed.is_empty() {
            return Some(PathBuf::from(trimmed).join("arunika").join("ui-locale"));
        }
    }
    if let Ok(home) = std::env::var("HOME") {
        let trimmed = home.trim();
        if !trimmed.is_empty() {
            return Some(
                PathBuf::from(trimmed)
                    .join(".config")
                    .join("arunika")
                    .join("ui-locale"),
            );
        }
    }
    None
}

pub fn load_persisted_locale() -> &'static str {
    let Some(path) = locale_file_path() else {
        return LOCALE_EN;
    };
    let Ok(raw) = std::fs::read_to_string(path) else {
        return LOCALE_EN;
    };
    normalize_locale(&raw)
}

pub fn set_and_persist_locale(locale: &str) -> &'static str {
    let normalized = set_locale(locale);
    if let Some(path) = locale_file_path() {
        if let Some(parent) = path.parent() {
            let _ = std::fs::create_dir_all(parent);
        }
        let _ = std::fs::write(path, normalized);
    }
    normalized
}

pub fn init_locale() -> &'static str {
    let locale = load_persisted_locale();
    set_locale(locale)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::BTreeMap;

    fn collect_placeholders(s: &str) -> Vec<String> {
        let mut out = Vec::new();
        let bytes = s.as_bytes();
        let mut i = 0;
        while i + 2 < bytes.len() {
            if bytes[i] == b'%' && bytes[i + 1] == b'{' {
                if let Some(rel_end) = s[i + 2..].find('}') {
                    out.push(s[i + 2..i + 2 + rel_end].to_string());
                    i += 2 + rel_end + 1;
                    continue;
                }
            }
            i += 1;
        }
        out.sort();
        out
    }

    #[test]
    fn all_locale_files_have_matching_en_and_id_entries() {
        let dir = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("locales");
        let mut entries_checked = 0usize;
        let mut files: Vec<PathBuf> = std::fs::read_dir(&dir)
            .expect("read locales dir")
            .filter_map(|e| e.ok().map(|e| e.path()))
            .filter(|p| p.extension().and_then(|e| e.to_str()) == Some("yml"))
            .collect();
        files.sort();
        assert!(!files.is_empty(), "expected at least one .yml locale file");

        for file in files {
            let content = std::fs::read_to_string(&file).expect("read locale yml");
            let mut stack: Vec<(usize, String)> = Vec::new();
            let mut leaves: BTreeMap<String, BTreeMap<String, String>> = BTreeMap::new();

            for (idx, line) in content.lines().enumerate() {
                if line.trim().is_empty() || line.trim_start().starts_with('#') {
                    continue;
                }
                if line.trim() == "_version: 2" {
                    continue;
                }
                let indent = line.len() - line.trim_start().len();
                let trimmed = line.trim();
                let Some((k, v)) = trimmed.split_once(':') else {
                    panic!("{}:{} invalid yaml line: {line}", file.display(), idx + 1);
                };
                let key = k.trim();
                let val = v.trim();
                while let Some((top_indent, _)) = stack.last() {
                    if *top_indent >= indent {
                        stack.pop();
                    } else {
                        break;
                    }
                }
                if val.is_empty() {
                    stack.push((indent, key.to_string()));
                } else {
                    let parent_key = stack
                        .iter()
                        .map(|(_, s)| s.as_str())
                        .collect::<Vec<_>>()
                        .join(".");
                    let unquoted = val
                        .strip_prefix('"')
                        .and_then(|s| s.strip_suffix('"'))
                        .unwrap_or(val)
                        .to_string();
                    leaves
                        .entry(parent_key)
                        .or_default()
                        .insert(key.to_string(), unquoted);
                }
            }

            for (key, langs) in leaves {
                let en = langs
                    .get("en")
                    .unwrap_or_else(|| panic!("{}: missing en for {key}", file.display()));
                let id = langs
                    .get("id")
                    .unwrap_or_else(|| panic!("{}: missing id for {key}", file.display()));
                assert!(!en.is_empty(), "{}: empty en for {key}", file.display());
                assert!(!id.is_empty(), "{}: empty id for {key}", file.display());
                assert_eq!(
                    collect_placeholders(en),
                    collect_placeholders(id),
                    "{}: mismatched placeholders for {key}",
                    file.display()
                );
                entries_checked += 1;
            }
        }
        assert!(entries_checked > 0, "expected translated entries");
    }

    #[test]
    fn normalize_and_switch_locale_updates_translations() {
        let prev = current_locale();
        assert_eq!(normalize_locale("id"), "id");
        assert_eq!(normalize_locale("id-ID"), "id");
        assert_eq!(normalize_locale("en-US"), "en");
        assert_eq!(normalize_locale("fr"), "en");

        set_locale("id");
        assert_eq!(rust_i18n::t!("shell.menu.view"), "Tampilan");
        assert_eq!(rust_i18n::t!("shell.view.language"), "Bahasa");

        set_locale("en");
        assert_eq!(rust_i18n::t!("shell.menu.view"), "View");
        assert_eq!(rust_i18n::t!("shell.view.language"), "Language");

        set_locale(prev);
    }
}
