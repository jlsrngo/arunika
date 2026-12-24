use crate::engine_api::permission::PermissionRequest;
use gpui_kit::SharedString;
use serde_json::Value;

pub const SCROLL_TO_BOTTOM_THRESHOLD: f32 = 160.0;

pub fn should_show_scroll_to_bottom(offset_y: f32, max_offset_y: f32) -> bool {
    max_offset_y > 0.0 && (max_offset_y + offset_y) > SCROLL_TO_BOTTOM_THRESHOLD
}

pub fn try_eval_arithmetic(input: &str) -> Option<String> {
    let trimmed = input.trim();
    let expr = trimmed.strip_suffix('=').unwrap_or(trimmed).trim();
    let bytes = expr.as_bytes();
    if bytes.is_empty() || bytes.len() > 200 {
        return None;
    }
    let mut parser = ArithParser {
        bytes,
        pos: 0,
        has_binary_op: false,
    };
    let val = parser.parse_expr()?;
    parser.skip_ws();
    if parser.pos != parser.bytes.len() || !parser.has_binary_op || !val.is_finite() {
        return None;
    }
    Some(format_arith_result(val))
}

fn is_arith_char(b: u8) -> bool {
    b.is_ascii_digit() || matches!(b, b'.' | b'+' | b'-' | b'*' | b'/' | b'(' | b')' | b' ')
}

fn is_valid_left_boundary(bytes: &[u8], start: usize) -> bool {
    if start == 0 {
        return true;
    }
    let prev = bytes[start - 1];
    prev.is_ascii_whitespace() || matches!(prev, b':' | b',' | b';' | b'=' | b'(' | b'[' | b'{')
}

fn is_valid_right_boundary(bytes: &[u8], end: usize) -> bool {
    if end >= bytes.len() {
        return true;
    }
    let next = bytes[end];
    if next == b'.' {
        return !(end + 1 < bytes.len() && bytes[end + 1].is_ascii_alphanumeric());
    }
    next.is_ascii_whitespace()
        || matches!(
            next,
            b'=' | b')' | b',' | b';' | b':' | b'?' | b'!' | b']' | b'}'
        )
}

fn is_year_str(s: &str) -> bool {
    s.len() == 4
        && s.bytes().all(|b| b.is_ascii_digit())
        && s.parse::<u32>()
            .is_ok_and(|y| (1900..=2100).contains(&y))
}

fn is_month_str(s: &str) -> bool {
    (1..=2).contains(&s.len())
        && s.bytes().all(|b| b.is_ascii_digit())
        && s.parse::<u32>().is_ok_and(|m| (1..=12).contains(&m))
}

fn is_date_like(expr: &str) -> bool {
    if expr.contains(' ') || expr.contains('+') || expr.contains('*') || expr.contains('(') {
        return false;
    }
    let sep = if expr.contains('-') && !expr.contains('/') {
        '-'
    } else if expr.contains('/') && !expr.contains('-') {
        '/'
    } else {
        return false;
    };
    let parts: Vec<&str> = expr.split(sep).collect();
    if parts.len() == 3 {
        return parts
            .iter()
            .all(|p| !p.is_empty() && p.len() <= 4 && p.bytes().all(|b| b.is_ascii_digit()));
    }
    if parts.len() == 2 {
        return (is_month_str(parts[0]) && is_year_str(parts[1]))
            || (is_year_str(parts[0]) && is_month_str(parts[1]));
    }
    false
}

pub fn find_inline_arithmetic(input: &str) -> Option<(std::ops::Range<usize>, String)> {
    let trimmed = input.trim();
    let whole_skip = !trimmed.ends_with('=') && is_date_like(trimmed);
    if !whole_skip {
        if let Some(val) = try_eval_arithmetic(input) {
            return Some((0..input.len(), val));
        }
    }
    let bytes = input.as_bytes();
    let mut i = 0usize;
    let mut best: Option<(std::ops::Range<usize>, String)> = None;
    while i < bytes.len() {
        if !is_arith_char(bytes[i]) {
            i += 1;
            continue;
        }
        let run_start = i;
        while i < bytes.len() && is_arith_char(bytes[i]) {
            i += 1;
        }
        let run_end = i;
        let mut s = run_start;
        let mut e = run_end;
        while s < e && bytes[s] == b' ' {
            s += 1;
        }
        while e > s && (bytes[e - 1] == b' ' || bytes[e - 1] == b'.') {
            e -= 1;
        }
        if s >= e {
            continue;
        }
        if !is_valid_left_boundary(bytes, s) || !is_valid_right_boundary(bytes, e) {
            continue;
        }
        let expr = &input[s..e];
        let has_explicit_equals = e < bytes.len() && bytes[e] == b'=';
        if !has_explicit_equals && is_date_like(expr) {
            continue;
        }
        if let Some(val) = try_eval_arithmetic(expr) {
            let replace_end = if has_explicit_equals {
                e + 1
            } else {
                e
            };
            best = Some((s..replace_end, val));
        }
    }
    best
}

