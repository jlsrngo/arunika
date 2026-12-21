use arunika_grid::{export_xlsx_bytes, CellRef, GridModel, GridValue};
use arunika_tool_runtime::graph::{build_or_update_graph, tools::execute_graph_tool, WorkspaceGraph};
use serde_json::Value;
use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};

fn copy_dir_recursive(src: &Path, dst: &Path) {
    std::fs::create_dir_all(dst).unwrap();
    for entry in std::fs::read_dir(src).unwrap().flatten() {
        let p = entry.path();
        let target = dst.join(entry.file_name());
        if p.is_dir() {
            copy_dir_recursive(&p, &target);
        } else if entry.file_name() != "generated_docs.json" {
            std::fs::copy(&p, &target).unwrap();
        }
    }
}

fn build_eval_workspace(tag: &str) -> PathBuf {
    let fixture_root = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests")
        .join("fixtures")
        .join("graph-eval");
    let temp = std::env::temp_dir().join(format!(
        "arunika-graph-eval-{}-{}",
        tag,
        arunika_contracts::paths::now_ms()
    ));
    let _ = std::fs::remove_dir_all(&temp);
    copy_dir_recursive(&fixture_root.join("code"), &temp.join("code"));
    copy_dir_recursive(&fixture_root.join("docs"), &temp.join("docs"));

    let gen_raw = std::fs::read_to_string(fixture_root.join("docs").join("generated_docs.json")).unwrap();
    let gen: Value = serde_json::from_str(&gen_raw).unwrap();
    if let Some(arr) = gen.get("docx").and_then(|v| v.as_array()) {
        for item in arr {
            let name = item["name"].as_str().unwrap();
            let md = item["markdown"].as_str().unwrap();
            let bytes = arunika_docs::create_docx_from_markdown(md).unwrap();
            let dst = temp.join(name);
            std::fs::create_dir_all(dst.parent().unwrap()).unwrap();
            std::fs::write(dst, bytes).unwrap();
        }
    }
    if let Some(arr) = gen.get("xlsx").and_then(|v| v.as_array()) {
        for item in arr {
            let name = item["name"].as_str().unwrap();
            let mut model = GridModel::new("Sheet1", 20, 10);
            if let Some(rows) = item.get("rows").and_then(|v| v.as_array()) {
                for (r_idx, row) in rows.iter().enumerate() {
                    if let Some(cells) = row.as_array() {
                        for (c_idx, cell) in cells.iter().enumerate() {
                            let val = cell.as_str().unwrap_or("");
                            model.set_cell(
                                CellRef::new(r_idx as u32, c_idx as u32),
                                GridValue::Text(val.into()),
                            );
                        }
                    }
                }
            }
            let bytes = export_xlsx_bytes(&model).unwrap();
            let dst = temp.join(name);
            std::fs::create_dir_all(dst.parent().unwrap()).unwrap();
            std::fs::write(dst, bytes).unwrap();
        }
    }
    temp
}

fn edge_precision_recall(
    graph: &WorkspaceGraph,
    expected: &[(String, String, String)],
    kind: &str,
) -> (f64, f64, usize, usize, usize) {
    let exp_set: BTreeSet<(&str, &str)> = expected
        .iter()
        .filter(|(k, _, _)| k == kind)
        .map(|(_, s, t)| (s.as_str(), t.as_str()))
        .collect();
    let got_set: BTreeSet<(&str, &str)> = graph
        .edges
        .iter()
        .filter(|e| e.kind == kind)
        .map(|e| (e.source.as_str(), e.target.as_str()))
        .collect();
    let tp = exp_set.intersection(&got_set).count();
    let precision = if got_set.is_empty() {
        0.0
    } else {
        tp as f64 / got_set.len() as f64
    };
    let recall = if exp_set.is_empty() {
        0.0
    } else {
        tp as f64 / exp_set.len() as f64
    };
    (precision, recall, tp, got_set.len(), exp_set.len())
}

fn read_source_chars(ws: &Path, rel: &str) -> usize {
    let full = ws.join(rel);
    let ext = full
        .extension()
        .and_then(|s| s.to_str())
        .unwrap_or("")
        .to_ascii_lowercase();
    let p_str = full.to_string_lossy();
    match ext.as_str() {
        "docx" => arunika_docs::build_word_map(&p_str).map(|s| s.chars().count()).unwrap_or(0),
        "xlsx" => arunika_docs::build_excel_map(&p_str).map(|s| s.chars().count()).unwrap_or(0),
        _ => std::fs::read_to_string(&full).map(|s| s.chars().count()).unwrap_or(0),
    }
}

