use super::{EdgeConfidence, EdgeOrigin, GraphCluster, GraphEdge, GraphNode, WorkspaceGraph};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet, VecDeque};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct GraphQueryHit {
    pub id: String,
    pub label: String,
    pub kind: String,
    pub path: String,
    pub cluster: usize,
    pub score: f32,
    pub summary: String,
    pub neighbors: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct GraphExplainReport {
    pub node: GraphNode,
    pub cluster_label: String,
    pub incoming: Vec<(String, String)>,
    pub outgoing: Vec<(String, String)>,
}

fn folder_prefix(path: &str) -> String {
    let parts: Vec<&str> = path.split('/').collect();
    if parts.len() >= 2 {
        format!("{}/{}", parts[0], parts[1])
    } else {
        parts[0].to_string()
    }
}

pub fn finalize_graph_analysis(
    nodes: &mut [GraphNode],
    edges: &mut [GraphEdge],
    workspace_dir: &str,
) -> Result<(Vec<GraphCluster>, Vec<String>, Vec<String>, String), String> {
    let mut used = String::new();
    finalize_graph_analysis_with_algo(nodes, edges, workspace_dir, "auto", false, &[], 0, &mut used)
}

pub fn finalize_graph_analysis_with_algo(
    nodes: &mut [GraphNode],
    edges: &mut [GraphEdge],
    workspace_dir: &str,
    algo_pref: &str,
    truncated: bool,
    skipped_files: &[String],
    ambiguous_calls: usize,
    algo_used: &mut String,
) -> Result<(Vec<GraphCluster>, Vec<String>, Vec<String>, String), String> {
    *algo_used = "folder".to_string();
    if nodes.is_empty() {
        let report = super::export::build_graph_report_markdown(
            workspace_dir,
            nodes,
            edges,
            &[],
            &[],
            &[],
            truncated,
            skipped_files,
            ambiguous_calls,
        );
        return Ok((Vec::new(), Vec::new(), Vec::new(), report));
    }

    let id_to_idx: BTreeMap<String, usize> = nodes
        .iter()
        .enumerate()
        .map(|(i, n)| (n.id.clone(), i))
        .collect();

    let mut adj: Vec<Vec<usize>> = vec![Vec::new(); nodes.len()];
    for e in edges.iter() {
        if let (Some(&u), Some(&v)) = (id_to_idx.get(&e.source), id_to_idx.get(&e.target)) {
            adj[u].push(v);
            adj[v].push(u);
        }
    }

    for (i, n) in nodes.iter_mut().enumerate() {
        let mut uniq: BTreeSet<usize> = BTreeSet::new();
        for &nb in &adj[i] {
            uniq.insert(nb);
        }
        n.degree = uniq.len();
    }

    let mut group_labels: BTreeMap<String, usize> = BTreeMap::new();
    let mut node_cluster: Vec<usize> = Vec::with_capacity(nodes.len());
    let mut has_unconnected = false;
    for n in nodes.iter() {
        if n.degree == 0 {
            has_unconnected = true;
            node_cluster.push(usize::MAX);
            continue;
        }
        let g = folder_prefix(&n.path);
        let next_id = group_labels.len();
        let cid = *group_labels.entry(g).or_insert(next_id);
        node_cluster.push(cid);
    }

    for _ in 0..4 {
        let prev = node_cluster.clone();
        for i in 0..nodes.len() {
            if adj[i].is_empty() || prev[i] == usize::MAX {
                continue;
            }
            let mut votes: BTreeMap<usize, usize> = BTreeMap::new();
            *votes.entry(prev[i]).or_insert(0) += 2;
            for &nb in &adj[i] {
                if prev[nb] != usize::MAX {
                    *votes.entry(prev[nb]).or_insert(0) += 1;
                }
            }
            if let Some((best, _)) = votes
                .into_iter()
                .max_by(|a, b| a.1.cmp(&b.1).then_with(|| b.0.cmp(&a.0)))
            {
                node_cluster[i] = best;
            }
        }
    }

    let folder_comm_snapshot: Vec<usize> = node_cluster
        .iter()
        .map(|&c| if c == usize::MAX { nodes.len() } else { c })
        .collect();
    let use_louvain = if edges.is_empty() {
        false
    } else if algo_pref == "louvain" {
        true
    } else if algo_pref == "folder" {
        false
    } else {
        let t0 = std::time::Instant::now();
        let (l_comm, q_l) = super::louvain::louvain_communities(nodes.len(), &id_to_idx, edges);
        let elapsed_ms = t0.elapsed().as_secs_f64() * 1000.0;
        let q_f = super::louvain::folder_modularity(nodes.len(), &id_to_idx, edges, &folder_comm_snapshot);
        if q_l >= q_f + 0.05 && elapsed_ms < 200.0 {
            for (i, cid) in l_comm.into_iter().enumerate() {
                if node_cluster[i] != usize::MAX {
                    node_cluster[i] = cid;
                }
            }
            *algo_used = "louvain".to_string();
        }
        false
    };
    if use_louvain {
        let (l_comm, _) = super::louvain::louvain_communities(nodes.len(), &id_to_idx, edges);
        for (i, cid) in l_comm.into_iter().enumerate() {
            if node_cluster[i] != usize::MAX {
                node_cluster[i] = cid;
            }
        }
        *algo_used = "louvain".to_string();
    }

    let mut remap: BTreeMap<usize, usize> = BTreeMap::new();
    let mut unconnected_cid: Option<usize> = None;
    for (i, cid) in node_cluster.iter().enumerate() {
        if *cid == usize::MAX {
            continue;
        }
        let next = remap.len();
        let dense = *remap.entry(*cid).or_insert(next);
        nodes[i].cluster = dense;
    }
    if has_unconnected {
        let uid = remap.len();
        unconnected_cid = Some(uid);
        for (i, cid) in node_cluster.iter().enumerate() {
            if *cid == usize::MAX {
                nodes[i].cluster = uid;
            }
        }
    }

    let mut cluster_members: BTreeMap<usize, Vec<usize>> = BTreeMap::new();
    for (i, n) in nodes.iter().enumerate() {
        cluster_members.entry(n.cluster).or_default().push(i);
    }

    let mut clusters: Vec<GraphCluster> = Vec::new();
    for (cid, mut members) in cluster_members {
        let is_unconnected = unconnected_cid == Some(cid);
        members.sort_by(|&a, &b| {
            nodes[b]
                .degree
                .cmp(&nodes[a].degree)
                .then_with(|| nodes[a].effective_label().cmp(nodes[b].effective_label()))
        });
        let top_nodes: Vec<String> = members
            .iter()
            .take(4)
            .map(|&i| nodes[i].effective_label().to_string())
            .collect();
        let label = if is_unconnected {
            "Tanpa relasi".to_string()
        } else {
            members
                .iter()
                .map(|&i| folder_prefix(&nodes[i].path))
                .fold(BTreeMap::<String, usize>::new(), |mut acc, p| {
                    *acc.entry(p).or_insert(0) += 1;
                    acc
                })
                .into_iter()
                .max_by_key(|(_, c)| *c)
                .map(|(p, _)| p)
                .unwrap_or_else(|| format!("Cluster {}", cid + 1))
        };
        let summary = if is_unconnected {
            format!("{} unconnected items", members.len())
        } else {
            format!(
                "{} items centered around {}",
                members.len(),
                if top_nodes.is_empty() {
                    label.clone()
                } else {
                    top_nodes.join(", ")
                }
            )
        };
        clusters.push(GraphCluster {
            id: cid,
            label,
            node_count: members.len(),
            top_nodes,
            summary,
            is_unconnected,
        });
    }
    clusters.sort_by(|a, b| {
        a.is_unconnected
            .cmp(&b.is_unconnected)
            .then_with(|| b.node_count.cmp(&a.node_count))
            .then_with(|| a.id.cmp(&b.id))
    });

    let mut ranked: Vec<usize> = (0..nodes.len()).collect();
    ranked.sort_by(|&a, &b| {
        nodes[b]
            .degree
            .cmp(&nodes[a].degree)
            .then_with(|| nodes[a].effective_label().cmp(nodes[b].effective_label()))
    });
    let god_nodes: Vec<String> = ranked
        .iter()
        .take(8)
        .filter(|&&i| nodes[i].degree > 0)
        .map(|&i| nodes[i].effective_label().to_string())
        .collect();
    let orphan_nodes: Vec<String> = nodes
        .iter()
        .filter(|n| n.degree == 0 && n.kind != "symbol")
        .take(50)
        .map(|n| n.path.clone())
        .collect();

    let report = super::export::build_graph_report_markdown(
        workspace_dir,
        nodes,
        edges,
        &clusters,
        &god_nodes,
        &orphan_nodes,
        truncated,
        skipped_files,
        ambiguous_calls,
    );

    Ok((clusters, god_nodes, orphan_nodes, report))
}

pub fn find_candidates<'a>(graph: &'a WorkspaceGraph, query: &str) -> Vec<&'a GraphNode> {
    let q = query.trim().to_lowercase();
    if q.is_empty() {
        return Vec::new();
    }
    let exact_id: Vec<&GraphNode> = graph.nodes.iter().filter(|n| n.id.to_lowercase() == q).collect();
    if !exact_id.is_empty() {
        return exact_id;
    }
    let exact_path: Vec<&GraphNode> = graph
        .nodes
        .iter()
        .filter(|n| n.path.to_lowercase() == q && n.id.starts_with("file:"))
        .collect();
    if !exact_path.is_empty() {
        return exact_path;
    }
    let exact_any_path: Vec<&GraphNode> = graph.nodes.iter().filter(|n| n.path.to_lowercase() == q).collect();
    if !exact_any_path.is_empty() {
        return exact_any_path;
    }
    let exact_label: Vec<&GraphNode> = graph
        .nodes
        .iter()
        .filter(|n| n.label.to_lowercase() == q || n.effective_label().to_lowercase() == q)
        .collect();
    if !exact_label.is_empty() {
        return exact_label;
    }
    graph
        .nodes
        .iter()
        .filter(|n| n.label.to_lowercase().contains(&q) || n.path.to_lowercase().contains(&q))
        .collect()
}

