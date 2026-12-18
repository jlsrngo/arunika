pub mod model;

use crate::engine_bridge::EngineBridge;
use crate::theme::tabular_nums;
use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::input::{Input, InputEvent, InputState, Textarea, TextareaState};
use gpui_kit::component::scroll::ScrollableElement as _;
use gpui_kit::component::{ActiveTheme as _, Icon, IconName, Sizable as _, StyledExt as _};
use gpui_kit::{
    AppContext as _, Context, Entity, InteractiveElement as _, IntoElement, ParentElement as _,
    PathPromptOptions, Render, SharedString, StatefulInteractiveElement as _, Styled as _,
    Subscription, Window, div, prelude::FluentBuilder as _, px, uniform_list,
};
use model::{
    KnowledgeEdge, KnowledgeNode, KnowledgeViewMode, encode_dir_query, filter_knowledge_nodes,
    parse_knowledge_edges, parse_knowledge_nodes,
};
use serde_json::{Value, json};
use std::ops::Range;

#[derive(Debug, Clone)]
pub enum KnowledgePageEvent {
    CloseRequested,
}

impl gpui_kit::EventEmitter<KnowledgePageEvent> for KnowledgePage {}

pub struct KnowledgePage {
    engine: EngineBridge,
    workspace_path: SharedString,
    nodes: Vec<KnowledgeNode>,
    edges: Vec<KnowledgeEdge>,
    selected_id: Option<String>,
    view_mode: KnowledgeViewMode,
    active_only: bool,
    search_input: Entity<InputState>,
    search_query: String,

    title_input: Entity<InputState>,
    city_input: Entity<InputState>,
    content_input: Entity<TextareaState>,
    urls_input: Entity<TextareaState>,

    syncing: bool,
    banner: Option<(bool, SharedString)>,
    _subscriptions: Vec<Subscription>,
}

impl KnowledgePage {
    pub fn new(engine: EngineBridge, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let workspace_path: SharedString = engine
            .engine()
            .active_workspace_root()
            .unwrap_or_default()
            .into();
        let search_input = cx.new(|cx| InputState::new(window, cx).placeholder("Filter knowledge nodes..."));
        let search_sub = cx.subscribe(&search_input, |this, state, event, cx| {
            if let InputEvent::Change = event {
                this.search_query = state.read(cx).value().to_string();
                cx.notify();
            }
        });
        let title_input = cx.new(|cx| InputState::new(window, cx).placeholder("Node title"));
        let city_input = cx.new(|cx| InputState::new(window, cx).placeholder("Tag / Location (optional)"));
        let content_input = cx.new(|cx| {
            let mut st = TextareaState::new(window, cx).placeholder("Knowledge content, SOP rules, or context...");
            st.set_auto_grow(4, 14, cx);
            st
        });
        let urls_input = cx.new(|cx| {
            let mut st = TextareaState::new(window, cx).placeholder("One URL per line (Google Sheets or reference links)");
            st.set_auto_grow(2, 6, cx);
            st
        });

        let page = Self {
            engine,
            workspace_path,
            nodes: Vec::new(),
            edges: Vec::new(),
            selected_id: None,
            view_mode: KnowledgeViewMode::Graph,
            active_only: false,
            search_input,
            search_query: String::new(),
            title_input,
            city_input,
            content_input,
            urls_input,
            syncing: false,
            banner: None,
            _subscriptions: vec![search_sub],
        };
        page.refresh(window, cx);
        page
    }

    pub fn set_workspace_path(
        &mut self,
        path: SharedString,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.workspace_path != path {
            self.workspace_path = path;
            self.selected_id = None;
            self.refresh(window, cx);
        }
    }

    fn dir_qs(&self) -> String {
        let ws = self.workspace_path.to_string();
        if ws.trim().is_empty() {
            String::new()
        } else {
            format!("?directory={}", encode_dir_query(&ws))
        }
    }

