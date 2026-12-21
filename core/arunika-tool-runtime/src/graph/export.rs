use super::{GraphCluster, GraphEdge, GraphNode, WorkspaceGraph};
use arunika_contracts::memory::workspace_arunika_dir;
use std::collections::BTreeMap;
use std::path::PathBuf;

pub const GRAPH_REPORT_FILE_NAME: &str = "GRAPH_REPORT.md";
pub const GRAPH_HTML_FILE_NAME: &str = "graph.html";

pub fn graph_report_path(workspace_dir: &str) -> PathBuf {
    workspace_arunika_dir(workspace_dir).join(GRAPH_REPORT_FILE_NAME)
}

pub fn graph_html_path(workspace_dir: &str) -> PathBuf {
    workspace_arunika_dir(workspace_dir).join(GRAPH_HTML_FILE_NAME)
}

pub fn build_graph_report_markdown(
    workspace_dir: &str,
    nodes: &[GraphNode],
    edges: &[GraphEdge],
    clusters: &[GraphCluster],
    god_nodes: &[String],
    orphan_nodes: &[String],
    truncated: bool,
    skipped_files: &[String],
    ambiguous_calls: usize,
) -> String {
    let mut report = String::new();
    report.push_str("# Knowledge Graph Report\n\n");
    report.push_str(&format!(
        "- **Workspace:** `{}`\n- **Nodes:** {} | **Edges:** {} | **Clusters:** {}\n",
        workspace_dir,
        nodes.len(),
        edges.len(),
        clusters.len()
    ));
    let orphan_count = nodes.iter().filter(|n| n.degree == 0).count();
    let orphan_pct = if nodes.is_empty() {
        0
    } else {
        (orphan_count * 100) / nodes.len()
    };
    report.push_str(&format!(
        "- **Unconnected:** {} ({}%) | **Ambiguous calls:** {} | **Truncated:** {}\n",
        orphan_count, orphan_pct, ambiguous_calls, truncated
    ));
    if !skipped_files.is_empty() {
        report.push_str(&format!(
            "- **Skipped files:** {} ({})\n",
            skipped_files.len(),
            skipped_files.iter().take(5).cloned().collect::<Vec<_>>().join(", ")
        ));
    }

    if !god_nodes.is_empty() {
        report.push_str("\n## Key Hubs (God Nodes)\n");
        for g in god_nodes {
            report.push_str(&format!("- `{}`\n", g));
        }
    }

    if !clusters.is_empty() {
        report.push_str("\n## Main Clusters\n");
        for c in clusters {
            let marker = if c.is_unconnected { " [unconnected]" } else { "" };
            report.push_str(&format!(
                "- **{}**{} ({} nodes): {}\n",
                c.label,
                marker,
                c.node_count,
                c.top_nodes.join(", ")
            ));
        }
    }

    let node_by_id: BTreeMap<&str, &GraphNode> = nodes.iter().map(|n| (n.id.as_str(), n)).collect();
    let mut cross_edges: Vec<&GraphEdge> = edges
        .iter()
        .filter(|e| {
            if let (Some(a), Some(b)) = (node_by_id.get(e.source.as_str()), node_by_id.get(e.target.as_str())) {
                a.cluster != b.cluster
            } else {
                false
            }
        })
        .collect();
    cross_edges.sort_by(|a, b| {
        a.weight
            .partial_cmp(&b.weight)
            .unwrap_or(std::cmp::Ordering::Equal)
            .then_with(|| a.source.cmp(&b.source))
            .then_with(|| a.target.cmp(&b.target))
    });

    if !cross_edges.is_empty() {
        report.push_str("\n## Surprising Cross-Cluster Connections\n");
        for e in cross_edges.iter().take(8) {
            let src = node_by_id.get(e.source.as_str()).map(|n| n.effective_label()).unwrap_or(&e.source);
            let dst = node_by_id.get(e.target.as_str()).map(|n| n.effective_label()).unwrap_or(&e.target);
            report.push_str(&format!(
                "- `{}` --[{} | {} | {}]--> `{}`\n",
                src,
                e.kind,
                e.confidence.as_str(),
                e.origin.as_str(),
                dst
            ));
        }
    }

    if !orphan_nodes.is_empty() {
        report.push_str("\n## Unconnected Files\n");
        for o in orphan_nodes.iter().take(12) {
            report.push_str(&format!("- `{}`\n", o));
        }
    }

    let mut questions = Vec::new();
    for g in god_nodes.iter().take(4) {
        questions.push(format!("What components depend on `{}`?", g));
    }
    for e in cross_edges.iter().take(4) {
        let src = node_by_id.get(e.source.as_str()).map(|n| n.effective_label()).unwrap_or(&e.source);
        let dst = node_by_id.get(e.target.as_str()).map(|n| n.effective_label()).unwrap_or(&e.target);
        questions.push(format!("Why does `{}` connect to `{}` via `{}`?", src, dst, e.kind));
    }
    if questions.len() < 5 && !clusters.is_empty() {
        for c in clusters.iter().take(5 - questions.len()) {
            questions.push(format!("What is the main responsibility of cluster `{}`?", c.label));
        }
    }
    if !questions.is_empty() {
        report.push_str("\n## Suggested Questions\n");
        for q in questions.iter().take(10) {
            report.push_str(&format!("- {}\n", q));
        }
    }

    report
}

