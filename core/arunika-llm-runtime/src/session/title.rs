
use serde_json::{json, Value};

pub fn is_emoji_char(c: char) -> bool {
    ('\u{1F300}'..='\u{1FAFF}').contains(&c)
        || ('\u{2600}'..='\u{27BF}').contains(&c)
        || ('\u{1F600}'..='\u{1F64F}').contains(&c)
        || ('\u{1F680}'..='\u{1F6FF}').contains(&c)
}

pub fn derive_session_title(prompt: &str) -> String {
    let first_line = prompt
        .lines()
        .map(|l| l.trim())
        .find(|l| !l.is_empty())
        .unwrap_or(prompt.trim());

    let no_emoji: String = first_line.chars().filter(|&c| !is_emoji_char(c)).collect();
    let mut candidate = no_emoji.trim();

    if let Some(rest) = candidate.strip_prefix("Execute Playbook:") {
        candidate = rest.trim();
    } else if let Some(rest) = candidate.strip_prefix("Playbook:") {
        candidate = rest.trim();
    }

    let cleaned = candidate
        .replace("**", "")
        .replace("__", "")
        .replace("`", "")
        .trim_start_matches(|c: char| {
            c == '#' || c == '*' || c == '-' || c == '>' || c == '`' || c == '@' || c == ':' || c.is_whitespace()
        })
        .trim_end_matches(|c: char| c == '*' || c == '`' || c.is_whitespace())
        .trim()
        .to_string();

    if cleaned.is_empty() {
        return "New Session".to_string();
    }

    if cleaned.chars().count() > 40 {
        let mut truncated = String::new();
        for ch in cleaned.chars() {
            if truncated.chars().count() >= 37 {
                break;
            }
            truncated.push(ch);
        }
        format!("{}...", truncated.trim())
    } else {
        cleaned
    }
}

pub fn title_agent_prompt(workspace_dir: &str) -> String {
    crate::session::agent::resolve_agent(workspace_dir, "title")
        .prompt
        .unwrap_or_else(|| include_str!("prompt/title.txt").to_string())
}

pub fn clean_generated_title(raw: &str) -> String {
    let first = raw
        .lines()
        .map(|l| l.trim())
        .find(|l| !l.is_empty())
        .unwrap_or("");
    let stripped = first
        .trim_start_matches(|c: char| c == '#' || c == '-' || c == '*' || c.is_whitespace())
        .trim_matches(|c: char| c == '"' || c == '\'' || c == '`')
        .trim();
    let without_prefix = stripped
        .strip_prefix("Title:")
        .or_else(|| stripped.strip_prefix("title:"))
        .unwrap_or(stripped)
        .trim()
        .trim_matches(|c: char| c == '"' || c == '\'' || c == '`')
        .trim();
    let collapsed = without_prefix
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ");
    if collapsed.chars().count() > 50 {
        let prefix: String = collapsed.chars().take(47).collect();
        format!("{}...", prefix.trim_end())
    } else {
        collapsed
    }
}

pub async fn generate_title_with_agent(
    provider_id: &str,
    model_id: &str,
    workspace_dir: &str,
    prompt_text: &str,
) -> Option<String> {
    let cfg = crate::provider::config::read_arunika_config();
    let base_url = cfg
        .pointer(&format!("/provider/{}/options/baseURL", provider_id))
        .or_else(|| cfg.pointer(&format!("/provider/{}/api/url", provider_id)))
        .or_else(|| cfg.pointer(&format!("/provider/{}/api", provider_id)))
        .and_then(|v| v.as_str())
        .map(|s| s.trim_end_matches('/').to_string())
        .unwrap_or_else(crate::bridge::get_bridge_base_url);
    let api_key = cfg
        .pointer(&format!("/provider/{}/options/apiKey", provider_id))
        .or_else(|| cfg.pointer(&format!("/provider/{}/api/key", provider_id)))
        .and_then(|v| v.as_str())
        .unwrap_or("local-cli-bridge");
    let prompt_clipped: String = if prompt_text.chars().count() > 4000 {
        prompt_text.chars().take(4000).collect()
    } else {
        prompt_text.to_string()
    };
    let system_prompt = title_agent_prompt(workspace_dir);
    let req_body = json!({
        "model": model_id,
        "messages": [
            { "role": "system", "content": system_prompt },
            { "role": "user", "content": prompt_clipped }
        ],
        "temperature": 0.2,
        "max_tokens": 64
    });
    let client = reqwest::Client::builder()
        .timeout(std::time::Duration::from_secs(8))
        .build()
        .ok()?;
    let resp = client
        .post(format!("{}/chat/completions", base_url))
        .header("Content-Type", "application/json")
        .header("Authorization", format!("Bearer {}", api_key))
        .json(&req_body)
        .send()
        .await
        .ok()?;
    if !resp.status().is_success() {
        return None;
    }
    let data: Value = resp.json().await.ok()?;
    let content = data
        .pointer("/choices/0/message/content")
        .and_then(|v| v.as_str())?;
    let title = clean_generated_title(content);
    if title.is_empty() || title.eq_ignore_ascii_case("New Session") {
        None
    } else {
        Some(title)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_derive_session_title() {
        assert_eq!(
            derive_session_title("✨ Rekap laporan keuangan bulan Oktober"),
            "Rekap laporan keuangan bulan Oktober"
        );
        assert_eq!(
            derive_session_title("### Analisis Cash Flow Q3 2026"),
            "Analisis Cash Flow Q3 2026"
        );
        assert_eq!(
            derive_session_title("Tolong periksa semua transaksi invoice yang belum lunas dalam folder"),
            "Tolong periksa semua transaksi invoic..."
        );
        assert_eq!(
            derive_session_title("Execute Playbook: **Sync LAPORAN-HARIAN.txt to REKAP 10-2026.xlsx**"),
            "Sync LAPORAN-HARIAN.txt to REKAP 10-2..."
        );
        assert_eq!(derive_session_title("   "), "New Session");
    }

    #[test]
    fn test_clean_generated_title_and_agent_prompt_override() {
        assert_eq!(
            clean_generated_title("  \"Fix login redirect bug\"  \n"),
            "Fix login redirect bug"
        );
        assert_eq!(
            clean_generated_title("Title: `Refactor config loader`"),
            "Refactor config loader"
        );
        assert_eq!(clean_generated_title(""), "");

        let dir = std::env::temp_dir().join(format!("arunika_title_test_{}", std::process::id()));
        let agent_dir = dir.join(".opencode").join("agent");
        let _ = std::fs::create_dir_all(&agent_dir);
        std::fs::write(
            agent_dir.join("title.md"),
            "---\ndescription: Custom title agent\n---\nCustom title generator prompt",
        )
        .unwrap();
        let ws = dir.to_string_lossy().to_string();
        assert_eq!(title_agent_prompt(&ws), "Custom title generator prompt");
        assert!(title_agent_prompt("").contains("title generator"));
        let _ = std::fs::remove_dir_all(dir);
    }
}