    pub fn refresh(&self, window: &mut Window, cx: &mut Context<Self>) {
        let engine = self.engine.clone();
        let qs = self.dir_qs();
        let win = window.window_handle();
        cx.spawn(async move |this, cx| {
            let nodes_res = engine
                .dispatch_json("GET", &format!("/api/knowledge{}", qs), Value::Null)
                .await;
            let edges_res = engine
                .dispatch_json("GET", &format!("/api/knowledge/edges{}", qs), Value::Null)
                .await;
            let _ = cx.update_window(win, |_, window, app| {
                let _ = this.update(app, |page, cx| {
                    if let Ok(v) = nodes_res {
                        page.nodes = parse_knowledge_nodes(&v);
                    }
                    if let Ok(v) = edges_res {
                        page.edges = parse_knowledge_edges(&v);
                    }
                    if let Some(sel) = page.selected_id.clone() {
                        if let Some(node) = page.nodes.iter().find(|n| n.id == sel).cloned() {
                            page.load_inspector(&node, window, cx);
                        } else {
                            page.selected_id = None;
                        }
                    }
                    cx.notify();
                });
            });
        })
        .detach();
    }

    fn load_inspector(&self, node: &KnowledgeNode, window: &mut Window, cx: &mut Context<Self>) {
        self.title_input
            .update(cx, |st, cx| st.set_value(node.title.clone(), window, cx));
        self.city_input
            .update(cx, |st, cx| st.set_value(node.city.clone(), window, cx));
        self.content_input
            .update(cx, |st, cx| st.set_value(node.content.clone(), window, cx));
        self.urls_input
            .update(cx, |st, cx| st.set_value(node.urls.join("\n"), window, cx));
    }

    fn select_node(&mut self, id: String, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(node) = self.nodes.iter().find(|n| n.id == id).cloned() {
            self.selected_id = Some(id);
            self.load_inspector(&node, window, cx);
            cx.notify();
        }
    }

    fn create_node(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let count = self.nodes.len();
        let px_pos = 140.0 + ((count % 4) as f64) * 210.0;
        let py_pos = 110.0 + ((count / 4) as f64) * 145.0;
        let engine = self.engine.clone();
        let qs = self.dir_qs();
        let win = window.window_handle();
        cx.spawn(async move |this, cx| {
            let created = engine
                .dispatch_json(
                    "POST",
                    &format!("/api/knowledge{}", qs),
                    json!({
                        "title": format!("Knowledge Note {}", count + 1),
                        "content": "",
                        "type": "note",
                        "positionX": px_pos,
                        "positionY": py_pos,
                    }),
                )
                .await;
            if let Ok(v) = &created {
                if let Some(nid) = v.pointer("/data/id").and_then(|s| s.as_str()) {
                    let _ = engine
                        .dispatch_json(
                            "POST",
                            &format!("/api/knowledge/edges{}", qs),
                            json!({
                                "sourceId": nid,
                                "targetId": "main-ai-node",
                            }),
                        )
                        .await;
                }
            }
            let _ = cx.update_window(win, |_, window, app| {
                let _ = this.update(app, |page, cx| {
                    match created {
                        Ok(v) => {
                            if let Some(nid) = v.pointer("/data/id").and_then(|s| s.as_str()) {
                                page.selected_id = Some(nid.to_string());
                            }
                            page.banner = Some((true, "Created knowledge node.".into()));
                            page.refresh(window, cx);
                        }
                        Err(e) => {
                            page.banner = Some((false, e.into()));
                            cx.notify();
                        }
                    }
                });
            });
        })
        .detach();
    }

    fn save_selected(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(id) = self.selected_id.clone() else {
            return;
        };
        if id == "main-ai-node" {
            self.banner = Some((false, "Agent Core root node cannot be overwritten.".into()));
            cx.notify();
            return;
        }
        let title = self.title_input.read(cx).value().trim().to_string();
        let city = self.city_input.read(cx).value().trim().to_string();
        let content = self.content_input.read(cx).value().to_string();
        let urls: Vec<String> = self
            .urls_input
            .read(cx)
            .value()
            .lines()
            .map(|l| l.trim().to_string())
            .filter(|l| !l.is_empty())
            .collect();
        let payload = json!({
            "title": if title.is_empty() { "Untitled".to_string() } else { title },
            "city": city,
            "content": content,
            "urls": urls,
        });
        let engine = self.engine.clone();
        let qs = self.dir_qs();
        let win = window.window_handle();
        cx.spawn(async move |this, cx| {
            let res = engine
                .dispatch_json("PATCH", &format!("/api/knowledge/{}{}", id, qs), payload)
                .await;
            let _ = cx.update_window(win, |_, window, app| {
                let _ = this.update(app, |page, cx| {
                    match res {
                        Ok(_) => {
                            page.banner = Some((true, "Knowledge node saved.".into()));
                            page.refresh(window, cx);
                        }
                        Err(e) => {
                            page.banner = Some((false, e.into()));
                            cx.notify();
                        }
                    }
                });
            });
        })
        .detach();
    }