pub fn apply_inline_arithmetic(input: &str, require_at_end: bool) -> Option<(String, usize)> {
    let (range, val) = find_inline_arithmetic(input)?;
    if require_at_end && range.end < input.trim_end().len() {
        return None;
    }
    let mut next = String::with_capacity(input.len() + val.len());
    next.push_str(&input[..range.start]);
    next.push_str(&val);
    let cursor = next.len();
    next.push_str(&input[range.end..]);
    Some((next, cursor))
}

struct ArithParser<'a> {
    bytes: &'a [u8],
    pos: usize,
    has_binary_op: bool,
}

impl<'a> ArithParser<'a> {
    fn skip_ws(&mut self) {
        while self.pos < self.bytes.len() && self.bytes[self.pos].is_ascii_whitespace() {
            self.pos += 1;
        }
    }

    fn peek(&self) -> Option<u8> {
        self.bytes.get(self.pos).copied()
    }

    fn parse_expr(&mut self) -> Option<f64> {
        let mut lhs = self.parse_term()?;
        loop {
            self.skip_ws();
            let op = match self.peek() {
                Some(b'+') => b'+',
                Some(b'-') => b'-',
                _ => break,
            };
            self.pos += 1;
            self.has_binary_op = true;
            let rhs = self.parse_term()?;
            lhs = if op == b'+' { lhs + rhs } else { lhs - rhs };
        }
        Some(lhs)
    }

    fn parse_term(&mut self) -> Option<f64> {
        let mut lhs = self.parse_unary()?;
        loop {
            self.skip_ws();
            let op = match self.peek() {
                Some(b'*') => b'*',
                Some(b'/') => b'/',
                _ => break,
            };
            self.pos += 1;
            self.has_binary_op = true;
            let rhs = self.parse_unary()?;
            lhs = if op == b'*' {
                lhs * rhs
            } else if rhs != 0.0 {
                lhs / rhs
            } else {
                return None;
            };
        }
        Some(lhs)
    }

    fn parse_unary(&mut self) -> Option<f64> {
        self.skip_ws();
        match self.peek() {
            Some(b'+') => {
                self.pos += 1;
                self.parse_unary()
            }
            Some(b'-') => {
                self.pos += 1;
                Some(-self.parse_unary()?)
            }
            _ => self.parse_primary(),
        }
    }

    fn parse_primary(&mut self) -> Option<f64> {
        self.skip_ws();
        if self.peek() == Some(b'(') {
            self.pos += 1;
            let val = self.parse_expr()?;
            self.skip_ws();
            if self.peek() != Some(b')') {
                return None;
            }
            self.pos += 1;
            return Some(val);
        }
        let start = self.pos;
        let mut has_digit = false;
        let mut has_dot = false;
        while let Some(b) = self.peek() {
            if b.is_ascii_digit() {
                has_digit = true;
                self.pos += 1;
            } else if b == b'.' && !has_dot {
                has_dot = true;
                self.pos += 1;
            } else {
                break;
            }
        }
        if !has_digit {
            return None;
        }
        std::str::from_utf8(&self.bytes[start..self.pos])
            .ok()?
            .parse::<f64>()
            .ok()
    }
}

