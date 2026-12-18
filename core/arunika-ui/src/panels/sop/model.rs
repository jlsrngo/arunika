use crate::engine_bridge::EngineBridge;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SopStepDef {
    #[serde(default)]
    pub step_index: usize,
    #[serde(default)]
    pub title: String,
    #[serde(default)]
    pub description: String,
    #[serde(default)]
    pub target_file: String,
    #[serde(default)]
    pub app: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SopPlaybookDef {
    pub id: String,
    pub title: String,
    #[serde(default)]
    pub category: String,
    #[serde(default)]
    pub description: String,
    #[serde(default)]
    pub estimated_minutes: u64,
    #[serde(default)]
    pub steps: Vec<SopStepDef>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DetectedDocumentItem {
    #[serde(default)]
    pub filename: String,
    #[serde(default)]
    pub path: String,
    #[serde(default)]
    pub extension: String,
    #[serde(default)]
    pub category: String,
    #[serde(default)]
    pub recommended_action: String,
    #[serde(default)]
    pub suggested_playbook_id: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum SopCenterMode {
    #[default]
    Playbook,
    NewPlaybook,
    Reconcile,
    Executive,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum ReconcileAuditMode {
    #[default]
    CashAndBank,
    ProcurementThreeWay,
}

impl ReconcileAuditMode {
    pub fn as_str(&self) -> &'static str {
        match self {
            Self::CashAndBank => "cash_and_bank",
            Self::ProcurementThreeWay => "procurement_three_way",
        }
    }

    pub fn label(&self) -> &'static str {
        match self {
            Self::CashAndBank => "Cash & Bank",
            Self::ProcurementThreeWay => "Procurement 3-Way",
        }
    }
}

#[derive(Debug, Clone, Default, Deserialize)]
pub struct ReconcileLineItem {
    #[serde(default)]
    pub reference_id: String,
    #[serde(default)]
    pub description: String,
    #[serde(default)]
    pub source_a: f64,
    #[serde(default)]
    pub source_b: f64,
    #[serde(default)]
    pub variance: f64,
    #[serde(default)]
    pub status: String,
}

#[derive(Debug, Clone, Default, Deserialize)]
pub struct ReconcileAuditSummary {
    #[serde(default)]
    pub audit_status: String,
    #[serde(default)]
    pub period: String,
    #[serde(default)]
    pub matched_count: usize,
    #[serde(default)]
    pub mismatch_count: usize,
    #[serde(default)]
    pub anomalies_count: usize,
    #[serde(default)]
    pub line_items: Vec<ReconcileLineItem>,
    #[serde(default)]
    pub deliverables: Vec<String>,
}

#[derive(Debug, Clone, Default, Deserialize)]
pub struct ExecutiveKpiSummary {
    #[serde(default)]
    pub period: String,
    #[serde(default)]
    pub gross_revenue: f64,
    #[serde(default)]
    pub operating_expenses: f64,
    #[serde(default)]
    pub net_operating_income: f64,
    #[serde(default)]
    pub operating_margin_pct: f64,
    #[serde(default)]
    pub audit_health_status: String,
    #[serde(default)]
    pub highlights: Vec<String>,
    #[serde(default)]
    pub recommendations: Vec<String>,
}

pub fn default_playbook_steps() -> Vec<SopStepDef> {
    vec![
        SopStepDef {
            step_index: 0,
            title: "Read & Parse Source Document".to_string(),
            description: "Extract daily records or notes from source file.".to_string(),
            target_file: "LAPORAN-HARIAN.txt".to_string(),
            app: "wordcraft".to_string(),
        },
        SopStepDef {
            step_index: 1,
            title: "Recap Data into Spreadsheet".to_string(),
            description: "Update columns and recalculate totals in GridCraft.".to_string(),
            target_file: "recap_summary.xlsx".to_string(),
            app: "gridcraft".to_string(),
        },
    ]
}

pub fn format_idr(amount: f64) -> String {
    let rounded = amount.round() as i64;
    let negative = rounded < 0;
    let digits = rounded.unsigned_abs().to_string();
    let mut out = String::with_capacity(digits.len() + digits.len() / 3 + 4);
    for (i, ch) in digits.chars().rev().enumerate() {
        if i > 0 && i % 3 == 0 {
            out.push('.');
        }
        out.push(ch);
    }
    let grouped: String = out.chars().rev().collect();
    if negative {
        format!("-Rp {}", grouped)
    } else {
        format!("Rp {}", grouped)
    }
}

pub async fn dispatch_json(
    engine: &EngineBridge,
    method: &str,
    path: &str,
    payload: Value,
) -> Result<Value, String> {
    let body = serde_json::to_vec(&payload).map_err(|e| e.to_string())?;
    let headers = vec![("content-type".to_string(), "application/json".to_string())];
    let rt = engine.engine().clone();
    let m = method.to_string();
    let p = path.to_string();
    let rx = engine.spawn_bg(async move { rt.dispatch_local(&m, &p, headers, Some(body)).await });
    let (status, _, bytes) = rx
        .await
        .map_err(|_| "Engine dispatch task dropped".to_string())?;
    let parsed: Value = serde_json::from_slice(&bytes).unwrap_or_else(|_| json!({}));
    if (200..300).contains(&status) {
        Ok(parsed)
    } else {
        Err(parsed
            .get("error")
            .and_then(|v| v.as_str())
            .map(|s| s.to_string())
            .unwrap_or_else(|| format!("Engine status {}", status)))
    }
}