    fn toggle_node(&mut self, id: String, window: &mut Window, cx: &mut Context<Self>) {
        if id == "main-ai-node" {
            return;
        }
        let engine = self.engine.clone();
        let qs = self.dir_qs();
        let win = window.window_handle();
        cx.spawn(async move |this, cx| {
            let _ = engine
                .dispatch_json(
                    "PATCH",
                    &format!("/api/knowledge/{}/toggle{}", id, qs),
                    json!({}),
                )
                .await;
            let _ = cx.update_window(win, |_, window, app| {
                let _ = this.update(app, |page, cx| page.refresh(window, cx));
            });
        })
        .detach();
    }

    fn delete_selected(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(id) = self.selected_id.clone() else {
            return;
        };
        if id == "main-ai-node" {
            return;
        }
        let engine = self.engine.clone();
        let qs = self.dir_qs();
        let win = window.window_handle();
        cx.spawn(async move |this, cx| {
            let res = engine
                .dispatch_json(
                    "DELETE",
                    &format!("/api/knowledge/{}{}", id, qs),
                    Value::Null,
                )
                .await;
            let _ = cx.update_window(win, |_, window, app| {
                let _ = this.update(app, |page, cx| {
                    match res {
                        Ok(_) => {
                            page.selected_id = None;
                            page.banner = Some((true, "Knowledge node deleted.".into()));
                            page.refresh(window, cx);
                        }
                        Err(e) => {
                            page.banner = Some((false, e.into()));
                            cx.notify();
                        }
                    }
                });
            });
        })
        .detach();
    }

    fn link_node(&mut self, source_id: String, target_id: String, window: &mut Window, cx: &mut Context<Self>) {
        if source_id == target_id {
            return;
        }
        let already = self.edges.iter().any(|e| {
            (e.source_id == source_id && e.target_id == target_id)
                || (e.source_id == target_id && e.target_id == source_id)
        });
        if already {
            return;
        }
        let engine = self.engine.clone();
        let qs = self.dir_qs();
        let win = window.window_handle();
        cx.spawn(async move |this, cx| {
            let _ = engine
                .dispatch_json(
                    "POST",
                    &format!("/api/knowledge/edges{}", qs),
                    json!({ "sourceId": source_id, "targetId": target_id }),
                )
                .await;
            let _ = cx.update_window(win, |_, window, app| {
                let _ = this.update(app, |page, cx| page.refresh(window, cx));
            });
        })
        .detach();
    }

    fn delete_edge(&mut self, edge_id: String, window: &mut Window, cx: &mut Context<Self>) {
        let engine = self.engine.clone();
        let qs = self.dir_qs();
        let win = window.window_handle();
        cx.spawn(async move |this, cx| {
            let _ = engine
                .dispatch_json(
                    "DELETE",
                    &format!("/api/knowledge/edges/{}{}", edge_id, qs),
                    Value::Null,
                )
                .await;
            let _ = cx.update_window(win, |_, window, app| {
                let _ = this.update(app, |page, cx| page.refresh(window, cx));
            });
        })
        .detach();
    }

    fn sync_urls(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.syncing {
            return;
        }
        self.syncing = true;
        cx.notify();
        let engine = self.engine.clone();
        let qs = self.dir_qs();
        let win = window.window_handle();
        cx.spawn(async move |this, cx| {
            let res = engine
                .dispatch_json("POST", &format!("/api/knowledge/sync{}", qs), json!({}))
                .await;
            let _ = cx.update_window(win, |_, window, app| {
                let _ = this.update(app, |page, cx| {
                    page.syncing = false;
                    match res {
                        Ok(v) => {
                            let cnt = v
                                .pointer("/data/syncedCount")
                                .and_then(|n| n.as_u64())
                                .unwrap_or(0);
                            let errs = v
                                .pointer("/data/errors")
                                .and_then(|a| a.as_array())
                                .map(|a| a.len())
                                .unwrap_or(0);
                            page.banner = Some((
                                errs == 0,
                                format!("Synced {} URLs ({} errors).", cnt, errs).into(),
                            ));
                            page.refresh(window, cx);
                        }
                        Err(e) => {
                            page.banner = Some((false, e.into()));
                            cx.notify();
                        }
                    }
                });
            });
        })
        .detach();
    }

