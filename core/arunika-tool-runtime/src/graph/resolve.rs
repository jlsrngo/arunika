use super::{
    CallRef, CitationRef, EdgeConfidence, EdgeOrigin, GraphEdge, GraphNode, ImportRef, InheritRef,
};
use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;

pub struct ResolveOutput {
    pub edges: Vec<GraphEdge>,
    pub ambiguous_calls: usize,
}

fn norm_path(p: &str) -> String {
    p.replace('\\', "/").trim_start_matches("./").to_string()
}

fn dir_of(rel: &str) -> &str {
    rel.rsplit_once('/').map(|(d, _)| d).unwrap_or("")
}

fn join_rel(base_dir: &str, rel_spec: &str) -> String {
    let mut parts: Vec<&str> = if base_dir.is_empty() {
        Vec::new()
    } else {
        base_dir.split('/').filter(|s| !s.is_empty()).collect()
    };
    let rel_norm = rel_spec.replace('\\', "/");
    for seg in rel_norm.split('/') {
        match seg {
            "" | "." => {}
            ".." => {
                parts.pop();
            }
            s => parts.push(s),
        }
    }
    parts.join("/")
}

fn resolve_import_target(
    src_rel: &str,
    specifier: &str,
    file_ids_by_path: &BTreeMap<String, String>,
) -> Option<String> {
    let src_dir = dir_of(src_rel);
    let src_ext = Path::new(src_rel)
        .extension()
        .and_then(|s| s.to_str())
        .unwrap_or("")
        .to_ascii_lowercase();

    let lookup = |candidate: &str| -> Option<String> {
        let lower = norm_path(candidate).to_ascii_lowercase();
        file_ids_by_path.get(&lower).cloned()
    };

    if src_ext == "rs" {
        if let Some(mod_name) = specifier.strip_prefix("mod::") {
            let direct = join_rel(src_dir, &format!("{mod_name}.rs"));
            if let Some(id) = lookup(&direct) {
                return Some(id);
            }
            let nested = join_rel(src_dir, &format!("{mod_name}/mod.rs"));
            return lookup(&nested);
        }
        let cleaned = specifier
            .trim()
            .trim_start_matches("crate::")
            .trim_start_matches("self::")
            .trim_start_matches("super::");
        let segs: Vec<&str> = cleaned.split("::").filter(|s| !s.is_empty()).collect();
        if segs.is_empty() {
            return None;
        }
        let mut root_dir = src_dir.to_string();
        if specifier.starts_with("crate::") {
            if let Some((prefix, _)) = src_rel.split_once("/src/") {
                root_dir = format!("{prefix}/src");
            } else if let Some((prefix, _)) = src_rel.split_once("/tests/") {
                root_dir = format!("{prefix}/src");
            } else if src_rel.starts_with("src/") || src_rel.starts_with("tests/") {
                root_dir = "src".to_string();
            } else {
                root_dir = String::new();
            }
        } else if specifier.starts_with("super::") {
            root_dir = dir_of(src_dir).to_string();
        }
        for len in (1..=segs.len()).rev() {
            let sub = segs[..len].join("/");
            for cand in [
                join_rel(&root_dir, &format!("{sub}.rs")),
                join_rel(&root_dir, &format!("{sub}/mod.rs")),
            ] {
                if let Some(id) = lookup(&cand) {
                    return Some(id);
                }
            }
        }
        return None;
    }

    if src_ext == "py" || src_ext == "pyw" {
        let dot_count = specifier.chars().take_while(|c| *c == '.').count();
        let rest = specifier[dot_count..].replace('.', "/");
        let mut base = src_dir.to_string();
        for _ in 1..dot_count {
            base = dir_of(&base).to_string();
        }
        let candidates = if dot_count > 0 {
            vec![
                join_rel(&base, &format!("{rest}.py")),
                join_rel(&base, &format!("{rest}/__init__.py")),
            ]
        } else {
            vec![
                join_rel(src_dir, &format!("{rest}.py")),
                join_rel(src_dir, &format!("{rest}/__init__.py")),
                format!("{rest}.py"),
                format!("{rest}/__init__.py"),
            ]
        };
        for cand in candidates {
            if let Some(id) = lookup(&cand) {
                return Some(id);
            }
        }
        return None;
    }

    let base_rel = join_rel(src_dir, specifier);
    let exts = ["", ".ts", ".tsx", ".js", ".jsx", ".mjs", ".cjs"];
    for ext in exts {
        if let Some(id) = lookup(&format!("{base_rel}{ext}")) {
            return Some(id);
        }
    }
    for idx in ["index.ts", "index.tsx", "index.js", "index.jsx"] {
        if let Some(id) = lookup(&format!("{base_rel}/{idx}")) {
            return Some(id);
        }
    }
    None
}

