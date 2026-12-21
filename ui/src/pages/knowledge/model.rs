use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::{BTreeMap, BTreeSet};
use std::f32::consts::TAU;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum KnowledgeViewMode {
    #[default]
    Graph,
    Report,
    Clusters,
    Memory,
}

fn default_edge_confidence() -> String {
    "extracted".to_string()
}

fn default_edge_origin() -> String {
    "parser".to_string()
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct GraphNodeView {
    pub id: String,
    pub label: String,
    #[serde(default)]
    pub display_label: String,
    pub kind: String,
    pub path: String,
    pub line: usize,
    pub cluster: usize,
    pub summary: String,
    pub degree: usize,
}

impl GraphNodeView {
    pub fn effective_label(&self) -> &str {
        if self.display_label.is_empty() {
            &self.label
        } else {
            &self.display_label
        }
    }
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct GraphEdgeView {
    pub source: String,
    pub target: String,
    pub kind: String,
    pub weight: f32,
    #[serde(default = "default_edge_confidence")]
    pub confidence: String,
    #[serde(default = "default_edge_origin")]
    pub origin: String,
    #[serde(default)]
    pub evidence: Option<String>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct GraphClusterView {
    pub id: usize,
    pub label: String,
    pub node_count: usize,
    pub top_nodes: Vec<String>,
    pub summary: String,
    #[serde(default)]
    pub is_unconnected: bool,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct GraphMetaStatsView {
    #[serde(default)]
    pub truncated: bool,
    #[serde(default)]
    pub skipped_files: Vec<String>,
    #[serde(default)]
    pub ambiguous_calls: usize,
    #[serde(default)]
    pub orphan_count: usize,
    #[serde(default)]
    pub orphan_pct: u32,
    #[serde(default)]
    pub cluster_algo: String,
    #[serde(default)]
    pub max_files: usize,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct GraphSnapshot {
    #[serde(default)]
    pub version: u32,
    #[serde(default)]
    pub arunika_version: String,
    #[serde(default)]
    pub generated_at_ms: u64,
    pub workspace_root: String,
    pub nodes: Vec<GraphNodeView>,
    pub edges: Vec<GraphEdgeView>,
    pub clusters: Vec<GraphClusterView>,
    pub god_nodes: Vec<String>,
    pub orphan_nodes: Vec<String>,
    pub summary_report: String,
    #[serde(default)]
    pub meta: GraphMetaStatsView,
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

pub fn encode_dir_query(dir: &str) -> String {
    let mut out = String::with_capacity(dir.len() * 2);
    for b in dir.bytes() {
        if b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_' | b'.' | b'~') {
            out.push(b as char);
        } else {
            out.push_str(&format!("%{:02X}", b));
        }
    }
    out
}

pub fn parse_graph_snapshot(val: &Value) -> GraphSnapshot {
    let root = val.get("graph").unwrap_or(val);
    let nodes = root
        .get("nodes")
        .and_then(|v| serde_json::from_value::<Vec<GraphNodeView>>(v.clone()).ok())
        .unwrap_or_default();
    let edges = root
        .get("edges")
        .and_then(|v| serde_json::from_value::<Vec<GraphEdgeView>>(v.clone()).ok())
        .unwrap_or_default();
    let clusters = root
        .get("clusters")
        .and_then(|v| serde_json::from_value::<Vec<GraphClusterView>>(v.clone()).ok())
        .unwrap_or_default();
    let god_nodes = root
        .get("god_nodes")
        .and_then(|v| v.as_array())
        .map(|a| {
            a.iter()
                .filter_map(|x| x.as_str().map(|s| s.to_string()))
                .collect()
        })
        .unwrap_or_default();
    let orphan_nodes = root
        .get("orphan_nodes")
        .and_then(|v| v.as_array())
        .map(|a| {
            a.iter()
                .filter_map(|x| x.as_str().map(|s| s.to_string()))
                .collect()
        })
        .unwrap_or_default();
    let summary_report = root
        .get("summary_report")
        .and_then(|v| v.as_str())
        .unwrap_or("")
        .to_string();
    let workspace_root = root
        .get("workspace_root")
        .and_then(|v| v.as_str())
        .unwrap_or("")
        .to_string();
    let version = root.get("version").and_then(|v| v.as_u64()).unwrap_or(2) as u32;
    let arunika_version = root
        .get("arunika_version")
        .and_then(|v| v.as_str())
        .unwrap_or("")
        .to_string();
    let generated_at_ms = root
        .get("generated_at_ms")
        .and_then(|v| v.as_u64())
        .unwrap_or(0);
    let meta = root
        .get("meta")
        .and_then(|v| serde_json::from_value::<GraphMetaStatsView>(v.clone()).ok())
        .unwrap_or_default();

    GraphSnapshot {
        version,
        arunika_version,
        generated_at_ms,
        workspace_root,
        nodes,
        edges,
        clusters,
        god_nodes,
        orphan_nodes,
        summary_report,
        meta,
    }
}

pub fn filter_graph_nodes<'a>(
    nodes: &'a [GraphNodeView],
    query: &str,
    kind_filter: &str,
    cluster_filter: Option<usize>,
    max_nodes: usize,
) -> Vec<&'a GraphNodeView> {
    let q = query.trim().to_lowercase();
    let mut matched: Vec<&GraphNodeView> = nodes
        .iter()
        .filter(|n| {
            if kind_filter != "all" && n.kind != kind_filter {
                return false;
            }
            if let Some(cid) = cluster_filter {
                if n.cluster != cid {
                    return false;
                }
            }
            if !q.is_empty() {
                let hay = format!("{} {} {}", n.label, n.path, n.summary).to_lowercase();
                if !hay.contains(&q) {
                    return false;
                }
            }
            true
        })
        .collect();
    matched.sort_by(|a, b| {
        b.degree
            .cmp(&a.degree)
            .then_with(|| a.kind.cmp(&b.kind))
            .then_with(|| a.label.cmp(&b.label))
    });
    matched.truncate(max_nodes);
    matched
}

pub fn relation_label(kind: &str) -> String {
    match kind.trim().to_ascii_lowercase().as_str() {
        "calls" => rust_i18n::t!("knowledge.rel_calls").to_string(),
        "invokes" => rust_i18n::t!("knowledge.rel_invokes").to_string(),
        "emits" => rust_i18n::t!("knowledge.rel_emits").to_string(),
        "reads" => rust_i18n::t!("knowledge.rel_reads").to_string(),
        "renders" => rust_i18n::t!("knowledge.rel_renders").to_string(),
        "event" => rust_i18n::t!("knowledge.rel_event").to_string(),
        "hosts" => rust_i18n::t!("knowledge.rel_hosts").to_string(),
        "opens" => rust_i18n::t!("knowledge.rel_opens").to_string(),
        "feeds" => rust_i18n::t!("knowledge.rel_feeds").to_string(),
        "injects" => rust_i18n::t!("knowledge.rel_injects").to_string(),
        "instructs" => rust_i18n::t!("knowledge.rel_instructs").to_string(),
        "references" => rust_i18n::t!("knowledge.rel_references").to_string(),
        "logs" => rust_i18n::t!("knowledge.rel_logs").to_string(),
        "imports" => rust_i18n::t!("knowledge.rel_imports").to_string(),
        "defines" => rust_i18n::t!("knowledge.rel_defines").to_string(),
        "uses" => rust_i18n::t!("knowledge.rel_uses").to_string(),
        _ => rust_i18n::t!("knowledge.rel_default").to_string(),
    }
}

pub fn compute_cluster_layout(
    nodes: &[&GraphNodeView],
    canvas_w: f32,
    canvas_h: f32,
) -> BTreeMap<String, (f32, f32)> {
    let mut positions = BTreeMap::new();
    if nodes.is_empty() {
        return positions;
    }

    let mut by_cluster: BTreeMap<usize, Vec<&GraphNodeView>> = BTreeMap::new();
    for &n in nodes {
        by_cluster.entry(n.cluster).or_default().push(n);
    }

    let cluster_count = by_cluster.len();
    let cx = canvas_w * 0.5;
    let cy = canvas_h * 0.5;
    let outer_r = (canvas_w.min(canvas_h) * 0.31).max(150.0);

    for (c_idx, (_, mut members)) in by_cluster.into_iter().enumerate() {
        members.sort_by(|a, b| b.degree.cmp(&a.degree).then_with(|| a.label.cmp(&b.label)));
        let (center_x, center_y) = if cluster_count == 1 {
            (cx, cy)
        } else {
            let angle = (c_idx as f32 / cluster_count as f32) * TAU - std::f32::consts::FRAC_PI_2;
            (cx + outer_r * angle.cos(), cy + outer_r * angle.sin())
        };

        let m_count = members.len();
        if m_count == 1 {
            positions.insert(members[0].id.clone(), (center_x, center_y));
            continue;
        }

        positions.insert(members[0].id.clone(), (center_x, center_y));
        let rest = &members[1..];
        let min_circ_r = ((rest.len() as f32) * 192.0) / TAU;
        let ring_r = if cluster_count == 1 {
            min_circ_r.max((canvas_w.min(canvas_h) * 0.28).max(160.0))
        } else {
            min_circ_r.max(128.0 + (rest.len() as f32 * 14.0))
        };
        for (i, n) in rest.iter().enumerate() {
            let angle = (i as f32 / rest.len() as f32) * TAU - std::f32::consts::FRAC_PI_6;
            let px = center_x + ring_r * angle.cos();
            let py = center_y + ring_r * angle.sin();
            positions.insert(n.id.clone(), (px, py));
        }
    }

    let min_dx = 178.0_f32;
    let min_dy = 72.0_f32;
    let keys: Vec<String> = positions.keys().cloned().collect();
    let mut coords: Vec<(f32, f32)> = keys.iter().map(|k| positions[k]).collect();
    for _ in 0..200 {
        let mut moved = false;
        for i in 0..coords.len() {
            for j in (i + 1)..coords.len() {
                let dx = coords[j].0 - coords[i].0;
                let dy = coords[j].1 - coords[i].1;
                let abs_dx = dx.abs();
                let abs_dy = dy.abs();
                if abs_dx < min_dx && abs_dy < min_dy {
                    let ox = min_dx - abs_dx;
                    let oy = min_dy - abs_dy;
                    if oy <= ox {
                        let shift = oy * 0.5 + 0.5;
                        let dir = if dy >= 0.0 { 1.0 } else { -1.0 };
                        coords[i].1 -= shift * dir;
                        coords[j].1 += shift * dir;
                    } else {
                        let shift = ox * 0.5 + 0.5;
                        let dir = if dx >= 0.0 { 1.0 } else { -1.0 };
                        coords[i].0 -= shift * dir;
                        coords[j].0 += shift * dir;
                    }
                    moved = true;
                }
            }
        }
        if !moved {
            break;
        }
    }

    let min_x = coords.iter().map(|p| p.0).fold(f32::INFINITY, f32::min);
    let max_x = coords.iter().map(|p| p.0).fold(f32::NEG_INFINITY, f32::max);
    let min_y = coords.iter().map(|p| p.1).fold(f32::INFINITY, f32::min);
    let max_y = coords.iter().map(|p| p.1).fold(f32::NEG_INFINITY, f32::max);
    let span_cx = (min_x + max_x) * 0.5;
    let span_cy = (min_y + max_y) * 0.5;
    let target_cx = canvas_w * 0.5;
    let target_cy = canvas_h * 0.5;
    let shift_x = target_cx - span_cx;
    let shift_y = target_cy - span_cy;
    for (k, c) in keys.into_iter().zip(coords.into_iter()) {
        positions.insert(k, (c.0 + shift_x, c.1 + shift_y));
    }

    positions
}

pub fn build_path_edge_set(path_nodes: &[String]) -> BTreeSet<(String, String)> {
    let mut set = BTreeSet::new();
    for pair in path_nodes.windows(2) {
        set.insert((pair[0].clone(), pair[1].clone()));
        set.insert((pair[1].clone(), pair[0].clone()));
    }
    set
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

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn parses_graph_and_computes_cluster_layout() {
        let val = json!({
            "ok": true,
            "graph": {
                "workspace_root": "E:/DEMO",
                "nodes": [
                    { "id": "file:a.rs", "label": "a.rs", "kind": "code", "path": "a.rs", "line": 1, "cluster": 0, "summary": "Alpha", "degree": 3 },
                    { "id": "file:b.rs", "label": "b.rs", "kind": "code", "path": "b.rs", "line": 1, "cluster": 0, "summary": "Beta", "degree": 1 },
                    { "id": "file:c.md", "label": "c.md", "kind": "doc", "path": "docs/c.md", "line": 1, "cluster": 1, "summary": "Doc", "degree": 1 }
                ],
                "edges": [
                    { "source": "file:a.rs", "target": "file:b.rs", "kind": "imports", "weight": 1.0 }
                ],
                "clusters": [
                    { "id": 0, "label": "src", "node_count": 2, "top_nodes": ["a.rs"], "summary": "Core" }
                ],
                "god_nodes": ["a.rs"],
                "orphan_nodes": [],
                "summary_report": "# Knowledge Graph Summary"
            }
        });
        let g = parse_graph_snapshot(&val);
        assert_eq!(g.nodes.len(), 3);
        let filtered = filter_graph_nodes(&g.nodes, "", "code", None, 20);
        assert_eq!(filtered.len(), 2);
        let layout = compute_cluster_layout(&filtered, 1000.0, 700.0);
        assert_eq!(layout.len(), 2);
        let set = build_path_edge_set(&vec!["file:a.rs".to_string(), "file:b.rs".to_string()]);
        assert!(set.contains(&("file:a.rs".to_string(), "file:b.rs".to_string())));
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

    #[test]
    fn sample_graph_layout_has_no_overlapping_nodes_and_readable_relations() {
        let g = build_sample_graph();
        let refs: Vec<&GraphNodeView> = g.nodes.iter().collect();
        let layout = compute_cluster_layout(&refs, 980.0, 620.0);
        assert_eq!(layout.len(), g.nodes.len());
        let coords: Vec<(f32, f32)> = layout.values().copied().collect();
        for i in 0..coords.len() {
            for j in (i + 1)..coords.len() {
                let dx = (coords[j].0 - coords[i].0).abs();
                let dy = (coords[j].1 - coords[i].1).abs();
                assert!(
                    dx >= 156.0 || dy >= 48.0,
                    "nodes {i} and {j} overlap: dx={dx:.1}, dy={dy:.1}"
                );
            }
        }
        assert_eq!(relation_label("calls"), "Calls");
        assert_eq!(relation_label("emits"), "Sends event to");
        assert_eq!(relation_label("unknown_edge"), "Related to");
    }

    #[test]
    fn parse_graph_snapshot_supports_v1_defaults_and_v2_metadata() {
        let v1 = serde_json::json!({
            "workspace_root": "/ws",
            "nodes": [{ "id": "a", "label": "a.rs", "kind": "code", "path": "a.rs", "line": 1, "cluster": 0, "summary": "", "degree": 1 }],
            "edges": [{ "source": "a", "target": "b", "kind": "imports", "weight": 1.0 }],
            "clusters": []
        });
        let s1 = parse_graph_snapshot(&v1);
        assert_eq!(s1.edges[0].confidence, "extracted");
        assert_eq!(s1.edges[0].origin, "parser");
        assert_eq!(s1.edges[0].evidence, None);

        let v2 = serde_json::json!({
            "version": 2,
            "arunika_version": "0.1.0",
            "workspace_root": "/ws",
            "nodes": [{ "id": "a", "label": "a.rs", "display_label": "a.rs · src", "kind": "code", "path": "src/a.rs", "line": 1, "cluster": 0, "summary": "", "degree": 1 }],
            "edges": [{ "source": "a", "target": "b", "kind": "calls", "weight": 0.8, "confidence": "inferred", "origin": "resolver", "evidence": "foo()" }],
            "clusters": [{ "id": 0, "label": "Tanpa relasi", "node_count": 1, "top_nodes": [], "summary": "", "is_unconnected": true }],
            "meta": { "truncated": true, "ambiguous_calls": 3, "orphan_count": 1, "orphan_pct": 100 }
        });
        let s2 = parse_graph_snapshot(&v2);
        assert_eq!(s2.version, 2);
        assert_eq!(s2.nodes[0].effective_label(), "a.rs · src");
        assert_eq!(s2.edges[0].confidence, "inferred");
        assert_eq!(s2.edges[0].origin, "resolver");
        assert_eq!(s2.edges[0].evidence.as_deref(), Some("foo()"));
        assert!(s2.clusters[0].is_unconnected);
        assert!(s2.meta.truncated);
        assert_eq!(s2.meta.ambiguous_calls, 3);
    }

    #[test]
    fn dense_single_cluster_layout_has_no_overlapping_nodes() {
        let nodes: Vec<GraphNodeView> = (0..28)
            .map(|i| GraphNodeView {
                id: format!("n{i}"),
                label: format!("file_{i}.txt"),
                kind: "doc".into(),
                path: format!("file_{i}.txt"),
                line: 1,
                cluster: 0,
                summary: String::new(),
                degree: if i == 0 { 12 } else { 1 },
                ..Default::default()
            })
            .collect();
        let refs: Vec<&GraphNodeView> = nodes.iter().collect();
        let layout = compute_cluster_layout(&refs, 1400.0, 920.0);
        let coords: Vec<(f32, f32)> = layout.values().copied().collect();
        assert_eq!(coords.len(), 28);
        for i in 0..coords.len() {
            for j in (i + 1)..coords.len() {
                let dx = (coords[j].0 - coords[i].0).abs();
                let dy = (coords[j].1 - coords[i].1).abs();
                assert!(
                    dx >= 156.0 || dy >= 48.0,
                    "dense nodes {i} and {j} overlap: dx={dx:.1}, dy={dy:.1}"
                );
            }
        }
    }
}

pub fn build_sample_graph() -> GraphSnapshot {
    let nodes = vec![
        GraphNodeView { id: "n1".into(), label: "agent_turn/mod.rs".into(), kind: "code".into(), path: "core/arunika-llm-runtime/src/session/agent_turn/mod.rs".into(), line: 1, cluster: 0, summary: "Main LLM turn loop, retries, compaction, and tool execution.".into(), degree: 4, ..Default::default() },
        GraphNodeView { id: "n2".into(), label: "context.rs".into(), kind: "code".into(), path: "core/arunika-llm-runtime/src/session/agent_turn/context.rs".into(), line: 15, cluster: 0, summary: "Assembles system prompt, env, memory, and instruction deltas.".into(), degree: 3, ..Default::default() },
        GraphNodeView { id: "n3".into(), label: "instruction_delta.rs".into(), kind: "symbol".into(), path: "core/arunika-llm-runtime/src/session/instruction_delta.rs".into(), line: 16, cluster: 0, summary: "SHA-256 delta hashing for dynamic context blocks.".into(), degree: 2, ..Default::default() },
        GraphNodeView { id: "n4".into(), label: "base.txt".into(), kind: "doc".into(), path: "core/arunika-llm-runtime/src/session/prompt/base.txt".into(), line: 1, cluster: 0, summary: "Unified Arunika base system prompt for all models.".into(), degree: 2, ..Default::default() },
        GraphNodeView { id: "n5".into(), label: "open_app.rs".into(), kind: "code".into(), path: "core/arunika-tool-runtime/src/open_app.rs".into(), line: 39, cluster: 1, summary: "Launches GridCraft, WordCraft, PdfCraft, and DeckCraft.".into(), degree: 3, ..Default::default() },
        GraphNodeView { id: "n6".into(), label: "ui_mapper.rs".into(), kind: "code".into(), path: "core/arunika-engine/src/session/ui_mapper.rs".into(), line: 401, cluster: 1, summary: "Maps tool steps with input/output JSON for the chat UI.".into(), degree: 3, ..Default::default() },
        GraphNodeView { id: "n7".into(), label: "chat/mod.rs".into(), kind: "code".into(), path: "ui/src/panels/chat/mod.rs".into(), line: 1, cluster: 1, summary: "GPUI chat panel with collapsible tool steps and scrollbar.".into(), degree: 3, ..Default::default() },
        GraphNodeView { id: "n8".into(), label: "shell/mod.rs".into(), kind: "code".into(), path: "ui/src/shell/mod.rs".into(), line: 684, cluster: 1, summary: "Workstation shell listening for open_document_app events.".into(), degree: 2, ..Default::default() },
        GraphNodeView { id: "n9".into(), label: "daily_report.xlsx".into(), kind: "data".into(), path: "workspace/daily_report.xlsx".into(), line: 1, cluster: 2, summary: "Daily revenue spreadsheet edited via GridCraft / excel_com.".into(), degree: 2, ..Default::default() },
        GraphNodeView { id: "n10".into(), label: "invoices_2026.pdf".into(), kind: "doc".into(), path: "workspace/invoices_2026.pdf".into(), line: 1, cluster: 2, summary: "Monthly vendor invoices analyzed via PdfCraft.".into(), degree: 2, ..Default::default() },
        GraphNodeView { id: "n11".into(), label: "MEMORY.md".into(), kind: "doc".into(), path: ".arunika/MEMORY.md".into(), line: 1, cluster: 2, summary: "Curated workspace memory injected into system prompt.".into(), degree: 2, ..Default::default() },
        GraphNodeView { id: "n12".into(), label: "AGENTS.md".into(), kind: "doc".into(), path: "AGENTS.md".into(), line: 1, cluster: 2, summary: "Repository rules and zero-comment guidelines.".into(), degree: 1, ..Default::default() },
    ];
    let edges = vec![
        GraphEdgeView { source: "n1".into(), target: "n2".into(), kind: "calls".into(), weight: 1.0, confidence: "extracted".into(), origin: "parser".into(), evidence: None },
        GraphEdgeView { source: "n2".into(), target: "n3".into(), kind: "calls".into(), weight: 1.0, confidence: "extracted".into(), origin: "parser".into(), evidence: None },
        GraphEdgeView { source: "n2".into(), target: "n4".into(), kind: "reads".into(), weight: 0.9, confidence: "extracted".into(), origin: "parser".into(), evidence: None },
        GraphEdgeView { source: "n1".into(), target: "n5".into(), kind: "invokes".into(), weight: 0.8, confidence: "inferred".into(), origin: "resolver".into(), evidence: None },
        GraphEdgeView { source: "n1".into(), target: "n6".into(), kind: "emits".into(), weight: 0.9, confidence: "extracted".into(), origin: "parser".into(), evidence: None },
        GraphEdgeView { source: "n6".into(), target: "n7".into(), kind: "renders".into(), weight: 1.0, confidence: "extracted".into(), origin: "parser".into(), evidence: None },
        GraphEdgeView { source: "n5".into(), target: "n8".into(), kind: "event".into(), weight: 1.0, confidence: "extracted".into(), origin: "parser".into(), evidence: None },
        GraphEdgeView { source: "n8".into(), target: "n7".into(), kind: "hosts".into(), weight: 0.7, confidence: "extracted".into(), origin: "parser".into(), evidence: None },
        GraphEdgeView { source: "n5".into(), target: "n9".into(), kind: "opens".into(), weight: 0.8, confidence: "inferred".into(), origin: "resolver".into(), evidence: None },
        GraphEdgeView { source: "n10".into(), target: "n9".into(), kind: "feeds".into(), weight: 0.9, confidence: "inferred".into(), origin: "resolver".into(), evidence: None },
        GraphEdgeView { source: "n11".into(), target: "n2".into(), kind: "injects".into(), weight: 1.0, confidence: "extracted".into(), origin: "parser".into(), evidence: None },
        GraphEdgeView { source: "n12".into(), target: "n2".into(), kind: "instructs".into(), weight: 0.8, confidence: "extracted".into(), origin: "parser".into(), evidence: None },
        GraphEdgeView { source: "n4".into(), target: "n11".into(), kind: "references".into(), weight: 0.6, confidence: "inferred".into(), origin: "resolver".into(), evidence: None },
        GraphEdgeView { source: "n10".into(), target: "n6".into(), kind: "logs".into(), weight: 0.5, confidence: "inferred".into(), origin: "resolver".into(), evidence: None },
    ];
    let clusters = vec![
        GraphClusterView { id: 0, label: "Prompt & Context".into(), node_count: 4, top_nodes: vec!["agent_turn/mod.rs".into(), "context.rs".into()], summary: "System prompt assembly, SHA-256 deltas, and base rules.".into(), is_unconnected: false },
        GraphClusterView { id: 1, label: "UI & Document Apps".into(), node_count: 4, top_nodes: vec!["open_app.rs".into(), "ui_mapper.rs".into(), "chat/mod.rs".into()], summary: "Tool step mapping and Center Panel launching.".into(), is_unconnected: false },
        GraphClusterView { id: 2, label: "Docs & Memory".into(), node_count: 4, top_nodes: vec!["daily_report.xlsx".into(), "MEMORY.md".into()], summary: "Workspace documents, invoices, and curated memory files.".into(), is_unconnected: false },
    ];
    GraphSnapshot {
        version: 2,
        arunika_version: "0.1.0".into(),
        workspace_root: "Sample Preview".into(),
        nodes,
        edges,
        clusters,
        god_nodes: vec!["agent_turn/mod.rs".into(), "context.rs".into(), "ui_mapper.rs".into()],
        orphan_nodes: Vec::new(),
        summary_report: "# Sample Knowledge Graph\n\n- **12 nodes**, **14 edges**, **3 clusters**\n- **Hubs:** `agent_turn/mod.rs`, `context.rs`, `ui_mapper.rs`\n- Click **Rebuild Graph** once a workspace folder is open to replace this sample with live data.".into(),
        ..Default::default()
    }
}
