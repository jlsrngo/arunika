use super::{
    CitationRef, EdgeConfidence, EdgeOrigin, GraphEdge, GraphNode, ParsedFileFragment,
};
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

#[derive(Debug, Clone)]
pub struct KnownFileEntry {
    pub id: String,
    pub rel: String,
    pub file_name: String,
    pub stem: String,
}

fn re_file_mention() -> &'static Regex {
    static R: OnceLock<Regex> = OnceLock::new();
    R.get_or_init(|| {
        Regex::new(r"\b([A-Za-z0-9_\-]+\.(?:rs|ts|tsx|js|jsx|py|sql|md|txt|pdf|docx|xlsx|pptx|csv|json|toml))\b")
            .unwrap()
    })
}

fn is_known_file_ext(lower: &str) -> bool {
    let Some((_, ext)) = lower.rsplit_once('.') else {
        return false;
    };
    matches!(
        ext,
        "rs" | "ts"
            | "tsx"
            | "js"
            | "jsx"
            | "py"
            | "sql"
            | "md"
            | "txt"
            | "pdf"
            | "docx"
            | "xlsx"
            | "pptx"
            | "csv"
            | "json"
            | "toml"
    )
}

fn contains_with_boundary(haystack_lower: &str, needle_lower: &str) -> bool {
    if needle_lower.is_empty() {
        return false;
    }
    let mut start = 0;
    while let Some(pos) = haystack_lower[start..].find(needle_lower) {
        let abs_start = start + pos;
        let abs_end = abs_start + needle_lower.len();
        let before_ok = haystack_lower[..abs_start]
            .chars()
            .next_back()
            .map(|c| !c.is_ascii_alphanumeric())
            .unwrap_or(true);
        let after_ok = haystack_lower[abs_end..]
            .chars()
            .next()
            .map(|c| !c.is_ascii_alphanumeric())
            .unwrap_or(true);
        if before_ok && after_ok {
            return true;
        }
        start = abs_start + needle_lower.len().max(1);
        if !haystack_lower.is_char_boundary(start) {
            break;
        }
    }
    false
}

fn is_specific_stem(stem_lower: &str) -> bool {
    stem_lower.len() >= 6
        && stem_lower
            .chars()
            .any(|c| c == '-' || c == '_' || c == ' ' || c.is_ascii_digit())
}

fn common_dir_depth(a_rel: &str, b_rel: &str) -> usize {
    let a_parts: Vec<&str> = a_rel.split('/').collect();
    let b_parts: Vec<&str> = b_rel.split('/').collect();
    let a_dir = &a_parts[..a_parts.len().saturating_sub(1)];
    let b_dir = &b_parts[..b_parts.len().saturating_sub(1)];
    a_dir
        .iter()
        .zip(b_dir.iter())
        .take_while(|(x, y)| x.eq_ignore_ascii_case(y))
        .count()
}

fn extract_known_file_mentions(
    src_fid: &str,
    src_rel: &str,
    text: &str,
    known_files: &[KnownFileEntry],
    out: &mut Vec<(String, String, String)>,
) {
    if known_files.is_empty() || text.is_empty() {
        return;
    }
    let hay = text.to_ascii_lowercase();
    let mut best_by_name: BTreeMap<&str, (&KnownFileEntry, usize)> = BTreeMap::new();
    let mut stem_counts: BTreeMap<&str, usize> = BTreeMap::new();
    for entry in known_files {
        if !entry.stem.is_empty() {
            *stem_counts.entry(entry.stem.as_str()).or_insert(0) += 1;
        }
        if entry.id == src_fid {
            continue;
        }
        let depth = common_dir_depth(src_rel, &entry.rel);
        match best_by_name.get(entry.file_name.as_str()) {
            Some((_, prev_depth)) if *prev_depth >= depth => {}
            _ => {
                best_by_name.insert(entry.file_name.as_str(), (entry, depth));
            }
        }
    }

    let mut matched_ids: BTreeSet<String> = BTreeSet::new();
    for (fname, (entry, _)) in best_by_name {
        if contains_with_boundary(&hay, fname) && matched_ids.insert(entry.id.clone()) {
            out.push((src_fid.to_string(), entry.id.clone(), "references".to_string()));
        }
    }

    for entry in known_files {
        if entry.id == src_fid || matched_ids.contains(&entry.id) {
            continue;
        }
        let is_unique_stem = stem_counts.get(entry.stem.as_str()).copied().unwrap_or(0) == 1;
        if is_unique_stem
            && is_specific_stem(&entry.stem)
            && contains_with_boundary(&hay, &entry.stem)
            && matched_ids.insert(entry.id.clone())
        {
            out.push((src_fid.to_string(), entry.id.clone(), "references".to_string()));
        }
    }
}

