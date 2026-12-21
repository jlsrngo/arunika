use super::{
    CallRef, CitationRef, EdgeConfidence, EdgeOrigin, GraphEdge, GraphNode, ImportRef, InheritRef,
    ParsedFileFragment,
};
use std::collections::BTreeSet;
use std::path::Path;
use std::time::{Duration, Instant};
use tree_sitter::{Language, Node, ParseOptions, Parser};

pub const MAX_AST_FILE_BYTES: usize = 1024 * 1024;
pub const AST_PARSE_TIMEOUT_MS: u64 = 200;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LangId {
    Rust,
    Python,
    TypeScript,
    Tsx,
    JavaScript,
    Go,
    Java,
    C,
    Cpp,
    CSharp,
    Ruby,
    Php,
}

#[derive(Clone, Copy)]
struct LangSpec {
    id: LangId,
    label: &'static str,
    symbol_kinds: &'static [&'static str],
    call_kinds: &'static [&'static str],
    import_kinds: &'static [&'static str],
}

const LANG_SPECS: &[LangSpec] = &[
    LangSpec {
        id: LangId::Rust,
        label: "Rust",
        symbol_kinds: &[
            "function_item",
            "function_signature_item",
            "struct_item",
            "enum_item",
            "trait_item",
            "mod_item",
        ],
        call_kinds: &["call_expression"],
        import_kinds: &["use_declaration", "mod_item"],
    },
    LangSpec {
        id: LangId::Python,
        label: "Python",
        symbol_kinds: &["function_definition", "class_definition"],
        call_kinds: &["call"],
        import_kinds: &["import_statement", "import_from_statement"],
    },
    LangSpec {
        id: LangId::TypeScript,
        label: "TypeScript",
        symbol_kinds: &[
            "function_declaration",
            "method_definition",
            "class_declaration",
            "interface_declaration",
            "type_alias_declaration",
            "enum_declaration",
        ],
        call_kinds: &["call_expression", "new_expression"],
        import_kinds: &["import_statement", "export_statement"],
    },
    LangSpec {
        id: LangId::Tsx,
        label: "TSX",
        symbol_kinds: &[
            "function_declaration",
            "method_definition",
            "class_declaration",
            "interface_declaration",
            "type_alias_declaration",
            "enum_declaration",
        ],
        call_kinds: &["call_expression", "new_expression"],
        import_kinds: &["import_statement", "export_statement"],
    },
    LangSpec {
        id: LangId::JavaScript,
        label: "JavaScript",
        symbol_kinds: &[
            "function_declaration",
            "method_definition",
            "class_declaration",
        ],
        call_kinds: &["call_expression", "new_expression"],
        import_kinds: &["import_statement", "export_statement"],
    },
    LangSpec {
        id: LangId::Go,
        label: "Go",
        symbol_kinds: &[
            "function_declaration",
            "method_declaration",
            "type_spec",
        ],
        call_kinds: &["call_expression"],
        import_kinds: &["import_spec"],
    },
    LangSpec {
        id: LangId::Java,
        label: "Java",
        symbol_kinds: &[
            "class_declaration",
            "interface_declaration",
            "enum_declaration",
            "method_declaration",
        ],
        call_kinds: &["method_invocation", "object_creation_expression"],
        import_kinds: &["import_declaration"],
    },
    LangSpec {
        id: LangId::C,
        label: "C",
        symbol_kinds: &[
            "function_definition",
            "struct_specifier",
            "enum_specifier",
        ],
        call_kinds: &["call_expression"],
        import_kinds: &["preproc_include"],
    },
    LangSpec {
        id: LangId::Cpp,
        label: "C++",
        symbol_kinds: &[
            "function_definition",
            "class_specifier",
            "struct_specifier",
            "enum_specifier",
        ],
        call_kinds: &["call_expression"],
        import_kinds: &["preproc_include"],
    },
    LangSpec {
        id: LangId::CSharp,
        label: "C#",
        symbol_kinds: &[
            "class_declaration",
            "interface_declaration",
            "struct_declaration",
            "enum_declaration",
            "method_declaration",
        ],
        call_kinds: &["invocation_expression", "object_creation_expression"],
        import_kinds: &["using_directive"],
    },
    LangSpec {
        id: LangId::Ruby,
        label: "Ruby",
        symbol_kinds: &["method", "class", "module"],
        call_kinds: &["call"],
        import_kinds: &["call"],
    },
    LangSpec {
        id: LangId::Php,
        label: "PHP",
        symbol_kinds: &[
            "function_definition",
            "method_declaration",
            "class_declaration",
            "interface_declaration",
            "trait_declaration",
        ],
        call_kinds: &["function_call_expression", "member_call_expression", "object_creation_expression"],
        import_kinds: &["namespace_use_declaration"],
    },
];

