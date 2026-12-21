use super::GraphEdge;
use std::collections::{BTreeMap, BTreeSet, VecDeque};

pub fn compute_modularity(
    n: usize,
    adj: &[Vec<(usize, f64)>],
    communities: &[usize],
    two_m: f64,
) -> f64 {
    if n == 0 || two_m <= 0.0 {
        return 0.0;
    }
    let mut k = vec![0.0f64; n];
    for (i, nbs) in adj.iter().enumerate() {
        k[i] = nbs.iter().map(|(_, w)| *w).sum();
    }
    let mut q = 0.0f64;
    for i in 0..n {
        for &(j, w) in &adj[i] {
            if communities[i] == communities[j] {
                q += w - (k[i] * k[j]) / two_m;
            }
        }
    }
    q / two_m
}

pub fn split_disconnected_communities(
    n: usize,
    adj: &[Vec<(usize, f64)>],
    communities: &mut [usize],
) {
    let mut next_cid = 0usize;
    let mut visited = vec![false; n];
    let mut out = vec![0usize; n];
    for i in 0..n {
        if visited[i] {
            continue;
        }
        let target_comm = communities[i];
        let mut queue = VecDeque::new();
        visited[i] = true;
        out[i] = next_cid;
        queue.push_back(i);
        while let Some(u) = queue.pop_front() {
            for &(v, _) in &adj[u] {
                if !visited[v] && communities[v] == target_comm {
                    visited[v] = true;
                    out[v] = next_cid;
                    queue.push_back(v);
                }
            }
        }
        next_cid += 1;
    }
    communities.copy_from_slice(&out);
}

pub fn louvain_communities(n: usize, id_to_idx: &BTreeMap<String, usize>, edges: &[GraphEdge]) -> (Vec<usize>, f64) {
    if n == 0 {
        return (Vec::new(), 0.0);
    }
    let mut adj: Vec<Vec<(usize, f64)>> = vec![Vec::new(); n];
    let mut two_m = 0.0f64;
    for e in edges {
        if let (Some(&u), Some(&v)) = (id_to_idx.get(&e.source), id_to_idx.get(&e.target)) {
            if u == v {
                continue;
            }
            let w = (e.weight as f64).max(0.1);
            adj[u].push((v, w));
            adj[v].push((u, w));
            two_m += 2.0 * w;
        }
    }
    if two_m <= 0.0 {
        return ((0..n).collect(), 0.0);
    }

    let mut k = vec![0.0f64; n];
    for (i, nbs) in adj.iter().enumerate() {
        k[i] = nbs.iter().map(|(_, w)| *w).sum();
    }

    let mut comm: Vec<usize> = (0..n).collect();
    let mut tot: Vec<f64> = k.clone();

    for _pass in 0..8 {
        let mut improved = false;
        for i in 0..n {
            if adj[i].is_empty() {
                continue;
            }
            let ci = comm[i];
            let ki = k[i];
            let mut weights_to_comm: BTreeMap<usize, f64> = BTreeMap::new();
            for &(nb, w) in &adj[i] {
                *weights_to_comm.entry(comm[nb]).or_insert(0.0) += w;
            }
            tot[ci] -= ki;
            let ki_in_old = weights_to_comm.get(&ci).copied().unwrap_or(0.0);
            let mut best_comm = ci;
            let mut best_gain = 0.0f64;
            for (&cj, &ki_in) in &weights_to_comm {
                if cj == ci {
                    continue;
                }
                let gain = (ki_in - ki_in_old) - ki * (tot[cj] - tot[ci]) / two_m;
                if gain > best_gain + 1e-9 || ((gain - best_gain).abs() <= 1e-9 && cj < best_comm && gain > 1e-9) {
                    best_gain = gain;
                    best_comm = cj;
                }
            }
            comm[i] = best_comm;
            tot[best_comm] += ki;
            if best_comm != ci {
                improved = true;
            }
        }
        if !improved {
            break;
        }
    }

    split_disconnected_communities(n, &adj, &mut comm);
    let mut remap: BTreeMap<usize, usize> = BTreeMap::new();
    for c in &mut comm {
        let next = remap.len();
        *c = *remap.entry(*c).or_insert(next);
    }
    let q = compute_modularity(n, &adj, &comm, two_m);
    (comm, q)
}

pub fn folder_modularity(n: usize, id_to_idx: &BTreeMap<String, usize>, edges: &[GraphEdge], folder_comm: &[usize]) -> f64 {
    let mut adj: Vec<Vec<(usize, f64)>> = vec![Vec::new(); n];
    let mut two_m = 0.0f64;
    for e in edges {
        if let (Some(&u), Some(&v)) = (id_to_idx.get(&e.source), id_to_idx.get(&e.target)) {
            if u == v {
                continue;
            }
            let w = (e.weight as f64).max(0.1);
            adj[u].push((v, w));
            adj[v].push((u, w));
            two_m += 2.0 * w;
        }
    }
    let mut seen: BTreeSet<(usize, usize)> = BTreeSet::new();
    let _ = &seen;
    seen.clear();
    compute_modularity(n, &adj, folder_comm, two_m)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::graph::{EdgeConfidence, EdgeOrigin};

    #[test]
    fn louvain_beats_mixed_folder_assignment_and_stays_fast_at_2000_nodes() {
        let n = 2000usize;
        let groups = 20usize;
        let mut id_to_idx = BTreeMap::new();
        for i in 0..n {
            id_to_idx.insert(format!("n{i}"), i);
        }
        let mut edges = Vec::new();
        for g in 0..groups {
            let base = g * (n / groups);
            let sz = n / groups;
            for j in 0..sz {
                let u = base + j;
                let v1 = base + (j + 1) % sz;
                let v2 = base + (j + 2) % sz;
                edges.push(GraphEdge::with_meta(format!("n{u}"), format!("n{v1}"), "calls".into(), 1.0, EdgeConfidence::Extracted, EdgeOrigin::Resolver, None));
                edges.push(GraphEdge::with_meta(format!("n{u}"), format!("n{v2}"), "imports".into(), 1.0, EdgeConfidence::Extracted, EdgeOrigin::Resolver, None));
            }
            let bridge_u = base;
            let bridge_v = ((g + 1) % groups) * sz;
            edges.push(GraphEdge::with_meta(format!("n{bridge_u}"), format!("n{bridge_v}"), "references".into(), 0.3, EdgeConfidence::Inferred, EdgeOrigin::Resolver, None));
        }

        let folder_comm: Vec<usize> = (0..n).map(|i| i % 5).collect();
        let q_folder = folder_modularity(n, &id_to_idx, &edges, &folder_comm);

        let t0 = std::time::Instant::now();
        let (comm, q_louvain) = louvain_communities(n, &id_to_idx, &edges);
        let elapsed_ms = t0.elapsed().as_secs_f64() * 1000.0;

        assert_eq!(comm.len(), n);
        assert!(q_louvain > q_folder + 0.05, "q_louvain={q_louvain:.3} vs q_folder={q_folder:.3}");
        assert!(elapsed_ms < 2000.0, "louvain took {elapsed_ms:.1} ms");
        println!(
            "LOUVAIN_BENCH nodes={n} edges={} q_folder={q_folder:.3} q_louvain={q_louvain:.3} delta={:.3} time_ms={elapsed_ms:.1}",
            edges.len(),
            q_louvain - q_folder
        );
    }
}