    fn import_file(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let win = window.window_handle();
        let engine = self.engine.clone();
        let qs = self.dir_qs();
        let rx = cx.prompt_for_paths(PathPromptOptions {
            files: true,
            directories: false,
            multiple: false,
            prompt: Some("Select text, markdown, CSV, or JSON document to import".into()),
        });
        cx.spawn(async move |this, cx| {
            if let Ok(Ok(Some(paths))) = rx.await {
                if let Some(first) = paths.into_iter().next() {
                    let read_rx = engine.spawn_blocking(move || {
                        let title = first
                            .file_stem()
                            .and_then(|s| s.to_str())
                            .unwrap_or("Document")
                            .to_string();
                        let text = std::fs::read_to_string(&first)
                            .unwrap_or_else(|e| format!("Failed to read file: {}", e));
                        (title, text)
                    });
                    if let Ok((title, text)) = read_rx.await {
                        let created = engine
                            .dispatch_json(
                                "POST",
                                &format!("/api/knowledge{}", qs),
                                json!({
                                    "title": title,
                                    "content": text.chars().take(60_000).collect::<String>(),
                                    "type": "document",
                                    "positionX": 360.0,
                                    "positionY": 320.0,
                                }),
                            )
                            .await;
                        if let Ok(v) = &created {
                            if let Some(nid) = v.pointer("/data/id").and_then(|s| s.as_str()) {
                                let _ = engine
                                    .dispatch_json(
                                        "POST",
                                        &format!("/api/knowledge/edges{}", qs),
                                        json!({
                                            "sourceId": nid,
                                            "targetId": "main-ai-node",
                                        }),
                                    )
                                    .await;
                            }
                        }
                        let _ = cx.update_window(win, |_, window, app| {
                            let _ = this.update(app, |page, cx| {
                                match created {
                                    Ok(v) => {
                                        if let Some(nid) =
                                            v.pointer("/data/id").and_then(|s| s.as_str())
                                        {
                                            page.selected_id = Some(nid.to_string());
                                        }
                                        page.banner =
                                            Some((true, "Imported file into Knowledge Graph.".into()));
                                        page.refresh(window, cx);
                                    }
                                    Err(e) => {
                                        page.banner = Some((false, e.into()));
                                        cx.notify();
                                    }
                                }
                            });
                        });
                    }
                }
            }
        })
        .detach();
    }

    fn node_edge_count(&self, id: &str) -> usize {
        self.edges
            .iter()
            .filter(|e| e.source_id == id || e.target_id == id)
            .count()
    }