pub fn detect_lang(ext: &str) -> Option<LangId> {
    match ext {
        "rs" => Some(LangId::Rust),
        "py" | "pyw" => Some(LangId::Python),
        "ts" | "mts" | "cts" => Some(LangId::TypeScript),
        "tsx" => Some(LangId::Tsx),
        "js" | "jsx" | "mjs" | "cjs" => Some(LangId::JavaScript),
        "go" => Some(LangId::Go),
        "java" => Some(LangId::Java),
        "c" | "h" => Some(LangId::C),
        "cpp" | "cc" | "cxx" | "hpp" | "hh" | "hxx" => Some(LangId::Cpp),
        "cs" => Some(LangId::CSharp),
        "rb" => Some(LangId::Ruby),
        "php" => Some(LangId::Php),
        _ => None,
    }
}

fn lang_spec(id: LangId) -> &'static LangSpec {
    LANG_SPECS.iter().find(|s| s.id == id).unwrap()
}

fn ts_language(id: LangId) -> Language {
    match id {
        LangId::Rust => tree_sitter_rust::LANGUAGE.into(),
        LangId::Python => tree_sitter_python::LANGUAGE.into(),
        LangId::TypeScript => tree_sitter_typescript::LANGUAGE_TYPESCRIPT.into(),
        LangId::Tsx => tree_sitter_typescript::LANGUAGE_TSX.into(),
        LangId::JavaScript => tree_sitter_javascript::LANGUAGE.into(),
        LangId::Go => tree_sitter_go::LANGUAGE.into(),
        LangId::Java => tree_sitter_java::LANGUAGE.into(),
        LangId::C => tree_sitter_c::LANGUAGE.into(),
        LangId::Cpp => tree_sitter_cpp::LANGUAGE.into(),
        LangId::CSharp => tree_sitter_c_sharp::LANGUAGE.into(),
        LangId::Ruby => tree_sitter_ruby::LANGUAGE.into(),
        LangId::Php => tree_sitter_php::LANGUAGE_PHP.into(),
    }
}

fn node_text<'a>(node: Node<'_>, src: &'a [u8]) -> &'a str {
    node.utf8_text(src).unwrap_or("")
}

fn clean_ident(raw: &str) -> String {
    raw.trim()
        .trim_matches('"')
        .trim_matches('\'')
        .trim_start_matches('&')
        .trim_start_matches("mut ")
        .trim()
        .to_string()
}

fn short_type_name(raw: &str) -> String {
    let trimmed = raw.trim();
    let base = trimmed
        .split('<')
        .next()
        .unwrap_or(trimmed)
        .rsplit("::")
        .next()
        .unwrap_or(trimmed)
        .rsplit('.')
        .next()
        .unwrap_or(trimmed)
        .trim();
    base.chars()
        .filter(|c| c.is_ascii_alphanumeric() || *c == '_')
        .collect()
}

fn unwrap_declarator_name(node: Node<'_>, src: &[u8]) -> Option<String> {
    if matches!(
        node.kind(),
        "identifier" | "type_identifier" | "property_identifier" | "field_identifier"
    ) {
        let s = clean_ident(node_text(node, src));
        return (!s.is_empty()).then_some(s);
    }
    if let Some(d) = node.child_by_field_name("declarator") {
        if let Some(name) = unwrap_declarator_name(d, src) {
            return Some(name);
        }
    }
    let mut c = node.walk();
    for ch in node.named_children(&mut c) {
        if matches!(
            ch.kind(),
            "identifier" | "type_identifier" | "property_identifier" | "field_identifier"
        ) {
            let s = clean_ident(node_text(ch, src));
            if !s.is_empty() {
                return Some(s);
            }
        }
    }
    None
}

fn find_symbol_name(node: Node<'_>, src: &[u8]) -> Option<String> {
    if let Some(n) = node.child_by_field_name("name") {
        let s = clean_ident(node_text(n, src));
        if !s.is_empty() {
            return Some(s);
        }
    }
    if let Some(d) = node.child_by_field_name("declarator") {
        if let Some(s) = unwrap_declarator_name(d, src) {
            return Some(s);
        }
    }
    let mut cursor = node.walk();
    for ch in node.children(&mut cursor) {
        if matches!(
            ch.kind(),
            "identifier" | "type_identifier" | "property_identifier"
        ) {
            let s = clean_ident(node_text(ch, src));
            if !s.is_empty() {
                return Some(s);
            }
        }
    }
    None
}

fn parse_rust_use_items(raw: &str) -> Vec<(String, Vec<String>)> {
    let cleaned = raw
        .trim()
        .trim_start_matches("pub ")
        .trim_start_matches("pub(crate) ")
        .trim_start_matches("use ")
        .trim_end_matches(';')
        .trim();
    if cleaned.is_empty() {
        return Vec::new();
    }
    if let (Some(open), Some(close)) = (cleaned.find('{'), cleaned.rfind('}')) {
        if open < close {
            let prefix = cleaned[..open].trim().trim_end_matches("::").to_string();
            let inner = &cleaned[open + 1..close];
            let mut names = Vec::new();
            for part in inner.split(',') {
                let item = part.trim();
                if item.is_empty() || item == "self" || item == "*" {
                    continue;
                }
                let base = item.split(" as ").next().unwrap_or(item).trim();
                let short = base.rsplit("::").next().unwrap_or(base).trim();
                if !short.is_empty() {
                    names.push(short.to_string());
                }
            }
            return vec![(prefix, names)];
        }
    }
    let base = cleaned.split(" as ").next().unwrap_or(cleaned).trim();
    if let Some((prefix, tail)) = base.rsplit_once("::") {
        let names = if tail == "*" || tail == "self" {
            Vec::new()
        } else {
            vec![tail.to_string()]
        };
        vec![(prefix.trim().to_string(), names)]
    } else {
        vec![(base.to_string(), Vec::new())]
    }
}

