use super::analysis::{
    affected_nodes, explain_node, query_graph, shortest_path_with_confidence,
};
use super::{build_or_update_graph, load_graph};
use serde_json::{json, Value};

pub fn graph_tool_definitions() -> Vec<Value> {
    vec![
        json!({
            "type": "function",
            "function": {
                "name": "graph_query",
                "description": "Query the local workspace knowledge graph (code symbols, files, docs, SQL tables) to find related nodes and connections without reading full files.",
                "parameters": {
                    "type": "object",
                    "properties": {
                        "query": { "type": "string", "description": "Keyword, symbol, or file name." },
                        "limit": { "type": "integer", "description": "Max hits (default 8)." }
                    },
                    "required": ["query"]
                }
            }
        }),
        json!({
            "type": "function",
            "function": {
                "name": "graph_path",
                "description": "Find the shortest connection path between two nodes/files in the workspace knowledge graph.",
                "parameters": {
                    "type": "object",
                    "properties": {
                        "from": { "type": "string" },
                        "to": { "type": "string" }
                    },
                    "required": ["from", "to"]
                }
            }
        }),
        json!({
            "type": "function",
            "function": {
                "name": "graph_affected",
                "description": "Analyze blast radius: list nodes and files impacted if the target node/file changes.",
                "parameters": {
                    "type": "object",
                    "properties": {
                        "node": { "type": "string" },
                        "max_depth": { "type": "integer", "description": "Traversal depth (default 3)." }
                    },
                    "required": ["node"]
                }
            }
        }),
        json!({
            "type": "function",
            "function": {
                "name": "graph_explain",
                "description": "Explain a specific node's summary, cluster, incoming links, and outgoing links.",
                "parameters": {
                    "type": "object",
                    "properties": {
                        "node": { "type": "string" }
                    },
                    "required": ["node"]
                }
            }
        }),
        json!({
            "type": "function",
            "function": {
                "name": "graph_report",
                "description": "Return the concise executive summary report of the workspace knowledge graph (hubs, clusters, unconnected files).",
                "parameters": {
                    "type": "object",
                    "properties": {
                        "rebuild": { "type": "boolean", "description": "Force incremental graph refresh before reporting." }
                    }
                }
            }
        }),
    ]
}

fn ensure_graph(workspace_dir: &str, force_refresh: bool) -> Result<super::WorkspaceGraph, String> {
    if !force_refresh {
        if let Some(g) = load_graph(workspace_dir) {
            return Ok(g);
        }
    }
    let (g, _) = build_or_update_graph(workspace_dir, false)?;
    Ok(g)
}