pub fn query_subgraph(
    graph: &WorkspaceGraph,
    query: &str,
    limit: usize,
    depth: usize,
    budget_chars: usize,
) -> (Vec<GraphQueryHit>, Vec<GraphNode>, Vec<GraphEdge>, bool) {
    let hits = query_graph(graph, query, limit);
    let mut visited: BTreeSet<String> = hits.iter().map(|h| h.id.clone()).collect();
    let mut frontier: Vec<String> = visited.iter().cloned().collect();
    for _ in 0..depth.min(3) {
        let mut next = Vec::new();
        for cur in &frontier {
            for e in &graph.edges {
                let nb = if &e.source == cur {
                    Some(&e.target)
                } else if &e.target == cur {
                    Some(&e.source)
                } else {
                    None
                };
                if let Some(id) = nb {
                    if visited.insert(id.clone()) {
                        next.push(id.clone());
                    }
                }
            }
        }
        frontier = next;
        if visited.len() >= 40 {
            break;
        }
    }

    let mut used = hits.len() * 64 + 64;
    let mut truncated = false;
    let mut sub_nodes = Vec::new();
    let mut kept_ids = BTreeSet::new();
    let node_budget = (budget_chars * 65) / 100;
    for id in &visited {
        if let Some(n) = graph.nodes.iter().find(|n| &n.id == id) {
            let cost = n.id.len() + n.effective_label().len() + n.path.len() + n.kind.len() + 48;
            if !sub_nodes.is_empty() && used + cost > node_budget {
                truncated = true;
                break;
            }
            used += cost;
            kept_ids.insert(n.id.clone());
            sub_nodes.push(n.clone());
        }
    }
    let mut sub_edges = Vec::new();
    for e in &graph.edges {
        if kept_ids.contains(&e.source) && kept_ids.contains(&e.target) {
            let cost = e.source.len() + e.target.len() + e.kind.len() + 36;
            if used + cost > budget_chars {
                truncated = true;
                break;
            }
            used += cost;
            sub_edges.push(e.clone());
        }
    }
    (hits, sub_nodes, sub_edges, truncated)
}

