use super::{sha256_hex, EdgeConfidence, EdgeOrigin, GraphEdge, GraphNode};
use arunika_contracts::memory::workspace_arunika_dir;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};

pub const SEMANTIC_CACHE_DIR_NAME: &str = "graph-semantic-cache";
pub const MAX_SEMANTIC_CHUNK_CHARS: usize = 8_000;
pub const MAX_SEMANTIC_DOCS: usize = 200;
pub const MAX_SEMANTIC_TOTAL_CHARS: usize = 1_500_000;
pub const MAX_ENTITIES_PER_CHUNK: usize = 40;
pub const MAX_RELATIONS_PER_CHUNK: usize = 40;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SemanticEntity {
    #[serde(rename = "type", default)]
    pub kind: String,
    pub name: String,
    pub evidence: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SemanticRelation {
    pub from: String,
    pub to: String,
    pub relation: String,
    pub evidence: String,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct SemanticExtractionPayload {
    #[serde(default)]
    pub entities: Vec<SemanticEntity>,
    #[serde(default)]
    pub relations: Vec<SemanticRelation>,
}

#[derive(Debug, Clone, Default)]
pub struct SemanticRunStats {
    pub docs_processed: usize,
    pub docs_cached: usize,
    pub total_chars_sent: usize,
    pub entities_kept: usize,
    pub entities_dropped_evidence: usize,
    pub relations_kept: usize,
    pub relations_dropped_evidence: usize,
    pub truncated: bool,
}

pub struct SemanticMergeResult {
    pub nodes: Vec<GraphNode>,
    pub edges: Vec<GraphEdge>,
    pub stats: SemanticRunStats,
}

pub fn semantic_cache_dir(workspace_dir: &str) -> PathBuf {
    workspace_arunika_dir(workspace_dir).join(SEMANTIC_CACHE_DIR_NAME)
}

pub fn clear_semantic_cache(workspace_dir: &str) -> Result<(), String> {
    let dir = semantic_cache_dir(workspace_dir);
    if dir.exists() {
        std::fs::remove_dir_all(&dir).map_err(|e| e.to_string())?;
    }
    Ok(())
}

pub fn collapse_ws(text: &str) -> String {
    text.split_whitespace().collect::<Vec<_>>().join(" ")
}

pub fn evidence_matches_source(source_text: &str, evidence: &str) -> bool {
    let ev = collapse_ws(evidence);
    if ev.is_empty() {
        return false;
    }
    let src = collapse_ws(source_text);
    src.contains(&ev)
}

pub fn normalize_entity_key(kind: &str, raw_name: &str) -> String {
    let k = kind.trim().to_ascii_lowercase();
    if k == "document_no" {
        return raw_name
            .chars()
            .filter(|c| !c.is_whitespace())
            .collect::<String>()
            .to_ascii_lowercase();
    }
    let lower = raw_name.to_ascii_lowercase();
    let tokens: Vec<String> = lower
        .split(|c: char| !c.is_ascii_alphanumeric())
        .filter(|t| !t.is_empty())
        .filter(|t| !matches!(*t, "pt" | "cv" | "tbk" | "ud" | "ltd" | "inc" | "llc"))
        .map(|t| t.to_string())
        .collect();
    if tokens.is_empty() {
        collapse_ws(&lower)
    } else {
        tokens.join(" ")
    }
}

pub fn parse_semantic_json(raw: &str) -> Option<SemanticExtractionPayload> {
    let trimmed = raw.trim();
    let stripped = trimmed
        .strip_prefix("```json")
        .or_else(|| trimmed.strip_prefix("```"))
        .map(|s| s.trim_end_matches("```").trim())
        .unwrap_or(trimmed);
    let mut payload: SemanticExtractionPayload = serde_json::from_str(stripped).ok()?;
    payload.entities.truncate(MAX_ENTITIES_PER_CHUNK);
    payload.relations.truncate(MAX_RELATIONS_PER_CHUNK);
    Some(payload)
}

pub fn split_chunks(text: &str, max_chars: usize) -> Vec<String> {
    if text.chars().count() <= max_chars {
        return vec![text.to_string()];
    }
    let mut out = Vec::new();
    let mut buf = String::new();
    let mut count = 0usize;
    for ch in text.chars() {
        buf.push(ch);
        count += 1;
        if count >= max_chars {
            out.push(std::mem::take(&mut buf));
            count = 0;
        }
    }
    if !buf.is_empty() {
        out.push(buf);
    }
    out
}

pub fn run_semantic_extraction<F>(
    workspace_dir: &str,
    enabled: bool,
    docs: &[(String, String)],
    mut call_llm: F,
) -> SemanticMergeResult
where
    F: FnMut(&str) -> Result<String, String>,
{
    if !enabled || docs.is_empty() {
        return SemanticMergeResult {
            nodes: Vec::new(),
            edges: Vec::new(),
            stats: SemanticRunStats::default(),
        };
    }

    let cache_dir = semantic_cache_dir(workspace_dir);
    let mut stats = SemanticRunStats::default();
    let mut entity_nodes: BTreeMap<String, GraphNode> = BTreeMap::new();
    let mut edges: Vec<GraphEdge> = Vec::new();
    let mut seen_edges: BTreeSet<(String, String, String)> = BTreeSet::new();

    for (doc_id, text) in docs {
        if stats.docs_processed + stats.docs_cached >= MAX_SEMANTIC_DOCS
            || stats.total_chars_sent >= MAX_SEMANTIC_TOTAL_CHARS
        {
            stats.truncated = true;
            break;
        }
        let hash = sha256_hex(text.as_bytes());
        let cache_file = cache_dir.join(format!("{hash}.json"));
        let cached_payload = std::fs::read_to_string(&cache_file)
            .ok()
            .and_then(|s| serde_json::from_str::<SemanticExtractionPayload>(&s).ok());

        let payload = if let Some(p) = cached_payload {
            stats.docs_cached += 1;
            p
        } else {
            let mut merged = SemanticExtractionPayload::default();
            let mut hit_cap = false;
            for chunk in split_chunks(text, MAX_SEMANTIC_CHUNK_CHARS) {
                let c_len = chunk.chars().count();
                if stats.total_chars_sent + c_len > MAX_SEMANTIC_TOTAL_CHARS {
                    stats.truncated = true;
                    hit_cap = true;
                    break;
                }
                stats.total_chars_sent += c_len;
                let mut parsed = None;
                for _attempt in 0..2 {
                    if let Ok(resp) = call_llm(&chunk) {
                        if let Some(p) = parse_semantic_json(&resp) {
                            parsed = Some(p);
                            break;
                        }
                    }
                }
                if let Some(p) = parsed {
                    for ent in p.entities {
                        if evidence_matches_source(&chunk, &ent.evidence) {
                            merged.entities.push(ent);
                        } else {
                            stats.entities_dropped_evidence += 1;
                        }
                    }
                    for rel in p.relations {
                        if evidence_matches_source(&chunk, &rel.evidence) {
                            merged.relations.push(rel);
                        } else {
                            stats.relations_dropped_evidence += 1;
                        }
                    }
                }
            }
            if !hit_cap && std::fs::create_dir_all(&cache_dir).is_ok() {
                if let Ok(raw) = serde_json::to_string(&merged) {
                    let _ = std::fs::write(&cache_file, raw);
                }
            }
            stats.docs_processed += 1;
            merged
        };

        for ent in payload.entities {
            if !evidence_matches_source(text, &ent.evidence) {
                stats.entities_dropped_evidence += 1;
                continue;
            }
            let norm_key = normalize_entity_key(&ent.kind, &ent.name);
            if norm_key.is_empty() {
                continue;
            }
            let eid = format!("ent:{}:{}", ent.kind.trim().to_ascii_lowercase(), norm_key);
            entity_nodes.entry(eid.clone()).or_insert_with(|| GraphNode {
                id: eid.clone(),
                label: ent.name.clone(),
                display_label: ent.name.clone(),
                kind: "entity".to_string(),
                path: norm_key.clone(),
                line: 1,
                cluster: 0,
                summary: format!("{} entity `{}`", ent.kind, ent.name),
                degree: 0,
            });
            let e_key = (doc_id.clone(), eid.clone(), "mentions".to_string());
            if seen_edges.insert(e_key) {
                edges.push(GraphEdge::with_meta(
                    doc_id.clone(),
                    eid,
                    "mentions".to_string(),
                    0.8,
                    EdgeConfidence::Inferred,
                    EdgeOrigin::Llm,
                    Some(ent.evidence),
                ));
                stats.entities_kept += 1;
            }
        }

        for rel in payload.relations {
            if !evidence_matches_source(text, &rel.evidence) {
                stats.relations_dropped_evidence += 1;
                continue;
            }
            let from_key = normalize_entity_key("other", &rel.from);
            let to_key = normalize_entity_key("other", &rel.to);
            let from_id = entity_nodes
                .keys()
                .find(|k| k.ends_with(&format!(":{from_key}")))
                .cloned();
            let to_id = entity_nodes
                .keys()
                .find(|k| k.ends_with(&format!(":{to_key}")))
                .cloned();
            if let (Some(fid), Some(tid)) = (from_id, to_id) {
                if fid != tid {
                    let e_key = (fid.clone(), tid.clone(), rel.relation.clone());
                    if seen_edges.insert(e_key) {
                        edges.push(GraphEdge::with_meta(
                            fid,
                            tid,
                            rel.relation,
                            0.75,
                            EdgeConfidence::Inferred,
                            EdgeOrigin::Llm,
                            Some(rel.evidence),
                        ));
                        stats.relations_kept += 1;
                    }
                }
            }
        }
    }

    SemanticMergeResult {
        nodes: entity_nodes.into_values().collect(),
        edges,
        stats,
    }
}

pub fn preview_semantic_scope(docs: &[(String, String)]) -> (usize, usize) {
    let count = docs.len().min(MAX_SEMANTIC_DOCS);
    let chars: usize = docs
        .iter()
        .take(count)
        .map(|(_, t)| t.chars().count())
        .sum::<usize>()
        .min(MAX_SEMANTIC_TOTAL_CHARS);
    (count, chars)
}

pub fn is_valid_semantic_doc(rel_path: &Path) -> bool {
    let s = rel_path.to_string_lossy();
    !arunika_contracts::ignore::is_ignored_temp_or_internal_path(&s)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn normalizes_indonesian_entities_and_doc_numbers() {
        assert_eq!(
            normalize_entity_key("vendor", "PT Maju Jaya"),
            normalize_entity_key("vendor", "Maju Jaya, PT")
        );
        assert_eq!(
            normalize_entity_key("vendor", "CV Sumber Makmur"),
            normalize_entity_key("vendor", "Sumber Makmur CV")
        );
        assert_eq!(
            normalize_entity_key("document_no", "INV 2026-101"),
            "inv2026-101"
        );
    }

    #[test]
    fn disabled_switch_sends_zero_calls_and_bad_evidence_is_dropped() {
        let ws = std::env::temp_dir().join(format!(
            "arunika-sem-test-{}",
            arunika_contracts::paths::now_ms()
        ));
        let _ = std::fs::remove_dir_all(&ws);
        std::fs::create_dir_all(&ws).unwrap();
        let ws_str = ws.to_string_lossy().to_string();

        let docs = vec![
            ("file:a.md".to_string(), "Faktur INV-2026-101 dari PT Maju Jaya.".to_string()),
            ("file:b.md".to_string(), "Kontrak dengan Maju Jaya, PT untuk cetak.".to_string()),
        ];

        let mut calls = 0usize;
        let off = run_semantic_extraction(&ws_str, false, &docs, |_| {
            calls += 1;
            Ok("{}".to_string())
        });
        assert_eq!(calls, 0);
        assert!(off.nodes.is_empty());

        let mut attempts = 0usize;
        let res = run_semantic_extraction(&ws_str, true, &docs, |chunk| {
            attempts += 1;
            if attempts == 1 {
                return Ok("not valid json".to_string());
            }
            if chunk.contains("INV-2026-101") {
                Ok(serde_json::json!({
                    "entities": [
                        { "type": "vendor", "name": "PT Maju Jaya", "evidence": "PT Maju Jaya" },
                        { "type": "vendor", "name": "Hallucinated Corp", "evidence": "tidak ada di teks" }
                    ],
                    "relations": []
                })
                .to_string())
            } else {
                Ok(serde_json::json!({
                    "entities": [
                        { "type": "vendor", "name": "Maju Jaya, PT", "evidence": "Maju Jaya, PT" }
                    ],
                    "relations": []
                })
                .to_string())
            }
        });

        assert_eq!(res.nodes.len(), 1);
        assert_eq!(res.edges.len(), 2);
        assert!(res.edges.iter().all(|e| e.confidence == EdgeConfidence::Inferred && e.origin == EdgeOrigin::Llm));
        assert_eq!(res.stats.entities_dropped_evidence, 1);

        let mut cached_calls = 0usize;
        let res2 = run_semantic_extraction(&ws_str, true, &docs, |_| {
            cached_calls += 1;
            Ok("{}".to_string())
        });
        assert_eq!(cached_calls, 0);
        assert_eq!(res2.stats.docs_cached, 2);

        clear_semantic_cache(&ws_str).unwrap();
        assert!(!semantic_cache_dir(&ws_str).exists());
        let _ = std::fs::remove_dir_all(&ws);
    }
}