fn file_node_id(rel: &str) -> String {
    format!("file:{}", rel)
}

fn line_of_offset(text: &str, offset: usize) -> usize {
    text[..offset.min(text.len())].bytes().filter(|&b| b == b'\n').count() + 1
}

pub fn first_summary_line_pub(text: &str, fallback: &str) -> String {
    first_summary_line(text, fallback)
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
        "rs" | "ts" | "tsx" | "js" | "jsx" | "py" | "go" | "java" | "c" | "h" | "cpp" | "cc"
        | "cxx" | "hpp" | "hh" | "hxx" | "cs" | "rb" | "php" => "code",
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
    root: &Path,
    full_path: &Path,
    rel: &str,
    bytes: &[u8],
) -> ParsedFileFragment {
    parse_file_fragment_with_known(root, full_path, rel, bytes, &[])
}

fn re_citation() -> &'static Regex {
    static R: OnceLock<Regex> = OnceLock::new();
    R.get_or_init(|| Regex::new(r"\b(ADR-\d+|RFC[\s-]\d+|#\d+)\b").unwrap())
}

pub fn extract_citations(source_id: &str, text: &str) -> Vec<CitationRef> {
    let mut out = Vec::new();
    let mut seen = BTreeSet::new();
    for cap in re_citation().captures_iter(text).take(30) {
        let Some(m) = cap.get(1) else {
            continue;
        };
        let raw = m.as_str().trim();
        let lower = raw.to_ascii_lowercase();
        let token = if let Some(num) = lower.strip_prefix("adr-") {
            let trimmed = num.trim_start_matches('0');
            format!("adr-{}", if trimmed.is_empty() { "0" } else { trimmed })
        } else if let Some(num) = lower.strip_prefix("rfc-").or_else(|| lower.strip_prefix("rfc ")) {
            let trimmed = num.trim_start_matches('0');
            format!("rfc-{}", if trimmed.is_empty() { "0" } else { trimmed })
        } else {
            continue;
        };
        if seen.insert(token.clone()) {
            out.push(CitationRef {
                source_id: source_id.to_string(),
                token,
                evidence: raw.to_string(),
            });
        }
    }
    out
}