    fn render_graph_canvas(
        &self,
        filtered: &[&KnowledgeNode],
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let mut inner = div().relative().w(px(1100.0)).h(px(680.0));
        for (idx, node) in filtered.iter().enumerate() {
            let selected = self.selected_id.as_deref() == Some(node.id.as_str());
            let is_core = node.id == "main-ai-node";
            let left_px = if node.position_x > 10.0 {
                node.position_x
            } else {
                80.0 + ((idx % 4) as f32) * 230.0
            };
            let top_px = if node.position_y > 10.0 {
                node.position_y
            } else {
                60.0 + ((idx / 4) as f32) * 145.0
            };
            let edges_cnt = self.node_edge_count(&node.id);
            let node_id = node.id.clone();

            inner = inner.child(
                div()
                    .id(SharedString::from(format!("kg-card-{}", node.id)))
                    .absolute()
                    .left(px(left_px.clamp(16.0, 860.0)))
                    .top(px(top_px.clamp(16.0, 540.0)))
                    .w(px(210.0))
                    .p_3()
                    .rounded(px(8.0))
                    .bg(cx.theme().background)
                    .border_1()
                    .border_color(if selected || is_core {
                        cx.theme().primary
                    } else {
                        cx.theme().border
                    })
                    .cursor_pointer()
                    .on_click(cx.listener(move |this, _, window, cx| {
                        this.select_node(node_id.clone(), window, cx);
                    }))
                    .v_flex()
                    .gap_1()
                    .child(
                        div()
                            .h_flex()
                            .items_center()
                            .justify_between()
                            .gap_2()
                            .child(
                                div()
                                    .text_xs()
                                    .font_semibold()
                                    .text_color(cx.theme().foreground)
                                    .truncate()
                                    .child(node.title.clone()),
                            )
                            .child(
                                div()
                                    .px_1()
                                    .rounded(px(4.0))
                                    .bg(cx.theme().secondary)
                                    .text_xs()
                                    .text_color(if node.active {
                                        cx.theme().primary
                                    } else {
                                        cx.theme().muted_foreground
                                    })
                                    .child(if node.active { "ON" } else { "OFF" }),
                            ),
                    )
                    .child(
                        div()
                            .text_xs()
                            .text_color(cx.theme().muted_foreground)
                            .truncate()
                            .child(if node.content.trim().is_empty() {
                                format!("{} · {} links", node.node_type, edges_cnt)
                            } else {
                                node.content.lines().next().unwrap_or("").to_string()
                            }),
                    )
                    .child(
                        div()
                            .h_flex()
                            .items_center()
                            .justify_between()
                            .text_xs()
                            .text_color(cx.theme().muted_foreground)
                            .font_features(tabular_nums())
                            .child(format!("{} links", edges_cnt))
                            .when(!node.urls.is_empty(), |this| {
                                this.child(format!("{} URLs", node.urls.len()))
                            }),
                    ),
            );
        }

        div()
            .relative()
            .flex_1()
            .min_w_0()
            .min_h_0()
            .bg(cx.theme().secondary)
            .border_1()
            .border_color(cx.theme().border)
            .rounded(px(8.0))
            .child(inner)
            .overflow_scrollbar()
    }

    fn render_list_view(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let filtered: Vec<KnowledgeNode> = filter_knowledge_nodes(
            &self.nodes,
            &self.search_query,
            self.active_only,
        )
        .into_iter()
        .cloned()
        .collect();
        let count = filtered.len();
        let edges = self.edges.clone();
        let selected_id = self.selected_id.clone();

        div()
            .flex_1()
            .min_w_0()
            .min_h_0()
            .rounded(px(8.0))
            .bg(cx.theme().secondary)
            .border_1()
            .border_color(cx.theme().border)
            .p_2()
            .child(
                uniform_list(
                    "knowledge-node-list",
                    count,
                    cx.processor(move |_, range: Range<usize>, _, cx| {
                        let mut rows = Vec::with_capacity(range.len());
                        for idx in range {
                            let node = &filtered[idx];
                            let is_sel = selected_id.as_deref() == Some(node.id.as_str());
                            let link_cnt = edges
                                .iter()
                                .filter(|e| e.source_id == node.id || e.target_id == node.id)
                                .count();
                            let nid = node.id.clone();
                            rows.push(
                                div()
                                    .id(SharedString::from(format!("kg-row-{}", node.id)))
                                    .h_flex()
                                    .items_center()
                                    .justify_between()
                                    .gap_3()
                                    .px_3()
                                    .py_2()
                                    .mb_1()
                                    .rounded(px(6.0))
                                    .bg(cx.theme().background)
                                    .border_1()
                                    .border_color(if is_sel {
                                        cx.theme().primary
                                    } else {
                                        cx.theme().border
                                    })
                                    .cursor_pointer()
                                    .on_click(cx.listener(move |this, _, window, cx| {
                                        this.select_node(nid.clone(), window, cx);
                                    }))
                                    .child(
                                        div()
                                            .v_flex()
                                            .flex_1()
                                            .min_w_0()
                                            .gap_0p5()
                                            .child(
                                                div()
                                                    .text_sm()
                                                    .font_semibold()
                                                    .text_color(cx.theme().foreground)
                                                    .truncate()
                                                    .child(node.title.clone()),
                                            )
                                            .child(
                                                div()
                                                    .text_xs()
                                                    .text_color(cx.theme().muted_foreground)
                                                    .truncate()
                                                    .child(format!(
                                                        "{} · {} links · {} URLs",
                                                        node.node_type,
                                                        link_cnt,
                                                        node.urls.len()
                                                    )),
                                            ),
                                    )
                                    .child(
                                        div()
                                            .px_2()
                                            .py_0p5()
                                            .rounded(px(4.0))
                                            .bg(cx.theme().secondary)
                                            .text_xs()
                                            .text_color(if node.active {
                                                cx.theme().primary
                                            } else {
                                                cx.theme().muted_foreground
                                            })
                                            .child(if node.active { "Active" } else { "Paused" }),
                                    ),
                            );
                        }
                        rows
                    }),
                )
                .size_full(),
            )
    }

