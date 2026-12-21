use super::analysis::{
    affected_nodes, explain_node, find_candidates, lookup_nodes, query_subgraph,
    shortest_path_with_confidence,
};
use super::{build_or_update_graph, load_graph};
use serde_json::{json, Value};

pub fn graph_tool_definitions() -> Vec<Value> {
    vec![
        json!({
            "type": "function",
            "function": {
                "name": "graph_query",
                "description": "Search the workspace knowledge graph and return a bounded subgraph of matching nodes and connections; use before broad file reads.",
                "parameters": {
                    "type": "object",
                    "properties": {
                        "query": { "type": "string", "description": "Keyword, symbol, or file name." },
                        "limit": { "type": "integer", "description": "Max seed hits (default 8)." },
                        "depth": { "type": "integer", "description": "Expansion depth (default 2)." },
                        "budget": { "type": "integer", "description": "Max output chars (default 2000)." }
                    },
                    "required": ["query"]
                }
            }
        }),
        json!({
            "type": "function",
            "function": {
                "name": "graph_lookup",
                "description": "Lookup exact def, callers, callees, importers, outline, or tests for a symbol or file without reading full sources.",
                "parameters": {
                    "type": "object",
                    "properties": {
                        "kind": { "type": "string", "enum": ["def", "callers", "callees", "importers", "outline", "tests"], "description": "Lookup type." },
                        "target": { "type": "string", "description": "Symbol, path, or file name." }
                    },
                    "required": ["kind", "target"]
                }
            }
        }),
        json!({
            "type": "function",
            "function": {
                "name": "graph_neighbors",
                "description": "Return immediate incoming and outgoing edges for a node; use to inspect local relationships.",
                "parameters": {
                    "type": "object",
                    "properties": {
                        "node": { "type": "string", "description": "Node id, path, or label." }
                    },
                    "required": ["node"]
                }
            }
        }),
        json!({
            "type": "function",
            "function": {
                "name": "graph_god_nodes",
                "description": "List the highest-degree hub nodes in the workspace graph; use to locate core modules.",
                "parameters": { "type": "object", "properties": {} }
            }
        }),
        json!({
            "type": "function",
            "function": {
                "name": "graph_stats",
                "description": "Return graph health metadata including node counts, orphans, ambiguous calls, skipped files, and truncation state.",
                "parameters": { "type": "object", "properties": {} }
            }
        }),
        json!({
            "type": "function",
            "function": {
                "name": "graph_path",
                "description": "Find the shortest path between two nodes with per-hop confidence; use to trace cross-file links.",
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
                "description": "List nodes impacted if a target node or file changes; use before modifying shared hubs.",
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
                "description": "Explain one node's summary, cluster, incoming links, and outgoing links.",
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
                "description": "Return the full GRAPH_REPORT.md executive summary of the workspace graph; use first when exploring an unfamiliar workspace.",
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
            let depth = arguments
                .get("depth")
                .and_then(|v| v.as_u64())
                .unwrap_or(2)
                .clamp(0, 3) as usize;
            let budget = arguments
                .get("budget")
                .and_then(|v| v.as_u64())
                .unwrap_or(2000)
                .clamp(256, 12000) as usize;
            match ensure_graph(workspace_dir, false) {
                Ok(g) => {
                    let (hits, nodes, edges, truncated) =
                        query_subgraph(&g, query, limit, depth, budget);
                    let compact_nodes: Vec<Value> = nodes
                        .iter()
                        .map(|n| json!({
                            "id": n.id,
                            "label": n.effective_label(),
                            "kind": n.kind,
                            "path": n.path,
                            "line": n.line
                        }))
                        .collect();
                    let compact_edges: Vec<Value> = edges
                        .iter()
                        .map(|e| json!({
                            "s": e.source,
                            "t": e.target,
                            "k": e.kind,
                            "c": e.confidence.as_str()
                        }))
                        .collect();
                    let compact_hits: Vec<Value> = hits
                        .iter()
                        .map(|h| json!({
                            "id": h.id,
                            "label": h.label,
                            "path": h.path
                        }))
                        .collect();
                    json!({
                        "ok": true,
                        "truncated": truncated,
                        "results": compact_hits,
                        "nodes": compact_nodes,
                        "edges": compact_edges
                    })
                }
                Err(e) => json!({ "ok": false, "error": e }),
            }
        }
        "graph_lookup" => {
            let kind = arguments.get("kind").and_then(|v| v.as_str()).unwrap_or("def");
            let target = arguments
                .get("target")
                .or_else(|| arguments.get("node"))
                .and_then(|v| v.as_str())
                .unwrap_or("");
            match ensure_graph(workspace_dir, false) {
                Ok(g) => match lookup_nodes(&g, kind, target) {
                    Ok(v) | Err(v) => v,
                },
                Err(e) => json!({ "ok": false, "error": e }),
            }
        }
        "graph_neighbors" => {
            let node = arguments
                .get("node")
                .or_else(|| arguments.get("target"))
                .and_then(|v| v.as_str())
                .unwrap_or("");
            match ensure_graph(workspace_dir, false) {
                Ok(g) => {
                    let cands = find_candidates(&g, node);
                    if cands.is_empty() {
                        json!({ "ok": false, "error": format!("Node not found: {node}") })
                    } else if cands.len() > 1 {
                        json!({
                            "ok": false,
                            "ambiguous": true,
                            "candidates": cands.iter().take(10).map(|n| json!({ "id": n.id, "label": n.effective_label(), "path": n.path })).collect::<Vec<_>>()
                        })
                    } else {
                        let id = &cands[0].id;
                        let edges: Vec<&super::GraphEdge> = g
                            .edges
                            .iter()
                            .filter(|e| &e.source == id || &e.target == id)
                            .collect();
                        json!({
                            "ok": true,
                            "node": cands[0],
                            "edges": edges
                        })
                    }
                }
                Err(e) => json!({ "ok": false, "error": e }),
            }
        }
        "graph_god_nodes" => match ensure_graph(workspace_dir, false) {
            Ok(g) => json!({ "ok": true, "god_nodes": g.god_nodes }),
            Err(e) => json!({ "ok": false, "error": e }),
        },
        "graph_stats" => match ensure_graph(workspace_dir, false) {
            Ok(g) => json!({
                "ok": true,
                "schema_version": g.version,
                "arunika_version": g.arunika_version,
                "generated_at": g.generated_at_ms,
                "node_count": g.nodes.len(),
                "edge_count": g.edges.len(),
                "cluster_count": g.clusters.len(),
                "truncated": g.meta.truncated,
                "skipped_files": g.meta.skipped_files,
                "ambiguous_calls": g.meta.ambiguous_calls,
                "orphan_count": g.meta.orphan_count,
                "orphan_pct": g.meta.orphan_pct,
                "cluster_algo": g.meta.cluster_algo,
                "max_files": g.meta.max_files
            }),
            Err(e) => json!({ "ok": false, "error": e }),
        },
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
    use crate::graph::analysis::{query_graph, shortest_path};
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
        std::fs::create_dir_all(ws.join(".arunika")).unwrap();

        std::fs::write(
            ws.join("src/engine.rs"),
            "pub fn run_invoice() {}\npub struct InvoiceState {}\n",
        )
        .unwrap();
        std::fs::write(
            ws.join("src/main.rs"),
            "use engine::run_invoice;\npub fn main() { run_invoice(); }\n",
        )
        .unwrap();
        std::fs::write(
            ws.join("docs/sop.md"),
            "# SOP Finance\nSee [[engine]] and main.rs for invoicing.\n",
        )
        .unwrap();
        std::fs::write(
            ws.join(".arunika/knowledge.json"),
            r#"{
                "nodes": [
                    { "id": "main-ai-node", "title": "Agent Core", "type": "agent", "active": true },
                    { "id": "note-1", "title": "Tax Policy", "content": "PPN 11%", "type": "note", "active": true },
                    { "id": "note-2", "title": "Invoice Rules", "content": "Check NPWP", "type": "note", "active": true },
                    { "id": "note-off", "title": "Disabled Note", "content": "skip", "type": "note", "active": false }
                ],
                "edges": [
                    { "sourceId": "note-1", "targetId": "note-2", "label": "governs" }
                ]
            }"#,
        )
        .unwrap();

        let ws_str = ws.to_string_lossy().to_string();
        let (g1, s1) = build_or_update_graph(&ws_str, true).unwrap();
        assert_eq!(s1.reparsed_files, 3);
        assert!(g1.nodes.len() >= 5);
        assert!(g1.edges.len() >= 3);
        assert!(!g1.clusters.is_empty());
        assert!(g1.summary_report.contains("Knowledge Graph Report"));
        assert!(g1.nodes.iter().any(|n| n.kind == "note" && n.label == "Tax Policy"));
        assert!(!g1.nodes.iter().any(|n| n.label == "Disabled Note"));
        assert!(g1.edges.iter().any(|e| e.origin == super::super::EdgeOrigin::Manual && e.confidence == super::super::EdgeConfidence::Extracted));

        let html_path = crate::graph::export::graph_html_path(&ws_str);
        assert!(html_path.is_file());
        let html = std::fs::read_to_string(&html_path).unwrap();
        assert!(!html.contains("http://") && !html.contains("https://"));

        let report_path = crate::graph::export::graph_report_path(&ws_str);
        assert!(report_path.is_file());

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

        let stats = execute_graph_tool("graph_stats", &ws_str, &json!({}));
        assert_eq!(stats["ok"], true);
        assert_eq!(stats["schema_version"], 2);

        let gods = execute_graph_tool("graph_god_nodes", &ws_str, &json!({}));
        assert_eq!(gods["ok"], true);

        let q = execute_graph_tool("graph_query", &ws_str, &json!({ "query": "Tax Policy", "budget": 1000 }));
        assert_eq!(q["ok"], true);
        assert!(q["nodes"].as_array().unwrap().iter().any(|n| n["label"] == "Tax Policy"));

        let missing = execute_graph_tool("graph_lookup", &ws_str, &json!({ "kind": "def", "target": "does_not_exist_xyz" }));
        assert_eq!(missing["ok"], false);

        let outline = execute_graph_tool("graph_lookup", &ws_str, &json!({ "kind": "outline", "target": "src/engine.rs" }));
        assert_eq!(outline["ok"], true);

        let _ = std::fs::remove_dir_all(&ws);
    }
}
