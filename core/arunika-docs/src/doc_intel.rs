use std::collections::HashSet;

#[derive(Debug, Clone, PartialEq)]
pub enum CitationLocator {
    PdfPage { page: u32, bbox: Option<[f32; 4]> },
    SheetCell { sheet: String, cell: String },
    DocSection { section: String, paragraph: u32 },
    Slide { index: u32 },
}

#[derive(Debug, Clone, PartialEq)]
pub struct EvidenceCitation {
    pub file: String,
    pub locator: CitationLocator,
    pub excerpt: String,
}

impl EvidenceCitation {
    pub fn validate(&self) -> Result<(), String> {
        if self.file.trim().is_empty() {
            return Err("Citation file path must not be empty.".to_string());
        }
        match &self.locator {
            CitationLocator::PdfPage { page, .. } if *page == 0 => {
                Err("PDF page number must be 1-based.".to_string())
            }
            CitationLocator::SheetCell { sheet, cell }
                if sheet.trim().is_empty() || cell.trim().is_empty() =>
            {
                Err("SheetCell locator requires non-empty sheet and cell.".to_string())
            }
            CitationLocator::DocSection { section, .. } if section.trim().is_empty() => {
                Err("DocSection locator requires non-empty section.".to_string())
            }
            CitationLocator::Slide { index } if *index == 0 => {
                Err("Slide index must be 1-based.".to_string())
            }
            _ => Ok(()),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CanonicalBlockKind {
    Heading,
    Paragraph,
    Table,
    ListItem,
    Caption,
    PageBreak,
}

#[derive(Debug, Clone, PartialEq)]
pub struct CanonicalBlock {
    pub kind: CanonicalBlockKind,
    pub level: Option<u8>,
    pub page: u32,
    pub text: String,
    pub citation: Option<EvidenceCitation>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct CanonicalDocument {
    pub source_file: String,
    pub format: String,
    pub title: String,
    pub blocks: Vec<CanonicalBlock>,
}

impl CanonicalDocument {
    pub fn from_markdown(source_file: &str, title: &str, markdown: &str) -> Self {
        let mut blocks = Vec::new();
        let mut page: u32 = 1;
        let mut para_idx: u32 = 0;
        let mut current_section = title.to_string();

        for raw_line in markdown.lines() {
            let line = raw_line.trim();
            if line.is_empty() {
                continue;
            }
            if line == "---page---" || line == "\u{000C}" {
                blocks.push(CanonicalBlock {
                    kind: CanonicalBlockKind::PageBreak,
                    level: None,
                    page,
                    text: String::new(),
                    citation: None,
                });
                page += 1;
                continue;
            }
            if line.starts_with('#') {
                let hashes = line.chars().take_while(|&c| c == '#').count() as u8;
                let text = line[hashes as usize..].trim().to_string();
                if !text.is_empty() {
                    current_section = text.clone();
                    blocks.push(CanonicalBlock {
                        kind: CanonicalBlockKind::Heading,
                        level: Some(hashes.min(6)),
                        page,
                        text: text.clone(),
                        citation: Some(EvidenceCitation {
                            file: source_file.to_string(),
                            locator: CitationLocator::DocSection {
                                section: text,
                                paragraph: 0,
                            },
                            excerpt: String::new(),
                        }),
                    });
                }
                continue;
            }
            let (kind, text) = if line.starts_with('|') && line.ends_with('|') {
                (CanonicalBlockKind::Table, line.to_string())
            } else if line.starts_with("- ") || line.starts_with("* ") {
                (CanonicalBlockKind::ListItem, line[2..].trim().to_string())
            } else {
                (CanonicalBlockKind::Paragraph, line.to_string())
            };
            para_idx += 1;
            let excerpt: String = text.chars().take(120).collect();
            blocks.push(CanonicalBlock {
                kind,
                level: None,
                page,
                text,
                citation: Some(EvidenceCitation {
                    file: source_file.to_string(),
                    locator: CitationLocator::DocSection {
                        section: current_section.clone(),
                        paragraph: para_idx,
                    },
                    excerpt,
                }),
            });
        }

        Self {
            source_file: source_file.to_string(),
            format: "markdown".to_string(),
            title: title.to_string(),
            blocks,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TocNode {
    pub node_id: String,
    pub title: String,
    pub level: u8,
    pub start_page: u32,
    pub end_page: u32,
    pub summary: String,
    pub children: Vec<TocNode>,
}

pub fn build_toc_tree(doc: &CanonicalDocument) -> Vec<TocNode> {
    let mut flat: Vec<(u8, String, u32, String)> = Vec::new();
    for block in &doc.blocks {
        match block.kind {
            CanonicalBlockKind::Heading => {
                flat.push((
                    block.level.unwrap_or(1),
                    block.text.clone(),
                    block.page,
                    String::new(),
                ));
            }
            CanonicalBlockKind::Paragraph | CanonicalBlockKind::ListItem => {
                if let Some(last) = flat.last_mut() {
                    if last.3.len() < 160 {
                        if !last.3.is_empty() {
                            last.3.push(' ');
                        }
                        let remain = 160usize.saturating_sub(last.3.len());
                        last.3.push_str(&block.text.chars().take(remain).collect::<String>());
                    }
                }
            }
            _ => {}
        }
    }

    let last_page = doc.blocks.last().map(|b| b.page).unwrap_or(1);
    let mut roots: Vec<TocNode> = Vec::new();
    let mut stack: Vec<TocNode> = Vec::new();

    for (idx, (level, title, start_page, summary)) in flat.into_iter().enumerate() {
        let node = TocNode {
            node_id: format!("{:04}", idx + 1),
            title,
            level,
            start_page,
            end_page: last_page,
            summary,
            children: Vec::new(),
        };
        while let Some(top) = stack.last() {
            if top.level >= level {
                let mut finished = stack.pop().unwrap();
                finished.end_page = start_page.max(finished.start_page);
                if let Some(parent) = stack.last_mut() {
                    parent.children.push(finished);
                } else {
                    roots.push(finished);
                }
            } else {
                break;
            }
        }
        stack.push(node);
    }

    while let Some(mut finished) = stack.pop() {
        finished.end_page = last_page.max(finished.start_page);
        if let Some(parent) = stack.last_mut() {
            parent.children.push(finished);
        } else {
            roots.push(finished);
        }
    }

    roots
}

#[derive(Debug, Clone, PartialEq)]
pub struct TocSearchHit {
    pub node_id: String,
    pub title: String,
    pub start_page: u32,
    pub end_page: u32,
    pub score: f64,
    pub summary: String,
}

fn collect_toc_hits(nodes: &[TocNode], terms: &HashSet<String>, out: &mut Vec<TocSearchHit>) {
    for n in nodes {
        let title_low = n.title.to_ascii_lowercase();
        let sum_low = n.summary.to_ascii_lowercase();
        let mut score = 0.0;
        for t in terms {
            if title_low.contains(t.as_str()) {
                score += 10.0;
            }
            if sum_low.contains(t.as_str()) {
                score += 3.0;
            }
        }
        if score > 0.0 {
            out.push(TocSearchHit {
                node_id: n.node_id.clone(),
                title: n.title.clone(),
                start_page: n.start_page,
                end_page: n.end_page,
                score,
                summary: n.summary.clone(),
            });
        }
        collect_toc_hits(&n.children, terms, out);
    }
}

pub fn search_toc_tree(nodes: &[TocNode], query: &str, limit: usize) -> Vec<TocSearchHit> {
    let terms: HashSet<String> = query
        .split_whitespace()
        .map(|t| t.trim_matches(|c: char| !c.is_alphanumeric()).to_ascii_lowercase())
        .filter(|t| t.len() >= 2)
        .collect();
    if terms.is_empty() {
        return Vec::new();
    }
    let mut hits = Vec::new();
    collect_toc_hits(nodes, &terms, &mut hits);
    hits.sort_by(|a, b| b.score.partial_cmp(&a.score).unwrap_or(std::cmp::Ordering::Equal));
    hits.truncate(limit.max(1));
    hits
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DocVerdict {
    Yes,
    No,
    Maybe,
    Iff,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DocVerificationReport {
    pub verdict: DocVerdict,
    pub unresolved_placeholders: Vec<String>,
    pub invalid_citations: usize,
}

pub fn verify_canonical_document(
    doc: &CanonicalDocument,
    required_placeholders: &[&str],
) -> DocVerificationReport {
    let mut unresolved = Vec::new();
    let mut invalid_citations = 0usize;

    for block in &doc.blocks {
        if let Some(ref c) = block.citation {
            if c.validate().is_err() {
                invalid_citations += 1;
            }
        }
        for ph in required_placeholders {
            if !ph.is_empty() && block.text.contains(ph) && !unresolved.contains(&ph.to_string()) {
                unresolved.push((*ph).to_string());
            }
        }
    }

    let verdict = if !unresolved.is_empty() || invalid_citations > 0 {
        DocVerdict::No
    } else if doc.blocks.is_empty() {
        DocVerdict::Maybe
    } else {
        DocVerdict::Yes
    };

    DocVerificationReport {
        verdict,
        unresolved_placeholders: unresolved,
        invalid_citations,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn toc_tree_hierarchy_page_ranges_and_search() {
        let md = "\
# Executive Summary
Revenue rose 18% in Q4.
## Regional Breakdown
Java contributed 60% of sales.
---page---
# Financial Statements
Balance sheet and cash flow overview.
## Revenue Notes
Deferred revenue adjustment footnote.
";
        let doc = CanonicalDocument::from_markdown("annual-2026.md", "Annual Report", md);
        let tree = build_toc_tree(&doc);
        assert_eq!(tree.len(), 2);
        assert_eq!(tree[0].title, "Executive Summary");
        assert_eq!(tree[0].children.len(), 1);
        assert_eq!(tree[0].children[0].title, "Regional Breakdown");
        assert_eq!(tree[1].start_page, 2);
        assert_eq!(tree[1].children[0].title, "Revenue Notes");

        let hits = search_toc_tree(&tree, "revenue footnote", 3);
        assert!(!hits.is_empty());
        assert_eq!(hits[0].title, "Revenue Notes");
        assert_eq!(hits[0].start_page, 2);
    }

    #[test]
    fn citations_and_doc_verifier_validate_evidence_and_placeholders() {
        let ok_cit = EvidenceCitation {
            file: "report.pdf".to_string(),
            locator: CitationLocator::PdfPage {
                page: 3,
                bbox: Some([10.0, 20.0, 200.0, 40.0]),
            },
            excerpt: "Total Rp 12.000.000".to_string(),
        };
        assert!(ok_cit.validate().is_ok());

        let bad_cit = EvidenceCitation {
            file: "report.pdf".to_string(),
            locator: CitationLocator::PdfPage { page: 0, bbox: None },
            excerpt: String::new(),
        };
        assert!(bad_cit.validate().is_err());

        let doc = CanonicalDocument::from_markdown("contract.md", "Contract", "# Terms\nSigned by {{CLIENT_NAME}}.");
        let bad = verify_canonical_document(&doc, &["{{CLIENT_NAME}}"]);
        assert_eq!(bad.verdict, DocVerdict::No);
        assert_eq!(bad.unresolved_placeholders, vec!["{{CLIENT_NAME}}"]);

        let clean = CanonicalDocument::from_markdown("contract.md", "Contract", "# Terms\nSigned by PT Arunika.");
        let ok = verify_canonical_document(&clean, &["{{CLIENT_NAME}}"]);
        assert_eq!(ok.verdict, DocVerdict::Yes);
    }
}