    fn render_inspector(&self, node: &KnowledgeNode, cx: &mut Context<Self>) -> impl IntoElement {
        let is_core = node.id == "main-ai-node";
        let node_id = node.id.clone();
        let node_id_toggle = node.id.clone();
        let node_id_link = node.id.clone();
        let connected_edges: Vec<KnowledgeEdge> = self
            .edges
            .iter()
            .filter(|e| e.source_id == node.id || e.target_id == node.id)
            .cloned()
            .collect();

        let mut panel = div()
            .v_flex()
            .w(px(360.0))
            .flex_shrink_0()
            .h_full()
            .min_h_0()
            .p_4()
            .gap_3()
            .rounded(px(8.0))
            .bg(cx.theme().secondary)
            .border_1()
            .border_color(cx.theme().border);

        panel = panel.child(
            div()
                .h_flex()
                .items_center()
                .justify_between()
                .gap_2()
                .child(
                    div()
                        .v_flex()
                        .gap_0p5()
                        .child(
                            div()
                                .text_sm()
                                .font_semibold()
                                .text_color(cx.theme().foreground)
                                .child(if is_core {
                                    "Agent Core Hub".to_string()
                                } else {
                                    node.title.clone()
                                }),
                        )
                        .child(
                            div()
                                .text_xs()
                                .text_color(cx.theme().muted_foreground)
                                .child(format!("Type: {} · ID: {}", node.node_type, node.id)),
                        ),
                )
                .child(
                    Button::new("kg-insp-close")
                        .icon(Icon::new(IconName::Close).xsmall())
                        .ghost()
                        .xsmall()
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.selected_id = None;
                            cx.notify();
                        })),
                ),
        );

        if !is_core {
            panel = panel
                .child(
                    div()
                        .h_flex()
                        .items_center()
                        .justify_between()
                        .child(
                            div()
                                .text_xs()
                                .text_color(cx.theme().muted_foreground)
                                .child("Include in Agent Prompt Context"),
                        )
                        .child(
                            Button::new("kg-insp-toggle")
                                .label(if node.active { "Active" } else { "Paused" })
                                .secondary()
                                .xsmall()
                                .on_click(cx.listener(move |this, _, window, cx| {
                                    this.toggle_node(node_id_toggle.clone(), window, cx);
                                })),
                        ),
                )
                .child(
                    div()
                        .v_flex()
                        .gap_1()
                        .child(
                            div()
                                .text_xs()
                                .text_color(cx.theme().muted_foreground)
                                .child("Title"),
                        )
                        .child(Input::new(&self.title_input).small()),
                )
                .child(
                    div()
                        .v_flex()
                        .gap_1()
                        .child(
                            div()
                                .text_xs()
                                .text_color(cx.theme().muted_foreground)
                                .child("Location / Category"),
                        )
                        .child(Input::new(&self.city_input).small()),
                )
                .child(
                    div()
                        .v_flex()
                        .gap_1()
                        .child(
                            div()
                                .text_xs()
                                .text_color(cx.theme().muted_foreground)
                                .child("Knowledge Content"),
                        )
                        .child(Textarea::new(&self.content_input).small()),
                )
                .child(
                    div()
                        .v_flex()
                        .gap_1()
                        .child(
                            div()
                                .text_xs()
                                .text_color(cx.theme().muted_foreground)
                                .child("Sync URLs (Google Sheets / Reference Links)"),
                        )
                        .child(Textarea::new(&self.urls_input).small()),
                );
        } else {
            panel = panel.child(
                div()
                    .p_3()
                    .rounded(px(6.0))
                    .bg(cx.theme().background)
                    .border_1()
                    .border_color(cx.theme().border)
                    .text_xs()
                    .text_color(cx.theme().muted_foreground)
                    .child("Central Agent Hub aggregates all active linked nodes automatically during chat turns."),
            );
        }

        let mut links_box = div().v_flex().gap_1().child(
            div()
                .h_flex()
                .items_center()
                .justify_between()
                .child(
                    div()
                        .text_xs()
                        .font_semibold()
                        .text_color(cx.theme().muted_foreground)
                        .child(format!("Edges ({})", connected_edges.len()))
                        .font_features(tabular_nums()),
                )
                .when(!is_core, |this| {
                    this.child(
                        Button::new("kg-link-core")
                            .label("Link to Core")
                            .ghost()
                            .xsmall()
                            .on_click(cx.listener(move |this, _, window, cx| {
                                this.link_node(
                                    node_id_link.clone(),
                                    "main-ai-node".to_string(),
                                    window,
                                    cx,
                                );
                            })),
                    )
                }),
        );
        for edge in &connected_edges {
            let other_id = if edge.source_id == node_id {
                edge.target_id.clone()
            } else {
                edge.source_id.clone()
            };
            let other_title = self
                .nodes
                .iter()
                .find(|n| n.id == other_id)
                .map(|n| n.title.clone())
                .unwrap_or(other_id);
            let eid = edge.id.clone();
            links_box = links_box.child(
                div()
                    .h_flex()
                    .items_center()
                    .justify_between()
                    .px_2()
                    .py_1()
                    .rounded(px(4.0))
                    .bg(cx.theme().background)
                    .border_1()
                    .border_color(cx.theme().border)
                    .child(
                        div()
                            .text_xs()
                            .text_color(cx.theme().foreground)
                            .truncate()
                            .child(other_title),
                    )
                    .child(
                        Button::new(SharedString::from(format!("kg-unedge-{}", edge.id)))
                            .icon(Icon::new(IconName::Close).xsmall())
                            .ghost()
                            .xsmall()
                            .on_click(cx.listener(move |this, _, window, cx| {
                                this.delete_edge(eid.clone(), window, cx);
                            })),
                    ),
            );
        }
        panel = panel.child(links_box);

        if !is_core {
            panel = panel.child(
                div()
                    .h_flex()
                    .items_center()
                    .justify_between()
                    .pt_2()
                    .border_t_1()
                    .border_color(cx.theme().border)
                    .child(
                        Button::new("kg-insp-delete")
                            .icon(Icon::new(IconName::Delete).xsmall())
                            .label("Delete")
                            .danger()
                            .small()
                            .on_click(cx.listener(|this, _, window, cx| {
                                this.delete_selected(window, cx);
                            })),
                    )
                    .child(
                        Button::new("kg-insp-save")
                            .icon(Icon::new(IconName::Check).xsmall())
                            .label("Save Node")
                            .primary()
                            .small()
                            .on_click(cx.listener(|this, _, window, cx| {
                                this.save_selected(window, cx);
                            })),
                    ),
            );
        }

        panel.overflow_y_scrollbar()
    }
}

