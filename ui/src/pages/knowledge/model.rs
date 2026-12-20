use serde::{Deserialize, Serialize};
use serde_json::Value;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct KnowledgeNode {
    pub id: String,
    pub title: String,
    pub content: String,
    pub node_type: String,
    pub active: bool,
    pub position_x: f32,
    pub position_y: f32,
    pub city: String,
    pub urls: Vec<String>,
    pub sync_status: String,
    pub last_synced_at: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct KnowledgeEdge {
    pub id: String,
    pub source_id: String,
    pub target_id: String,
    pub label: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum KnowledgeViewMode {
    #[default]
    Graph,
    List,
    Memory,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct MemoryLayerSnapshot {
    pub target: String,
    pub path: String,
    pub used_chars: usize,
    pub max_chars: usize,
    pub usage_pct: usize,
    pub entries: Vec<String>,
    pub raw_content: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MemoryDailyLogItem {
    pub date: String,
    pub bytes: u64,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MemoryProposalItem {
    pub id: String,
    pub text: String,
    pub source_target: String,
    pub status: String,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct MemorySnapshot {
    pub workspace: MemoryLayerSnapshot,
    pub user: MemoryLayerSnapshot,
    pub soul: MemoryLayerSnapshot,
    pub daily_logs: Vec<MemoryDailyLogItem>,
    pub proposals: Vec<MemoryProposalItem>,
    pub candidate_count: usize,
}

fn parse_layer(v: Option<&Value>, fallback_target: &str, fallback_max: usize) -> MemoryLayerSnapshot {
    let Some(obj) = v else {
        return MemoryLayerSnapshot {
            target: fallback_target.to_string(),
            max_chars: fallback_max,
            ..Default::default()
        };
    };
    let raw_content = obj
        .get("content")
        .and_then(|x| x.as_str())
        .unwrap_or("")
        .to_string();
    let entries: Vec<String> = raw_content
        .lines()
        .map(str::trim)
        .filter(|l| {
            l.starts_with("- ")
                && !l.contains("No learned workspace notes yet")
                && !l.contains("No learned preferences yet")
        })
        .map(|l| l.trim_start_matches("- ").trim().to_string())
        .filter(|l| !l.is_empty())
        .collect();
    MemoryLayerSnapshot {
        target: obj
            .get("target")
            .and_then(|x| x.as_str())
            .unwrap_or(fallback_target)
            .to_string(),
        path: obj
            .get("path")
            .and_then(|x| x.as_str())
            .unwrap_or("")
            .to_string(),
        used_chars: obj.get("usedChars").and_then(|x| x.as_u64()).unwrap_or(0) as usize,
        max_chars: obj
            .get("maxChars")
            .and_then(|x| x.as_u64())
            .unwrap_or(fallback_max as u64) as usize,
        usage_pct: obj.get("usagePct").and_then(|x| x.as_u64()).unwrap_or(0) as usize,
        entries,
        raw_content,
    }
}

pub fn parse_memory_snapshot(val: &Value) -> MemorySnapshot {
    let daily_logs = val
        .get("dailyLogs")
        .and_then(|v| v.as_array())
        .map(|arr| {
            arr.iter()
                .filter_map(|it| {
                    let date = it.get("date").and_then(|x| x.as_str())?.to_string();
                    let bytes = it.get("bytes").and_then(|x| x.as_u64()).unwrap_or(0);
                    Some(MemoryDailyLogItem { date, bytes })
                })
                .collect()
        })
        .unwrap_or_default();
    let proposals = val
        .get("proposals")
        .and_then(|v| v.as_array())
        .map(|arr| {
            arr.iter()
                .filter_map(|it| {
                    let id = it.get("id").and_then(|x| x.as_str())?.to_string();
                    let text = it.get("text").and_then(|x| x.as_str())?.to_string();
                    let status = it
                        .get("status")
                        .and_then(|x| x.as_str())
                        .unwrap_or("pending")
                        .to_string();
                    let source_target = it
                        .get("source_target")
                        .and_then(|x| x.as_str())
                        .unwrap_or("workspace")
                        .to_string();
                    Some(MemoryProposalItem {
                        id,
                        text,
                        source_target,
                        status,
                    })
                })
                .collect()
        })
        .unwrap_or_default();
    let candidate_count = val
        .get("candidates")
        .and_then(|v| v.as_array())
        .map(|a| a.len())
        .unwrap_or(0);

    MemorySnapshot {
        workspace: parse_layer(val.get("workspace"), "workspace", 2000),
        user: parse_layer(val.get("user"), "user", 1200),
        soul: parse_layer(val.get("soul"), "soul", 800),
        daily_logs,
        proposals,
        candidate_count,
    }
}

pub fn parse_urls_field(val: Option<&Value>) -> Vec<String> {
    let Some(v) = val else {
        return Vec::new();
    };
    if let Some(arr) = v.as_array() {
        return arr
            .iter()
            .filter_map(|x| x.as_str())
            .map(|s| s.trim().to_string())
            .filter(|s| !s.is_empty())
            .collect();
    }
    if let Some(s) = v.as_str() {
        if let Ok(parsed) = serde_json::from_str::<Vec<String>>(s) {
            return parsed
                .into_iter()
                .map(|x| x.trim().to_string())
                .filter(|x| !x.is_empty())
                .collect();
        }
    }
    Vec::new()
}

pub fn parse_knowledge_nodes(val: &Value) -> Vec<KnowledgeNode> {
    let arr = val
        .get("data")
        .and_then(|v| v.as_array())
        .or_else(|| val.as_array())
        .cloned()
        .unwrap_or_default();
    arr.into_iter()
        .filter_map(|n| {
            let id = n.get("id").and_then(|v| v.as_str())?.to_string();
            let title = n
                .get("title")
                .and_then(|v| v.as_str())
                .unwrap_or("Untitled")
                .to_string();
            let content = n
                .get("content")
                .and_then(|v| v.as_str())
                .unwrap_or("")
                .to_string();
            let node_type = n
                .get("type")
                .and_then(|v| v.as_str())
                .unwrap_or("note")
                .to_string();
            let active = n.get("active").and_then(|v| v.as_bool()).unwrap_or(true);
            let position_x = n
                .get("positionX")
                .and_then(|v| v.as_f64())
                .unwrap_or(200.0) as f32;
            let position_y = n
                .get("positionY")
                .and_then(|v| v.as_f64())
                .unwrap_or(200.0) as f32;
            let city = n
                .get("city")
                .and_then(|v| v.as_str())
                .unwrap_or("")
                .to_string();
            let urls = parse_urls_field(n.get("urls"));
            let sync_status = n
                .get("syncStatus")
                .and_then(|v| v.as_str())
                .unwrap_or("")
                .to_string();
            let last_synced_at = n
                .get("lastSyncedAt")
                .and_then(|v| v.as_str())
                .unwrap_or("")
                .to_string();
            Some(KnowledgeNode {
                id,
                title,
                content,
                node_type,
                active,
                position_x,
                position_y,
                city,
                urls,
                sync_status,
                last_synced_at,
            })
        })
        .collect()
}

pub fn parse_knowledge_edges(val: &Value) -> Vec<KnowledgeEdge> {
    let arr = val
        .get("data")
        .and_then(|v| v.as_array())
        .or_else(|| val.as_array())
        .cloned()
        .unwrap_or_default();
    arr.into_iter()
        .filter_map(|e| {
            let id = e.get("id").and_then(|v| v.as_str())?.to_string();
            let source_id = e
                .get("sourceId")
                .and_then(|v| v.as_str())
                .unwrap_or("")
                .to_string();
            let target_id = e
                .get("targetId")
                .and_then(|v| v.as_str())
                .unwrap_or("")
                .to_string();
            if source_id.is_empty() || target_id.is_empty() {
                return None;
            }
            let label = e
                .get("label")
                .and_then(|v| v.as_str())
                .unwrap_or("")
                .to_string();
            Some(KnowledgeEdge {
                id,
                source_id,
                target_id,
                label,
            })
        })
        .collect()
}

pub fn filter_knowledge_nodes<'a>(
    nodes: &'a [KnowledgeNode],
    query: &str,
    active_only: bool,
) -> Vec<&'a KnowledgeNode> {
    let q = query.trim().to_lowercase();
    nodes
        .iter()
        .filter(|n| {
            if active_only && !n.active {
                return false;
            }
            if q.is_empty() {
                return true;
            }
            n.title.to_lowercase().contains(&q)
                || n.content.to_lowercase().contains(&q)
                || n.city.to_lowercase().contains(&q)
                || n.node_type.to_lowercase().contains(&q)
        })
        .collect()
}

pub fn encode_dir_query(dir: &str) -> String {
    let mut out = String::with_capacity(dir.len() + 16);
    for b in dir.bytes() {
        match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => {
                out.push(b as char);
            }
            _ => out.push_str(&format!("%{:02X}", b)),
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn parse_nodes_edges_and_filters_behave_accurately() {
        let nodes_val = json!({
            "data": [
                {
                    "id": "main-ai-node",
                    "title": "Agent Core",
                    "content": "Central AI agent node",
                    "type": "agent",
                    "active": true,
                    "positionX": 300,
                    "positionY": 200,
                    "urls": "[]"
                },
                {
                    "id": "node-1",
                    "title": "SOP Inventory",
                    "content": "Monthly stock opname checklist",
                    "type": "document",
                    "active": false,
                    "positionX": 520,
                    "positionY": 160,
                    "city": "Jakarta",
                    "urls": "[\"https://docs.google.com/spreadsheets/d/abc\"]",
                    "syncStatus": "success"
                }
            ]
        });
        let edges_val = json!({
            "data": [
                { "id": "edge-1", "sourceId": "node-1", "targetId": "main-ai-node" }
            ]
        });

        let nodes = parse_knowledge_nodes(&nodes_val);
        let edges = parse_knowledge_edges(&edges_val);
        assert_eq!(nodes.len(), 2);
        assert_eq!(nodes[1].urls, vec!["https://docs.google.com/spreadsheets/d/abc"]);
        assert_eq!(edges.len(), 1);
        assert_eq!(filter_knowledge_nodes(&nodes, "opname", false).len(), 1);
        assert_eq!(filter_knowledge_nodes(&nodes, "opname", true).len(), 0);
        assert_eq!(encode_dir_query("E:\\ARUNAKI"), "E%3A%5CARUNAKI");
    }

    #[test]
    fn parses_memory_snapshot_layers_logs_and_proposals() {
        let val = json!({
            "workspace": {
                "target": "workspace",
                "usedChars": 120,
                "maxChars": 2000,
                "usagePct": 6,
                "content": "# Workspace Memory\n\n## Learned Notes\n- Use Rupiah format.\n- No learned workspace notes yet.\n"
            },
            "user": { "target": "user", "usedChars": 40, "maxChars": 1200, "usagePct": 3, "content": "- Reply concisely.\n" },
            "soul": { "target": "soul", "usedChars": 0, "maxChars": 800, "usagePct": 0, "content": "" },
            "dailyLogs": [{ "date": "2026-12-20", "bytes": 320 }],
            "proposals": [{ "id": "prop_1", "text": "Keep totals checked.", "source_target": "workspace", "status": "pending" }],
            "candidates": [{ "key": "k1" }]
        });
        let snap = parse_memory_snapshot(&val);
        assert_eq!(snap.workspace.entries, vec!["Use Rupiah format."]);
        assert_eq!(snap.user.entries, vec!["Reply concisely."]);
        assert_eq!(snap.daily_logs.len(), 1);
        assert_eq!(snap.proposals.len(), 1);
        assert_eq!(snap.candidate_count, 1);
    }
}
