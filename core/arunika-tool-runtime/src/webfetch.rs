use serde_json::{json, Value};
use std::time::Duration;

const MAX_RESPONSE_SIZE: usize = 5 * 1024 * 1024;
const DEFAULT_TIMEOUT_SECS: u64 = 30;
const MAX_TIMEOUT_SECS: u64 = 120;

pub fn webfetch_tool_definition() -> Value {
    json!({
        "type": "function",
        "function": {
            "name": "webfetch",
            "description": include_str!("prompt/webfetch.txt"),
            "parameters": {
                "type": "object",
                "properties": {
                    "url": {
                        "type": "string",
                        "description": "The URL to fetch content from"
                    },
                    "format": {
                        "type": "string",
                        "enum": ["text", "markdown", "html"],
                        "description": "The format to return the content in (text, markdown, or html). Defaults to markdown."
                    },
                    "timeout": {
                        "type": "number",
                        "description": "Optional timeout in seconds (max 120)"
                    }
                },
                "required": ["url"]
            }
        }
    })
}

fn strip_tag_blocks(html: &str, tag: &str) -> String {
    let open_pat = format!("(?is)<{}\\b[^>]*>.*?</{}>", tag, tag);
    if let Ok(re) = regex::Regex::new(&open_pat) {
        re.replace_all(html, "").to_string()
    } else {
        html.to_string()
    }
}

fn decode_basic_entities(text: &str) -> String {
    text.replace("&nbsp;", " ")
        .replace("&amp;", "&")
        .replace("&lt;", "<")
        .replace("&gt;", ">")
        .replace("&quot;", "\"")
        .replace("&#39;", "'")
}

fn extract_text_from_html(html: &str) -> String {
    let mut cleaned = html.to_string();
    for tag in ["script", "style", "noscript", "iframe", "object", "embed"] {
        cleaned = strip_tag_blocks(&cleaned, tag);
    }
    let tag_re = regex::Regex::new(r"(?is)<[^>]+>").expect("valid tag regex");
    let no_tags = tag_re.replace_all(&cleaned, " ");
    let decoded = decode_basic_entities(&no_tags);
    let ws_re = regex::Regex::new(r"[ \t\r\n]+").expect("valid ws regex");
    ws_re.replace_all(&decoded, " ").trim().to_string()
}

fn convert_html_to_markdown(html: &str) -> String {
    let mut s = html.to_string();
    for tag in ["script", "style", "meta", "link", "noscript"] {
        s = strip_tag_blocks(&s, tag);
    }
    for level in 1..=6 {
        let hashes = "#".repeat(level);
        let pat = format!("(?is)<h{}\\b[^>]*>(.*?)</h{}>", level, level);
        if let Ok(re) = regex::Regex::new(&pat) {
            s = re
                .replace_all(&s, |caps: &regex::Captures| {
                    format!("\n\n{} {}\n\n", hashes, caps[1].trim())
                })
                .to_string();
        }
    }
    if let Ok(re) = regex::Regex::new(r#"(?is)<a\b[^>]*href=["']([^"']+)["'][^>]*>(.*?)</a>"#) {
        s = re.replace_all(&s, "[$2]($1)").to_string();
    }
    if let Ok(re) = regex::Regex::new(r"(?is)<li\b[^>]*>(.*?)</li>") {
        s = re.replace_all(&s, "\n- $1").to_string();
    }
    if let Ok(re) = regex::Regex::new(r"(?is)<br\s*/?>") {
        s = re.replace_all(&s, "\n").to_string();
    }
    if let Ok(re) = regex::Regex::new(r"(?is)</?(p|div|section|article|tr)\b[^>]*>") {
        s = re.replace_all(&s, "\n").to_string();
    }
    if let Ok(re) = regex::Regex::new(r"(?is)<hr\s*/?>") {
        s = re.replace_all(&s, "\n---\n").to_string();
    }
    let tag_re = regex::Regex::new(r"(?is)<[^>]+>").expect("valid tag regex");
    let stripped = tag_re.replace_all(&s, "");
    let decoded = decode_basic_entities(&stripped);
    let nl_re = regex::Regex::new(r"\n{3,}").expect("valid nl regex");
    nl_re.replace_all(&decoded, "\n\n").trim().to_string()
}