#[test]
fn graph_eval_metrics_report() {
    let fixture_root = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests")
        .join("fixtures")
        .join("graph-eval");
    let ws = build_eval_workspace("base");
    let ws_str = ws.to_string_lossy().to_string();

    let t0 = std::time::Instant::now();
    let (graph, stats) = build_or_update_graph(&ws_str, true).unwrap();
    let elapsed_ms = t0.elapsed().as_secs_f64() * 1000.0;

    let exp_raw = std::fs::read_to_string(fixture_root.join("expected_edges.json")).unwrap();
    let exp_json: Value = serde_json::from_str(&exp_raw).unwrap();
    let expected: Vec<(String, String, String)> = exp_json["edges"]
        .as_array()
        .unwrap()
        .iter()
        .map(|e| {
            (
                e["kind"].as_str().unwrap().to_string(),
                e["source"].as_str().unwrap().to_string(),
                e["target"].as_str().unwrap().to_string(),
            )
        })
        .collect();

    let mut pr_lines = BTreeMap::new();
    for kind in ["imports", "calls", "inherits", "mixes_in"] {
        let (p, r, tp, got, exp) = edge_precision_recall(&graph, &expected, kind);
        let exp_set: BTreeSet<(&str, &str)> = expected
            .iter()
            .filter(|(k, _, _)| k == kind)
            .map(|(_, s, t)| (s.as_str(), t.as_str()))
            .collect();
        let got_set: BTreeSet<(&str, &str)> = graph
            .edges
            .iter()
            .filter(|e| e.kind == kind)
            .map(|e| (e.source.as_str(), e.target.as_str()))
            .collect();
        let mut detail = format!("{kind}: precision={p:.3} recall={r:.3} (tp={tp}, got={got}, exp={exp})");
        for (s, t) in exp_set.difference(&got_set) {
            detail.push_str(&format!("\n  MISS: {s} -> {t}"));
        }
        for (s, t) in got_set.difference(&exp_set) {
            detail.push_str(&format!("\n  EXTRA: {s} -> {t}"));
        }
        pr_lines.insert(kind, detail);
    }

    let q_raw = std::fs::read_to_string(fixture_root.join("questions.json")).unwrap();
    let questions: Vec<Value> = serde_json::from_str(&q_raw).unwrap();
    let mut code_hits = 0usize;
    let mut code_total = 0usize;
    let mut doc_hits = 0usize;
    let mut doc_total = 0usize;
    let mut tool_chars = 0usize;
    let mut raw_chars = 0usize;

    for q in &questions {
        let group = q["group"].as_str().unwrap();
        let tool = q["tool"].as_str().unwrap();
        let args = &q["args"];
        let top_k = q["top_k"].as_u64().unwrap_or(5) as usize;
        let expected_paths: Vec<&str> = q["expected"]
            .as_array()
            .unwrap()
            .iter()
            .map(|v| v.as_str().unwrap())
            .collect();
        let res = execute_graph_tool(tool, &ws_str, args);
        let res_str = serde_json::to_string(&res).unwrap();
        tool_chars += res_str.chars().count();
        for sf in q["source_files"].as_array().unwrap() {
            raw_chars += read_source_chars(&ws, sf.as_str().unwrap());
        }

        let got_paths: Vec<String> = res
            .get("results")
            .and_then(|v| v.as_array())
            .map(|arr| {
                arr.iter()
                    .take(top_k)
                    .filter_map(|item| item.get("path").and_then(|p| p.as_str()).map(|s| s.to_string()))
                    .collect()
            })
            .unwrap_or_default();

        let matched = expected_paths
            .iter()
            .filter(|ep| got_paths.iter().any(|gp| gp == **ep))
            .count();
        if group == "code" {
            code_hits += matched;
            code_total += expected_paths.len();
        } else {
            doc_hits += matched;
            doc_total += expected_paths.len();
        }
    }

    let code_recall = if code_total == 0 { 0.0 } else { code_hits as f64 / code_total as f64 };
    let doc_recall = if doc_total == 0 { 0.0 } else { doc_hits as f64 / doc_total as f64 };
    let ratio = if raw_chars == 0 { 0.0 } else { tool_chars as f64 / raw_chars as f64 };

    println!("=== GRAPH EVAL REPORT ===");
    println!(
        "files={} nodes={} edges={} orphans={} clusters={} build_ms={:.1}",
        stats.total_files,
        graph.nodes.len(),
        graph.edges.len(),
        graph.orphan_nodes.len(),
        graph.clusters.len(),
        elapsed_ms
    );
    for line in pr_lines.values() {
        println!("{}", line);
    }
    println!(
        "recall@k: code={:.3} ({}/{}) doc={:.3} ({}/{})",
        code_recall, code_hits, code_total, doc_recall, doc_hits, doc_total
    );
    println!(
        "context: tool_chars={} raw_chars={} ratio={:.2}x",
        tool_chars, raw_chars, ratio
    );

    assert!(graph.nodes.len() >= 20);
    let _ = std::fs::remove_dir_all(&ws);
}

