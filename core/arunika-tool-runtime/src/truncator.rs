
pub const MAX_TOOL_OUTPUT_BYTES: usize = 50 * 1024;

pub const MAX_TOOL_OUTPUT_LINES: usize = 2_000;

pub const MAX_LINE_LENGTH: usize = 2_000;

const MIN_SECRET_LENGTH: usize = 8;

fn is_secret_env_name(name: &str) -> bool {
    let upper = name.to_uppercase();
    if matches!(
        upper.as_str(),
        "PATH"
            | "HOME"
            | "USER"
            | "SHELL"
            | "OS"
            | "USERNAME"
            | "USERPROFILE"
            | "APPDATA"
            | "LOCALAPPDATA"
            | "TEMP"
            | "TMP"
            | "PROGRAMFILES"
            | "SYSTEMROOT"
            | "COMSPEC"
            | "PATHEXT"
            | "PWD"
            | "TERM"
            | "PUBLIC"
            | "SESSIONNAME"
            | "COMPUTERNAME"
            | "USERDOMAIN"
    ) {
        return false;
    }
    upper.contains("KEY")
        || upper.contains("TOKEN")
        || upper.contains("SECRET")
        || upper.contains("PASSWORD")
        || upper.contains("CREDENTIAL")
        || upper.ends_with("_AUTH")
        || upper == "AUTH"
}

pub fn redact_secrets_with_pairs(input: &str, pairs: &[(String, String)]) -> String {
    if input.len() < MIN_SECRET_LENGTH || pairs.is_empty() {
        return input.to_string();
    }
    let mut ordered: Vec<(&str, &str)> = pairs
        .iter()
        .filter(|(_, val)| val.len() >= MIN_SECRET_LENGTH)
        .map(|(k, v)| (k.as_str(), v.as_str()))
        .collect();
    if ordered.is_empty() {
        return input.to_string();
    }
    ordered.sort_by(|a, b| b.1.len().cmp(&a.1.len()));

    let mut out = input.to_string();
    for (name, secret) in ordered {
        if out.contains(secret) {
            out = out.replace(secret, &format!("[REDACTED:{}]", name));
        }
    }
    out
}

pub fn redact_env_secrets(input: &str) -> String {
    if input.len() < MIN_SECRET_LENGTH {
        return input.to_string();
    }
    let pairs: Vec<(String, String)> = std::env::vars()
        .filter(|(k, v)| v.len() >= MIN_SECRET_LENGTH && is_secret_env_name(k))
        .collect();
    redact_secrets_with_pairs(input, &pairs)
}

pub fn bound_tool_output(tool_name: &str, raw_output: &str) -> (String, bool) {
    let scrubbed = redact_env_secrets(raw_output);
    let raw_output = scrubbed.as_str();
    if raw_output.len() <= MAX_TOOL_OUTPUT_BYTES && !raw_output.contains('\n') {
        return (raw_output.to_string(), false);
    }

    let raw_lines: Vec<&str> = raw_output.lines().collect();
    let total_lines = raw_lines.len();
    let total_bytes = raw_output.len();

    let needs_line_truncation = total_lines > MAX_TOOL_OUTPUT_LINES;
    let needs_byte_truncation = total_bytes > MAX_TOOL_OUTPUT_BYTES;
    let has_oversized_lines = raw_lines.iter().any(|l| l.len() > MAX_LINE_LENGTH);

    if !needs_line_truncation && !needs_byte_truncation && !has_oversized_lines {
        return (raw_output.to_string(), false);
    }

    let mut bounded = String::with_capacity(MAX_TOOL_OUTPUT_BYTES + 512);
    let mut lines_included = 0usize;

    for line in raw_lines.iter().take(MAX_TOOL_OUTPUT_LINES) {
        let clean_line = if line.len() > MAX_LINE_LENGTH {
            let truncate_at = line
                .char_indices()
                .take_while(|(idx, _)| *idx < MAX_LINE_LENGTH)
                .last()
                .map(|(idx, ch)| idx + ch.len_utf8())
                .unwrap_or(0);
            format!("{}... [line truncated]", &line[..truncate_at])
        } else {
            line.to_string()
        };

        if bounded.len() + clean_line.len() + 1 > MAX_TOOL_OUTPUT_BYTES {
            break;
        }

        if !bounded.is_empty() {
            bounded.push('\n');
        }
        bounded.push_str(&clean_line);
        lines_included += 1;
    }

    let truncated_kb = bounded.len() / 1024;
    let total_kb = (total_bytes + 1023) / 1024;

    bounded.push_str(&format!(
        "\n\n[Output truncated by harness: displayed ~{} KB ({} lines). Total: {} KB ({} lines). In tool '{}', use pagination ('offset' / 'limit') or specific query filters to inspect further.]",
        truncated_kb, lines_included, total_kb, total_lines, tool_name
    ));

    (bounded, true)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_small_output_passes_unmodified() {
        let small = "{\"status\":\"ok\",\"count\":5}";
        let (output, truncated) = bound_tool_output("test", small);
        assert!(!truncated);
        assert_eq!(output, small);
    }

    #[test]
    fn test_truncates_excessive_lines() {
        let mut lines = Vec::new();
        for i in 1..=3000 {
            lines.push(format!("Row {}", i));
        }
        let raw = lines.join("\n");
        let (output, truncated) = bound_tool_output("read", &raw);

        assert!(truncated);
        assert!(output.contains("[Output truncated by harness"));
        assert!(output.contains("3000 lines"));
        assert!(output.len() <= MAX_TOOL_OUTPUT_BYTES + 1024);
    }

    #[test]
    fn test_truncates_giant_single_line() {
        let giant = "A".repeat(80 * 1024);
        let (output, truncated) = bound_tool_output("read", &giant);

        assert!(truncated);
        assert!(output.contains("[Output truncated by harness"));
        assert!(output.len() <= MAX_TOOL_OUTPUT_BYTES + 1024);
    }

    #[test]
    fn test_redact_secrets_replaces_longest_first() {
        let pairs = vec![
            ("SHORT_KEY".to_string(), "sk_test_1234".to_string()),
            ("FULL_TOKEN".to_string(), "sk_test_1234567890".to_string()),
        ];
        let out = redact_secrets_with_pairs("Authorization: Bearer sk_test_1234567890 ok", &pairs);
        assert_eq!(out, "Authorization: Bearer [REDACTED:FULL_TOKEN] ok");
        assert!(!out.contains("sk_test_"));
    }
}

