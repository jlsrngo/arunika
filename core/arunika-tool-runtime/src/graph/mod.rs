pub mod analysis;
#[cfg(feature = "graph-ast")]
pub mod ast;
pub mod config;
pub mod export;
pub mod louvain;
pub mod parsers;
pub mod resolve;
pub mod semantic;
pub mod tools;

use arunika_contracts::memory::workspace_arunika_dir;
use arunika_contracts::paths::now_ms;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};

pub const GRAPH_FILE_NAME: &str = "graph.json";
pub const GRAPH_CACHE_DIR_NAME: &str = "graph-cache";
pub const GRAPH_WIKI_FILE_NAME: &str = "graph-wiki.md";
pub const GRAPH_SCHEMA_VERSION: u32 = 2;
pub const ARUNIKA_VERSION: &str = env!("CARGO_PKG_VERSION");
pub const MAX_SCAN_FILES: usize = config::DEFAULT_MAX_FILES;

fn default_arunika_version() -> String {
    ARUNIKA_VERSION.to_string()
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Default)]
#[serde(rename_all = "lowercase")]
pub enum EdgeConfidence {
    Inferred,
    #[default]
    Extracted,
}

impl EdgeConfidence {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Extracted => "extracted",
            Self::Inferred => "inferred",
        }
    }

    pub fn weakest(self, other: Self) -> Self {
        if matches!(self, Self::Inferred) || matches!(other, Self::Inferred) {
            Self::Inferred
        } else {
            Self::Extracted
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Default)]
#[serde(rename_all = "lowercase")]
pub enum EdgeOrigin {
    #[default]
    Parser,
    Resolver,
    Llm,
    Manual,
}