pub fn parse_file_fragment_with_known(
    _root: &Path,
    full_path: &Path,
    rel: &str,
    bytes: &[u8],
    known_files: &[KnownFileEntry],
) -> ParsedFileFragment {
    let ext = full_path
        .extension()
        .and_then(|s| s.to_str())
        .unwrap_or("")
        .to_ascii_lowercase();

    #[cfg(feature = "graph-ast")]
    if let Some(lang_id) = super::ast::detect_lang(&ext) {
        if let Ok(mut frag) = super::ast::parse_code_ast(full_path, rel, bytes, lang_id) {
            let text = String::from_utf8_lossy(bytes);
            let fid = file_node_id(rel);
            extract_known_file_mentions(&fid, rel, &text, known_files, &mut frag.raw_refs);
            return frag;
        }
    }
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
        label: label.clone(),
        display_label: label,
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
                            display_label: sym.to_string(),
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
                            display_label: sym.to_string(),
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
                            display_label: sym.to_string(),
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
                            display_label: tbl.to_string(),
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
    extract_known_file_mentions(&fid, rel, &text, known_files, &mut raw_refs);
    let citations = extract_citations(&fid, &text);

    let mut rationale_edges = Vec::new();
    for (idx, line) in text.lines().enumerate() {
        let t = line.trim();
        let stripped = t
            .trim_start_matches("///")
            .trim_start_matches("//!")
            .trim_start_matches("//")
            .trim_start_matches('#')
            .trim();
        let upper = stripped.to_ascii_uppercase();
        for tag in ["NOTE:", "WHY:", "HACK:", "DECISION:"] {
            if upper.starts_with(tag) && stripped.len() > tag.len() {
                let body: String = stripped[tag.len()..].trim().chars().take(160).collect();
                if !body.is_empty() {
                    let rid = format!("rat:{}::L{}", rel, idx + 1);
                    let rlabel = format!("{} {}", tag, body.chars().take(40).collect::<String>());
                    nodes.push(GraphNode {
                        id: rid.clone(),
                        label: rlabel.clone(),
                        display_label: rlabel,
                        kind: "rationale".to_string(),
                        path: rel.to_string(),
                        line: idx + 1,
                        cluster: 0,
                        summary: format!("{} {}", tag, body),
                        degree: 0,
                    });
                    rationale_edges.push(GraphEdge::with_meta(
                        rid,
                        fid.clone(),
                        "explains".to_string(),
                        1.0,
                        EdgeConfidence::Extracted,
                        EdgeOrigin::Parser,
                        None,
                    ));
                }
                break;
            }
        }
    }

    ParsedFileFragment {
        nodes,
        raw_refs,
        imports: Vec::new(),
        calls: Vec::new(),
        inherits: Vec::new(),
        rationale_edges,
        citations,
    }
}