impl Render for KnowledgePage {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let filtered = filter_knowledge_nodes(&self.nodes, &self.search_query, self.active_only);
        let active_cnt = self.nodes.iter().filter(|n| n.active && n.id != "main-ai-node").count();
        let selected_node = self
            .selected_id
            .as_deref()
            .and_then(|sid| self.nodes.iter().find(|n| n.id == sid))
            .cloned();
        let has_selected = selected_node.is_some();

        div()
            .v_flex()
            .flex_1()
            .size_full()
            .min_w_0()
            .min_h_0()
            .bg(cx.theme().background)
            .p_5()
            .gap_4()
            .child(
                div()
                    .h_flex()
                    .items_center()
                    .justify_between()
                    .gap_3()
                    .child(
                        div()
                            .v_flex()
                            .gap_1()
                            .child(
                                div()
                                    .h_flex()
                                    .items_center()
                                    .gap_2()
                                    .child(
                                        Icon::new(IconName::Network)
                                            .small()
                                            .text_color(cx.theme().primary),
                                    )
                                    .child(
                                        div()
                                            .text_lg()
                                            .font_semibold()
                                            .text_color(cx.theme().foreground)
                                            .child("Knowledge Graph"),
                                    ),
                            )
                            .child(
                                div()
                                    .text_xs()
                                    .text_color(cx.theme().muted_foreground)
                                    .font_features(tabular_nums())
                                    .child(format!(
                                        "{} nodes · {} active context · {} links",
                                        self.nodes.len(),
                                        active_cnt,
                                        self.edges.len()
                                    )),
                            ),
                    )
                    .child(
                        div()
                            .h_flex()
                            .items_center()
                            .gap_2()
                            .child(div().w(px(210.0)).child(Input::new(&self.search_input).small()))
                            .child(
                                Button::new("kg-mode-graph")
                                    .label("Graph")
                                    .with_variant(if self.view_mode == KnowledgeViewMode::Graph {
                                        gpui_kit::component::button::ButtonVariant::Secondary
                                    } else {
                                        gpui_kit::component::button::ButtonVariant::Ghost
                                    })
                                    .small()
                                    .on_click(cx.listener(|this, _, _, cx| {
                                        this.view_mode = KnowledgeViewMode::Graph;
                                        cx.notify();
                                    })),
                            )
                            .child(
                                Button::new("kg-mode-list")
                                    .label("Directory")
                                    .with_variant(if self.view_mode == KnowledgeViewMode::List {
                                        gpui_kit::component::button::ButtonVariant::Secondary
                                    } else {
                                        gpui_kit::component::button::ButtonVariant::Ghost
                                    })
                                    .small()
                                    .on_click(cx.listener(|this, _, _, cx| {
                                        this.view_mode = KnowledgeViewMode::List;
                                        cx.notify();
                                    })),
                            )
                            .child(
                                Button::new("kg-active-only")
                                    .label(if self.active_only { "Active Only" } else { "All" })
                                    .secondary()
                                    .small()
                                    .on_click(cx.listener(|this, _, _, cx| {
                                        this.active_only = !this.active_only;
                                        cx.notify();
                                    })),
                            )
                            .child(
                                Button::new("kg-sync-urls")
                                    .icon(Icon::new(IconName::RefreshCw).xsmall())
                                    .label(if self.syncing { "Syncing..." } else { "Sync" })
                                    .secondary()
                                    .small()
                                    .on_click(cx.listener(|this, _, window, cx| {
                                        this.sync_urls(window, cx);
                                    })),
                            )
                            .child(
                                Button::new("kg-import-file")
                                    .icon(Icon::new(IconName::FileText).xsmall())
                                    .label("Import")
                                    .secondary()
                                    .small()
                                    .on_click(cx.listener(|this, _, window, cx| {
                                        this.import_file(window, cx);
                                    })),
                            )
                            .child(
                                Button::new("kg-new-node")
                                    .icon(Icon::new(IconName::Plus).xsmall())
                                    .label("New Node")
                                    .with_variant(if has_selected {
                                        gpui_kit::component::button::ButtonVariant::Secondary
                                    } else {
                                        gpui_kit::component::button::ButtonVariant::Primary
                                    })
                                    .small()
                                    .on_click(cx.listener(|this, _, window, cx| {
                                        this.create_node(window, cx);
                                    })),
                            )
                            .child(
                                Button::new("kg-back-ws")
                                    .label("Workstation")
                                    .ghost()
                                    .small()
                                    .on_click(cx.listener(|_, _, _, cx| {
                                        cx.emit(KnowledgePageEvent::CloseRequested);
                                    })),
                            ),
                    ),
            )
            .when_some(self.banner.clone(), |this, (ok, msg)| {
                this.child(
                    div()
                        .h_flex()
                        .items_center()
                        .justify_between()
                        .px_3()
                        .py_2()
                        .rounded(px(6.0))
                        .bg(cx.theme().secondary)
                        .border_1()
                        .border_color(if ok {
                            cx.theme().primary
                        } else {
                            cx.theme().danger
                        })
                        .child(div().text_xs().text_color(cx.theme().foreground).child(msg))
                        .child(
                            Button::new("kg-banner-close")
                                .icon(Icon::new(IconName::Close).xsmall())
                                .ghost()
                                .xsmall()
                                .on_click(cx.listener(|this, _, _, cx| {
                                    this.banner = None;
                                    cx.notify();
                                })),
                        ),
                )
            })
            .child(
                div()
                    .h_flex()
                    .flex_1()
                    .min_w_0()
                    .min_h_0()
                    .gap_4()
                    .child(match self.view_mode {
                        KnowledgeViewMode::Graph => {
                            self.render_graph_canvas(&filtered, cx).into_any_element()
                        }
                        KnowledgeViewMode::List => self.render_list_view(cx).into_any_element(),
                    })
                    .when_some(selected_node, |this, node| {
                        this.child(self.render_inspector(&node, cx))
                    }),
            )
    }
}