fn is_test_path(path: &str) -> bool {
    let lower = path.to_ascii_lowercase();
    lower.contains("/tests/")
        || lower.starts_with("tests/")
        || lower.contains("_test.")
        || lower.contains(".test.")
        || lower.contains("/test_")
        || lower.starts_with("test_")
}

pub fn lookup_nodes(
    graph: &WorkspaceGraph,
    kind: &str,
    target: &str,
) -> Result<serde_json::Value, serde_json::Value> {
    let cands = find_candidates(graph, target);
    if cands.is_empty() {
        return Err(serde_json::json!({ "ok": false, "error": format!("Node not found: {target}") }));
    }
    if cands.len() > 1 {
        let list: Vec<serde_json::Value> = cands
            .iter()
            .take(10)
            .map(|n| serde_json::json!({ "id": n.id, "label": n.effective_label(), "path": n.path, "kind": n.kind }))
            .collect();
        return Ok(serde_json::json!({ "ok": false, "ambiguous": true, "candidates": list }));
    }
    let node = cands[0];
    let node_by_id: BTreeMap<&str, &GraphNode> = graph.nodes.iter().map(|n| (n.id.as_str(), n)).collect();
    let k = kind.trim().to_ascii_lowercase();
    match k.as_str() {
        "def" => Ok(serde_json::json!({
            "ok": true,
            "kind": "def",
            "node": node,
        })),
        "callers" => {
            let items: Vec<serde_json::Value> = graph
                .edges
                .iter()
                .filter(|e| e.target == node.id && e.kind == "calls")
                .filter_map(|e| {
                    let src = node_by_id.get(e.source.as_str())?;
                    Some(serde_json::json!({ "id": src.id, "label": src.effective_label(), "path": src.path, "line": src.line, "confidence": e.confidence.as_str(), "evidence": e.evidence }))
                })
                .collect();
            Ok(serde_json::json!({ "ok": true, "kind": "callers", "target": node.effective_label(), "results": items }))
        }
        "callees" => {
            let items: Vec<serde_json::Value> = graph
                .edges
                .iter()
                .filter(|e| e.source == node.id && e.kind == "calls")
                .filter_map(|e| {
                    let dst = node_by_id.get(e.target.as_str())?;
                    Some(serde_json::json!({ "id": dst.id, "label": dst.effective_label(), "path": dst.path, "line": dst.line, "confidence": e.confidence.as_str(), "evidence": e.evidence }))
                })
                .collect();
            Ok(serde_json::json!({ "ok": true, "kind": "callees", "target": node.effective_label(), "results": items }))
        }
        "importers" => {
            let items: Vec<serde_json::Value> = graph
                .edges
                .iter()
                .filter(|e| e.target == node.id && e.kind == "imports")
                .filter_map(|e| {
                    let src = node_by_id.get(e.source.as_str())?;
                    Some(serde_json::json!({ "id": src.id, "label": src.effective_label(), "path": src.path, "confidence": e.confidence.as_str(), "evidence": e.evidence }))
                })
                .collect();
            Ok(serde_json::json!({ "ok": true, "kind": "importers", "target": node.effective_label(), "results": items }))
        }
        "outline" => {
            let items: Vec<serde_json::Value> = graph
                .nodes
                .iter()
                .filter(|n| n.path == node.path && n.id != node.id)
                .map(|n| serde_json::json!({ "id": n.id, "label": n.effective_label(), "kind": n.kind, "line": n.line }))
                .collect();
            Ok(serde_json::json!({ "ok": true, "kind": "outline", "path": node.path, "results": items }))
        }
        "tests" => {
            let items: Vec<serde_json::Value> = graph
                .edges
                .iter()
                .filter(|e| e.target == node.id)
                .filter_map(|e| {
                    let src = node_by_id.get(e.source.as_str())?;
                    is_test_path(&src.path).then(|| {
                        serde_json::json!({ "id": src.id, "label": src.effective_label(), "path": src.path, "line": src.line, "relation": e.kind })
                    })
                })
                .collect();
            Ok(serde_json::json!({ "ok": true, "kind": "tests", "target": node.effective_label(), "results": items }))
        }
        _ => Err(serde_json::json!({ "ok": false, "error": format!("Unsupported lookup kind: {kind}") })),
    }
}

