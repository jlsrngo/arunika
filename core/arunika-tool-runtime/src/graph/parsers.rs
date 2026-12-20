use super::{GraphEdge, GraphNode, ParsedFileFragment};
use regex::Regex;
use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;
use std::sync::OnceLock;

fn re_rs_fn() -> &'static Regex {
    static R: OnceLock<Regex> = OnceLock::new();
    R.get_or_init(|| {
        Regex::new(r"(?m)^\s*(?:pub(?:\([^)]*\))?\s+)?(?:async\s+)?(?:fn|struct|enum|trait)\s+([A-Za-z_][A-Za-z0-9_]*)")
            .unwrap()
    })
}

fn re_rs_use() -> &'static Regex {
    static R: OnceLock<Regex> = OnceLock::new();
    R.get_or_init(|| Regex::new(r"(?m)^\s*(?:pub\s+)?(?:use|mod)\s+([A-Za-z0-9_:]+)").unwrap())
}

fn re_ts_decl() -> &'static Regex {
    static R: OnceLock<Regex> = OnceLock::new();
    R.get_or_init(|| {
        Regex::new(r"(?m)^\s*(?:export\s+)?(?:default\s+)?(?:async\s+)?(?:function|class|interface|type)\s+([A-Za-z_][A-Za-z0-9_]*)")
            .unwrap()
    })
}

fn re_ts_import() -> &'static Regex {
    static R: OnceLock<Regex> = OnceLock::new();
    R.get_or_init(|| Regex::new(r#"(?m)(?:from|require\()\s*['"]([^'"]+)['"]"#).unwrap())
}

fn re_py_decl() -> &'static Regex {
    static R: OnceLock<Regex> = OnceLock::new();
    R.get_or_init(|| Regex::new(r"(?m)^(?:async\s+)?(?:def|class)\s+([A-Za-z_][A-Za-z0-9_]*)").unwrap())
}

fn re_py_import() -> &'static Regex {
    static R: OnceLock<Regex> = OnceLock::new();
    R.get_or_init(|| Regex::new(r"(?m)^\s*(?:from\s+([A-Za-z0-9_\.]+)\s+import|import\s+([A-Za-z0-9_\.]+))").unwrap())
}

fn re_sql_table() -> &'static Regex {
    static R: OnceLock<Regex> = OnceLock::new();
    R.get_or_init(|| {
        Regex::new(r"(?im)\bCREATE\s+TABLE\s+(?:IF\s+NOT\s+EXISTS\s+)?([A-Za-z_][A-Za-z0-9_\.]*)")
            .unwrap()
    })
}

fn re_sql_ref() -> &'static Regex {
    static R: OnceLock<Regex> = OnceLock::new();
    R.get_or_init(|| Regex::new(r"(?im)\b(?:REFERENCES|JOIN|FROM)\s+([A-Za-z_][A-Za-z0-9_\.]*)").unwrap())
}

fn re_wiki_link() -> &'static Regex {
    static R: OnceLock<Regex> = OnceLock::new();
    R.get_or_init(|| Regex::new(r"\[\[([^\[\]|]+)(?:\|[^\[\]]+)?\]\]").unwrap())
}

fn re_md_link() -> &'static Regex {
    static R: OnceLock<Regex> = OnceLock::new();
    R.get_or_init(|| Regex::new(r"\[[^\]]+\]\(([^)#\s]+)").unwrap())
}

fn re_file_mention() -> &'static Regex {
    static R: OnceLock<Regex> = OnceLock::new();
    R.get_or_init(|| {
        Regex::new(r"\b([A-Za-z0-9_\-]+\.(?:rs|ts|tsx|js|jsx|py|sql|md|pdf|docx|xlsx|pptx|csv|json|toml))\b")
            .unwrap()
    })
}

fn file_node_id(rel: &str) -> String {
    format!("file:{}", rel)
}

fn line_of_offset(text: &str, offset: usize) -> usize {
    text[..offset.min(text.len())].bytes().filter(|&b| b == b'\n').count() + 1
}

fn first_summary_line(text: &str, fallback: &str) -> String {
    for line in text.lines() {
        let t = line.trim().trim_start_matches('#').trim();
        if t.len() >= 12 && !t.starts_with("use ") && !t.starts_with("import ") && !t.starts_with("```") {
            return t.chars().take(120).collect();
        }
    }
    fallback.to_string()
}

fn classify_file_kind(ext: &str) -> &'static str {
    match ext {
        "rs" | "ts" | "tsx" | "js" | "jsx" | "py" => "code",
        "sql" | "csv" | "xlsx" | "json" | "toml" => "data",
        "md" | "txt" | "pdf" | "docx" | "pptx" => "doc",
        _ => "file",
    }
}

