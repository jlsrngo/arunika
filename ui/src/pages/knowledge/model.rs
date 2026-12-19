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
}
