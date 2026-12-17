use crate::session::compaction::is_context_overflow_error;

pub const RETRY_INITIAL_DELAY_MS: u64 = 2_000;
pub const RETRY_BACKOFF_FACTOR: u32 = 2;
pub const RETRY_JITTER_FACTOR: f64 = 0.25;
pub const RETRY_MAX_DELAY_NO_HEADERS_MS: u64 = 30_000;
pub const RETRY_MAX_DELAY_MS: u64 = i32::MAX as u64;
pub const RETRY_MAX_RETRIES: usize = 5;

const RETRYABLE_SUBSTRINGS: &[&str] = &[
    "429",
    "500",
    "502",
    "503",
    "504",
    "524",
    "rate increased too quickly",
    "rate limit",
    "rate-limit",
    "rate_limit",
    "too many requests",
    "too_many_requests",
    "overloaded",
    "service unavailable",
    "service_unavailable",
    "service-unavailable",
    "internal error",
    "internal_error",
    "internal server error",
    "server error",
    "server_error",
    "server-error",
    "provider returned error",
    "provider_returned_error",
    "provider-returned-error",
    "terminated",
    "fetch failed",
    "failed to fetch",
    "network error",
    "network_error",
    "network-error",
    "upstream connect",
    "connection error",
    "connection refused",
    "connection lost",
    "socket connection was closed",
    "socket hang up",
    "reset before headers",
    "getaddrinfo",
    "enotfound",
    "eai_again",
    "econnrefused",
    "econnreset",
    "etimedout",
    "broken pipe",
    "unexpected eof",
    "request timeout",
    "request timed out",
    "response timeout",
    "response timed out",
    "connection timeout",
    "connection timed out",
    "network timeout",
    "network timed out",
    "stream timeout",
    "stream timed out",
    "read timeout",
    "read timed out",
    "try your request again",
    "retry your request",
    "resource exhausted",
    "resource_exhausted",
    "try again later",
    "try again in",
    "currently at capacity",
    "temporarily at capacity",
];

pub fn matches_retryable_message(value: &str) -> bool {
    let trimmed = value.trim();
    if trimmed.is_empty() {
        return false;
    }
    let lower = trimmed.to_lowercase();
    if lower == "timeout" {
        return true;
    }
    RETRYABLE_SUBSTRINGS.iter().any(|s| lower.contains(s))
}

pub fn is_retryable_error(status: Option<u16>, message: &str, body: &str) -> Option<String> {
    if is_context_overflow_error(message) || is_context_overflow_error(body) {
        return None;
    }

    if let Some(code) = status {
        if code == 413 {
            return None;
        }
        let is_transient_status = code >= 500 || code == 429 || code == 408;
        if !is_transient_status && !matches_retryable_message(message) && !matches_retryable_message(body) {
            return None;
        }
    } else if !matches_retryable_message(message) && !matches_retryable_message(body) {
        return None;
    }

    let combined = if !message.trim().is_empty() {
        message.trim()
    } else {
        body.trim()
    };
    let lower = combined.to_lowercase();
    if lower.contains("too_many_requests") || lower.contains("too many requests") || status == Some(429) {
        return Some("Too Many Requests".to_string());
    }
    if lower.contains("overloaded") || lower.contains("exhausted") || lower.contains("unavailable") {
        return Some("Provider is overloaded".to_string());
    }
    if combined.is_empty() {
        if let Some(code) = status {
            return Some(format!("HTTP {}", code));
        }
        return Some("Transient network error".to_string());
    }
    let snippet: String = combined.chars().take(240).collect();
    Some(snippet)
}

fn cap_delay(ms: u64) -> u64 {
    ms.min(RETRY_MAX_DELAY_MS)
}

fn exponential_backoff(attempt: usize, jitter: f64) -> u64 {
    let exp = attempt.saturating_sub(1).min(20) as i32;
    let base = (RETRY_INITIAL_DELAY_MS as f64) * (RETRY_BACKOFF_FACTOR as f64).powi(exp);
    let clamped_jitter = jitter.clamp(0.0, 1.0);
    (base + base * RETRY_JITTER_FACTOR * clamped_jitter).ceil() as u64
}

pub fn retry_delay_ms(
    attempt: usize,
    retry_after_ms: Option<&str>,
    retry_after: Option<&str>,
    jitter: f64,
) -> u64 {
    if let Some(raw_ms) = retry_after_ms {
        if let Ok(parsed) = raw_ms.trim().parse::<f64>() {
            if parsed.is_finite() && parsed >= 0.0 {
                return cap_delay(parsed.ceil() as u64);
            }
        }
    }

    if let Some(raw_sec) = retry_after {
        if let Ok(parsed_sec) = raw_sec.trim().parse::<f64>() {
            if parsed_sec.is_finite() && parsed_sec >= 0.0 {
                return cap_delay((parsed_sec * 1000.0).ceil() as u64);
            }
        }
        return cap_delay(exponential_backoff(attempt, jitter));
    }

    cap_delay(exponential_backoff(attempt, jitter).min(RETRY_MAX_DELAY_NO_HEADERS_MS))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_context_overflow_is_never_retried() {
        assert_eq!(
            is_retryable_error(Some(400), "maximum context length exceeded", ""),
            None
        );
        assert_eq!(
            is_retryable_error(Some(413), "Payload Too Large", ""),
            None
        );
    }

    #[test]
    fn test_retryable_status_and_patterns() {
        assert_eq!(
            is_retryable_error(Some(429), "rate limit reached", ""),
            Some("Too Many Requests".to_string())
        );
        assert_eq!(
            is_retryable_error(Some(503), "Service Unavailable", ""),
            Some("Provider is overloaded".to_string())
        );
        assert!(is_retryable_error(Some(502), "Bad Gateway", "").is_some());
        assert!(is_retryable_error(None, "connection reset by peer / econnreset", "").is_some());
        assert_eq!(
            is_retryable_error(Some(401), "Invalid API key", ""),
            None
        );
        assert_eq!(
            is_retryable_error(Some(400), "Invalid argument: model", ""),
            None
        );
    }

    #[test]
    fn test_retry_delay_respects_headers_and_caps() {
        assert_eq!(retry_delay_ms(1, Some("1500"), None, 0.0), 1500);
        assert_eq!(retry_delay_ms(1, None, Some("4"), 0.0), 4000);
        assert_eq!(retry_delay_ms(1, None, None, 0.0), 2000);
        assert_eq!(retry_delay_ms(2, None, None, 0.0), 4000);
        assert_eq!(retry_delay_ms(3, None, None, 1.0), 10000);
        assert_eq!(retry_delay_ms(6, None, None, 1.0), RETRY_MAX_DELAY_NO_HEADERS_MS);
    }
}