pub async fn execute_webfetch(arguments: &Value) -> Value {
    let raw_url = arguments
        .get("url")
        .and_then(|v| v.as_str())
        .unwrap_or("")
        .trim();
    if !raw_url.starts_with("http://") && !raw_url.starts_with("https://") {
        return json!({ "error": "URL must start with http:// or https://" });
    }

    let format = arguments
        .get("format")
        .and_then(|v| v.as_str())
        .unwrap_or("markdown");
    if !matches!(format, "text" | "markdown" | "html") {
        return json!({ "error": format!("Unsupported format '{}'; expected text, markdown, or html", format) });
    }

    let timeout_secs = arguments
        .get("timeout")
        .and_then(|v| v.as_u64())
        .unwrap_or(DEFAULT_TIMEOUT_SECS)
        .clamp(1, MAX_TIMEOUT_SECS);

    let accept_header = match format {
        "markdown" => "text/markdown;q=1.0, text/x-markdown;q=0.9, text/plain;q=0.8, text/html;q=0.7, */*;q=0.1",
        "text" => "text/plain;q=1.0, text/html;q=0.9, */*;q=0.1",
        _ => "text/html;q=1.0, application/xhtml+xml;q=0.9, text/plain;q=0.8, */*;q=0.1",
    };

    let client = match reqwest::Client::builder()
        .timeout(Duration::from_secs(timeout_secs))
        .user_agent("Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/143.0.0.0 Safari/537.36")
        .build()
    {
        Ok(c) => c,
        Err(e) => return json!({ "error": format!("HTTP client error: {}", e) }),
    };

    let resp = match client
        .get(raw_url)
        .header("Accept", accept_header)
        .header("Accept-Language", "en-US,en;q=0.9")
        .send()
        .await
    {
        Ok(r) => r,
        Err(e) => return json!({ "error": format!("Request failed: {}", e) }),
    };

    let status = resp.status();
    if !status.is_success() {
        return json!({ "error": format!("Request failed with status code: {}", status.as_u16()) });
    }

    if let Some(len) = resp.content_length() {
        if len as usize > MAX_RESPONSE_SIZE {
            return json!({ "error": "Response too large (exceeds 5MB limit)" });
        }
    }

    let content_type = resp
        .headers()
        .get(reqwest::header::CONTENT_TYPE)
        .and_then(|v| v.to_str().ok())
        .unwrap_or("")
        .to_string();

    let bytes = match resp.bytes().await {
        Ok(b) => b,
        Err(e) => return json!({ "error": format!("Failed to read response body: {}", e) }),
    };
    if bytes.len() > MAX_RESPONSE_SIZE {
        return json!({ "error": "Response too large (exceeds 5MB limit)" });
    }

    let raw_text = String::from_utf8_lossy(&bytes).to_string();
    let is_html = content_type.contains("text/html") || raw_text.trim_start().starts_with('<');
    let output = match format {
        "markdown" if is_html => convert_html_to_markdown(&raw_text),
        "text" if is_html => extract_text_from_html(&raw_text),
        _ => raw_text,
    };

    json!({
        "title": format!("{} ({})", raw_url, content_type),
        "contentType": content_type,
        "format": format,
        "output": output
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_html_conversion_to_markdown_and_text() {
        let html = "<html><head><style>body{}</style></head><body><h1>Title</h1><p>Hello <a href=\"https://example.com\">world</a></p><script>alert(1)</script></body></html>";
        let md = convert_html_to_markdown(html);
        assert!(md.contains("# Title"));
        assert!(md.contains("[world](https://example.com)"));
        assert!(!md.contains("alert(1)"));

        let txt = extract_text_from_html(html);
        assert!(txt.contains("Title"));
        assert!(txt.contains("Hello world"));
        assert!(!txt.contains("alert(1)"));
    }
}