pub fn execute_graph_tool(name: &str, workspace_dir: &str, arguments: &Value) -> Value {
    match name {
        "graph_query" => {
            let query = arguments
                .get("query")
                .or_else(|| arguments.get("q"))
                .and_then(|v| v.as_str())
                .unwrap_or("");
            let limit = arguments
                .get("limit")
                .and_then(|v| v.as_u64())
                .unwrap_or(8)
                .clamp(1, 30) as usize;
            match ensure_graph(workspace_dir, false) {
                Ok(g) => {
                    let hits = query_graph(&g, query, limit);
                    json!({ "ok": true, "query": query, "results": hits })
                }
                Err(e) => json!({ "ok": false, "error": e }),
            }
        }
        "graph_path" => {
            let from = arguments.get("from").and_then(|v| v.as_str()).unwrap_or("");
            let to = arguments.get("to").and_then(|v| v.as_str()).unwrap_or("");
            match ensure_graph(workspace_dir, false) {
                Ok(g) => {
                    let path_res = shortest_path_with_confidence(&g, from, to);
                    let nodes = path_res.as_ref().map(|r| r.nodes.clone());
                    let confidence = path_res.as_ref().map(|r| r.confidence.as_str());
                    let hops = path_res.as_ref().map(|r| r.hops.clone());
                    json!({
                        "ok": true,
                        "from": from,
                        "to": to,
                        "path": nodes,
                        "confidence": confidence,
                        "hops": hops
                    })
                }
                Err(e) => json!({ "ok": false, "error": e }),
            }
        }
        "graph_affected" => {
            let node = arguments
                .get("node")
                .or_else(|| arguments.get("target"))
                .and_then(|v| v.as_str())
                .unwrap_or("");
            let depth = arguments
                .get("max_depth")
                .and_then(|v| v.as_u64())
                .unwrap_or(3)
                .clamp(1, 6) as usize;
            match ensure_graph(workspace_dir, false) {
                Ok(g) => json!({
                    "ok": true,
                    "node": node,
                    "affected": affected_nodes(&g, node, depth)
                }),
                Err(e) => json!({ "ok": false, "error": e }),
            }
        }
        "graph_explain" => {
            let node = arguments
                .get("node")
                .or_else(|| arguments.get("target"))
                .and_then(|v| v.as_str())
                .unwrap_or("");
            match ensure_graph(workspace_dir, false) {
                Ok(g) => match explain_node(&g, node) {
                    Some(rep) => json!({ "ok": true, "explain": rep }),
                    None => json!({ "ok": false, "error": format!("Node not found: {}", node) }),
                },
                Err(e) => json!({ "ok": false, "error": e }),
            }
        }
        "graph_report" => {
            let rebuild = arguments
                .get("rebuild")
                .and_then(|v| v.as_bool())
                .unwrap_or(false);
            match ensure_graph(workspace_dir, rebuild) {
                Ok(g) => json!({
                    "ok": true,
                    "nodeCount": g.nodes.len(),
                    "edgeCount": g.edges.len(),
                    "clusterCount": g.clusters.len(),
                    "godNodes": g.god_nodes,
                    "orphanNodes": g.orphan_nodes,
                    "report": g.summary_report
                }),
                Err(e) => json!({ "ok": false, "error": e }),
            }
        }
        _ => json!({ "ok": false, "error": format!("Unknown graph tool: {}", name) }),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::graph::analysis::shortest_path;
    use crate::graph::export_graph_wiki;

    #[test]
    fn graph_builds_incrementally_clusters_paths_affected_and_exports_wiki() {
        let ws = std::env::temp_dir().join(format!(
            "arunika-graph-test-{}",
            arunika_contracts::paths::now_ms()
        ));
        let _ = std::fs::remove_dir_all(&ws);
        std::fs::create_dir_all(ws.join("src")).unwrap();
        std::fs::create_dir_all(ws.join("docs")).unwrap();

        std::fs::write(
            ws.join("src/engine.rs"),
            "pub fn run_invoice() {}\npub struct InvoiceState {}\n",
        )
        .unwrap();
        std::fs::write(
            ws.join("src/main.rs"),
            "use engine::run_invoice;\npub fn main() {}\n",
        )
        .unwrap();
        std::fs::write(
            ws.join("docs/sop.md"),
            "# SOP Finance\nSee [[engine]] and main.rs for invoicing.\n",
        )
        .unwrap();

        let ws_str = ws.to_string_lossy().to_string();
        let (g1, s1) = build_or_update_graph(&ws_str, true).unwrap();
        assert_eq!(s1.reparsed_files, 3);
        assert!(g1.nodes.len() >= 5);
        assert!(g1.edges.len() >= 3);
        assert!(!g1.clusters.is_empty());
        assert!(g1.summary_report.contains("Knowledge Graph Summary"));

        let (_g2, s2) = build_or_update_graph(&ws_str, false).unwrap();
        assert_eq!(s2.reused_files, 3);
        assert_eq!(s2.reparsed_files, 0);

        let hits = query_graph(&g1, "invoice", 5);
        assert!(!hits.is_empty());

        let path = shortest_path(&g1, "sop.md", "engine.rs");
        assert!(path.is_some());

        let aff = affected_nodes(&g1, "engine.rs", 3);
        assert!(aff.iter().any(|id| id.contains("main.rs") || id.contains("sop.md")));

        let exp = explain_node(&g1, "engine.rs").expect("explain");
        assert_eq!(exp.node.label, "engine.rs");

        let wiki = export_graph_wiki(&ws_str, &g1).unwrap();
        assert!(wiki.is_file());
        let wiki_txt = std::fs::read_to_string(&wiki).unwrap();
        assert!(wiki_txt.contains("## Clusters"));

        let rep = execute_graph_tool("graph_report", &ws_str, &json!({}));
        assert_eq!(rep["ok"], true);

        let _ = std::fs::remove_dir_all(&ws);
    }
}