pub fn resolve_ast_refs(
    nodes: &[GraphNode],
    imports: &[ImportRef],
    calls: &[CallRef],
    inherits: &[InheritRef],
    citations: &[CitationRef],
) -> ResolveOutput {
    let mut id_set: BTreeSet<&str> = BTreeSet::new();
    let mut path_by_id: BTreeMap<&str, &str> = BTreeMap::new();
    let mut file_ids_by_path: BTreeMap<String, String> = BTreeMap::new();
    let mut syms_by_file: BTreeMap<String, BTreeMap<String, String>> = BTreeMap::new();
    let mut syms_global: BTreeMap<String, Vec<String>> = BTreeMap::new();
    let mut docs_by_token: BTreeMap<String, Vec<String>> = BTreeMap::new();

    for n in nodes {
        id_set.insert(n.id.as_str());
        path_by_id.insert(n.id.as_str(), n.path.as_str());
        let np = norm_path(&n.path);
        if n.id.starts_with("file:") {
            file_ids_by_path.insert(np.to_ascii_lowercase(), n.id.clone());
            let hay = format!("{} {}", n.label, n.summary).to_ascii_lowercase();
            for token in extract_doc_citation_tokens(&hay) {
                docs_by_token.entry(token).or_default().push(n.id.clone());
            }
        } else if n.kind == "symbol" || n.kind == "data" {
            let file_id = format!("file:{}", n.path);
            syms_by_file
                .entry(file_id)
                .or_default()
                .insert(n.label.clone(), n.id.clone());
            syms_global
                .entry(n.label.clone())
                .or_default()
                .push(n.id.clone());
        }
    }

    let mut edges = Vec::new();
    let mut imported_files_by_src: BTreeMap<String, BTreeSet<String>> = BTreeMap::new();
    let mut imported_syms_by_src: BTreeMap<String, BTreeMap<String, String>> = BTreeMap::new();

    for imp in imports {
        let Some(src_path) = path_by_id.get(imp.source_file_id.as_str()).copied() else {
            continue;
        };
        if let Some(target_file_id) = resolve_import_target(src_path, &imp.specifier, &file_ids_by_path) {
            if target_file_id != imp.source_file_id {
                edges.push(GraphEdge::with_meta(
                    imp.source_file_id.clone(),
                    target_file_id.clone(),
                    "imports".to_string(),
                    1.0,
                    EdgeConfidence::Extracted,
                    EdgeOrigin::Resolver,
                    Some(imp.evidence.clone()),
                ));
                imported_files_by_src
                    .entry(imp.source_file_id.clone())
                    .or_default()
                    .insert(target_file_id.clone());
                if let Some(target_syms) = syms_by_file.get(&target_file_id) {
                    let map = imported_syms_by_src
                        .entry(imp.source_file_id.clone())
                        .or_default();
                    for name in &imp.imported_names {
                        if let Some(sid) = target_syms.get(name) {
                            map.insert(name.clone(), sid.clone());
                        }
                    }
                    if imp.imported_names.is_empty() {
                        for (name, sid) in target_syms {
                            map.entry(name.clone()).or_insert_with(|| sid.clone());
                        }
                    }
                }
            }
        }
    }

    let mut ambiguous_calls = 0usize;
    for call in calls {
        if !id_set.contains(call.caller_id.as_str()) {
            continue;
        }
        let caller_path = path_by_id.get(call.caller_id.as_str()).copied().unwrap_or("");
        let caller_file_id = format!("file:{}", caller_path);

        if let Some(local_sid) = syms_by_file
            .get(&caller_file_id)
            .and_then(|m| m.get(&call.callee_name))
        {
            if local_sid != &call.caller_id {
                edges.push(GraphEdge::with_meta(
                    call.caller_id.clone(),
                    local_sid.clone(),
                    "calls".to_string(),
                    1.0,
                    EdgeConfidence::Extracted,
                    EdgeOrigin::Resolver,
                    Some(call.evidence.clone()),
                ));
            }
            continue;
        }

        if let Some(imp_sid) = imported_syms_by_src
            .get(&caller_file_id)
            .and_then(|m| m.get(&call.callee_name))
        {
            if imp_sid != &call.caller_id {
                edges.push(GraphEdge::with_meta(
                    call.caller_id.clone(),
                    imp_sid.clone(),
                    "calls".to_string(),
                    0.95,
                    EdgeConfidence::Extracted,
                    EdgeOrigin::Resolver,
                    Some(call.evidence.clone()),
                ));
            }
            continue;
        }

        if let Some(imp_files) = imported_files_by_src.get(&caller_file_id) {
            let mut hits = Vec::new();
            for tf in imp_files {
                if let Some(sid) = syms_by_file.get(tf).and_then(|m| m.get(&call.callee_name)) {
                    hits.push(sid.clone());
                }
            }
            if hits.len() == 1 && hits[0] != call.caller_id {
                edges.push(GraphEdge::with_meta(
                    call.caller_id.clone(),
                    hits[0].clone(),
                    "calls".to_string(),
                    0.9,
                    EdgeConfidence::Extracted,
                    EdgeOrigin::Resolver,
                    Some(call.evidence.clone()),
                ));
                continue;
            }
        }

        if let Some(global_hits) = syms_global.get(&call.callee_name) {
            let filtered: Vec<&String> = global_hits
                .iter()
                .filter(|id| id.as_str() != call.caller_id.as_str())
                .collect();
            if filtered.len() == 1 {
                edges.push(GraphEdge::with_meta(
                    call.caller_id.clone(),
                    filtered[0].clone(),
                    "calls".to_string(),
                    0.7,
                    EdgeConfidence::Inferred,
                    EdgeOrigin::Resolver,
                    Some(call.evidence.clone()),
                ));
            } else if filtered.len() > 1 {
                ambiguous_calls += 1;
            }
        }
    }

    for inh in inherits {
        if !id_set.contains(inh.child_id.as_str()) {
            continue;
        }
        let child_path = path_by_id.get(inh.child_id.as_str()).copied().unwrap_or("");
        let child_file_id = format!("file:{}", child_path);

        if let Some(local_pid) = syms_by_file
            .get(&child_file_id)
            .and_then(|m| m.get(&inh.parent_name))
        {
            if local_pid != &inh.child_id {
                edges.push(GraphEdge::with_meta(
                    inh.child_id.clone(),
                    local_pid.clone(),
                    inh.relation.clone(),
                    1.0,
                    EdgeConfidence::Extracted,
                    EdgeOrigin::Resolver,
                    Some(inh.evidence.clone()),
                ));
            }
            continue;
        }

        if let Some(imp_pid) = imported_syms_by_src
            .get(&child_file_id)
            .and_then(|m| m.get(&inh.parent_name))
        {
            if imp_pid != &inh.child_id {
                edges.push(GraphEdge::with_meta(
                    inh.child_id.clone(),
                    imp_pid.clone(),
                    inh.relation.clone(),
                    0.95,
                    EdgeConfidence::Extracted,
                    EdgeOrigin::Resolver,
                    Some(inh.evidence.clone()),
                ));
            }
            continue;
        }

        if let Some(global_hits) = syms_global.get(&inh.parent_name) {
            if global_hits.len() == 1 && global_hits[0] != inh.child_id {
                edges.push(GraphEdge::with_meta(
                    inh.child_id.clone(),
                    global_hits[0].clone(),
                    inh.relation.clone(),
                    0.75,
                    EdgeConfidence::Inferred,
                    EdgeOrigin::Resolver,
                    Some(inh.evidence.clone()),
                ));
            }
        }
    }

    for cit in citations {
        if !id_set.contains(cit.source_id.as_str()) {
            continue;
        }
        let tok = cit.token.to_ascii_lowercase();
        if let Some(targets) = docs_by_token.get(&tok) {
            for t in targets {
                if t != &cit.source_id {
                    edges.push(GraphEdge::with_meta(
                        cit.source_id.clone(),
                        t.clone(),
                        "cites".to_string(),
                        0.75,
                        EdgeConfidence::Inferred,
                        EdgeOrigin::Resolver,
                        Some(cit.evidence.clone()),
                    ));
                }
            }
        }
    }

    ResolveOutput {
        edges,
        ambiguous_calls,
    }
}

fn extract_doc_citation_tokens(lower_hay: &str) -> Vec<String> {
    let mut out = Vec::new();
    let norm = lower_hay.replace('_', "-");
    for prefix in ["adr-", "rfc-", "rfc "] {
        let mut start = 0;
        while let Some(pos) = norm[start..].find(prefix) {
            let abs = start + pos;
            let after = &norm[abs + prefix.len()..];
            let digits: String = after.chars().take_while(|c| c.is_ascii_digit()).collect();
            if !digits.is_empty() {
                let canonical_prefix = if prefix.starts_with("adr") { "adr" } else { "rfc" };
                let num = digits.trim_start_matches('0');
                let num = if num.is_empty() { "0" } else { num };
                out.push(format!("{canonical_prefix}-{num}"));
            }
            start = abs + prefix.len();
        }
    }
    out
}