impl EdgeOrigin {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Parser => "parser",
            Self::Resolver => "resolver",
            Self::Llm => "llm",
            Self::Manual => "manual",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct GraphMetaStats {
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

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct GraphNode {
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

impl GraphNode {
    pub fn effective_label(&self) -> &str {
        if self.display_label.is_empty() {
            &self.label
        } else {
            &self.display_label
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct GraphEdge {
    pub source: String,
    pub target: String,
    pub kind: String,
    pub weight: f32,
    #[serde(default)]
    pub confidence: EdgeConfidence,
    #[serde(default)]
    pub origin: EdgeOrigin,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub evidence: Option<String>,
}

impl GraphEdge {
    pub fn new(source: String, target: String, kind: String, weight: f32) -> Self {
        Self {
            source,
            target,
            kind,
            weight,
            confidence: EdgeConfidence::Extracted,
            origin: EdgeOrigin::Parser,
            evidence: None,
        }
    }

    pub fn with_meta(
        source: String,
        target: String,
        kind: String,
        weight: f32,
        confidence: EdgeConfidence,
        origin: EdgeOrigin,
        evidence: Option<String>,
    ) -> Self {
        Self {
            source,
            target,
            kind,
            weight,
            confidence,
            origin,
            evidence,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct GraphCluster {
    pub id: usize,
    pub label: String,
    pub node_count: usize,
    pub top_nodes: Vec<String>,
    pub summary: String,
    #[serde(default)]
    pub is_unconnected: bool,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct WorkspaceGraph {
    pub version: u32,
    #[serde(default = "default_arunika_version")]
    pub arunika_version: String,
    pub workspace_root: String,
    pub generated_at_ms: u64,
    pub file_hashes: BTreeMap<String, String>,
    pub nodes: Vec<GraphNode>,
    pub edges: Vec<GraphEdge>,
    pub clusters: Vec<GraphCluster>,
    pub god_nodes: Vec<String>,
    pub orphan_nodes: Vec<String>,
    pub summary_report: String,
    #[serde(default)]
    pub meta: GraphMetaStats,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct ImportRef {
    pub source_file_id: String,
    pub specifier: String,
    #[serde(default)]
    pub imported_names: Vec<String>,
    #[serde(default)]
    pub is_relative: bool,
    #[serde(default)]
    pub evidence: String,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct CallRef {
    pub caller_id: String,
    pub callee_name: String,
    #[serde(default)]
    pub receiver_is_self: bool,
    #[serde(default)]
    pub line: usize,
    #[serde(default)]
    pub evidence: String,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct InheritRef {
    pub child_id: String,
    pub parent_name: String,
    pub relation: String,
    #[serde(default)]
    pub evidence: String,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct CitationRef {
    pub source_id: String,
    pub token: String,
    #[serde(default)]
    pub evidence: String,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct ParsedFileFragment {
    pub nodes: Vec<GraphNode>,
    #[serde(default)]
    pub raw_refs: Vec<(String, String, String)>,
    #[serde(default)]
    pub imports: Vec<ImportRef>,
    #[serde(default)]
    pub calls: Vec<CallRef>,
    #[serde(default)]
    pub inherits: Vec<InheritRef>,
    #[serde(default)]
    pub rationale_edges: Vec<GraphEdge>,
    #[serde(default)]
    pub citations: Vec<CitationRef>,
}

pub fn graph_cache_dir(workspace_dir: &str) -> PathBuf {
    workspace_arunika_dir(workspace_dir).join(GRAPH_CACHE_DIR_NAME)
}

fn load_cached_fragment(cache_dir: &Path, hash: &str) -> Option<ParsedFileFragment> {
    let p = cache_dir.join(format!("{hash}.json"));
    let raw = std::fs::read_to_string(p).ok()?;
    serde_json::from_str(&raw).ok()
}

fn save_cached_fragment(cache_dir: &Path, hash: &str, frag: &ParsedFileFragment) {
    if std::fs::create_dir_all(cache_dir).is_err() {
        return;
    }
    if let Ok(json) = serde_json::to_string(frag) {
        let _ = std::fs::write(cache_dir.join(format!("{hash}.json")), json);
    }
}

pub fn graph_file_path(workspace_dir: &str) -> PathBuf {
    workspace_arunika_dir(workspace_dir).join(GRAPH_FILE_NAME)
}

pub fn graph_wiki_path(workspace_dir: &str) -> PathBuf {
    workspace_arunika_dir(workspace_dir).join(GRAPH_WIKI_FILE_NAME)
}

pub fn sha256_hex(bytes: &[u8]) -> String {
    let mut hasher = Sha256::new();
    hasher.update(bytes);
    let digest = hasher.finalize();
    let mut out = String::with_capacity(64);
    for b in digest {
        out.push_str(&format!("{:02x}", b));
    }
    out
}

pub fn parse_graph_with_migration(raw: &str) -> Option<WorkspaceGraph> {
    let mut g: WorkspaceGraph = serde_json::from_str(raw).ok()?;
    if g.version == 0 || g.version > GRAPH_SCHEMA_VERSION {
        return None;
    }
    if g.version == 1 {
        for e in &mut g.edges {
            e.confidence = EdgeConfidence::Extracted;
            e.origin = EdgeOrigin::Parser;
        }
        g.version = GRAPH_SCHEMA_VERSION;
    }
    if g.arunika_version.trim().is_empty() {
        g.arunika_version = ARUNIKA_VERSION.to_string();
    }
    for n in &mut g.nodes {
        if n.display_label.is_empty() {
            n.display_label = n.label.clone();
        }
    }
    Some(g)
}

pub fn load_graph(workspace_dir: &str) -> Option<WorkspaceGraph> {
    if workspace_dir.trim().is_empty() {
        return None;
    }
    let path = graph_file_path(workspace_dir);
    let raw = std::fs::read_to_string(path).ok()?;
    parse_graph_with_migration(&raw)
}

pub fn save_graph(workspace_dir: &str, graph: &WorkspaceGraph) -> Result<PathBuf, String> {
    if workspace_dir.trim().is_empty() {
        return Err("workspace_not_set".to_string());
    }
    let path = graph_file_path(workspace_dir);
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent).map_err(|e| e.to_string())?;
    }
    let json = serde_json::to_string_pretty(graph).map_err(|e| e.to_string())?;
    std::fs::write(&path, json).map_err(|e| e.to_string())?;
    Ok(path)
}

fn should_skip_dir(name: &str) -> bool {
    arunika_contracts::ignore::WorkspaceIgnore::is_ignored_dir_name(name)
}

fn collect_workspace_files(
    root: &Path,
    dir: &Path,
    ignore: &arunika_contracts::ignore::WorkspaceIgnore,
    out: &mut Vec<PathBuf>,
    max_files: usize,
) {
    if out.len() >= max_files {
        return;
    }
    let Ok(rd) = std::fs::read_dir(dir) else {
        return;
    };
    let mut entries: Vec<PathBuf> = rd.flatten().map(|e| e.path()).collect();
    entries.sort();
    for path in entries {
        if out.len() >= max_files {
            break;
        }
        let rel = normalize_rel(root, &path);
        let name = path.file_name().and_then(|n| n.to_str()).unwrap_or("");
        if path.is_dir() {
            if !should_skip_dir(name) && !ignore.is_ignored(&rel, name, true) {
                collect_workspace_files(root, &path, ignore, out, max_files);
            }
        } else if path.is_file() && is_supported_file(&path) {
            if ignore.is_ignored(&rel, name, false)
                || arunika_contracts::ignore::is_ignored_temp_or_internal_path(&rel)
            {
                continue;
            }
            if let Ok(meta) = path.metadata() {
                if meta.len() <= 8 * 1024 * 1024 {
                    out.push(path);
                }
            }
        }
    }
}

pub fn normalize_series_name(file_name: &str) -> String {
    let stem = Path::new(file_name)
        .file_stem()
        .and_then(|s| s.to_str())
        .unwrap_or(file_name)
        .to_ascii_lowercase();
    let tokens: Vec<&str> = stem
        .split(|c: char| !c.is_ascii_alphanumeric())
        .filter(|t| !t.is_empty())
        .filter(|t| !t.chars().all(|c| c.is_ascii_digit()))
        .filter(|t| {
            !matches!(
                *t,
                "jan"
                    | "january"
                    | "januari"
                    | "feb"
                    | "february"
                    | "februari"
                    | "mar"
                    | "march"
                    | "maret"
                    | "apr"
                    | "april"
                    | "may"
                    | "mei"
                    | "jun"
                    | "june"
                    | "juni"
                    | "jul"
                    | "july"
                    | "juli"
                    | "aug"
                    | "august"
                    | "agu"
                    | "agustus"
                    | "sep"
                    | "sept"
                    | "september"
                    | "oct"
                    | "october"
                    | "okt"
                    | "oktober"
                    | "nov"
                    | "november"
                    | "dec"
                    | "december"
                    | "des"
                    | "desember"
            )
        })
        .collect();
    tokens.join(" ")
}

fn natural_series_sort_key(label: &str) -> (String, u64, String) {
    let lower = label.to_ascii_lowercase();
    let first_num = lower
        .split(|c: char| !c.is_ascii_digit())
        .find(|s| !s.is_empty())
        .and_then(|s| s.parse::<u64>().ok())
        .unwrap_or(0);
    let prefix: String = lower
        .chars()
        .take_while(|c| !c.is_ascii_digit())
        .collect();
    (prefix, first_num, lower)
}

pub fn build_same_series_edges(nodes: &[GraphNode]) -> Vec<GraphEdge> {
    let mut groups: BTreeMap<(String, String), Vec<&GraphNode>> = BTreeMap::new();
    for n in nodes {
        if !n.id.starts_with("file:") {
            continue;
        }
        let norm_path = n.path.replace('\\', "/");
        let dir = norm_path
            .rsplit_once('/')
            .map(|(d, _)| d.to_ascii_lowercase())
            .unwrap_or_default();
        let norm_name = normalize_series_name(&n.label);
        if norm_name.len() < 3 {
            continue;
        }
        groups.entry((dir, norm_name)).or_default().push(n);
    }

    let mut edges = Vec::new();
    for ((_, norm_name), mut members) in groups {
        if members.len() < 2 {
            continue;
        }
        members.sort_by_key(|n| natural_series_sort_key(&n.label));
        for pair in members.windows(2) {
            edges.push(GraphEdge::with_meta(
                pair[0].id.clone(),
                pair[1].id.clone(),
                "same_series".to_string(),
                0.7,
                EdgeConfidence::Inferred,
                EdgeOrigin::Resolver,
                Some(norm_name.clone()),
            ));
        }
    }
    edges
}

pub fn disambiguate_node_labels(nodes: &mut [GraphNode]) {
    let mut counts: BTreeMap<String, usize> = BTreeMap::new();
    for n in nodes.iter() {
        *counts.entry(n.label.to_ascii_lowercase()).or_insert(0) += 1;
    }
    for n in nodes.iter_mut() {
        let dup = counts
            .get(&n.label.to_ascii_lowercase())
            .copied()
            .unwrap_or(0)
            > 1;
        if dup {
            let norm_path = n.path.replace('\\', "/");
            if let Some((parent, _)) = norm_path.rsplit_once('/') {
                if !parent.is_empty() {
                    n.display_label = format!("{} · {}", n.label, parent);
                    continue;
                }
            }
        }
        n.display_label = n.label.clone();
    }
}

fn is_supported_file(path: &Path) -> bool {
    let Some(ext) = path.extension().and_then(|s| s.to_str()) else {
        return false;
    };
    matches!(
        ext.to_ascii_lowercase().as_str(),
        "rs"
            | "ts"
            | "tsx"
            | "js"
            | "jsx"
            | "py"
            | "go"
            | "java"
            | "c"
            | "h"
            | "cpp"
            | "cc"
            | "cxx"
            | "hpp"
            | "hh"
            | "hxx"
            | "cs"
            | "rb"
            | "php"
            | "sql"
            | "toml"
            | "json"
            | "md"
            | "txt"
            | "pdf"
            | "docx"
            | "xlsx"
            | "pptx"
            | "csv"
    )
}

fn normalize_rel(root: &Path, path: &Path) -> String {
    path.strip_prefix(root)
        .unwrap_or(path)
        .to_string_lossy()
        .replace('\\', "/")
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BuildStats {
    pub total_files: usize,
    pub reparsed_files: usize,
    pub reused_files: usize,
    pub removed_files: usize,
    pub node_count: usize,
    pub edge_count: usize,
    pub cluster_count: usize,
}

pub fn build_or_update_graph(
    workspace_dir: &str,
    force_full: bool,
) -> Result<(WorkspaceGraph, BuildStats), String> {
    if workspace_dir.trim().is_empty() {
        return Err("workspace_not_set".to_string());
    }
    let root = Path::new(workspace_dir);
    if !root.is_dir() {
        return Err(format!("Workspace directory not found: {}", workspace_dir));
    }

    let previous = if force_full {
        None
    } else {
        load_graph(workspace_dir)
    };

    let cfg = config::load_graph_config(workspace_dir);
    let max_files = cfg.max_files.clamp(1, config::HARD_MAX_FILES);
    let ignore = arunika_contracts::ignore::WorkspaceIgnore::load(root);
    let mut files = Vec::new();
    let mut scan_truncated = false;
    collect_workspace_files(root, root, &ignore, &mut files, max_files + 1);
    if files.len() > max_files {
        files.truncate(max_files);
        scan_truncated = true;
    }

    let mut current_paths: BTreeSet<String> = BTreeSet::new();
    let mut known_files: Vec<parsers::KnownFileEntry> = Vec::with_capacity(files.len());
    for full_path in &files {
        let rel = normalize_rel(root, full_path);
        current_paths.insert(rel.clone());
        let file_name = full_path
            .file_name()
            .and_then(|n| n.to_str())
            .unwrap_or(&rel)
            .to_ascii_lowercase();
        let stem = full_path
            .file_stem()
            .and_then(|s| s.to_str())
            .unwrap_or("")
            .to_ascii_lowercase();
        known_files.push(parsers::KnownFileEntry {
            id: format!("file:{}", rel),
            rel,
            file_name,
            stem,
        });
    }

    let cache_dir = graph_cache_dir(workspace_dir);
    let mut new_hashes: BTreeMap<String, String> = BTreeMap::new();
    let mut work_items: Vec<(PathBuf, String, String, Vec<u8>)> = Vec::new();
    let mut all_nodes: Vec<GraphNode> = Vec::new();
    let mut raw_refs: Vec<(String, String, String)> = Vec::new();
    let mut all_imports: Vec<ImportRef> = Vec::new();
    let mut all_calls: Vec<CallRef> = Vec::new();
    let mut all_inherits: Vec<InheritRef> = Vec::new();
    let mut all_rationale_edges: Vec<GraphEdge> = Vec::new();
    let mut all_citations: Vec<CitationRef> = Vec::new();
    let mut skipped_files: Vec<String> = Vec::new();
    let mut reparsed_files = 0usize;
    let mut reused_files = 0usize;

    for full_path in &files {
        let rel = normalize_rel(root, full_path);
        let Ok(bytes) = std::fs::read(full_path) else {
            skipped_files.push(format!("{rel} (read_error)"));
            continue;
        };
        let hash = sha256_hex(&bytes);
        new_hashes.insert(rel.clone(), hash.clone());
        if !force_full {
            if let Some(frag) = load_cached_fragment(&cache_dir, &hash) {
                reused_files += 1;
                all_nodes.extend(frag.nodes);
                raw_refs.extend(frag.raw_refs);
                all_imports.extend(frag.imports);
                all_calls.extend(frag.calls);
                all_inherits.extend(frag.inherits);
                all_rationale_edges.extend(frag.rationale_edges);
                all_citations.extend(frag.citations);
                continue;
            }
        }
        work_items.push((full_path.clone(), rel, hash, bytes));
    }

    let worker_count = std::thread::available_parallelism()
        .map(|n| n.get())
        .unwrap_or(1)
        .clamp(1, 4);
    let parsed_results: Vec<(String, ParsedFileFragment)> = if work_items.len() <= 2 || worker_count == 1 {
        work_items
            .iter()
            .map(|(fp, rel, hash, bytes)| {
                let frag = parsers::parse_file_fragment_with_known(root, fp, rel, bytes, &known_files);
                (hash.clone(), frag)
            })
            .collect()
    } else {
        let chunk_size = (work_items.len() + worker_count - 1) / worker_count;
        std::thread::scope(|s| {
            let handles: Vec<_> = work_items
                .chunks(chunk_size)
                .map(|chunk| {
                    let known = &known_files;
                    s.spawn(move || {
                        chunk
                            .iter()
                            .map(|(fp, rel, hash, bytes)| {
                                let frag = parsers::parse_file_fragment_with_known(root, fp, rel, bytes, known);
                                (hash.clone(), frag)
                            })
                            .collect::<Vec<_>>()
                    })
                })
                .collect();
            let mut merged = Vec::with_capacity(work_items.len());
            for h in handles {
                if let Ok(part) = h.join() {
                    merged.extend(part);
                }
            }
            merged
        })
    };

    for (hash, frag) in parsed_results {
        reparsed_files += 1;
        save_cached_fragment(&cache_dir, &hash, &frag);
        all_nodes.extend(frag.nodes);
        raw_refs.extend(frag.raw_refs);
        all_imports.extend(frag.imports);
        all_calls.extend(frag.calls);
        all_inherits.extend(frag.inherits);
        all_rationale_edges.extend(frag.rationale_edges);
        all_citations.extend(frag.citations);
    }

    let removed_files = previous
        .as_ref()
        .map(|pg| {
            pg.file_hashes
                .keys()
                .filter(|k| !current_paths.contains(*k))
                .count()
        })
        .unwrap_or(0);

    let mut edges = parsers::resolve_raw_refs(&all_nodes, &raw_refs);
    let ast_resolved = resolve::resolve_ast_refs(
        &all_nodes,
        &all_imports,
        &all_calls,
        &all_inherits,
        &all_citations,
    );
    let ambiguous_calls = ast_resolved.ambiguous_calls;
    edges.extend(ast_resolved.edges);
    edges.extend(all_rationale_edges);
    edges.extend(build_same_series_edges(&all_nodes));
    load_manual_knowledge_into_graph(workspace_dir, &mut all_nodes, &mut edges);
    disambiguate_node_labels(&mut all_nodes);

    let mut edge_seen: BTreeSet<(String, String, String)> = BTreeSet::new();
    edges.retain(|e| {
        e.source != e.target
            && edge_seen.insert((e.source.clone(), e.target.clone(), e.kind.clone()))
    });

    let mut cluster_algo_used = String::new();
    analysis::finalize_graph_analysis_with_algo(
        &mut all_nodes,
        &mut edges,
        workspace_dir,
        &cfg.cluster_algo,
        scan_truncated,
        &skipped_files,
        ambiguous_calls,
        &mut cluster_algo_used,
    )
    .map(|(clusters, god_nodes, orphan_nodes, summary_report)| {
            let orphan_count = all_nodes.iter().filter(|n| n.degree == 0).count();
            let orphan_pct = if all_nodes.is_empty() {
                0
            } else {
                ((orphan_count * 100) / all_nodes.len()) as u32
            };
            let graph = WorkspaceGraph {
                version: GRAPH_SCHEMA_VERSION,
                arunika_version: ARUNIKA_VERSION.to_string(),
                workspace_root: workspace_dir.to_string(),
                generated_at_ms: now_ms(),
                file_hashes: new_hashes,
                nodes: all_nodes,
                edges,
                clusters,
                god_nodes,
                orphan_nodes,
                summary_report,
                meta: GraphMetaStats {
                    truncated: scan_truncated,
                    max_files,
                    skipped_files,
                    ambiguous_calls,
                    orphan_count,
                    orphan_pct,
                    cluster_algo: cluster_algo_used,
                },
            };
            let _ = save_graph(workspace_dir, &graph);
            let _ = export::export_graph_report(workspace_dir, &graph);
            let _ = export::export_graph_html(workspace_dir, &graph);
            let stats = BuildStats {
                total_files: files.len(),
                reparsed_files,
                reused_files,
                removed_files,
                node_count: graph.nodes.len(),
                edge_count: graph.edges.len(),
                cluster_count: graph.clusters.len(),
            };
            (graph, stats)
        })
}

pub fn load_manual_knowledge_into_graph(
    workspace_dir: &str,
    nodes: &mut Vec<GraphNode>,
    edges: &mut Vec<GraphEdge>,
) {
    let kpath = workspace_arunika_dir(workspace_dir).join("knowledge.json");
    let Ok(raw) = std::fs::read_to_string(kpath) else {
        return;
    };
    let Ok(parsed) = serde_json::from_str::<serde_json::Value>(&raw) else {
        return;
    };
    let mut active_ids = BTreeSet::new();
    if let Some(arr) = parsed.get("nodes").and_then(|v| v.as_array()) {
        for n in arr {
            let id = n.get("id").and_then(|v| v.as_str()).unwrap_or("");
            if id.is_empty() || id == "main-ai-node" || id == "arunika-rulebook" {
                continue;
            }
            if n.get("type").and_then(|v| v.as_str()) == Some("rules") {
                continue;
            }
            if !n.get("active").and_then(|v| v.as_bool()).unwrap_or(true) {
                continue;
            }
            let title = n.get("title").and_then(|v| v.as_str()).unwrap_or("Untitled");
            let content = n.get("content").and_then(|v| v.as_str()).unwrap_or("");
            let nid = format!("note:{id}");
            active_ids.insert(id.to_string());
            nodes.push(GraphNode {
                id: nid,
                label: title.to_string(),
                display_label: title.to_string(),
                kind: "note".to_string(),
                path: format!(".arunika/knowledge.json#{id}"),
                line: 1,
                cluster: 0,
                summary: content.chars().take(160).collect(),
                degree: 0,
            });
        }
    }
    if let Some(arr) = parsed.get("edges").and_then(|v| v.as_array()) {
        for e in arr {
            let src = e
                .get("sourceId")
                .or_else(|| e.get("source"))
                .and_then(|v| v.as_str())
                .unwrap_or("");
            let dst = e
                .get("targetId")
                .or_else(|| e.get("target"))
                .and_then(|v| v.as_str())
                .unwrap_or("");
            if active_ids.contains(src) && active_ids.contains(dst) {
                let rel = e
                    .get("label")
                    .or_else(|| e.get("relation"))
                    .and_then(|v| v.as_str())
                    .unwrap_or("relates_to");
                edges.push(GraphEdge::with_meta(
                    format!("note:{src}"),
                    format!("note:{dst}"),
                    rel.to_string(),
                    1.0,
                    EdgeConfidence::Extracted,
                    EdgeOrigin::Manual,
                    Some("manual knowledge edge".to_string()),
                ));
            }
        }
    }
}

pub fn export_graph_wiki(workspace_dir: &str, graph: &WorkspaceGraph) -> Result<PathBuf, String> {
    let path = graph_wiki_path(workspace_dir);
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent).map_err(|e| e.to_string())?;
    }
    let mut doc = String::new();
    doc.push_str(&graph.summary_report);
    doc.push_str("\n\n## Clusters\n\n");
    for c in &graph.clusters {
        doc.push_str(&format!(
            "### {} ({} nodes)\n{}\n\nKey nodes: {}\n\n",
            c.label,
            c.node_count,
            c.summary,
            c.top_nodes.join(", ")
        ));
    }
    doc.push_str("## Connections\n\n");
    for e in graph.edges.iter().take(200) {
        doc.push_str(&format!("- `{}` --[{}]--> `{}`\n", e.source, e.kind, e.target));
    }
    std::fs::write(&path, doc).map_err(|e| e.to_string())?;
    Ok(path)
}

#[cfg(test)]
mod schema_tests {
    use super::*;
    use crate::graph::analysis::shortest_path_with_confidence;

    #[test]
    fn migrates_v1_graph_and_computes_weakest_hop_confidence() {
        let v1_json = r#"{
            "version": 1,
            "workspace_root": "/tmp/ws",
            "generated_at_ms": 10,
            "file_hashes": {},
            "nodes": [
                { "id": "a", "label": "a", "kind": "code", "path": "a.rs", "line": 1, "cluster": 0, "summary": "", "degree": 1 },
                { "id": "b", "label": "b", "kind": "code", "path": "b.rs", "line": 1, "cluster": 0, "summary": "", "degree": 2 },
                { "id": "c", "label": "c", "kind": "code", "path": "c.rs", "line": 1, "cluster": 0, "summary": "", "degree": 1 }
            ],
            "edges": [
                { "source": "a", "target": "b", "kind": "imports", "weight": 1.0 },
                { "source": "b", "target": "c", "kind": "calls", "weight": 0.7 }
            ],
            "clusters": [],
            "god_nodes": [],
            "orphan_nodes": [],
            "summary_report": ""
        }"#;
        let mut g = parse_graph_with_migration(v1_json).expect("v1 migrates");
        assert_eq!(g.version, GRAPH_SCHEMA_VERSION);
        assert_eq!(g.edges[0].confidence, EdgeConfidence::Extracted);
        assert_eq!(g.edges[0].origin, EdgeOrigin::Parser);

        let p_extracted = shortest_path_with_confidence(&g, "a", "c").unwrap();
        assert_eq!(p_extracted.confidence, EdgeConfidence::Extracted);
        assert_eq!(p_extracted.hops.len(), 2);

        g.edges[1].confidence = EdgeConfidence::Inferred;
        g.edges[1].origin = EdgeOrigin::Resolver;
        let p_inferred = shortest_path_with_confidence(&g, "a", "c").unwrap();
        assert_eq!(p_inferred.confidence, EdgeConfidence::Inferred);
        assert_eq!(p_inferred.hops[0].confidence, EdgeConfidence::Extracted);
        assert_eq!(p_inferred.hops[1].confidence, EdgeConfidence::Inferred);

        let roundtrip = parse_graph_with_migration(&serde_json::to_string(&g).unwrap()).unwrap();
        assert_eq!(roundtrip.edges[1].origin, EdgeOrigin::Resolver);
        assert_eq!(roundtrip.edges[1].confidence, EdgeConfidence::Inferred);
    }

    #[test]
    fn item_1b_filters_noise_links_series_disambiguates_and_groups_orphans() {
        let ws = std::env::temp_dir().join(format!(
            "arunika-graph-1b-{}",
            arunika_contracts::paths::now_ms()
        ));
        let _ = std::fs::remove_dir_all(&ws);
        std::fs::create_dir_all(ws.join(".arunika")).unwrap();
        std::fs::create_dir_all(ws.join(".arunaki")).unwrap();
        std::fs::create_dir_all(ws.join("arsip/2025")).unwrap();
        std::fs::create_dir_all(ws.join("arsip/2026")).unwrap();

        std::fs::write(ws.join("~$REKAP 9-2026.xlsx"), "lock").unwrap();
        std::fs::write(ws.join(".~lock.memo.docx#"), "lock").unwrap();
        std::fs::write(ws.join("temp.tmp"), "tmp").unwrap();
        std::fs::write(ws.join("backup.bak"), "bak").unwrap();
        std::fs::write(ws.join("knowledge.json"), "{}").unwrap();
        std::fs::write(ws.join("tasks.json"), "{}").unwrap();
        std::fs::write(ws.join("governance.json"), "{}").unwrap();
        std::fs::write(ws.join("telegram_dispatches.json"), "{}").unwrap();
        std::fs::write(ws.join(".arunika/knowledge.json"), "{}").unwrap();
        std::fs::write(ws.join(".arunaki/arunaki.json"), "{}").unwrap();

        std::fs::write(ws.join("REKAP 9-2026.csv"), "a,b\n1,2\n").unwrap();
        std::fs::write(ws.join("REKAP 10-2026.csv"), "a,b\n3,4\n").unwrap();
        std::fs::write(ws.join("REKAP 11-2026.csv"), "a,b\n5,6\n").unwrap();
        std::fs::write(ws.join("REKAP 12-2026.csv"), "a,b\n7,8\n").unwrap();
        std::fs::write(ws.join("arsip/2025/ORDER.txt"), "order 2025").unwrap();
        std::fs::write(ws.join("arsip/2026/ORDER.txt"), "order 2026").unwrap();
        std::fs::write(ws.join("catatan_terpisah.md"), "# Catatan mandiri\n").unwrap();
        std::fs::write(ws.join("memo_terpisah.md"), "# Memo mandiri\n").unwrap();

        let ws_str = ws.to_string_lossy().to_string();
        let (g, _) = build_or_update_graph(&ws_str, true).unwrap();

        assert!(g.nodes.iter().all(|n| !n.label.starts_with("~$")));
        assert!(g.nodes.iter().all(|n| !n.label.starts_with(".~lock")));
        assert!(g.nodes.iter().all(|n| n.label != "knowledge.json"));
        assert!(g.nodes.iter().all(|n| n.label != "tasks.json"));
        assert!(g.nodes.iter().all(|n| n.label != "governance.json"));
        assert!(g.nodes.iter().all(|n| n.label != "telegram_dispatches.json"));
        assert!(g.nodes.iter().all(|n| n.label != "arunaki.json"));
        assert_eq!(g.nodes.len(), 8);

        let series_edges: Vec<&GraphEdge> = g
            .edges
            .iter()
            .filter(|e| e.kind == "same_series")
            .collect();
        assert_eq!(series_edges.len(), 3);
        assert!(series_edges.iter().all(|e| e.confidence == EdgeConfidence::Inferred));
        assert!(series_edges.iter().all(|e| e.origin == EdgeOrigin::Resolver));
        assert!(series_edges.iter().all(|e| e.evidence.as_deref() == Some("rekap")));

        let order_nodes: Vec<&GraphNode> = g
            .nodes
            .iter()
            .filter(|n| n.label == "ORDER.txt")
            .collect();
        assert_eq!(order_nodes.len(), 2);
        assert!(order_nodes.iter().any(|n| n.effective_label() == "ORDER.txt · arsip/2025"));
        assert!(order_nodes.iter().any(|n| n.effective_label() == "ORDER.txt · arsip/2026"));

        let unconn: Vec<&GraphCluster> = g
            .clusters
            .iter()
            .filter(|c| c.is_unconnected)
            .collect();
        assert_eq!(unconn.len(), 1);
        assert_eq!(unconn[0].label, "Tanpa relasi");
        assert_eq!(unconn[0].node_count, 4);
        assert_eq!(g.meta.orphan_count, 4);
        assert_eq!(g.meta.orphan_pct, 50);

        println!(
            "ITEM_1B_MEASURE nodes={} edges={} orphans={} ({}%) clusters={}",
            g.nodes.len(),
            g.edges.len(),
            g.meta.orphan_count,
            g.meta.orphan_pct,
            g.clusters.len()
        );
        let _ = std::fs::remove_dir_all(&ws);
    }
}
