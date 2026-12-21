use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TextAlign {
    Left,
    Center,
    Right,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum BorderStyle {
    Thin,
    Medium,
    Double,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CondOperator {
    Gt,
    Lt,
    Ge,
    Le,
    Eq,
    Ne,
}

#[derive(Clone, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum CondFormatRule {
    CellIs {
        operator: CondOperator,
        formula: String,
        fill_hex: Option<String>,
        font_color_hex: Option<String>,
        bold: bool,
    },
    DataBar {
        color_hex: String,
    },
    ColorScale {
        min_hex: String,
        mid_hex: Option<String>,
        max_hex: String,
    },
    Expression {
        formula: String,
        fill_hex: Option<String>,
        font_color_hex: Option<String>,
        bold: bool,
    },
}

#[derive(Clone, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct CondFormat {
    pub range: crate::addr::RangeRef,
    pub rule: CondFormatRule,
}

#[derive(Clone, Debug, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
pub struct ThemeColorRef {
    pub theme: u16,
    #[serde(default)]
    pub tint: Option<String>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
pub struct CellStyle {
    pub fill_hex: Option<String>,
    #[serde(default)]
    pub fill_theme: Option<ThemeColorRef>,
    pub font_color_hex: Option<String>,
    #[serde(default)]
    pub font_color_theme: Option<ThemeColorRef>,
    pub bold: bool,
    pub italic: bool,
    #[serde(default)]
    pub underline: bool,
    #[serde(default)]
    pub font_family: Option<String>,
    #[serde(default)]
    pub font_size: Option<u16>,
    #[serde(default)]
    pub wrap_text: bool,
    #[serde(default)]
    pub indent: u8,
    pub align: Option<TextAlign>,
    pub border: Option<BorderStyle>,
    pub border_color_hex: Option<String>,
    #[serde(default)]
    pub border_color_theme: Option<ThemeColorRef>,
    pub num_fmt: Option<String>,
}

pub fn normalize_hex_rgb(raw: &str) -> Option<String> {
    let hex = raw.trim().strip_prefix('#').unwrap_or(raw.trim());
    if hex.len() != 6 || !hex.bytes().all(|b| b.is_ascii_hexdigit()) {
        return None;
    }
    Some(hex.to_ascii_uppercase())
}