fn parse_js_import_names(stmt: &str) -> Vec<String> {
    let mut names = Vec::new();
    if let (Some(open), Some(close)) = (stmt.find('{'), stmt.find('}')) {
        if open < close {
            for part in stmt[open + 1..close].split(',') {
                let item = part.trim();
                if item.is_empty() {
                    continue;
                }
                let item = item.trim_start_matches("type ").trim();
                let local = item.split(" as ").last().unwrap_or(item).trim();
                if !local.is_empty() {
                    names.push(local.to_string());
                }
            }
        }
    }
    let after_kw = stmt
        .trim()
        .trim_start_matches("import ")
        .trim_start_matches("type ")
        .trim();
    if !after_kw.starts_with('{') && !after_kw.starts_with('*') && !after_kw.starts_with('"') && !after_kw.starts_with('\'') {
        if let Some(first) = after_kw.split([',', ' ']).next() {
            let trimmed = first.trim();
            if !trimmed.is_empty() && trimmed != "from" {
                names.push(trimmed.to_string());
            }
        }
    }
    names
}

fn extract_rationale_comment(text: &str) -> Option<(&'static str, String)> {
    let stripped = text
        .trim()
        .trim_start_matches("///")
        .trim_start_matches("//!")
        .trim_start_matches("//")
        .trim_start_matches("/*")
        .trim_end_matches("*/")
        .trim_start_matches('#')
        .trim();
    for tag in ["NOTE:", "WHY:", "HACK:", "DECISION:"] {
        if let Some(rest) = stripped.strip_prefix(tag) {
            let body = rest.trim();
            if !body.is_empty() {
                return Some((tag, body.chars().take(160).collect()));
            }
        }
        let upper = stripped.to_ascii_uppercase();
        if upper.starts_with(tag) && stripped.len() >= tag.len() {
            let body = stripped[tag.len()..].trim();
            if !body.is_empty() {
                return Some((tag, body.chars().take(160).collect()));
            }
        }
    }
    None
}

fn extract_call_target(node: Node<'_>, lang: LangId, src: &[u8]) -> Option<(String, bool)> {
    let raw_target = match lang {
        LangId::Python => node.child_by_field_name("function"),
        LangId::Rust => node.child_by_field_name("function"),
        LangId::TypeScript | LangId::Tsx | LangId::JavaScript => {
            if node.kind() == "new_expression" {
                node.child_by_field_name("constructor")
            } else {
                node.child_by_field_name("function")
            }
        }
        LangId::Go | LangId::C | LangId::Cpp => node.child_by_field_name("function"),
        LangId::Java => {
            if node.kind() == "object_creation_expression" {
                node.child_by_field_name("type")
            } else {
                node.child_by_field_name("name")
            }
        }
        LangId::CSharp => {
            if node.kind() == "object_creation_expression" {
                node.child_by_field_name("type")
            } else {
                node.child_by_field_name("function")
            }
        }
        LangId::Ruby => node.child_by_field_name("method"),
        LangId::Php => {
            if node.kind() == "object_creation_expression" {
                node.child_by_field_name("type")
            } else if node.kind() == "member_call_expression" {
                node.child_by_field_name("name")
            } else {
                node.child_by_field_name("function")
            }
        }
    }?;
    let kind = raw_target.kind();
    let txt = node_text(raw_target, src).trim();
    if txt.is_empty() {
        return None;
    }
    if matches!(kind, "identifier" | "type_identifier") {
        let name = clean_ident(txt);
        return (!name.is_empty()).then_some((name, false));
    }
    if matches!(
        kind,
        "field_expression" | "member_expression" | "attribute"
    ) {
        let field = raw_target
            .child_by_field_name("field")
            .or_else(|| raw_target.child_by_field_name("property"))
            .or_else(|| raw_target.child_by_field_name("attribute"));
        let obj = raw_target
            .child_by_field_name("value")
            .or_else(|| raw_target.child_by_field_name("object"));
        let method = field.map(|f| clean_ident(node_text(f, src))).unwrap_or_default();
        let is_self = obj
            .map(|o| matches!(node_text(o, src).trim(), "self" | "this" | "super"))
            .unwrap_or(false);
        if !method.is_empty() {
            return Some((method, is_self));
        }
    }
    if kind == "scoped_identifier" {
        let name = short_type_name(txt);
        return (!name.is_empty()).then_some((name, false));
    }
    None
}

