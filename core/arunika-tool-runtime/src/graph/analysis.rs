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
    if nodes.is_empty() {
        let report = format!(
            "# Knowledge Graph Summary\n\nWorkspace `{}` has no indexed nodes yet.",
            workspace_dir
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

    let mut report = String::new();
    report.push_str("# Knowledge Graph Summary\n\n");
    report.push_str(&format!(
        "- **Workspace:** `{}`\n- **Nodes:** {} | **Edges:** {} | **Clusters:** {}\n",
        workspace_dir,
        nodes.len(),
        edges.len(),
        clusters.len()
    ));
    if !god_nodes.is_empty() {
        report.push_str("\n## Key Hubs (God Nodes)\n");
        for g in &god_nodes {
            report.push_str(&format!("- `{}`\n", g));
        }
    }
    if !clusters.is_empty() {
        report.push_str("\n## Main Clusters\n");
        for c in clusters.iter().take(8) {
            report.push_str(&format!("- **{}** ({} nodes): {}\n", c.label, c.node_count, c.top_nodes.join(", ")));
        }
    }
    if !orphan_nodes.is_empty() {
        report.push_str("\n## Unconnected Files\n");
        for o in orphan_nodes.iter().take(8) {
            report.push_str(&format!("- `{}`\n", o));
        }
    }

    Ok((clusters, god_nodes, orphan_nodes, report))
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