pub fn resolve_raw_refs(
    nodes: &[GraphNode],
    raw_refs: &[(String, String, String)],
) -> Vec<GraphEdge> {
    let mut id_set: BTreeSet<&str> = BTreeSet::new();
    let mut path_by_id: BTreeMap<&str, &str> = BTreeMap::new();
    let mut by_label: BTreeMap<String, Vec<String>> = BTreeMap::new();
    let mut by_stem: BTreeMap<String, Vec<String>> = BTreeMap::new();
    let mut by_path: BTreeMap<String, String> = BTreeMap::new();

    for n in nodes {
        id_set.insert(n.id.as_str());
        path_by_id.insert(n.id.as_str(), n.path.as_str());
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

    let pick_closest = |src_id: &str, candidates: &[String]| -> Option<String> {
        let src_path = path_by_id.get(src_id).copied().unwrap_or("");
        candidates
            .iter()
            .filter(|id| id.as_str() != src_id)
            .max_by_key(|id| {
                let target_path = path_by_id.get(id.as_str()).copied().unwrap_or("");
                common_dir_depth(src_path, target_path)
            })
            .cloned()
    };

    let mut edges = Vec::new();
    for (src, target_raw, kind) in raw_refs {
        if !id_set.contains(src.as_str()) {
            continue;
        }
        if id_set.contains(target_raw.as_str()) {
            let (conf, orig) = if kind == "references" {
                (EdgeConfidence::Inferred, EdgeOrigin::Resolver)
            } else {
                (EdgeConfidence::Extracted, EdgeOrigin::Parser)
            };
            edges.push(GraphEdge::with_meta(
                src.clone(),
                target_raw.clone(),
                kind.clone(),
                1.0,
                conf,
                orig,
                Some(target_raw.clone()),
            ));
            continue;
        }

        let clean = target_raw
            .trim()
            .trim_start_matches("./")
            .trim_start_matches("../")
            .replace('\\', "/");
        let lower = clean.to_lowercase();

        if let Some(tid) = by_path.get(&lower) {
            edges.push(GraphEdge::with_meta(
                src.clone(),
                tid.clone(),
                kind.clone(),
                1.0,
                EdgeConfidence::Extracted,
                EdgeOrigin::Resolver,
                Some(target_raw.clone()),
            ));
            continue;
        }

        let file_seg = clean
            .rsplit('/')
            .next()
            .unwrap_or(&clean)
            .to_lowercase();
        let last_seg = if is_known_file_ext(&file_seg) {
            file_seg.clone()
        } else {
            clean
                .rsplit(|c| c == '/' || c == ':' || c == '.')
                .find(|s| !s.is_empty())
                .unwrap_or(&clean)
                .to_lowercase()
        };

        if let Some(targets) = by_label
            .get(&lower)
            .or_else(|| by_label.get(&file_seg))
            .or_else(|| by_label.get(&last_seg))
        {
            if let Some(chosen) = pick_closest(src, targets) {
                let conf = if kind == "calls" || kind == "references" || targets.len() > 1 {
                    EdgeConfidence::Inferred
                } else {
                    EdgeConfidence::Extracted
                };
                edges.push(GraphEdge::with_meta(
                    src.clone(),
                    chosen,
                    kind.clone(),
                    if targets.len() == 1 { 0.95 } else { 0.65 },
                    conf,
                    EdgeOrigin::Resolver,
                    Some(target_raw.clone()),
                ));
                continue;
            }
        }

        if let Some(targets) = by_stem.get(&lower).or_else(|| by_stem.get(&last_seg)) {
            if targets.len() == 1 {
                edges.push(GraphEdge::with_meta(
                    src.clone(),
                    targets[0].clone(),
                    kind.clone(),
                    0.8,
                    EdgeConfidence::Inferred,
                    EdgeOrigin::Resolver,
                    Some(target_raw.clone()),
                ));
            }
        }
    }
    edges
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn extracts_txt_and_spaced_filename_mentions_without_false_positives() {
        let known = vec![
            KnownFileEntry {
                id: "file:LIVING-MEMORY.txt".to_string(),
                rel: "LIVING-MEMORY.txt".to_string(),
                file_name: "living-memory.txt".to_string(),
                stem: "living-memory".to_string(),
            },
            KnownFileEntry {
                id: "file:REKAP 9-2026.xlsx".to_string(),
                rel: "REKAP 9-2026.xlsx".to_string(),
                file_name: "rekap 9-2026.xlsx".to_string(),
                stem: "rekap 9-2026".to_string(),
            },
            KnownFileEntry {
                id: "file:REKAP 10-2026.xlsx".to_string(),
                rel: "REKAP 10-2026.xlsx".to_string(),
                file_name: "rekap 10-2026.xlsx".to_string(),
                stem: "rekap 10-2026".to_string(),
            },
            KnownFileEntry {
                id: "file:ORDER.txt".to_string(),
                rel: "ORDER.txt".to_string(),
                file_name: "order.txt".to_string(),
                stem: "order".to_string(),
            },
        ];
        let text = "Lihat REKAP 9-2026.xlsx, ringkasan REKAP 10-2026, dan catatan di ORDER.txt. Jangan cocokkan REKAP 9-20260 atau kata order biasa.";
        let mut out = Vec::new();
        extract_known_file_mentions("file:LIVING-MEMORY.txt", "LIVING-MEMORY.txt", text, &known, &mut out);
        let targets: BTreeSet<String> = out.into_iter().map(|(_, t, _)| t).collect();
        assert!(targets.contains("file:REKAP 9-2026.xlsx"));
        assert!(targets.contains("file:REKAP 10-2026.xlsx"));
        assert!(targets.contains("file:ORDER.txt"));
        assert!(!targets.contains("file:LIVING-MEMORY.txt"));
    }

    #[test]
    fn contains_with_boundary_rejects_partial_number_suffix() {
        assert!(contains_with_boundary("buka rekap 9-2026 hari ini", "rekap 9-2026"));
        assert!(!contains_with_boundary("buka rekap 9-20260 hari ini", "rekap 9-2026"));
        assert!(!contains_with_boundary("buka rekap 19-2026 hari ini", "rekap 9-2026"));
    }
}