struct WalkCtx<'a> {
    spec: &'static LangSpec,
    src: &'a [u8],
    rel: &'a str,
    fid: &'a str,
    nodes: Vec<GraphNode>,
    raw_refs: Vec<(String, String, String)>,
    imports: Vec<ImportRef>,
    calls: Vec<CallRef>,
    inherits: Vec<InheritRef>,
    rationale_edges: Vec<GraphEdge>,
    citations: Vec<CitationRef>,
    seen_syms: BTreeSet<String>,
    symbol_positions: Vec<(usize, String)>,
    rationale_nodes: Vec<(usize, String)>,
}

impl<'a> WalkCtx<'a> {
    fn walk(&mut self, node: Node<'_>, scope_id: &str) {
        let kind = node.kind();
        let line = node.start_position().row + 1;

        if matches!(kind, "line_comment" | "block_comment" | "comment") {
            let txt = node_text(node, self.src);
            if let Some((tag, body)) = extract_rationale_comment(txt) {
                let rid = format!("rat:{}::L{}", self.rel, line);
                let label = format!("{} {}", tag, body.chars().take(40).collect::<String>());
                self.nodes.push(GraphNode {
                    id: rid.clone(),
                    label: label.clone(),
                    display_label: label,
                    kind: "rationale".to_string(),
                    path: self.rel.to_string(),
                    line,
                    cluster: 0,
                    summary: format!("{} {}", tag, body),
                    degree: 0,
                });
                self.rationale_nodes.push((line, rid));
            }
            return;
        }

        if self.spec.import_kinds.contains(&kind) {
            self.handle_import(node);
        }

        if kind == "impl_item" && self.spec.id == LangId::Rust {
            self.handle_rust_impl(node);
        }

        let mut next_scope = scope_id.to_string();
        if self.spec.symbol_kinds.contains(&kind) {
            if kind == "mod_item" && self.spec.id == LangId::Rust {
                if node.child_by_field_name("body").is_none() {
                    return;
                }
            }
            if let Some(name) = find_symbol_name(node, self.src) {
                let sid = format!("sym:{}::{}", self.rel, name);
                if self.seen_syms.insert(name.clone()) {
                    let sym_kind = if kind.contains("class")
                        || kind.contains("struct")
                        || kind.contains("enum")
                        || kind.contains("trait")
                        || kind.contains("interface")
                        || kind.contains("type_alias")
                    {
                        "symbol"
                    } else {
                        "symbol"
                    };
                    self.nodes.push(GraphNode {
                        id: sid.clone(),
                        label: name.clone(),
                        display_label: name.clone(),
                        kind: sym_kind.to_string(),
                        path: self.rel.to_string(),
                        line,
                        cluster: 0,
                        summary: format!("{} {} `{}` in {}", self.spec.label, kind, name, self.rel),
                        degree: 0,
                    });
                    self.raw_refs.push((self.fid.to_string(), sid.clone(), "defines".to_string()));
                    self.symbol_positions.push((line, sid.clone()));
                }
                if self.spec.id == LangId::Python && kind == "class_definition" {
                    self.handle_python_inheritance(node, &sid);
                }
                if matches!(
                    self.spec.id,
                    LangId::TypeScript | LangId::Tsx | LangId::JavaScript
                ) && kind == "class_declaration"
                {
                    self.handle_ts_js_heritage(node, &sid);
                }
                if self.spec.id == LangId::Java && kind == "class_declaration" {
                    self.handle_java_heritage(node, &sid);
                }
                if self.spec.id == LangId::Cpp && matches!(kind, "class_specifier" | "struct_specifier") {
                    self.handle_cpp_heritage(node, &sid);
                }
                if self.spec.id == LangId::Php && kind == "class_declaration" {
                    self.handle_php_heritage(node, &sid);
                }
                if !matches!(
                    kind,
                    "struct_item" | "enum_item" | "interface_declaration" | "type_alias_declaration"
                ) {
                    next_scope = sid;
                }
            }
        }

        if self.spec.call_kinds.contains(&kind) {
            if let Some((callee, is_self)) = extract_call_target(node, self.spec.id, self.src) {
                let evidence = node_text(node, self.src)
                    .lines()
                    .next()
                    .unwrap_or("")
                    .trim()
                    .chars()
                    .take(80)
                    .collect::<String>();
                self.calls.push(CallRef {
                    caller_id: scope_id.to_string(),
                    callee_name: callee,
                    receiver_is_self: is_self,
                    line,
                    evidence,
                });
            }
        } else if self.spec.id == LangId::Rust && kind == "macro_invocation" {
            let mut c = node.walk();
            let tt = node
                .child_by_field_name("token_tree")
                .or_else(|| node.children(&mut c).find(|ch| ch.kind() == "token_tree"));
            if let Some(tt) = tt {
                self.extract_rust_macro_calls(tt, scope_id, line);
            }
        }

        let mut cursor = node.walk();
        for ch in node.children(&mut cursor) {
            self.walk(ch, &next_scope);
        }
    }

