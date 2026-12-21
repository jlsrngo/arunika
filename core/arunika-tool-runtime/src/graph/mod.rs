pub mod analysis;
pub mod parsers;
pub mod tools;

use arunika_contracts::memory::workspace_arunika_dir;
use arunika_contracts::paths::now_ms;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};

pub const GRAPH_FILE_NAME: &str = "graph.json";
pub const GRAPH_WIKI_FILE_NAME: &str = "graph-wiki.md";
pub const GRAPH_SCHEMA_VERSION: u32 = 2;
pub const MAX_SCAN_FILES: usize = 400;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct GraphNode {
    pub id: String,
    pub label: String,
    pub kind: String,
    pub path: String,
    pub line: usize,
    pub cluster: usize,
    pub summary: String,
    pub degree: usize,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct GraphEdge {
    pub source: String,
    pub target: String,
    pub kind: String,
    pub weight: f32,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct GraphCluster {
    pub id: usize,
    pub label: String,
    pub node_count: usize,
    pub top_nodes: Vec<String>,
    pub summary: String,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct WorkspaceGraph {
    pub version: u32,
    pub workspace_root: String,
    pub generated_at_ms: u64,
    pub file_hashes: BTreeMap<String, String>,
    pub nodes: Vec<GraphNode>,
    pub edges: Vec<GraphEdge>,
    pub clusters: Vec<GraphCluster>,
    pub god_nodes: Vec<String>,
    pub orphan_nodes: Vec<String>,
    pub summary_report: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ParsedFileFragment {
    pub nodes: Vec<GraphNode>,
    pub raw_refs: Vec<(String, String, String)>,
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

pub fn load_graph(workspace_dir: &str) -> Option<WorkspaceGraph> {
    if workspace_dir.trim().is_empty() {
        return None;
    }
    let path = graph_file_path(workspace_dir);
    let raw = std::fs::read_to_string(path).ok()?;
    let g: WorkspaceGraph = serde_json::from_str(&raw).ok()?;
    if g.version != GRAPH_SCHEMA_VERSION {
        return None;
    }
    Some(g)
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
    name.starts_with('.')
        || matches!(
            name.to_ascii_lowercase().as_str(),
            "node_modules" | "target" | "dist" | "build" | "__pycache__" | "venv"
        )
}

fn should_skip_file(name: &str) -> bool {
    name.starts_with('.')
        || name.starts_with("~$")
        || name.to_ascii_lowercase().ends_with(".tmp")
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

fn collect_workspace_files(root: &Path, dir: &Path, out: &mut Vec<PathBuf>, max_files: usize) {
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
        if path.is_dir() {
            let name = path
                .file_name()
                .and_then(|n| n.to_str())
                .unwrap_or("");
            if !should_skip_dir(name) {
                collect_workspace_files(root, &path, out, max_files);
            }
        } else if path.is_file() && is_supported_file(&path) {
            let name = path.file_name().and_then(|n| n.to_str()).unwrap_or("");
            if should_skip_file(name) {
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

    let mut files = Vec::new();
    collect_workspace_files(root, root, &mut files, MAX_SCAN_FILES);

    let mut prev_nodes_by_path: BTreeMap<String, Vec<GraphNode>> = BTreeMap::new();
    let mut prev_edges_by_src_path: BTreeMap<String, Vec<GraphEdge>> = BTreeMap::new();
    if let Some(ref pg) = previous {
        let id_to_path: BTreeMap<&str, &str> = pg
            .nodes
            .iter()
            .map(|n| (n.id.as_str(), n.path.as_str()))
            .collect();
        for n in &pg.nodes {
            prev_nodes_by_path
                .entry(n.path.clone())
                .or_default()
                .push(n.clone());
        }
        for e in &pg.edges {
            if let Some(sp) = id_to_path.get(e.source.as_str()) {
                prev_edges_by_src_path
                    .entry((*sp).to_string())
                    .or_default()
                    .push(e.clone());
            }
        }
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

    let file_set_changed = match previous.as_ref() {
        None => true,
        Some(pg) => {
            pg.file_hashes.len() != current_paths.len()
                || pg.file_hashes.keys().any(|k| !current_paths.contains(k))
        }
    };

    let mut new_hashes: BTreeMap<String, String> = BTreeMap::new();
    let mut all_nodes: Vec<GraphNode> = Vec::new();
    let mut raw_refs: Vec<(String, String, String)> = Vec::new();
    let mut reused_edges: Vec<GraphEdge> = Vec::new();
    let mut reparsed_files = 0usize;
    let mut reused_files = 0usize;

    for full_path in &files {
        let rel = normalize_rel(root, full_path);
        let Ok(bytes) = std::fs::read(full_path) else {
            continue;
        };
        let hash = sha256_hex(&bytes);
        let unchanged = !file_set_changed
            && previous
                .as_ref()
                .and_then(|pg| pg.file_hashes.get(&rel))
                .map(|h| h == &hash)
                .unwrap_or(false)
            && prev_nodes_by_path.contains_key(&rel);

        new_hashes.insert(rel.clone(), hash);
        if unchanged {
            reused_files += 1;
            if let Some(ns) = prev_nodes_by_path.get(&rel) {
                all_nodes.extend(ns.iter().cloned());
            }
            if let Some(es) = prev_edges_by_src_path.get(&rel) {
                reused_edges.extend(es.iter().cloned());
            }
        } else {
            reparsed_files += 1;
            let frag =
                parsers::parse_file_fragment_with_known(root, full_path, &rel, &bytes, &known_files);
            all_nodes.extend(frag.nodes);
            raw_refs.extend(frag.raw_refs);
        }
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
    let node_ids: BTreeSet<String> = all_nodes.iter().map(|n| n.id.clone()).collect();
    for e in reused_edges {
        if node_ids.contains(&e.source) && node_ids.contains(&e.target) {
            edges.push(e);
        }
    }

    let mut edge_seen: BTreeSet<(String, String, String)> = BTreeSet::new();
    edges.retain(|e| {
        e.source != e.target
            && edge_seen.insert((e.source.clone(), e.target.clone(), e.kind.clone()))
    });

    analysis::finalize_graph_analysis(&mut all_nodes, &mut edges, workspace_dir)
        .map(|(clusters, god_nodes, orphan_nodes, summary_report)| {
            let graph = WorkspaceGraph {
                version: GRAPH_SCHEMA_VERSION,
                workspace_root: workspace_dir.to_string(),
                generated_at_ms: now_ms(),
                file_hashes: new_hashes,
                nodes: all_nodes,
                edges,
                clusters,
                god_nodes,
                orphan_nodes,
                summary_report,
            };
            let _ = save_graph(workspace_dir, &graph);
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