#[test]
fn graph_eval_semantic_stub_improves_doc_recall_and_reduces_orphans() {
    use arunika_tool_runtime::graph::semantic::run_semantic_extraction;
    let ws = build_eval_workspace("semantic");
    let ws_str = ws.to_string_lossy().to_string();
    let (mut graph, _) = build_or_update_graph(&ws_str, true).unwrap();
    let before_orphans = graph.nodes.iter().filter(|n| n.degree == 0 && n.id.starts_with("file:")).count();

    let mut docs = Vec::new();
    for n in &graph.nodes {
        if n.id.starts_with("file:docs/") {
            let full = ws.join(&n.path);
            let ext = full.extension().and_then(|s| s.to_str()).unwrap_or("").to_ascii_lowercase();
            let p_str = full.to_string_lossy();
            let text = match ext.as_str() {
                "docx" => arunika_docs::build_word_map(&p_str).unwrap_or_default(),
                "xlsx" => arunika_docs::build_excel_map(&p_str).unwrap_or_default(),
                _ => std::fs::read_to_string(&full).unwrap_or_default(),
            };
            docs.push((n.id.clone(), text));
        }
    }

    let patterns = [
        ("vendor", "PT Maju Jaya"),
        ("vendor", "Maju Jaya, PT"),
        ("vendor", "CV Sumber Makmur"),
        ("vendor", "Sumber Makmur CV"),
        ("vendor", "PT Nusantara Karya"),
        ("vendor", "Nusantara Karya, PT"),
        ("document_no", "INV-2026-101"),
        ("document_no", "INV-2026-102"),
        ("document_no", "INV-2026-103"),
        ("account", "5101-PRINT"),
        ("account", "5102-LOG"),
        ("account", "5103-MAINT"),
    ];

    let sem = run_semantic_extraction(&ws_str, true, &docs, |chunk| {
        let mut ents = Vec::new();
        for (kind, name) in patterns {
            if chunk.contains(name) {
                ents.push(serde_json::json!({ "type": kind, "name": name, "evidence": name }));
            }
        }
        Ok(serde_json::json!({ "entities": ents, "relations": [] }).to_string())
    });

    graph.nodes.extend(sem.nodes);
    graph.edges.extend(sem.edges);
    let mut dummy_algo = String::new();
    let _ = arunika_tool_runtime::graph::analysis::finalize_graph_analysis_with_algo(
        &mut graph.nodes,
        &mut graph.edges,
        &ws_str,
        "auto",
        false,
        &[],
        0,
        &mut dummy_algo,
    )
    .unwrap();
    let after_orphans = graph.nodes.iter().filter(|n| n.degree == 0 && n.id.starts_with("file:")).count();

    let fixture_root = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests")
        .join("fixtures")
        .join("graph-eval");
    let q_raw = std::fs::read_to_string(fixture_root.join("questions.json")).unwrap();
    let questions: Vec<Value> = serde_json::from_str(&q_raw).unwrap();
    let mut doc_hits = 0usize;
    let mut doc_total = 0usize;
    for q in questions.iter().filter(|q| q["group"] == "doc") {
        let query = q["args"]["query"].as_str().unwrap();
        let top_k = q["top_k"].as_u64().unwrap_or(5) as usize;
        let expected_paths: Vec<&str> = q["expected"].as_array().unwrap().iter().map(|v| v.as_str().unwrap()).collect();
        let (hits, sub_nodes, _, _) = arunika_tool_runtime::graph::analysis::query_subgraph(&graph, query, top_k, 2, 4000);
        let mut got_paths: BTreeSet<String> = hits.iter().map(|h| h.path.clone()).collect();
        for sn in &sub_nodes {
            if sn.id.starts_with("file:") {
                got_paths.insert(sn.path.clone());
            }
        }
        doc_hits += expected_paths.iter().filter(|ep| got_paths.contains(**ep)).count();
        doc_total += expected_paths.len();
    }
    let doc_recall = doc_hits as f64 / doc_total.max(1) as f64;
    println!(
        "SEMANTIC_EVAL before_doc_orphans={before_orphans} after_doc_orphans={after_orphans} sem_entities={} sem_edges={} doc_recall@k={doc_recall:.3} ({doc_hits}/{doc_total})",
        graph.nodes.iter().filter(|n| n.kind == "entity").count(),
        graph.edges.iter().filter(|e| e.origin == arunika_tool_runtime::graph::EdgeOrigin::Llm).count()
    );
    assert!(after_orphans <= before_orphans);
    assert!(doc_recall > 0.5, "expected semantic doc recall > 0.5, got {doc_recall:.3}");
    let _ = std::fs::remove_dir_all(&ws);
}