    fn handle_import(&mut self, node: Node<'_>) {
        let txt = node_text(node, self.src).trim();
        let evidence = txt.lines().next().unwrap_or(txt).chars().take(120).collect::<String>();
        match self.spec.id {
            LangId::Rust => {
                if node.kind() == "mod_item" {
                    if let Some(name) = find_symbol_name(node, self.src) {
                        if node.child_by_field_name("body").is_none() {
                            self.imports.push(ImportRef {
                                source_file_id: self.fid.to_string(),
                                specifier: format!("mod::{}", name),
                                imported_names: vec![name],
                                is_relative: true,
                                evidence,
                            });
                        }
                    }
                    return;
                }
                for (prefix, names) in parse_rust_use_items(txt) {
                    self.imports.push(ImportRef {
                        source_file_id: self.fid.to_string(),
                        specifier: prefix,
                        imported_names: names,
                        is_relative: false,
                        evidence: evidence.clone(),
                    });
                }
            }
            LangId::Python => {
                let clean = txt.trim_start_matches("from ").trim_start_matches("import ").trim();
                if txt.starts_with("from ") {
                    if let Some((module, rest)) = clean.split_once(" import ") {
                        let spec = module.trim().to_string();
                        let names: Vec<String> = rest
                            .trim_matches(|c| c == '(' || c == ')')
                            .split(',')
                            .filter_map(|p| {
                                let base = p.trim().split(" as ").next().unwrap_or("").trim();
                                (!base.is_empty() && base != "*").then(|| base.to_string())
                            })
                            .collect();
                        let is_rel = spec.starts_with('.');
                        self.imports.push(ImportRef {
                            source_file_id: self.fid.to_string(),
                            specifier: spec,
                            imported_names: names,
                            is_relative: is_rel,
                            evidence,
                        });
                    }
                } else {
                    for part in clean.split(',') {
                        let spec = part.trim().split(" as ").next().unwrap_or("").trim();
                        if !spec.is_empty() {
                            self.imports.push(ImportRef {
                                source_file_id: self.fid.to_string(),
                                specifier: spec.to_string(),
                                imported_names: Vec::new(),
                                is_relative: false,
                                evidence: evidence.clone(),
                            });
                        }
                    }
                }
            }
            LangId::TypeScript | LangId::Tsx | LangId::JavaScript => {
                if let Some(src_node) = node.child_by_field_name("source") {
                    let spec = clean_ident(node_text(src_node, self.src));
                    if !spec.is_empty() {
                        let names = parse_js_import_names(txt);
                        let is_rel = spec.starts_with('.');
                        self.imports.push(ImportRef {
                            source_file_id: self.fid.to_string(),
                            specifier: spec,
                            imported_names: names,
                            is_relative: is_rel,
                            evidence,
                        });
                    }
                }
            }
            LangId::Go => {
                let path_node = node.child_by_field_name("path").unwrap_or(node);
                let spec = clean_ident(node_text(path_node, self.src));
                if !spec.is_empty() {
                    self.imports.push(ImportRef {
                        source_file_id: self.fid.to_string(),
                        specifier: spec,
                        imported_names: Vec::new(),
                        is_relative: false,
                        evidence,
                    });
                }
            }
            LangId::Java | LangId::CSharp | LangId::Php => {
                let cleaned = txt
                    .trim_start_matches("import ")
                    .trim_start_matches("static ")
                    .trim_start_matches("using ")
                    .trim_start_matches("use ")
                    .trim_end_matches(';')
                    .trim();
                if !cleaned.is_empty() {
                    let short = short_type_name(cleaned);
                    self.imports.push(ImportRef {
                        source_file_id: self.fid.to_string(),
                        specifier: cleaned.to_string(),
                        imported_names: if short.is_empty() { Vec::new() } else { vec![short] },
                        is_relative: false,
                        evidence,
                    });
                }
            }
            LangId::C | LangId::Cpp => {
                if let Some(path_node) = node.child_by_field_name("path") {
                    let spec = node_text(path_node, self.src)
                        .trim()
                        .trim_matches(['"', '<', '>'])
                        .to_string();
                    if !spec.is_empty() {
                        self.imports.push(ImportRef {
                            source_file_id: self.fid.to_string(),
                            specifier: spec,
                            imported_names: Vec::new(),
                            is_relative: node_text(path_node, self.src).trim().starts_with('"'),
                            evidence,
                        });
                    }
                }
            }
            LangId::Ruby => {
                let method = node
                    .child_by_field_name("method")
                    .map(|m| node_text(m, self.src).trim())
                    .unwrap_or("");
                if matches!(method, "require" | "require_relative") {
                    if let Some(args) = node.child_by_field_name("arguments") {
                        let spec = clean_ident(node_text(args, self.src).trim_matches(['(', ')']));
                        if !spec.is_empty() {
                            self.imports.push(ImportRef {
                                source_file_id: self.fid.to_string(),
                                specifier: spec,
                                imported_names: Vec::new(),
                                is_relative: method == "require_relative",
                                evidence,
                            });
                        }
                    }
                }
            }
        }
    }