pub fn export_graph_report(workspace_dir: &str, graph: &WorkspaceGraph) -> Result<PathBuf, String> {
    let path = graph_report_path(workspace_dir);
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent).map_err(|e| e.to_string())?;
    }
    std::fs::write(&path, &graph.summary_report).map_err(|e| e.to_string())?;
    Ok(path)
}

pub fn render_graph_html(graph: &WorkspaceGraph) -> String {
    let nodes_json = serde_json::to_string(&graph.nodes).unwrap_or_else(|_| "[]".to_string());
    let edges_json = serde_json::to_string(&graph.edges).unwrap_or_else(|_| "[]".to_string());
    let safe_nodes = nodes_json.replace("</", "<\\/");
    let safe_edges = edges_json.replace("</", "<\\/");
    format!(
        r#"<!doctype html>
<html lang="en">
<head>
<meta charset="utf-8">
<title>Arunika Knowledge Graph</title>
<style>
body{{margin:0;background:#111318;color:#e5e7eb;font-family:system-ui,-apple-system,sans-serif;display:flex;flex-direction:column;height:100vh}}
header{{padding:10px 16px;border-bottom:1px solid #272b36;display:flex;gap:16px;align-items:center;font-size:13px}}
canvas{{flex:1;width:100%;display:block}}
.meta{{color:#9ca3af;font-size:12px}}
</style>
</head>
<body>
<header>
<strong>Arunika Knowledge Graph</strong>
<span class="meta">Nodes: {} | Edges: {} | Clusters: {}</span>
<span class="meta">Solid = extracted | Dashed = inferred</span>
</header>
<canvas id="c"></canvas>
<script>
const nodes = {};
const edges = {};
const canvas = document.getElementById('c');
const ctx = canvas.getContext('2d');
function draw() {{
  canvas.width = window.innerWidth;
  canvas.height = Math.max(300, window.innerHeight - 44);
  const cx = canvas.width / 2;
  const cy = canvas.height / 2;
  const r = Math.min(cx, cy) * 0.72;
  const pos = {{}};
  nodes.forEach((n, i) => {{
    const a = (i / Math.max(1, nodes.length)) * Math.PI * 2 - Math.PI / 2;
    pos[n.id] = [cx + r * Math.cos(a), cy + r * Math.sin(a)];
  }});
  ctx.clearRect(0, 0, canvas.width, canvas.height);
  edges.forEach(e => {{
    const p0 = pos[e.source], p1 = pos[e.target];
    if (!p0 || !p1) return;
    ctx.beginPath();
    ctx.setLineDash(e.confidence === 'inferred' ? [5, 4] : []);
    ctx.strokeStyle = e.confidence === 'inferred' ? '#6b7280' : '#60a5fa';
    ctx.lineWidth = e.confidence === 'inferred' ? 1 : 1.6;
    ctx.moveTo(p0[0], p0[1]);
    ctx.lineTo(p1[0], p1[1]);
    ctx.stroke();
  }});
  ctx.setLineDash([]);
  nodes.forEach(n => {{
    const p = pos[n.id];
    ctx.fillStyle = n.kind === 'rationale' ? '#a855f7' : n.kind === 'data' ? '#22c55e' : n.kind === 'doc' ? '#f59e0b' : '#3b82f6';
    ctx.beginPath();
    ctx.arc(p[0], p[1], 6, 0, Math.PI * 2);
    ctx.fill();
    ctx.fillStyle = '#e5e7eb';
    ctx.font = '11px sans-serif';
    ctx.fillText(n.display_label || n.label, p[0] + 9, p[1] + 4);
  }});
}}
window.addEventListener('resize', draw);
draw();
</script>
</body>
</html>
"#,
        graph.nodes.len(),
        graph.edges.len(),
        graph.clusters.len(),
        safe_nodes,
        safe_edges
    )
}

pub fn export_graph_html(workspace_dir: &str, graph: &WorkspaceGraph) -> Result<PathBuf, String> {
    let path = graph_html_path(workspace_dir);
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent).map_err(|e| e.to_string())?;
    }
    std::fs::write(&path, render_graph_html(graph)).map_err(|e| e.to_string())?;
    Ok(path)
}