fn extract_document_text_lossy(path: &Path, ext: &str, bytes: &[u8]) -> String {
    let p_str = path.to_string_lossy();
    match ext {
        "pdf" => arunika_docs::build_pdf_map(&p_str, Some(8)).unwrap_or_default(),
        "docx" => arunika_docs::build_word_map(&p_str).unwrap_or_default(),
        "pptx" => arunika_docs::build_ppt_map(&p_str).unwrap_or_default(),
        "xlsx" => arunika_docs::build_excel_map(&p_str).unwrap_or_default(),
        _ => String::from_utf8_lossy(bytes).to_string(),
    }
}

pub fn parse_file_fragment(
    _root: &Path,
    full_path: &Path,
    rel: &str,
    bytes: &[u8],
) -> ParsedFileFragment {
    let ext = full_path
        .extension()
        .and_then(|s| s.to_str())
        .unwrap_or("")
        .to_ascii_lowercase();
    let label = full_path
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or(rel)
        .to_string();
    let fid = file_node_id(rel);
    let kind = classify_file_kind(&ext).to_string();
    let text = extract_document_text_lossy(full_path, &ext, bytes);
    let summary = first_summary_line(&text, &format!("{} file ({})", ext.to_uppercase(), rel));

    let mut nodes = vec![GraphNode {
        id: fid.clone(),
        label,
        kind,
        path: rel.to_string(),
        line: 1,
        cluster: 0,
        summary,
        degree: 0,
    }];
    let mut raw_refs: Vec<(String, String, String)> = Vec::new();
    let mut seen_syms: BTreeSet<String> = BTreeSet::new();

    match ext.as_str() {
        "rs" => {
            for cap in re_rs_fn().captures_iter(&text).take(16) {
                if let Some(m) = cap.get(1) {
                    let sym = m.as_str();
                    if seen_syms.insert(sym.to_string()) {
                        let sid = format!("sym:{}::{}", rel, sym);
                        let line = line_of_offset(&text, m.start());
                        nodes.push(GraphNode {
                            id: sid.clone(),
                            label: sym.to_string(),
                            kind: "symbol".to_string(),
                            path: rel.to_string(),
                            line,
                            cluster: 0,
                            summary: format!("Rust symbol `{}` in {}", sym, rel),
                            degree: 0,
                        });
                        raw_refs.push((fid.clone(), sid, "defines".to_string()));
                    }
                }
            }
            for cap in re_rs_use().captures_iter(&text).take(32) {
                if let Some(m) = cap.get(1) {
                    raw_refs.push((fid.clone(), m.as_str().to_string(), "imports".to_string()));
                }
            }
        }
        "ts" | "tsx" | "js" | "jsx" => {
            for cap in re_ts_decl().captures_iter(&text).take(16) {
                if let Some(m) = cap.get(1) {
                    let sym = m.as_str();
                    if seen_syms.insert(sym.to_string()) {
                        let sid = format!("sym:{}::{}", rel, sym);
                        let line = line_of_offset(&text, m.start());
                        nodes.push(GraphNode {
                            id: sid.clone(),
                            label: sym.to_string(),
                            kind: "symbol".to_string(),
                            path: rel.to_string(),
                            line,
                            cluster: 0,
                            summary: format!("JS/TS symbol `{}` in {}", sym, rel),
                            degree: 0,
                        });
                        raw_refs.push((fid.clone(), sid, "defines".to_string()));
                    }
                }
            }
            for cap in re_ts_import().captures_iter(&text).take(32) {
                if let Some(m) = cap.get(1) {
                    raw_refs.push((fid.clone(), m.as_str().to_string(), "imports".to_string()));
                }
            }
        }
        "py" => {
            for cap in re_py_decl().captures_iter(&text).take(16) {
                if let Some(m) = cap.get(1) {
                    let sym = m.as_str();
                    if seen_syms.insert(sym.to_string()) {
                        let sid = format!("sym:{}::{}", rel, sym);
                        let line = line_of_offset(&text, m.start());
                        nodes.push(GraphNode {
                            id: sid.clone(),
                            label: sym.to_string(),
                            kind: "symbol".to_string(),
                            path: rel.to_string(),
                            line,
                            cluster: 0,
                            summary: format!("Python symbol `{}` in {}", sym, rel),
                            degree: 0,
                        });
                        raw_refs.push((fid.clone(), sid, "defines".to_string()));
                    }
                }
            }
            for cap in re_py_import().captures_iter(&text).take(32) {
                if let Some(m) = cap.get(1).or_else(|| cap.get(2)) {
                    raw_refs.push((fid.clone(), m.as_str().to_string(), "imports".to_string()));
                }
            }
        }
        "sql" => {
            for cap in re_sql_table().captures_iter(&text).take(24) {
                if let Some(m) = cap.get(1) {
                    let tbl = m.as_str();
                    if seen_syms.insert(tbl.to_string()) {
                        let sid = format!("sym:{}::{}", rel, tbl);
                        let line = line_of_offset(&text, m.start());
                        nodes.push(GraphNode {
                            id: sid.clone(),
                            label: tbl.to_string(),
                            kind: "data".to_string(),
                            path: rel.to_string(),
                            line,
                            cluster: 0,
                            summary: format!("SQL table `{}` in {}", tbl, rel),
                            degree: 0,
                        });
                        raw_refs.push((fid.clone(), sid, "defines".to_string()));
                    }
                }
            }
            for cap in re_sql_ref().captures_iter(&text).take(32) {
                if let Some(m) = cap.get(1) {
                    raw_refs.push((fid.clone(), m.as_str().to_string(), "references".to_string()));
                }
            }
        }
        _ => {}
    }

    for cap in re_wiki_link().captures_iter(&text).take(30) {
        if let Some(m) = cap.get(1) {
            raw_refs.push((fid.clone(), m.as_str().trim().to_string(), "links_to".to_string()));
        }
    }
    for cap in re_md_link().captures_iter(&text).take(30) {
        if let Some(m) = cap.get(1) {
            let link = m.as_str().trim();
            if !link.starts_with("http://") && !link.starts_with("https://") && !link.starts_with("mailto:") {
                raw_refs.push((fid.clone(), link.to_string(), "links_to".to_string()));
            }
        }
    }
    for cap in re_file_mention().captures_iter(&text).take(25) {
        if let Some(m) = cap.get(1) {
            let hit = m.as_str().trim();
            if !rel.ends_with(hit) {
                raw_refs.push((fid.clone(), hit.to_string(), "references".to_string()));
            }
        }
    }

    ParsedFileFragment { nodes, raw_refs }
}