fn format_arith_result(value: f64) -> String {
    let normalized = if value.abs() < 1e-12 { 0.0 } else { value };
    if normalized.fract() == 0.0 && normalized.abs() < 1e15 {
        return format!("{:.0}", normalized);
    }
    let formatted = format!("{:.12}", normalized);
    formatted
        .trim_end_matches('0')
        .trim_end_matches('.')
        .to_string()
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ChatRole {
    User,
    Assistant,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ExecutionStep {
    pub label: SharedString,
    pub status: SharedString,
    pub detail: Option<SharedString>,
    pub tool_name: Option<SharedString>,
    pub command: Option<SharedString>,
    pub output: Option<SharedString>,
}

impl ExecutionStep {
    pub fn is_terminal(&self) -> bool {
        if let Some(name) = self.tool_name.as_deref() {
            let lower = name.to_ascii_lowercase();
            if matches!(
                lower.as_str(),
                "bash" | "run_command" | "powershell" | "shell" | "terminal" | "cmd"
            ) {
                return true;
            }
        }
        let lbl = self.label.as_ref();
        lbl.starts_with("Ran ") || lbl.starts_with("Running ")
    }
}

pub fn is_image_path_or_uri(s: &str) -> bool {
    let trimmed = s.trim();
    if trimmed.starts_with("data:image/") {
        return true;
    }
    let clean = trimmed
        .split('?')
        .next()
        .unwrap_or(trimmed)
        .to_ascii_lowercase();
    clean.ends_with(".png")
        || clean.ends_with(".jpg")
        || clean.ends_with(".jpeg")
        || clean.ends_with(".webp")
        || clean.ends_with(".gif")
        || clean.ends_with(".bmp")
}

pub fn image_local_path(uri: &str) -> Option<std::path::PathBuf> {
    let trimmed = uri.trim();
    if trimmed.is_empty()
        || trimmed.starts_with("data:")
        || trimmed.starts_with("http://")
        || trimmed.starts_with("https://")
    {
        return None;
    }
    let stripped = if let Some(rest) = trimmed.strip_prefix("file:///") {
        if rest.as_bytes().get(1) == Some(&b':') {
            rest.to_string()
        } else {
            format!("/{rest}")
        }
    } else if let Some(rest) = trimmed.strip_prefix("file://") {
        rest.to_string()
    } else {
        trimmed.to_string()
    };
    if !is_image_path_or_uri(&stripped) {
        return None;
    }
    let p = std::path::PathBuf::from(stripped);
    if p.is_file() {
        Some(p)
    } else {
        None
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ChatAttachment {
    pub name: SharedString,
    pub uri: SharedString,
}

impl ChatAttachment {
    pub fn is_image(&self) -> bool {
        is_image_path_or_uri(self.uri.as_ref()) || is_image_path_or_uri(self.name.as_ref())
    }

    pub fn local_image_path(&self) -> Option<std::path::PathBuf> {
        image_local_path(self.uri.as_ref())
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ChatMessageView {
    pub id: String,
    pub role: ChatRole,
    pub content: SharedString,
    pub reasoning: Option<SharedString>,
    pub steps: Vec<ExecutionStep>,
    pub files: Vec<ChatAttachment>,
    pub time_label: Option<SharedString>,
    pub duration_ms: Option<u64>,
}

fn format_step_value(val: &Value) -> Option<String> {
    if val.is_null() {
        return None;
    }
    if let Some(s) = val.as_str() {
        let t = s.trim();
        if t.is_empty() {
            return None;
        }
        return Some(t.chars().take(1200).collect());
    }
    serde_json::to_string_pretty(val)
        .ok()
        .map(|s| s.chars().take(1200).collect())
}

fn extract_terminal_command(s: &Value) -> Option<String> {
    let inp = s.get("input").or_else(|| s.get("args"))?;
    if let Some(text) = inp.as_str() {
        let t = text.trim();
        return if t.is_empty() { None } else { Some(t.to_string()) };
    }
    if let Some(obj) = inp.as_object() {
        for key in ["CommandLine", "commandLine", "command", "cmd", "script"] {
            if let Some(text) = obj.get(key).and_then(|v| v.as_str()) {
                let t = text.trim();
                if !t.is_empty() {
                    return Some(t.to_string());
                }
            }
        }
    }
    None
}

fn extract_terminal_output(s: &Value) -> Option<String> {
    let out = s.get("output").or_else(|| s.get("result"))?;
    if let Some(obj) = out.as_object() {
        let mut chunks = Vec::new();
        if let Some(stdout) = obj.get("stdout").and_then(format_step_value) {
            chunks.push(stdout);
        }
        if let Some(stderr) = obj.get("stderr").and_then(format_step_value) {
            chunks.push(stderr);
        }
        if !chunks.is_empty() {
            return Some(chunks.join("\n"));
        }
    }
    format_step_value(out)
}

fn extract_step_detail(s: &Value) -> Option<String> {
    let mut parts = Vec::new();
    if let Some(d) = s.get("detail").or_else(|| s.get("summary")).and_then(format_step_value) {
        parts.push(d);
    }
    if let Some(inp) = s.get("input").or_else(|| s.get("args")).and_then(format_step_value) {
        parts.push(format!("Input:\n{}", inp));
    }
    if let Some(out) = s.get("output").or_else(|| s.get("result")).and_then(format_step_value) {
        parts.push(format!("Output:\n{}", out));
    }
    if parts.is_empty() {
        None
    } else {
        Some(parts.join("\n\n"))
    }
}

pub fn format_duration_label(ms: u64) -> String {
    if ms < 1000 {
        return format!("{:.1}s", (ms as f64 / 1000.0).max(0.1));
    }
    let total_secs = ms / 1000;
    if total_secs < 60 {
        let tenths = (ms % 1000) / 100;
        if tenths == 0 {
            format!("{}s", total_secs)
        } else {
            format!("{}.{}s", total_secs, tenths)
        }
    } else {
        format!("{}m {}s", total_secs / 60, total_secs % 60)
    }
}

pub fn builtin_slash_commands(show_thinking: bool, calc_enabled: bool) -> Vec<SlashSuggestion> {
    vec![
        SlashSuggestion {
            name: "thinking".to_string(),
            description: if show_thinking {
                rust_i18n::t!("chat.collapse_thinking").to_string().into()
            } else {
                rust_i18n::t!("chat.expand_thinking").to_string().into()
            },
        },
        SlashSuggestion {
            name: "calc".to_string(),
            description: if calc_enabled {
                rust_i18n::t!("chat.slash.calc_disable").to_string().into()
            } else {
                rust_i18n::t!("chat.slash.calc_enable").to_string().into()
            },
        },
        SlashSuggestion {
            name: "compact".to_string(),
            description: rust_i18n::t!("chat.slash.compact").to_string().into(),
        },
        SlashSuggestion {
            name: "grill-me".to_string(),
            description: rust_i18n::t!("chat.slash.grill_me").to_string().into(),
        },
        SlashSuggestion {
            name: "new".to_string(),
            description: rust_i18n::t!("chat.slash.new").to_string().into(),
        },
        SlashSuggestion {
            name: "search-section".to_string(),
            description: rust_i18n::t!("chat.slash.search_section").to_string().into(),
        },
        SlashSuggestion {
            name: "clear".to_string(),
            description: rust_i18n::t!("chat.slash.clear").to_string().into(),
        },
    ]
}

pub fn merge_slash_commands(
    show_thinking: bool,
    calc_enabled: bool,
    engine_cmds: Vec<SlashSuggestion>,
) -> Vec<SlashSuggestion> {
    let mut out = builtin_slash_commands(show_thinking, calc_enabled);
    for cmd in engine_cmds {
        if !out
            .iter()
            .any(|existing| existing.name.eq_ignore_ascii_case(&cmd.name))
        {
            out.push(cmd);
        }
    }
    out
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct QuestionOptionView {
    pub label: SharedString,
    pub description: SharedString,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PendingQuestionItem {
    pub id: String,
    pub header: SharedString,
    pub question: SharedString,
    pub options: Vec<QuestionOptionView>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PendingPermissionItem {
    pub id: String,
    pub permission: SharedString,
    pub patterns: SharedString,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ModelChoice {
    pub provider_id: String,
    pub id: String,
    pub label: SharedString,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SlashSuggestion {
    pub name: String,
    pub description: SharedString,
}

pub fn format_provider_error_display(raw: &str) -> String {
    let stripped = raw
        .trim()
        .strip_prefix("Error from AI provider:")
        .map(str::trim)
        .unwrap_or_else(|| raw.trim());
    let mut current = stripped.to_string();
    for _ in 0..3 {
        if let Ok(val) = serde_json::from_str::<Value>(&current) {
            if let Some(msg) = val
                .pointer("/error/message")
                .or_else(|| val.get("detail"))
                .or_else(|| val.get("message"))
                .and_then(|v| v.as_str())
                .map(str::trim)
                .filter(|s| !s.is_empty())
            {
                current = msg.to_string();
                continue;
            }
        }
        if let Some((prefix, json_part)) = current.split_once(": {") {
            let candidate = format!("{{{}", json_part);
            if let Ok(val) = serde_json::from_str::<Value>(&candidate) {
                if let Some(inner) = val
                    .pointer("/error/message")
                    .or_else(|| val.get("detail"))
                    .or_else(|| val.get("message"))
                    .and_then(|v| v.as_str())
                    .map(str::trim)
                    .filter(|s| !s.is_empty())
                {
                    return format!("{}: {}", prefix.trim(), inner);
                }
            }
        }
        break;
    }
    current
}

pub fn parse_ui_messages(raw: &[Value]) -> Vec<ChatMessageView> {
    raw.iter()
        .enumerate()
        .map(|(ix, m)| {
            let id = m
                .get("id")
                .and_then(|v| v.as_str())
                .map(|s| s.to_string())
                .unwrap_or_else(|| format!("msg-{}", ix));
            let role = if m.get("role").and_then(|v| v.as_str()) == Some("user") {
                ChatRole::User
            } else {
                ChatRole::Assistant
            };
            let content = m
                .get("content")
                .and_then(|v| v.as_str())
                .map(|s| s.trim().to_string())
                .filter(|s| !s.is_empty())
                .or_else(|| {
                    m.get("text")
                        .and_then(|v| v.as_str())
                        .map(|s| s.trim().to_string())
                        .filter(|s| !s.is_empty())
                })
                .or_else(|| {
                    m.pointer("/error/message")
                        .or_else(|| m.get("error").and_then(|e| e.as_str().map(|_| e)))
                        .and_then(|v| v.as_str())
                        .map(|s| s.trim())
                        .filter(|s| !s.is_empty())
                        .map(|s| {
                            if s.starts_with("Error from AI provider:") {
                                s.to_string()
                            } else {
                                format!("Error from AI provider: {}", s)
                            }
                        })
                })
                .unwrap_or_default();
            let reasoning = m
                .get("reasoning")
                .and_then(|v| v.as_str())
                .map(|s| s.trim().to_string())
                .filter(|s| !s.is_empty())
                .map(SharedString::from);
            let steps = m
                .get("executionSteps")
                .and_then(|v| v.as_array())
                .map(|arr| {
                    arr.iter()
                        .filter_map(|s| {
                            let label = s
                                .get("label")
                                .or_else(|| s.get("title"))
                                .or_else(|| s.get("name"))
                                .and_then(|v| v.as_str())?
                                .to_string();
                            let status = s
                                .get("status")
                                .and_then(|v| v.as_str())
                                .unwrap_or("done")
                                .to_string();
                            let detail = extract_step_detail(s);
                            let tool_name = s
                                .get("toolName")
                                .or_else(|| s.get("tool"))
                                .and_then(|v| v.as_str())
                                .map(|v| v.trim().to_string())
                                .filter(|v| !v.is_empty())
                                .map(Into::into);
                            let command = extract_terminal_command(s).map(Into::into);
                            let output = extract_terminal_output(s).map(Into::into);
                            Some(ExecutionStep {
                                label: label.into(),
                                status: status.into(),
                                detail: detail.map(Into::into),
                                tool_name,
                                command,
                                output,
                            })
                        })
                        .collect()
                })
                .unwrap_or_default();
            let files = m
                .get("files")
                .and_then(|v| v.as_array())
                .map(|arr| {
                    arr.iter()
                        .filter_map(|f| {
                            let uri = f
                                .get("uri")
                                .or_else(|| f.get("url"))
                                .and_then(|v| v.as_str())
                                .unwrap_or("")
                                .to_string();
                            let name = f
                                .get("name")
                                .and_then(|v| v.as_str())
                                .filter(|s| !s.trim().is_empty())
                                .map(|s| s.to_string())
                                .or_else(|| {
                                    if uri.is_empty() || uri.starts_with("data:") {
                                        None
                                    } else {
                                        std::path::Path::new(&uri)
                                            .file_name()
                                            .and_then(|n| n.to_str())
                                            .map(|s| s.to_string())
                                    }
                                })
                                .unwrap_or_else(|| "attachment".to_string());
                            if uri.is_empty() && name == "attachment" {
                                return None;
                            }
                            Some(ChatAttachment {
                                name: name.into(),
                                uri: uri.into(),
                            })
                        })
                        .collect()
                })
                .unwrap_or_default();
            let time_label = m
                .get("timeLabel")
                .and_then(|v| v.as_str())
                .map(|s| s.trim().to_string())
                .filter(|s| !s.is_empty())
                .map(SharedString::from);
            let duration_ms = m
                .get("thoughtMs")
                .and_then(|v| v.as_u64())
                .or_else(|| m.get("thoughtSec").and_then(|v| v.as_u64()).map(|s| s * 1000))
                .or_else(|| {
                    let start = m
                        .pointer("/time/created")
                        .or_else(|| m.get("createdAt"))
                        .and_then(|v| v.as_u64());
                    let end = m
                        .pointer("/time/completed")
                        .or_else(|| m.pointer("/time/end"))
                        .and_then(|v| v.as_u64());
                    match (start, end) {
                        (Some(s), Some(e)) if e > s => Some(e - s),
                        _ => None,
                    }
                });
            ChatMessageView {
                id,
                role,
                content: content.into(),
                reasoning,
                steps,
                files,
                time_label,
                duration_ms,
            }
        })
        .collect()
}

pub fn parse_pending_questions(raw: &[Value]) -> Vec<PendingQuestionItem> {
    raw.iter()
        .filter_map(|item| {
            let id = item.get("id")?.as_str()?.to_string();
            let first = item.get("questions")?.as_array()?.first()?;
            let header = first
                .get("header")
                .and_then(|v| v.as_str())
                .unwrap_or("Clarification Needed")
                .to_string();
            let question = first
                .get("question")
                .and_then(|v| v.as_str())
                .unwrap_or("")
                .to_string();
            let options = first
                .get("options")
                .and_then(|v| v.as_array())
                .map(|arr| {
                    arr.iter()
                        .filter_map(|opt| {
                            let label = opt.get("label")?.as_str()?.to_string();
                            let description = opt
                                .get("description")
                                .and_then(|v| v.as_str())
                                .unwrap_or("")
                                .to_string();
                            Some(QuestionOptionView {
                                label: label.into(),
                                description: description.into(),
                            })
                        })
                        .collect()
                })
                .unwrap_or_default();
            Some(PendingQuestionItem {
                id,
                header: header.into(),
                question: question.into(),
                options,
            })
        })
        .collect()
}

pub fn parse_pending_permissions(reqs: &[PermissionRequest]) -> Vec<PendingPermissionItem> {
    reqs.iter()
        .map(|r| PendingPermissionItem {
            id: r.id.clone(),
            permission: r.permission.clone().into(),
            patterns: r.patterns.join(", ").into(),
        })
        .collect()
}

pub fn detect_at_mention_query(text: &str) -> Option<String> {
    let token = text.split_whitespace().last()?;
    let query = token.strip_prefix('@')?;
    if query.contains('/') || query.contains('\\') {
        return None;
    }
    Some(query.to_lowercase())
}

pub fn detect_slash_query(text: &str) -> Option<String> {
    let trimmed = text.trim_start();
    let rest = trimmed.strip_prefix('/')?;
    if rest.contains(char::is_whitespace) {
        return None;
    }
    Some(rest.to_lowercase())
}

fn is_cli_provider_key(pid: &str, entry: &Value) -> bool {
    let id = pid.trim().to_ascii_lowercase();
    if matches!(
        id.as_str(),
        "local-cli"
            | "claude-cli"
            | "claude-code"
            | "claude"
            | "opencode"
            | "opencode-zen"
            | "codex"
            | "codex-cli"
            | "9router"
            | "gemini-cli"
            | "antigravity"
            | "antigravity-local"
            | "kiro"
            | "kiro-cli"
    ) || id.ends_with("-cli")
        || id.contains("local-cli")
    {
        return true;
    }
    let url = entry
        .pointer("/options/baseURL")
        .or_else(|| entry.pointer("/api/url"))
        .or_else(|| entry.get("api").filter(|v| v.is_string()))
        .and_then(|v| v.as_str())
        .unwrap_or("")
        .to_ascii_lowercase();
    url.contains(":20188") || url.contains(":20189")
}

fn normalize_cli_target(raw: &str) -> &str {
    match raw.trim() {
        "claude-cli" | "claude-code" | "claude" => "claude",
        "opencode-zen" | "opencode" => "opencode",
        "antigravity-local" | "antigravity" | "gemini-cli" => "antigravity",
        "codex-cli" | "codex" => "codex",
        "kiro-cli" | "kiro" => "kiro",
        "9router" => "9router",
        other => other,
    }
}

fn model_belongs_to_cli_target(mid: &str, target: &str) -> bool {
    match target {
        "kiro" => mid.starts_with("kiro/"),
        "opencode" => mid.starts_with("opencode/"),
        "antigravity" => {
            mid.starts_with("gemini-")
                || mid.ends_with("-agy")
                || mid == "claude-opus-4-6-thinking"
                || mid.starts_with("gpt-oss-")
        }
        "claude" => {
            mid.starts_with("claude-")
                && !mid.ends_with("-agy")
                && mid != "claude-opus-4-6-thinking"
        }
        "codex" => mid.starts_with("gpt-5"),
        _ => true,
    }
}

fn infer_cli_target_from_model_id(mid: &str) -> Option<&'static str> {
    if mid.starts_with("kiro/") {
        Some("kiro")
    } else if mid.starts_with("opencode/") {
        Some("opencode")
    } else if mid.starts_with("gemini-")
        || mid.ends_with("-agy")
        || mid == "claude-opus-4-6-thinking"
        || mid.starts_with("gpt-oss-")
    {
        Some("antigravity")
    } else if mid.starts_with("claude-") {
        Some("claude")
    } else if mid.starts_with("gpt-5") {
        Some("codex")
    } else {
        None
    }
}

fn detect_active_cli_target_from_cfg(cfg: &Value, default_ref: &Value) -> Option<String> {
    if cfg
        .pointer("/provider/local-cli/active")
        .and_then(|v| v.as_bool())
        == Some(false)
        || cfg
            .pointer("/provider/local-cli/disabled")
            .and_then(|v| v.as_bool())
            == Some(true)
    {
        return None;
    }
    if let Some(raw) = cfg.get("activeCli").and_then(|v| v.as_str()) {
        let norm = normalize_cli_target(raw);
        if !norm.is_empty() {
            return Some(norm.to_string());
        }
    }
    let def_pid = default_ref
        .get("providerID")
        .and_then(|v| v.as_str())
        .unwrap_or("");
    let def_mid = default_ref.get("id").and_then(|v| v.as_str()).unwrap_or("");
    let norm_def_pid = normalize_cli_target(def_pid);
    if matches!(
        norm_def_pid,
        "codex" | "claude" | "kiro" | "antigravity" | "opencode" | "9router"
    ) {
        return Some(norm_def_pid.to_string());
    }
    if let Some(target) = infer_cli_target_from_model_id(def_mid) {
        return Some(target.to_string());
    }
    if let Some(model_str) = cfg.get("model").and_then(|v| v.as_str()) {
        let (pid, mid) = model_str.split_once('/').unwrap_or(("", model_str));
        let norm_pid = normalize_cli_target(pid);
        if matches!(
            norm_pid,
            "codex" | "claude" | "kiro" | "antigravity" | "opencode" | "9router"
        ) {
            return Some(norm_pid.to_string());
        }
        if let Some(target) = infer_cli_target_from_model_id(mid) {
            return Some(target.to_string());
        }
    }
    None
}

pub fn load_model_choices_from_settings(cfg: &Value, default_ref: &Value) -> Vec<ModelChoice> {
    let mut choices = Vec::new();
    if let Some(providers) = cfg.get("provider").and_then(|v| v.as_object()) {
        if let Some(local_cli) = providers.get("local-cli") {
            let local_disabled = local_cli
                .get("active")
                .and_then(|v| v.as_bool())
                == Some(false)
                || local_cli
                    .get("disabled")
                    .and_then(|v| v.as_bool())
                    == Some(true);
            if !local_disabled {
                if let Some(target) = detect_active_cli_target_from_cfg(cfg, default_ref) {
                    if let Some(models) = local_cli.get("models").and_then(|v| v.as_object()) {
                        let before = choices.len();
                        for (mid, mval) in models {
                            if !model_belongs_to_cli_target(mid, &target) {
                                continue;
                            }
                            let name = mval
                                .get("name")
                                .and_then(|v| v.as_str())
                                .filter(|s| !s.trim().is_empty())
                                .unwrap_or(mid);
                            choices.push(ModelChoice {
                                provider_id: "local-cli".to_string(),
                                id: mid.clone(),
                                label: format!("local-cli/{}", name).into(),
                            });
                        }
                        if choices.len() == before {
                            let def_mid =
                                default_ref.get("id").and_then(|v| v.as_str()).unwrap_or("");
                            if !def_mid.is_empty() && models.contains_key(def_mid) {
                                let name = models[def_mid]
                                    .get("name")
                                    .and_then(|v| v.as_str())
                                    .filter(|s| !s.trim().is_empty())
                                    .unwrap_or(def_mid);
                                choices.push(ModelChoice {
                                    provider_id: "local-cli".to_string(),
                                    id: def_mid.to_string(),
                                    label: format!("local-cli/{}", name).into(),
                                });
                            }
                        }
                    }
                }
            }
        }

        for (pid, entry) in providers {
            if is_cli_provider_key(pid, entry) {
                continue;
            }
            if entry.get("active").and_then(|v| v.as_bool()) == Some(false)
                || entry.get("disabled").and_then(|v| v.as_bool()) == Some(true)
            {
                continue;
            }
            if let Some(models) = entry.get("models").and_then(|v| v.as_object()) {
                for (mid, mval) in models {
                    let name = mval
                        .get("name")
                        .and_then(|v| v.as_str())
                        .filter(|s| !s.trim().is_empty())
                        .unwrap_or(mid);
                    choices.push(ModelChoice {
                        provider_id: pid.clone(),
                        id: mid.clone(),
                        label: format!("{}/{}", pid, name).into(),
                    });
                }
            }
        }
    }
    if choices.is_empty() {
        let pid = default_ref
            .get("providerID")
            .and_then(|v| v.as_str())
            .unwrap_or("antigravity")
            .to_string();
        let mid = default_ref
            .get("id")
            .and_then(|v| v.as_str())
            .unwrap_or("gemini-3.8-flash-low")
            .to_string();
        choices.push(ModelChoice {
            label: format!("{}/{}", pid, mid).into(),
            provider_id: pid,
            id: mid,
        });
    }
    choices
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn parse_ui_messages_extracts_error_fallback_when_content_missing() {
        let raw = vec![json!({
            "id": "m1",
            "role": "assistant",
            "content": "",
            "error": { "message": "{\"error\":{\"message\":\"Codex CLI credentials not found.\"}}" }
        })];
        let parsed = parse_ui_messages(&raw);
        assert_eq!(parsed.len(), 1);
        assert!(parsed[0].content.starts_with("Error from AI provider:"));
        assert!(parsed[0].content.contains("Codex CLI credentials not found."));
    }

    #[test]
    fn load_model_choices_only_includes_active_cli_and_active_api_providers() {
        let cfg = json!({
            "activeCli": "codex",
            "model": "local-cli/gpt-5.6-terra",
            "provider": {
                "local-cli": {
                    "active": true,
                    "models": {
                        "gpt-5.6-terra": { "name": "GPT-5.6 Terra" },
                        "gpt-5.4": { "name": "GPT-5.4" },
                        "kiro/auto": { "name": "Auto (Kiro)" },
                        "gemini-3.8-pro-high": { "name": "Gemini 3.8 Pro" }
                    }
                },
                "codex-cli": {
                    "active": true,
                    "models": { "gpt-5.6-terra": { "name": "Dup Codex" } }
                },
                "kiro": {
                    "active": false,
                    "models": { "kiro/auto": { "name": "Disabled Kiro" } }
                },
                "kiro-cli": {
                    "active": true,
                    "models": { "kiro/auto": { "name": "Dup Kiro" } }
                },
                "openrouter": {
                    "active": true,
                    "options": { "baseURL": "https://openrouter.ai/api/v1" },
                    "models": { "deepseek/r1": { "name": "DeepSeek R1" } }
                },
                "groq": {
                    "active": false,
                    "options": { "baseURL": "https://api.groq.com/openai/v1" },
                    "models": { "llama-3.3-70b": { "name": "Llama 3.3 70B" } }
                }
            }
        });
        let default_ref = json!({ "providerID": "local-cli", "id": "gpt-5.6-terra" });
        let choices = load_model_choices_from_settings(&cfg, &default_ref);
        let ids: Vec<(String, String)> = choices
            .iter()
            .map(|c| (c.provider_id.clone(), c.id.clone()))
            .collect();
        assert_eq!(ids.len(), 3);
        assert!(ids.contains(&("local-cli".to_string(), "gpt-5.6-terra".to_string())));
        assert!(ids.contains(&("local-cli".to_string(), "gpt-5.4".to_string())));
        assert!(ids.contains(&("openrouter".to_string(), "deepseek/r1".to_string())));
        assert!(!ids.iter().any(|(p, _)| p == "kiro" || p == "kiro-cli" || p == "codex-cli" || p == "groq"));
        assert!(!ids.iter().any(|(_, m)| m == "kiro/auto" || m == "gemini-3.8-pro-high"));
    }

    #[test]
    fn format_provider_error_display_unwraps_nested_json() {
        let raw = r#"Error from AI provider: {"error":{"message":"Codex error (400 Bad Request): {\"detail\":\"The 'gpt-5.2-codex' model is not supported.\"}"}}"#;
        let out = format_provider_error_display(raw);
        assert_eq!(
            out,
            "Codex error (400 Bad Request): The 'gpt-5.2-codex' model is not supported."
        );
    }

    #[test]
    fn format_duration_and_merge_builtin_slash_commands() {
        assert_eq!(format_duration_label(450), "0.5s");
        assert_eq!(format_duration_label(3000), "3s");
        assert_eq!(format_duration_label(2865), "2.8s");
        assert_eq!(format_duration_label(65000), "1m 5s");

        let merged = merge_slash_commands(
            true,
            true,
            vec![
                SlashSuggestion {
                    name: "compact".to_string(),
                    description: "dup".into(),
                },
                SlashSuggestion {
                    name: "review".to_string(),
                    description: "Review changes".into(),
                },
            ],
        );
        let names: Vec<&str> = merged.iter().map(|c| c.name.as_str()).collect();
        assert_eq!(
            names,
            vec!["thinking", "calc", "compact", "grill-me", "new", "search-section", "clear", "review"]
        );
        assert_eq!(merged[0].description.as_ref(), "Collapse thinking");
        assert_eq!(merged[1].description.as_ref(), "Disable instant arithmetic calculation");
        let disabled = builtin_slash_commands(true, false);
        assert_eq!(disabled[1].description.as_ref(), "Enable instant arithmetic calculation");
    }

    #[test]
    fn try_eval_arithmetic_basic_ops() {
        assert_eq!(try_eval_arithmetic("1+1"), Some("2".to_string()));
        assert_eq!(try_eval_arithmetic("150+20"), Some("170".to_string()));
        assert_eq!(try_eval_arithmetic("150+20="), Some("170".to_string()));
        assert_eq!(try_eval_arithmetic("5 - 3"), Some("2".to_string()));
        assert_eq!(try_eval_arithmetic("4*7"), Some("28".to_string()));
        assert_eq!(try_eval_arithmetic("10 / 2"), Some("5".to_string()));
        assert_eq!(try_eval_arithmetic("2 / 1"), Some("2".to_string()));
        assert_eq!(try_eval_arithmetic("7.5 + 2.5"), Some("10".to_string()));
        assert_eq!(try_eval_arithmetic("0.1 + 0.2"), Some("0.3".to_string()));
        assert_eq!(try_eval_arithmetic("1+2+3"), Some("6".to_string()));
        assert_eq!(try_eval_arithmetic("2 + 3 * 4"), Some("14".to_string()));
        assert_eq!(try_eval_arithmetic("(2 + 3) * 4"), Some("20".to_string()));
        assert_eq!(try_eval_arithmetic("-5 + 3"), Some("-2".to_string()));
        assert_eq!(try_eval_arithmetic("10/0"), None);
        assert_eq!(try_eval_arithmetic("42"), None);
        assert_eq!(try_eval_arithmetic("hello"), None);
        assert_eq!(try_eval_arithmetic("1 + foo"), None);
    }

    #[test]
    fn find_and_apply_inline_arithmetic_with_surrounding_text() {
        assert_eq!(
            apply_inline_arithmetic("tolong hitung 100+50", false),
            Some(("tolong hitung 150".to_string(), 17))
        );
        assert_eq!(
            apply_inline_arithmetic("tolong hitung 100+50=", false),
            Some(("tolong hitung 150".to_string(), 17))
        );
        assert_eq!(
            apply_inline_arithmetic("harga 10+20 rupiah", false),
            Some(("harga 30 rupiah".to_string(), 8))
        );
        assert_eq!(
            apply_inline_arithmetic("harga 10+20 rupiah", true),
            None
        );
        assert_eq!(
            apply_inline_arithmetic("tolong hitung 100+50", true),
            Some(("tolong hitung 150".to_string(), 17))
        );
        assert_eq!(
            apply_inline_arithmetic("totalnya (2 + 3) * 4 pcs", false),
            Some(("totalnya 20 pcs".to_string(), 11))
        );
        assert_eq!(find_inline_arithmetic("tanggal 2026-12-23"), None);
        assert_eq!(find_inline_arithmetic("tgl 23/12/2026"), None);
        assert_eq!(find_inline_arithmetic("cek foo-1+2 bar"), None);
        assert_eq!(find_inline_arithmetic("@REKAP 10-2026.xlsx"), None);
        assert_eq!(find_inline_arithmetic("REKAP 12-2026.xlsx"), None);
        assert_eq!(find_inline_arithmetic("@Laporan 1+2.docx"), None);
        assert_eq!(find_inline_arithmetic("@REKAP 10-2026"), None);
        assert_eq!(
            apply_inline_arithmetic("hitung 10-2026=", false),
            Some(("hitung -2016".to_string(), 12))
        );
        assert_eq!(
            apply_inline_arithmetic("harga 10.5+20.5.", false),
            Some(("harga 31.".to_string(), 8))
        );
    }

    #[test]
    fn should_show_scroll_to_bottom_respects_threshold() {
        assert!(!should_show_scroll_to_bottom(0.0, 0.0));
        assert!(!should_show_scroll_to_bottom(-500.0, 500.0));
        assert!(!should_show_scroll_to_bottom(-400.0, 500.0));
        assert!(!should_show_scroll_to_bottom(-340.0, 500.0));
        assert!(should_show_scroll_to_bottom(-339.0, 500.0));
        assert!(should_show_scroll_to_bottom(0.0, 500.0));
    }
}
