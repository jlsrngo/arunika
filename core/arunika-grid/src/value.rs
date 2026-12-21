use serde::{Deserialize, Serialize};
use std::fmt;
use std::sync::Arc;

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, Default)]
pub enum GridValue {
    #[default]
    Empty,
    Number(f64),
    Text(Arc<str>),
    Bool(bool),
}

pub fn normalize_15_sig_digits(n: f64) -> f64 {
    if !n.is_finite() || n == 0.0 {
        return 0.0;
    }
    let s = format!("{n:.14e}");
    let parsed = s.parse::<f64>().unwrap_or(n);
    if parsed == 0.0 { 0.0 } else { parsed }
}

impl GridValue {
    pub fn is_empty(&self) -> bool {
        matches!(self, GridValue::Empty)
    }

    pub fn from_input(raw: &str) -> Self {
        let trimmed = raw.trim();
        if trimmed.is_empty() {
            return GridValue::Empty;
        }
        if trimmed.eq_ignore_ascii_case("true") {
            return GridValue::Bool(true);
        }
        if trimmed.eq_ignore_ascii_case("false") {
            return GridValue::Bool(false);
        }
        if let Ok(n) = trimmed.parse::<f64>() {
            if n.is_finite() {
                return GridValue::Number(n);
            }
        }
        GridValue::Text(Arc::from(raw))
    }

    pub fn as_display_string(&self) -> String {
        match self {
            GridValue::Empty => String::new(),
            GridValue::Number(n) => {
                let norm = normalize_15_sig_digits(*n);
                if norm.fract() == 0.0 && norm.abs() < 1e15 {
                    format!("{}", norm as i64)
                } else {
                    norm.to_string()
                }
            }
            GridValue::Text(s) => s.to_string(),
            GridValue::Bool(b) => {
                if *b {
                    "TRUE".to_string()
                } else {
                    "FALSE".to_string()
                }
            }
        }
    }
}

impl fmt::Display for GridValue {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}", self.as_display_string())
    }
}