pub fn resolve_raw_refs(
    nodes: &[GraphNode],
    raw_refs: &[(String, String, String)],
) -> Vec<GraphEdge> {
    let mut id_set: BTreeSet<&str> = BTreeSet::new();
    let mut by_label: BTreeMap<String, Vec<String>> = BTreeMap::new();
    let mut by_stem: BTreeMap<String, Vec<String>> = BTreeMap::new();
    let mut by_path: BTreeMap<String, String> = BTreeMap::new();

    for n in nodes {
        id_set.insert(n.id.as_str());
        by_label
            .entry(n.label.to_lowercase())
            .or_default()
            .push(n.id.clone());
        if n.id.starts_with("file:") {
            by_path.insert(n.path.to_lowercase(), n.id.clone());
            if let Some(stem) = Path::new(&n.path).file_stem().and_then(|s| s.to_str()) {
                by_stem
                    .entry(stem.to_lowercase())
                    .or_default()
                    .push(n.id.clone());
            }
        }
    }

    let mut edges = Vec::new();
    for (src, target_raw, kind) in raw_refs {
        if !id_set.contains(src.as_str()) {
            continue;
        }
        if id_set.contains(target_raw.as_str()) {
            edges.push(GraphEdge {
                source: src.clone(),
                target: target_raw.clone(),
                kind: kind.clone(),
                weight: 1.0,
            });
            continue;
        }

        let clean = target_raw
            .trim()
            .trim_start_matches("./")
            .trim_start_matches("../")
            .replace('\\', "/");
        let lower = clean.to_lowercase();

        if let Some(tid) = by_path.get(&lower) {
            edges.push(GraphEdge {
                source: src.clone(),
                target: tid.clone(),
                kind: kind.clone(),
                weight: 1.0,
            });
            continue;
        }

        let last_seg = clean
            .rsplit(|c| c == '/' || c == ':' || c == '.')
            .find(|s| !s.is_empty())
            .unwrap_or(&clean)
            .to_lowercase();

        if let Some(targets) = by_label.get(&lower).or_else(|| by_label.get(&last_seg)) {
            if let Some(first) = targets.first() {
                edges.push(GraphEdge {
                    source: src.clone(),
                    target: first.clone(),
                    kind: kind.clone(),
                    weight: if targets.len() == 1 { 0.95 } else { 0.65 },
                });
                continue;
            }
        }

        if let Some(targets) = by_stem.get(&lower).or_else(|| by_stem.get(&last_seg)) {
            if targets.len() == 1 {
                edges.push(GraphEdge {
                    source: src.clone(),
                    target: targets[0].clone(),
                    kind: kind.clone(),
                    weight: 0.8,
                });
            }
        }
    }
    edges
}