    fn handle_rust_impl(&mut self, node: Node<'_>) {
        let Some(trait_node) = node.child_by_field_name("trait") else {
            return;
        };
        let Some(type_node) = node.child_by_field_name("type") else {
            return;
        };
        let trait_name = short_type_name(node_text(trait_node, self.src));
        let type_name = short_type_name(node_text(type_node, self.src));
        if trait_name.is_empty() || type_name.is_empty() {
            return;
        }
        let child_id = format!("sym:{}::{}", self.rel, type_name);
        let evidence = node_text(node, self.src)
            .lines()
            .next()
            .unwrap_or("")
            .trim()
            .chars()
            .take(100)
            .collect::<String>();
        self.inherits.push(InheritRef {
            child_id,
            parent_name: trait_name,
            relation: "mixes_in".to_string(),
            evidence,
        });
    }

    fn handle_python_inheritance(&mut self, node: Node<'_>, child_id: &str) {
        let Some(sup) = node.child_by_field_name("superclasses") else {
            return;
        };
        let evidence = node_text(node, self.src)
            .lines()
            .next()
            .unwrap_or("")
            .trim()
            .chars()
            .take(100)
            .collect::<String>();
        let mut cursor = sup.walk();
        for ch in sup.named_children(&mut cursor) {
            let parent = short_type_name(node_text(ch, self.src));
            if !parent.is_empty() && parent != "object" {
                self.inherits.push(InheritRef {
                    child_id: child_id.to_string(),
                    parent_name: parent,
                    relation: "inherits".to_string(),
                    evidence: evidence.clone(),
                });
            }
        }
    }

    fn extract_rust_macro_calls(&mut self, token_tree: Node<'_>, scope_id: &str, line: usize) {
        let raw = node_text(token_tree, self.src);
        let bytes = raw.as_bytes();
        let mut i = 0;
        while i < bytes.len() {
            if bytes[i].is_ascii_alphabetic() || bytes[i] == b'_' {
                let start = i;
                while i < bytes.len() && (bytes[i].is_ascii_alphanumeric() || bytes[i] == b'_') {
                    i += 1;
                }
                let mut j = i;
                while j < bytes.len() && bytes[j].is_ascii_whitespace() {
                    j += 1;
                }
                if j < bytes.len() && bytes[j] == b'(' {
                    let prev_is_dot_or_colon = start > 0 && matches!(bytes[start - 1], b'.' | b':');
                    let ident = &raw[start..i];
                    if !prev_is_dot_or_colon
                        && !matches!(
                            ident,
                            "if" | "for" | "while" | "match" | "loop" | "Some" | "None" | "Ok" | "Err"
                        )
                    {
                        self.calls.push(CallRef {
                            caller_id: scope_id.to_string(),
                            callee_name: ident.to_string(),
                            receiver_is_self: false,
                            line,
                            evidence: raw.lines().next().unwrap_or(raw).trim().chars().take(80).collect(),
                        });
                    }
                }
            } else {
                i += 1;
            }
        }
    }

    fn handle_ts_js_heritage(&mut self, node: Node<'_>, child_id: &str) {
        let evidence = node_text(node, self.src)
            .lines()
            .next()
            .unwrap_or("")
            .trim()
            .chars()
            .take(100)
            .collect::<String>();
        let mut cursor = node.walk();
        for ch in node.children(&mut cursor) {
            if ch.kind() == "class_heritage" {
                let mut h_cursor = ch.walk();
                for clause in ch.named_children(&mut h_cursor) {
                    if clause.kind() == "extends_clause" || clause.kind() == "implements_clause" {
                        let rel = if clause.kind() == "implements_clause" {
                            "mixes_in"
                        } else {
                            "inherits"
                        };
                        let mut c_cursor = clause.walk();
                        for t in clause.named_children(&mut c_cursor) {
                            let parent = short_type_name(node_text(t, self.src));
                            if !parent.is_empty() {
                                self.inherits.push(InheritRef {
                                    child_id: child_id.to_string(),
                                    parent_name: parent,
                                    relation: rel.to_string(),
                                    evidence: evidence.clone(),
                                });
                            }
                        }
                    } else if matches!(clause.kind(), "identifier" | "type_identifier" | "member_expression") {
                        let parent = short_type_name(node_text(clause, self.src));
                        if !parent.is_empty() {
                            self.inherits.push(InheritRef {
                                child_id: child_id.to_string(),
                                parent_name: parent,
                                relation: "inherits".to_string(),
                                evidence: evidence.clone(),
                            });
                        }
                    }
                }
            }
        }
    }

    fn handle_java_heritage(&mut self, node: Node<'_>, child_id: &str) {
        let evidence = node_text(node, self.src).lines().next().unwrap_or("").trim().chars().take(100).collect::<String>();
        let mut cursor = node.walk();
        for ch in node.children(&mut cursor) {
            if ch.kind() == "superclass" {
                let parent = short_type_name(node_text(ch, self.src).trim_start_matches("extends "));
                if !parent.is_empty() {
                    self.inherits.push(InheritRef {
                        child_id: child_id.to_string(),
                        parent_name: parent,
                        relation: "inherits".to_string(),
                        evidence: evidence.clone(),
                    });
                }
            } else if ch.kind() == "super_interfaces" {
                let mut ic = ch.walk();
                for t in ch.named_children(&mut ic) {
                    let parent = short_type_name(node_text(t, self.src));
                    if !parent.is_empty() {
                        self.inherits.push(InheritRef {
                            child_id: child_id.to_string(),
                            parent_name: parent,
                            relation: "mixes_in".to_string(),
                            evidence: evidence.clone(),
                        });
                    }
                }
            }
        }
    }

