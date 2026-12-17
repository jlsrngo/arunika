
#[derive(Debug, Clone)]
pub struct DoomLoopDetector {
    consecutive_call: Option<(String, String)>,
    consecutive_count: usize,
    threshold: usize,
}

impl Default for DoomLoopDetector {
    fn default() -> Self {
        Self::new(3)
    }
}

impl DoomLoopDetector {
    pub fn new(threshold: usize) -> Self {
        Self {
            consecutive_call: None,
            consecutive_count: 0,
            threshold: threshold.max(2),
        }
    }

    pub fn check_and_record(&mut self, tool_name: &str, args_canonical: &str) -> Option<String> {
        let key = (
            tool_name.trim().to_lowercase(),
            args_canonical.trim().to_string(),
        );

        if let Some(ref prev) = self.consecutive_call {
            if prev == &key {
                self.consecutive_count += 1;
            } else {
                self.consecutive_call = Some(key);
                self.consecutive_count = 1;
            }
        } else {
            self.consecutive_call = Some(key);
            self.consecutive_count = 1;
        }

        if self.consecutive_count >= self.threshold {
            Some(format!(
                "Repeated identical invocation of tool '{}' detected ({} consecutive times).",
                tool_name, self.consecutive_count
            ))
        } else {
            None
        }
    }

    pub fn reset(&mut self) {
        self.consecutive_call = None;
        self.consecutive_count = 0;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_allows_normal_calls_and_varying_args() {
        let mut detector = DoomLoopDetector::new(3);

        assert!(detector.check_and_record("read_file", r#"{"path":"a.txt"}"#).is_none());
        assert!(detector.check_and_record("read_file", r#"{"path":"b.txt"}"#).is_none());
        assert!(detector.check_and_record("read_file", r#"{"path":"c.txt"}"#).is_none());
    }

    #[test]
    fn test_blocks_consecutive_identical_calls_at_threshold() {
        let mut detector = DoomLoopDetector::new(3);

        assert!(detector.check_and_record("edit", r#"{"path":"doc.docx"}"#).is_none());
        assert!(detector.check_and_record("edit", r#"{"path":"doc.docx"}"#).is_none());

        let blocked = detector.check_and_record("edit", r#"{"path":"doc.docx"}"#);
        assert!(blocked.is_some());
        let msg = blocked.unwrap();
        assert!(msg.contains("Repeated identical invocation"));
        assert!(msg.contains("edit"));
    }

    #[test]
    fn test_allows_alternating_repeated_calls() {
        let mut detector = DoomLoopDetector::new(3);

        assert!(detector.check_and_record("tool_a", "{}").is_none());
        assert!(detector.check_and_record("tool_b", "{}").is_none());
        assert!(detector.check_and_record("tool_a", "{}").is_none());
        assert!(detector.check_and_record("tool_b", "{}").is_none());
        assert!(detector.check_and_record("tool_a", "{}").is_none());
        assert!(detector.check_and_record("tool_b", "{}").is_none());
        assert!(detector.check_and_record("tool_a", "{}").is_none());
    }
}

