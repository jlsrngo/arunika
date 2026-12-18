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
                if n.fract() == 0.0 && n.abs() < 1e15 {
                    format!("{}", *n as i64)
                } else {
                    n.to_string()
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