    fn handle_cpp_heritage(&mut self, node: Node<'_>, child_id: &str) {
        let evidence = node_text(node, self.src).lines().next().unwrap_or("").trim().chars().take(100).collect::<String>();
        let mut cursor = node.walk();
        for ch in node.children(&mut cursor) {
            if ch.kind() == "base_class_clause" {
                let mut bc = ch.walk();
                for item in ch.named_children(&mut bc) {
                    if matches!(item.kind(), "type_identifier" | "qualified_identifier") {
                        let parent = short_type_name(node_text(item, self.src));
                        if !parent.is_empty() {
                            self.inherits.push(InheritRef {
                                child_id: child_id.to_string(),
                                parent_name: parent,
                                relation: "inherits".to_string(),
                                evidence: evidence.clone(),
                            });
                        }
                    }
                }
            }
        }
    }

    fn handle_php_heritage(&mut self, node: Node<'_>, child_id: &str) {
        let evidence = node_text(node, self.src).lines().next().unwrap_or("").trim().chars().take(100).collect::<String>();
        let mut cursor = node.walk();
        for ch in node.children(&mut cursor) {
            if ch.kind() == "base_clause" || ch.kind() == "class_interface_clause" {
                let rel = if ch.kind() == "class_interface_clause" { "mixes_in" } else { "inherits" };
                let mut ic = ch.walk();
                for t in ch.named_children(&mut ic) {
                    let parent = short_type_name(node_text(t, self.src));
                    if !parent.is_empty() {
                        self.inherits.push(InheritRef {
                            child_id: child_id.to_string(),
                            parent_name: parent,
                            relation: rel.to_string(),
                            evidence: evidence.clone(),
                        });
                    }
                }
            }
        }
    }

    fn link_rationales(&mut self) {
        for (r_line, rid) in &self.rationale_nodes {
            let nearest = self
                .symbol_positions
                .iter()
                .filter(|(s_line, _)| *s_line >= *r_line)
                .min_by_key(|(s_line, _)| *s_line - *r_line)
                .or_else(|| {
                    self.symbol_positions
                        .iter()
                        .min_by_key(|(s_line, _)| s_line.abs_diff(*r_line))
                });
            let target = nearest
                .map(|(_, sid)| sid.clone())
                .unwrap_or_else(|| self.fid.to_string());
            self.rationale_edges.push(GraphEdge::with_meta(
                rid.clone(),
                target,
                "explains".to_string(),
                1.0,
                EdgeConfidence::Extracted,
                EdgeOrigin::Parser,
                None,
            ));
        }
    }
}