fn find_node_id(graph: &WorkspaceGraph, query: &str) -> Option<String> {
    let q = query.trim().to_lowercase();
    if q.is_empty() {
        return None;
    }
    if let Some(n) = graph.nodes.iter().find(|n| n.id.to_lowercase() == q) {
        return Some(n.id.clone());
    }
    if let Some(n) = graph.nodes.iter().find(|n| n.path.to_lowercase() == q) {
        return Some(n.id.clone());
    }
    if let Some(n) = graph.nodes.iter().find(|n| n.label.to_lowercase() == q) {
        return Some(n.id.clone());
    }
    graph
        .nodes
        .iter()
        .find(|n| n.label.to_lowercase().contains(&q) || n.path.to_lowercase().contains(&q))
        .map(|n| n.id.clone())
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct GraphPathHop {
    pub source: String,
    pub target: String,
    pub kind: String,
    pub confidence: EdgeConfidence,
    pub origin: EdgeOrigin,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub evidence: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct GraphPathResult {
    pub nodes: Vec<String>,
    pub hops: Vec<GraphPathHop>,
    pub confidence: EdgeConfidence,
}

pub fn shortest_path_with_confidence(
    graph: &WorkspaceGraph,
    from: &str,
    to: &str,
) -> Option<GraphPathResult> {
    let nodes = shortest_path(graph, from, to)?;
    let mut hops = Vec::new();
    let mut weakest = EdgeConfidence::Extracted;
    for pair in nodes.windows(2) {
        let a = &pair[0];
        let b = &pair[1];
        if let Some(edge) = graph
            .edges
            .iter()
            .filter(|e| (&e.source == a && &e.target == b) || (&e.source == b && &e.target == a))
            .max_by_key(|e| (e.confidence, (e.weight * 100.0) as i32))
        {
            weakest = weakest.weakest(edge.confidence);
            hops.push(GraphPathHop {
                source: a.clone(),
                target: b.clone(),
                kind: edge.kind.clone(),
                confidence: edge.confidence,
                origin: edge.origin,
                evidence: edge.evidence.clone(),
            });
        }
    }
    Some(GraphPathResult {
        nodes,
        hops,
        confidence: weakest,
    })
}

pub fn shortest_path(graph: &WorkspaceGraph, from: &str, to: &str) -> Option<Vec<String>> {
    let start = find_node_id(graph, from)?;
    let goal = find_node_id(graph, to)?;
    if start == goal {
        return Some(vec![start]);
    }
    let mut adj: BTreeMap<&str, Vec<&str>> = BTreeMap::new();
    for e in &graph.edges {
        adj.entry(e.source.as_str()).or_default().push(e.target.as_str());
        adj.entry(e.target.as_str()).or_default().push(e.source.as_str());
    }
    let mut queue = VecDeque::new();
    let mut parent: BTreeMap<&str, &str> = BTreeMap::new();
    let mut visited: BTreeSet<&str> = BTreeSet::new();
    visited.insert(start.as_str());
    queue.push_back(start.as_str());

    while let Some(cur) = queue.pop_front() {
        if cur == goal.as_str() {
            let mut path = vec![cur.to_string()];
            let mut step = cur;
            while let Some(&prev) = parent.get(step) {
                path.push(prev.to_string());
                step = prev;
            }
            path.reverse();
            return Some(path);
        }
        if let Some(nbs) = adj.get(cur) {
            for &nb in nbs {
                if visited.insert(nb) {
                    parent.insert(nb, cur);
                    queue.push_back(nb);
                }
            }
        }
    }
    None
}

pub fn affected_nodes(graph: &WorkspaceGraph, target: &str, max_depth: usize) -> Vec<String> {
    let Some(start) = find_node_id(graph, target) else {
        return Vec::new();
    };
    let mut rev_adj: BTreeMap<&str, Vec<&str>> = BTreeMap::new();
    for e in &graph.edges {
        rev_adj.entry(e.target.as_str()).or_default().push(e.source.as_str());
    }
    let mut queue = VecDeque::new();
    let mut visited: BTreeSet<String> = BTreeSet::new();
    visited.insert(start.clone());
    queue.push_back((start.as_str(), 0usize));
    let mut out = Vec::new();

    while let Some((cur, depth)) = queue.pop_front() {
        if depth >= max_depth {
            continue;
        }
        if let Some(dependents) = rev_adj.get(cur) {
            for &dep in dependents {
                if visited.insert(dep.to_string()) {
                    out.push(dep.to_string());
                    queue.push_back((dep, depth + 1));
                }
            }
        }
    }
    out
}

pub fn explain_node(graph: &WorkspaceGraph, target: &str) -> Option<GraphExplainReport> {
    let id = find_node_id(graph, target)?;
    let node = graph.nodes.iter().find(|n| n.id == id)?.clone();
    let cluster_label = graph
        .clusters
        .iter()
        .find(|c| c.id == node.cluster)
        .map(|c| c.label.clone())
        .unwrap_or_else(|| format!("Cluster {}", node.cluster + 1));
    let incoming: Vec<(String, String)> = graph
        .edges
        .iter()
        .filter(|e| e.target == id)
        .map(|e| (e.source.clone(), e.kind.clone()))
        .collect();
    let outgoing: Vec<(String, String)> = graph
        .edges
        .iter()
        .filter(|e| e.source == id)
        .map(|e| (e.target.clone(), e.kind.clone()))
        .collect();
    Some(GraphExplainReport {
        node,
        cluster_label,
        incoming,
        outgoing,
    })
}

pub fn query_graph(graph: &WorkspaceGraph, query: &str, limit: usize) -> Vec<GraphQueryHit> {
    let q_lower = query.trim().to_lowercase();
    let terms: Vec<&str> = q_lower
        .split(|c: char| !c.is_alphanumeric())
        .filter(|s| s.len() >= 2)
        .collect();
    if terms.is_empty() || limit == 0 {
        return Vec::new();
    }
    let mut hits = Vec::new();
    for n in &graph.nodes {
        let hay_label = n.label.to_lowercase();
        let hay_path = n.path.to_lowercase();
        let hay_sum = n.summary.to_lowercase();
        let mut score = 0.0f32;
        for t in &terms {
            if hay_label == *t {
                score += 4.0;
            } else if hay_label.contains(t) {
                score += 2.5;
            }
            if hay_path.contains(t) {
                score += 1.5;
            }
            if hay_sum.contains(t) {
                score += 1.0;
            }
        }
        if score <= 0.0 {
            continue;
        }
        score += (n.degree as f32).min(10.0) * 0.1;
        let neighbors: Vec<String> = graph
            .edges
            .iter()
            .filter(|e| e.source == n.id || e.target == n.id)
            .take(6)
            .map(|e| {
                if e.source == n.id {
                    format!("-> {} ({})", e.target, e.kind)
                } else {
                    format!("<- {} ({})", e.source, e.kind)
                }
            })
            .collect();
        hits.push(GraphQueryHit {
            id: n.id.clone(),
            label: n.effective_label().to_string(),
            kind: n.kind.clone(),
            path: n.path.clone(),
            cluster: n.cluster,
            score,
            summary: n.summary.clone(),
            neighbors,
        });
    }
    hits.sort_by(|a, b| {
        b.score
            .partial_cmp(&a.score)
            .unwrap_or(std::cmp::Ordering::Equal)
    });
    hits.truncate(limit);
    hits
}