pub fn parse_code_ast(
    full_path: &Path,
    rel: &str,
    bytes: &[u8],
    lang_id: LangId,
) -> Result<ParsedFileFragment, String> {
    if bytes.len() > MAX_AST_FILE_BYTES {
        return Err(format!("ast_size_limit_exceeded: {}", rel));
    }
    let spec = lang_spec(lang_id);
    let mut parser = Parser::new();
    parser
        .set_language(&ts_language(lang_id))
        .map_err(|e| format!("set_language_failed: {}", e))?;

    let deadline = Instant::now() + Duration::from_millis(AST_PARSE_TIMEOUT_MS);
    let mut timed_out = false;
    let mut cb = |_: &tree_sitter::ParseState| -> bool {
        if Instant::now() >= deadline {
            timed_out = true;
            true
        } else {
            false
        }
    };
    let opts = ParseOptions::new().progress_callback(&mut cb);
    let tree = parser
        .parse_with_options(
            &mut |byte, _| {
                if byte < bytes.len() {
                    &bytes[byte..]
                } else {
                    &[]
                }
            },
            None,
            Some(opts),
        )
        .ok_or_else(|| {
            if timed_out {
                format!("ast_parse_timeout: {}", rel)
            } else {
                format!("ast_parse_failed: {}", rel)
            }
        })?;

    let label = full_path
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or(rel)
        .to_string();
    let fid = format!("file:{}", rel);
    let text = String::from_utf8_lossy(bytes);
    let summary = super::parsers::first_summary_line_pub(&text, &format!("{} file ({})", spec.label, rel));

    let mut ctx = WalkCtx {
        spec,
        src: bytes,
        rel,
        fid: &fid,
        nodes: vec![GraphNode {
            id: fid.clone(),
            label: label.clone(),
            display_label: label,
            kind: "code".to_string(),
            path: rel.to_string(),
            line: 1,
            cluster: 0,
            summary,
            degree: 0,
        }],
        raw_refs: Vec::new(),
        imports: Vec::new(),
        calls: Vec::new(),
        inherits: Vec::new(),
        rationale_edges: Vec::new(),
        citations: super::parsers::extract_citations(&fid, &text),
        seen_syms: BTreeSet::new(),
        symbol_positions: Vec::new(),
        rationale_nodes: Vec::new(),
    };

    ctx.walk(tree.root_node(), &fid);
    ctx.link_rationales();

    Ok(ParsedFileFragment {
        nodes: ctx.nodes,
        raw_refs: ctx.raw_refs,
        imports: ctx.imports,
        calls: ctx.calls,
        inherits: ctx.inherits,
        rationale_edges: ctx.rationale_edges,
        citations: ctx.citations,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::graph::resolve::resolve_ast_refs;

    #[test]
    fn parses_rationale_comments_and_citations_and_handles_ambiguous_calls() {
        let rs_a = b"pub fn dup_helper() {}\npub fn alpha() { dup_helper(); }\n";
        let rs_b = b"pub fn dup_helper() {}\n";
        let rs_c = b"pub fn beta() {\n    dup_helper();\n}\n";
        let fa = parse_code_ast(Path::new("a.rs"), "a.rs", rs_a, LangId::Rust).unwrap();
        let fb = parse_code_ast(Path::new("b.rs"), "b.rs", rs_b, LangId::Rust).unwrap();
        let fc = parse_code_ast(Path::new("c.rs"), "c.rs", rs_c, LangId::Rust).unwrap();

        let mut nodes = Vec::new();
        let mut calls = Vec::new();
        for f in [fa, fb, fc] {
            nodes.extend(f.nodes);
            calls.extend(f.calls);
        }
        let resolved = resolve_ast_refs(&nodes, &[], &calls, &[], &[]);
        assert_eq!(resolved.ambiguous_calls, 1);
        assert!(resolved
            .edges
            .iter()
            .any(|e| e.source == "sym:a.rs::alpha" && e.target == "sym:a.rs::dup_helper" && e.confidence == EdgeConfidence::Extracted));
        assert!(!resolved
            .edges
            .iter()
            .any(|e| e.source == "sym:c.rs::beta" && e.kind == "calls"));
    }

    #[test]
    fn extracts_rationale_explains_and_skips_oversized_ast() {
        let src = b"// WHY: keep rounding deterministic per ADR-001\npub fn compute() {}\n";
        let frag = parse_code_ast(Path::new("m.rs"), "m.rs", src, LangId::Rust).unwrap();
        assert!(frag.nodes.iter().any(|n| n.kind == "rationale"));
        assert!(frag
            .rationale_edges
            .iter()
            .any(|e| e.kind == "explains" && e.target == "sym:m.rs::compute" && e.confidence == EdgeConfidence::Extracted));
        assert!(frag.citations.iter().any(|c| c.token == "adr-1"));

        let huge = vec![b' '; MAX_AST_FILE_BYTES + 16];
        assert!(parse_code_ast(Path::new("big.rs"), "big.rs", &huge, LangId::Rust).is_err());

        let broken = b"pub fn broken( {{{";
        assert!(parse_code_ast(Path::new("broken.rs"), "broken.rs", broken, LangId::Rust).is_ok());
    }

    #[test]
    fn emits_distinct_mixes_in_and_inherits_and_parses_all_tier2_languages() {
        let rs = b"pub trait Rule {}\npub struct MyRule {}\nimpl Rule for MyRule {}\n";
        let fr = parse_code_ast(Path::new("r.rs"), "r.rs", rs, LangId::Rust).unwrap();
        assert!(fr.inherits.iter().any(|i| i.relation == "mixes_in" && i.parent_name == "Rule"));

        let ts = b"interface Ser {}\nclass Base {}\nclass Child extends Base implements Ser {}\n";
        let ft = parse_code_ast(Path::new("t.ts"), "t.ts", ts, LangId::TypeScript).unwrap();
        assert!(ft.inherits.iter().any(|i| i.relation == "inherits" && i.parent_name == "Base"));
        assert!(ft.inherits.iter().any(|i| i.relation == "mixes_in" && i.parent_name == "Ser"));

        let cases: &[(LangId, &str, &[u8])] = &[
            (LangId::Go, "a.go", b"package main\nimport \"fmt\"\nfunc run() { fmt.Println() }\n"),
            (LangId::Java, "A.java", b"import java.util.List;\nclass Sub extends Base implements Runner { void go() {} }\n"),
            (LangId::C, "a.c", b"#include \"util.h\"\nint run() { return helper(); }\n"),
            (LangId::Cpp, "a.cpp", b"#include \"base.hpp\"\nclass Sub : public Base { void run() {} };\n"),
            (LangId::CSharp, "A.cs", b"using System;\nclass App { void Run() {} }\n"),
            (LangId::Ruby, "a.rb", b"require_relative \"helper\"\nclass App\n  def run; end\nend\n"),
            (LangId::Php, "a.php", b"<?php\nuse App\\Helper;\nclass Sub extends Base implements Contract { public function run() {} }\n"),
        ];
        for (lang, fname, src) in cases {
            let frag = parse_code_ast(Path::new(fname), fname, src, *lang).unwrap();
            assert!(frag.nodes.len() >= 2, "expected symbols for {fname}");
        }
    }
}
