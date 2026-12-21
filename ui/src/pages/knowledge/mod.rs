pub mod model;

use crate::components::{icon_pill_button, pill_button, pill_group};
use crate::engine_bridge::EngineBridge;
use crate::theme::tabular_nums;
use gpui_kit::assets::IconName as AssetIcon;
use gpui_kit::component::button::{Button, ButtonRounded, ButtonVariants as _};
use gpui_kit::component::input::{Input, InputEvent, InputState};
use gpui_kit::component::scroll::ScrollableElement as _;
use gpui_kit::component::text::TextView;
use gpui_kit::component::{ActiveTheme as _, Icon, IconName, Sizable as _, StyledExt as _};
use gpui_kit::{
    AppContext as _, Bounds, Context, Entity, EventEmitter, InteractiveElement as _, IntoElement,
    MouseButton, MouseDownEvent, MouseMoveEvent, ParentElement as _, PathBuilder, Pixels, Render,
    SharedString, StatefulInteractiveElement as _, Styled as _, Subscription, Window, canvas, div,
    point, prelude::FluentBuilder as _, px, relative,
};
use model::{
    GraphSnapshot, KnowledgeViewMode, MemorySnapshot, build_path_edge_set, build_sample_graph,
    compute_cluster_layout, encode_dir_query, filter_graph_nodes, parse_graph_snapshot,
    parse_memory_snapshot, relation_label,
};
use serde_json::{Value, json};
use std::collections::BTreeSet;

#[derive(Debug, Clone)]
pub enum KnowledgePageEvent {
    CloseRequested,
}

impl EventEmitter<KnowledgePageEvent> for KnowledgePage {}

pub struct KnowledgePage {
    engine: EngineBridge,
    workspace_path: SharedString,
    graph: GraphSnapshot,
    view_mode: KnowledgeViewMode,
    kind_filter: &'static str,
    cluster_filter: Option<usize>,
    selected_node_id: Option<String>,
    path_start_id: Option<String>,
    highlighted_path: Vec<String>,
    affected_ids: BTreeSet<String>,
    search_input: Entity<InputState>,
    search_query: String,
    zoom_scale: f32,
    pan_offset: (f32, f32),
    drag_origin: Option<(f32, f32, f32, f32)>,
    inspector_open: bool,
    is_sample_graph: bool,
    rebuilding: bool,
    banner: Option<(bool, SharedString)>,
    memory_snapshot: MemorySnapshot,
    memory_target: &'static str,
    memory_entry_input: Entity<InputState>,
    _subscriptions: Vec<Subscription>,
}

impl KnowledgePage {
    pub fn new(
        engine: EngineBridge,
        initial_workspace: Option<String>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let workspace_path: SharedString = initial_workspace.unwrap_or_default().into();
        let search_input = cx.new(|cx| {
            InputState::new(window, cx)
                .placeholder(rust_i18n::t!("knowledge.search_placeholder").to_string())
        });
        let search_sub = cx.subscribe(&search_input, |this, state, event, cx| {
            if let InputEvent::Change = event {
                this.search_query = state.read(cx).value().to_string();
                cx.notify();
            }
        });
        let memory_entry_input = cx.new(|cx| {
            InputState::new(window, cx)
                .placeholder(rust_i18n::t!("knowledge.memory_placeholder").to_string())
        });

        Self {
            engine,
            workspace_path,
            graph: GraphSnapshot::default(),
            view_mode: KnowledgeViewMode::Graph,
            kind_filter: "all",
            cluster_filter: None,
            selected_node_id: None,
            path_start_id: None,
            highlighted_path: Vec::new(),
            affected_ids: BTreeSet::new(),
            search_input,
            search_query: String::new(),
            zoom_scale: 1.0,
            pan_offset: (0.0, 0.0),
            drag_origin: None,
            inspector_open: true,
            is_sample_graph: false,
            rebuilding: false,
            banner: None,
            memory_snapshot: MemorySnapshot::default(),
            memory_target: "workspace",
            memory_entry_input,
            _subscriptions: vec![search_sub],
        }
    }

    pub fn set_workspace_path(
        &mut self,
        path: SharedString,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.workspace_path != path {
            self.workspace_path = path;
            self.selected_node_id = None;
            self.cluster_filter = None;
            self.path_start_id = None;
            self.highlighted_path.clear();
            self.affected_ids.clear();
            self.refresh(window, cx);
        }
    }

    fn ws_qs(&self) -> String {
        let ws = self.workspace_path.to_string();
        if ws.trim().is_empty() {
            String::new()
        } else {
            format!("?workspace={}", encode_dir_query(&ws))
        }
    }

    pub fn refresh(&self, _window: &mut Window, cx: &mut Context<Self>) {
        let eng = self.engine.clone();
        let qs = self.ws_qs();
        let mem_path = format!("/api/memory{}", qs);
        let graph_path = format!("/api/graph{}", qs);
        cx.spawn(async move |this, cx| {
            let g_res = eng.dispatch_json("GET", &graph_path, Value::Null).await;
            let m_res = eng.dispatch_json("GET", &mem_path, Value::Null).await;
            _ = this.update(cx, |page, cx| {
                if let Ok(v) = g_res {
                    if v.get("ok").and_then(|x| x.as_bool()) == Some(true) {
                        page.graph = parse_graph_snapshot(&v);
                        page.is_sample_graph = false;
                    } else if let Some(msg) = v.get("error").and_then(|x| x.as_str()) {
                        page.banner = Some((false, msg.to_string().into()));
                    }
                }
                if let Ok(v) = m_res {
                    page.memory_snapshot = parse_memory_snapshot(&v);
                }
                cx.notify();
            });
        })
        .detach();
    }

    fn clear_sample_graph(&mut self, cx: &mut Context<Self>) {
        self.graph = GraphSnapshot::default();
        self.is_sample_graph = false;
        self.selected_node_id = None;
        self.path_start_id = None;
        self.cluster_filter = None;
        self.highlighted_path.clear();
        self.affected_ids.clear();
        self.zoom_scale = 1.0;
        self.pan_offset = (0.0, 0.0);
        self.banner = None;
        cx.notify();
    }

    fn rebuild_graph(&mut self, force: bool, cx: &mut Context<Self>) {
        if self.rebuilding {
            return;
        }
        self.rebuilding = true;
        self.banner = Some((true, rust_i18n::t!("knowledge.msg_scanning_graph").to_string().into()));
        cx.notify();
        let eng = self.engine.clone();
        let body = json!({
            "workspace": self.workspace_path.to_string(),
            "force": force
        });
        cx.spawn(async move |this, cx| {
            let res = eng.dispatch_json("POST", "/api/graph/rebuild", body).await;
            _ = this.update(cx, |page, cx| {
                page.rebuilding = false;
                match res {
                    Ok(v) if v.get("ok").and_then(|x| x.as_bool()) == Some(true) => {
                        page.graph = parse_graph_snapshot(&v);
                        page.is_sample_graph = false;
                        let reparsed = v
                            .pointer("/stats/reparsed_files")
                            .and_then(|x| x.as_u64())
                            .unwrap_or(0);
                        let reused = v
                            .pointer("/stats/reused_files")
                            .and_then(|x| x.as_u64())
                            .unwrap_or(0);
                        page.banner = Some((
                            true,
                            rust_i18n::t!(
                                "knowledge.msg_graph_updated",
                                nodes = page.graph.nodes.len(),
                                edges = page.graph.edges.len(),
                                parsed = reparsed,
                                cached = reused
                            )
                            .to_string()
                            .into(),
                        ));
                    }
                    Ok(v) => {
                        let err = v
                            .get("error")
                            .and_then(|x| x.as_str())
                            .map(|s| s.to_string())
                            .unwrap_or_else(|| rust_i18n::t!("knowledge.msg_graph_fail").to_string());
                        page.banner = Some((false, err.into()));
                    }
                    Err(e) => page.banner = Some((false, e.into())),
                }
                cx.notify();
            });
        })
        .detach();
    }

    fn export_wiki(&mut self, cx: &mut Context<Self>) {
        let eng = self.engine.clone();
        let body = json!({ "workspace": self.workspace_path.to_string() });
        cx.spawn(async move |this, cx| {
            let res = eng.dispatch_json("POST", "/api/graph/export", body).await;
            _ = this.update(cx, |page, cx| {
                match res {
                    Ok(v) if v.get("ok").and_then(|x| x.as_bool()) == Some(true) => {
                        let msg = v
                            .get("message")
                            .and_then(|x| x.as_str())
                            .map(|s| s.to_string())
                            .unwrap_or_else(|| rust_i18n::t!("knowledge.msg_exported_wiki").to_string());
                        page.banner = Some((true, msg.into()));
                    }
                    Ok(v) => {
                        let err = v
                            .get("error")
                            .and_then(|x| x.as_str())
                            .map(|s| s.to_string())
                            .unwrap_or_else(|| rust_i18n::t!("knowledge.msg_export_fail").to_string());
                        page.banner = Some((false, err.into()));
                    }
                    Err(e) => page.banner = Some((false, e.into())),
                }
                cx.notify();
            });
        })
        .detach();
    }

    fn export_report_and_html(&mut self, cx: &mut Context<Self>) {
        let eng = self.engine.clone();
        let body = json!({ "workspace": self.workspace_path.to_string() });
        cx.spawn(async move |this, cx| {
            let res = eng.dispatch_json("POST", "/api/graph/export-html", body).await;
            _ = this.update(cx, |page, cx| {
                match res {
                    Ok(v) if v.get("ok").and_then(|x| x.as_bool()) == Some(true) => {
                        let report_p = v.get("reportPath").and_then(|x| x.as_str()).unwrap_or("GRAPH_REPORT.md");
                        let html_p = v.get("htmlPath").and_then(|x| x.as_str()).unwrap_or("graph.html");
                        page.banner = Some((true, format!("Exported {report_p} & {html_p}").into()));
                    }
                    Ok(v) => {
                        let err = v
                            .get("error")
                            .and_then(|x| x.as_str())
                            .map(|s| s.to_string())
                            .unwrap_or_else(|| rust_i18n::t!("knowledge.msg_export_fail").to_string());
                        page.banner = Some((false, err.into()));
                    }
                    Err(e) => page.banner = Some((false, e.into())),
                }
                cx.notify();
            });
        })
        .detach();
    }

    fn load_affected(&mut self, node_id: String, cx: &mut Context<Self>) {
        let ws = self.workspace_path.to_string();
        let route = format!(
            "/api/graph/affected?workspace={}&node={}&depth=3",
            encode_dir_query(&ws),
            encode_dir_query(&node_id)
        );
        let eng = self.engine.clone();
        cx.spawn(async move |this, cx| {
            let res = eng.dispatch_json("GET", &route, Value::Null).await;
            _ = this.update(cx, |page, cx| {
                if let Ok(v) = res {
                    let list: BTreeSet<String> = v
                        .get("affected")
                        .and_then(|a| a.as_array())
                        .map(|arr| {
                            arr.iter()
                                .filter_map(|x| x.as_str().map(|s| s.to_string()))
                                .collect()
                        })
                        .unwrap_or_default();
                    let count = list.len();
                    page.affected_ids = list;
                    page.highlighted_path.clear();
                    page.banner = Some((
                        true,
                        rust_i18n::t!("knowledge.msg_blast_radius", count = count).to_string().into(),
                    ));
                    cx.notify();
                }
            });
        })
        .detach();
    }

    fn load_shortest_path(&mut self, from_id: String, to_id: String, cx: &mut Context<Self>) {
        let ws = self.workspace_path.to_string();
        let route = format!(
            "/api/graph/path?workspace={}&from={}&to={}",
            encode_dir_query(&ws),
            encode_dir_query(&from_id),
            encode_dir_query(&to_id)
        );
        let eng = self.engine.clone();
        cx.spawn(async move |this, cx| {
            let res = eng.dispatch_json("GET", &route, Value::Null).await;
            _ = this.update(cx, |page, cx| {
                if let Ok(v) = res {
                    let path: Vec<String> = v
                        .get("path")
                        .and_then(|a| a.as_array())
                        .map(|arr| {
                            arr.iter()
                                .filter_map(|x| x.as_str().map(|s| s.to_string()))
                                .collect()
                        })
                        .unwrap_or_default();
                    page.affected_ids.clear();
                    if path.is_empty() {
                        page.highlighted_path.clear();
                        page.banner = Some((false, rust_i18n::t!("knowledge.msg_path_not_found").to_string().into()));
                    } else {
                        let hops = path.len().saturating_sub(1);
                        page.highlighted_path = path;
                        page.banner = Some((true, rust_i18n::t!("knowledge.msg_path_found", hops = hops).to_string().into()));
                    }
                    cx.notify();
                }
            });
        })
        .detach();
    }

    fn refresh_memory(&mut self, cx: &mut Context<Self>) {
        let eng = self.engine.clone();
        let path = format!("/api/memory{}", self.ws_qs());
        cx.spawn(async move |this, cx| {
            let res = eng.dispatch_json("GET", &path, Value::Null).await;
            _ = this.update(cx, |page, cx| {
                if let Ok(val) = res {
                    page.memory_snapshot = parse_memory_snapshot(&val);
                    cx.notify();
                }
            });
        })
        .detach();
    }

    fn mutate_memory(
        &mut self,
        action: &'static str,
        target: &'static str,
        content: Option<String>,
        old_text: Option<String>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let body = json!({
            "workspace": self.workspace_path.to_string(),
            "action": action,
            "target": target,
            "content": content,
            "old_text": old_text
        });
        let eng = self.engine.clone();
        if action == "add" {
            self.memory_entry_input
                .update(cx, |s, cx| s.set_value("", window, cx));
        }
        cx.spawn(async move |this, cx| {
            let res = eng.dispatch_json("POST", "/api/memory", body).await;
            _ = this.update(cx, |page, cx| {
                match res {
                    Ok(val) if val.get("ok").and_then(|v| v.as_bool()) != Some(false) => {
                        let msg = val
                            .get("message")
                            .and_then(|v| v.as_str())
                            .map(|s| s.to_string())
                            .unwrap_or_else(|| rust_i18n::t!("knowledge.msg_memory_updated").to_string());
                        page.banner = Some((true, msg.into()));
                    }
                    Ok(val) => {
                        let err = val
                            .get("error")
                            .and_then(|v| v.as_str())
                            .map(|s| s.to_string())
                            .unwrap_or_else(|| rust_i18n::t!("knowledge.msg_memory_fail").to_string());
                        page.banner = Some((false, err.into()));
                    }
                    Err(e) => page.banner = Some((false, e.into())),
                }
                page.refresh_memory(cx);
                cx.notify();
            });
        })
        .detach();
    }

    fn resolve_proposal(&mut self, id: String, approve: bool, cx: &mut Context<Self>) {
        let body = json!({
            "workspace": self.workspace_path.to_string(),
            "approve": approve
        });
        let route = format!("/api/memory/proposals/{}/resolve", id);
        let eng = self.engine.clone();
        cx.spawn(async move |this, cx| {
            let res = eng.dispatch_json("POST", &route, body).await;
            _ = this.update(cx, |page, cx| {
                match res {
                    Ok(val) if val.get("ok").and_then(|v| v.as_bool()) == Some(true) => {
                        let msg = val
                            .get("message")
                            .and_then(|v| v.as_str())
                            .map(|s| s.to_string())
                            .unwrap_or_else(|| rust_i18n::t!("knowledge.msg_proposal_updated").to_string());
                        page.banner = Some((true, msg.into()));
                    }
                    Ok(val) => {
                        let err = val
                            .get("error")
                            .and_then(|v| v.as_str())
                            .map(|s| s.to_string())
                            .unwrap_or_else(|| rust_i18n::t!("knowledge.msg_proposal_fail").to_string());
                        page.banner = Some((false, err.into()));
                    }
                    Err(e) => page.banner = Some((false, e.into())),
                }
                page.refresh_memory(cx);
                cx.notify();
            });
        })
        .detach();
    }

    fn cluster_accent(&self, cluster_id: usize, cx: &Context<Self>) -> gpui_kit::Hsla {
        match cluster_id % 5 {
            0 => cx.theme().primary,
            1 => cx.theme().info,
            2 => cx.theme().success,
            3 => cx.theme().warning,
            _ => cx.theme().secondary_foreground,
        }
    }

    fn render_graph_view(&mut self, cx: &mut Context<Self>) -> impl IntoElement {
        let filtered = filter_graph_nodes(
            &self.graph.nodes,
            &self.search_query,
            self.kind_filter,
            self.cluster_filter,
            72,
        );
        let visible_ids: BTreeSet<String> = filtered.iter().map(|n| n.id.clone()).collect();
        let base_w = if filtered.len() > 16 { 1400.0 } else { 980.0 };
        let base_h = if filtered.len() > 16 { 920.0 } else { 620.0 };
        let raw_layout = compute_cluster_layout(&filtered, base_w, base_h);
        let zoom = self.zoom_scale;
        let pan = self.pan_offset;
        let layout: std::collections::BTreeMap<String, (f32, f32)> = raw_layout
            .into_iter()
            .map(|(k, (x, y))| (k, (x * zoom + pan.0, y * zoom + pan.1)))
            .collect();
        let path_edges = build_path_edge_set(&self.highlighted_path);
        let path_nodes: BTreeSet<String> = self.highlighted_path.iter().cloned().collect();
        let selected_id = self.selected_node_id.clone();
        let affected_ids = self.affected_ids.clone();
        let node_w = (156.0 * zoom).clamp(96.0, 220.0);
        let node_h = (46.0 * zoom).clamp(32.0, 64.0);
        let is_dragging = self.drag_origin.is_some();

        let edge_segments: Vec<((f32, f32), (f32, f32), gpui_kit::Hsla, f32, bool)> = self
            .graph
            .edges
            .iter()
            .filter(|e| visible_ids.contains(&e.source) && visible_ids.contains(&e.target))
            .filter_map(|e| {
                let p0 = *layout.get(&e.source)?;
                let p1 = *layout.get(&e.target)?;
                let is_path = path_edges.contains(&(e.source.clone(), e.target.clone()));
                let is_sel = selected_id
                    .as_deref()
                    .map(|s| s == e.source || s == e.target)
                    .unwrap_or(false);
                let is_aff = affected_ids.contains(&e.source) || affected_ids.contains(&e.target);
                let is_inferred = e.confidence == "inferred";
                let (color, width) = if is_path {
                    (cx.theme().success, 2.4)
                } else if is_sel {
                    (cx.theme().primary, 2.0)
                } else if is_aff {
                    (cx.theme().warning.opacity(0.85), 1.6)
                } else {
                    (cx.theme().border.opacity(0.8), 1.0)
                };
                Some((p0, p1, color, width, is_inferred))
            })
            .collect();

        let selected_node = selected_id
            .as_deref()
            .and_then(|id| self.graph.nodes.iter().find(|n| n.id == id))
            .cloned();

        let kind_pills: [(&'static str, String); 5] = [
            ("all", rust_i18n::t!("knowledge.kind_all").to_string()),
            ("code", rust_i18n::t!("knowledge.kind_code").to_string()),
            ("doc", rust_i18n::t!("knowledge.kind_doc").to_string()),
            ("data", rust_i18n::t!("knowledge.kind_data").to_string()),
            ("symbol", rust_i18n::t!("knowledge.kind_symbol").to_string()),
        ];

        div()
            .flex_1()
            .h_full()
            .min_h_0()
            .w_full()
            .flex()
            .flex_row()
            .items_stretch()
            .child(
                div()
                    .flex_1()
                    .h_full()
                    .min_w_0()
                    .min_h_0()
                    .flex()
                    .flex_col()
                    .justify_start()
                    .child(
                        div()
                            .flex_shrink_0()
                            .h_flex()
                            .flex_wrap()
                            .items_center()
                            .justify_between()
                            .gap_2()
                            .px_5()
                            .py_2p5()
                            .border_b_1()
                            .border_color(cx.theme().border)
                            .child(
                                div()
                                    .h_flex()
                                    .items_center()
                                    .gap_1()
                                    .children(kind_pills.into_iter().enumerate().map(|(ix, (k, label))| {
                                        let active = self.kind_filter == k;
                                        pill_button(("kg-kind", ix), label, active)
                                            .on_click(cx.listener(move |this, _, _, cx| {
                                                this.kind_filter = k;
                                                cx.notify();
                                            }))
                                    }))
                                    .when_some(self.cluster_filter, |d, cid| {
                                        d.child(
                                            Button::new("kg-clear-cluster")
                                                .label(rust_i18n::t!("knowledge.cluster_clear", num = cid + 1).to_string())
                                                .secondary()
                                                .small()
                                                .rounded(ButtonRounded::Size(px(999.)))
                                                .on_click(cx.listener(|this, _, _, cx| {
                                                    this.cluster_filter = None;
                                                    cx.notify();
                                                })),
                                        )
                                    }),
                            )
                            .child(
                                div()
                                    .h_flex()
                                    .items_center()
                                    .gap_1p5()
                                    .child(
                                        Button::new("kg-zoom-out")
                                            .label("-")
                                            .secondary()
                                            .small()
                                            .rounded(ButtonRounded::Size(px(999.)))
                                            .on_click(cx.listener(|this, _, _, cx| {
                                                this.zoom_scale = (this.zoom_scale - 0.15).max(0.5);
                                                cx.notify();
                                            })),
                                    )
                                    .child(
                                        div()
                                            .min_w(px(44.))
                                            .text_center()
                                            .text_xs()
                                            .font_features(tabular_nums())
                                            .text_color(cx.theme().muted_foreground)
                                            .child(format!("{}%", (self.zoom_scale * 100.0).round() as i32)),
                                    )
                                    .child(
                                        Button::new("kg-zoom-in")
                                            .label("+")
                                            .secondary()
                                            .small()
                                            .rounded(ButtonRounded::Size(px(999.)))
                                            .on_click(cx.listener(|this, _, _, cx| {
                                                this.zoom_scale = (this.zoom_scale + 0.15).min(2.0);
                                                cx.notify();
                                            })),
                                    )
                                    .child(
                                        Button::new("kg-zoom-reset")
                                            .label(rust_i18n::t!("knowledge.reset").to_string())
                                            .ghost()
                                            .small()
                                            .tooltip(if self.is_sample_graph {
                                                rust_i18n::t!("knowledge.reset_tip_sample").to_string()
                                            } else {
                                                rust_i18n::t!("knowledge.reset_tip").to_string()
                                            })
                                            .rounded(ButtonRounded::Size(px(999.)))
                                            .on_click(cx.listener(|this, _, _, cx| {
                                                let at_default_view = (this.zoom_scale - 1.0).abs() < 0.01
                                                    && this.pan_offset.0.abs() < 0.5
                                                    && this.pan_offset.1.abs() < 0.5;
                                                if this.is_sample_graph && at_default_view {
                                                    this.clear_sample_graph(cx);
                                                } else {
                                                    this.zoom_scale = 1.0;
                                                    this.pan_offset = (0.0, 0.0);
                                                    cx.notify();
                                                }
                                            })),
                                    )
                                    .when(self.is_sample_graph, |d| {
                                        d.child(
                                            Button::new("kg-exit-sample")
                                                .label(rust_i18n::t!("knowledge.exit_sample").to_string())
                                                .secondary()
                                                .small()
                                                .rounded(ButtonRounded::Size(px(999.)))
                                                .on_click(cx.listener(|this, _, _, cx| {
                                                    this.clear_sample_graph(cx);
                                                })),
                                        )
                                    }),
                            ),
                    )
                    .child(if self.graph.nodes.is_empty() {
                        div()
                            .flex_1()
                            .flex()
                            .v_flex()
                            .items_center()
                            .justify_center()
                            .gap_3()
                            .p_6()
                            .child(Icon::new(AssetIcon::Brain).size_8().text_color(cx.theme().muted_foreground))
                            .child(
                                div()
                                    .text_sm()
                                    .font_semibold()
                                    .text_color(cx.theme().foreground)
                                    .child(rust_i18n::t!("knowledge.empty_title").to_string()),
                            )
                            .child(
                                div()
                                    .text_xs()
                                    .text_color(cx.theme().muted_foreground)
                                    .child(rust_i18n::t!("knowledge.empty_desc").to_string()),
                            )
                            .child(
                                div()
                                    .h_flex()
                                    .items_center()
                                    .gap_2p5()
                                    .pt_1()
                                    .child(
                                        Button::new("kg-empty-rebuild")
                                            .label(rust_i18n::t!("knowledge.rebuild_graph").to_string())
                                            .primary()
                                            .h(px(36.))
                                            .px_5()
                                            .rounded(ButtonRounded::Size(px(999.)))
                                            .on_click(cx.listener(|this, _, _, cx| {
                                                this.rebuild_graph(false, cx);
                                            })),
                                    )
                                    .child(
                                        Button::new("kg-empty-sample")
                                            .label(rust_i18n::t!("knowledge.preview_sample").to_string())
                                            .secondary()
                                            .h(px(36.))
                                            .px_5()
                                            .rounded(ButtonRounded::Size(px(999.)))
                                            .on_click(cx.listener(|this, _, _, cx| {
                                                this.graph = build_sample_graph();
                                                this.is_sample_graph = true;
                                                this.pan_offset = (0.0, 0.0);
                                                this.zoom_scale = 1.0;
                                                this.selected_node_id = Some("n1".to_string());
                                                this.inspector_open = true;
                                                this.banner = Some((true, rust_i18n::t!("knowledge.msg_sample_banner").to_string().into()));
                                                cx.notify();
                                            })),
                                    ),
                            )
                            .into_any_element()
                    } else {
                        div()
                            .id("kg-graph-viewport")
                            .flex_1()
                            .min_w_0()
                            .min_h_0()
                            .m_4()
                            .rounded_xl()
                            .border_1()
                            .border_color(cx.theme().border)
                            .bg(cx.theme().background)
                            .overflow_hidden()
                            .relative()
                            .when(!is_dragging, |d| d.cursor_grab())
                            .when(is_dragging, |d| d.cursor_grabbing())
                            .on_mouse_down(
                                MouseButton::Left,
                                cx.listener(|this, ev: &MouseDownEvent, _, cx| {
                                    this.drag_origin = Some((
                                        ev.position.x.as_f32(),
                                        ev.position.y.as_f32(),
                                        this.pan_offset.0,
                                        this.pan_offset.1,
                                    ));
                                    cx.notify();
                                }),
                            )
                            .on_mouse_move(cx.listener(|this, ev: &MouseMoveEvent, _, cx| {
                                if let Some((sx, sy, px0, py0)) = this.drag_origin {
                                    this.pan_offset = (
                                        px0 + (ev.position.x.as_f32() - sx),
                                        py0 + (ev.position.y.as_f32() - sy),
                                    );
                                    cx.notify();
                                }
                            }))
                            .on_mouse_up(
                                MouseButton::Left,
                                cx.listener(|this, _, _, cx| {
                                    if this.drag_origin.take().is_some() {
                                        cx.notify();
                                    }
                                }),
                            )
                            .on_mouse_up_out(
                                MouseButton::Left,
                                cx.listener(|this, _, _, cx| {
                                    if this.drag_origin.take().is_some() {
                                        cx.notify();
                                    }
                                }),
                            )
                            .on_scroll(cx.listener(|this, ev: &gpui_kit::ScrollEvent, _, cx| {
                                let dy = ev.delta.pixel_delta(px(16.)).y.as_f32();
                                if dy.abs() > 0.1 {
                                    let step = if dy > 0.0 { 0.08 } else { -0.08 };
                                    this.zoom_scale = (this.zoom_scale + step).clamp(0.5, 2.0);
                                    cx.notify();
                                }
                            }))
                            .child(
                                canvas(
                                    move |bounds: Bounds<Pixels>, _, _| bounds,
                                    move |_, bounds, window, _| {
                                        let ox = bounds.origin.x.as_f32();
                                        let oy = bounds.origin.y.as_f32();
                                        for (p0, p1, color, width, is_inferred) in &edge_segments {
                                            let mut pb = PathBuilder::stroke(px(*width));
                                            if *is_inferred {
                                                let dx = p1.0 - p0.0;
                                                let dy = p1.1 - p0.1;
                                                let dist = (dx * dx + dy * dy).sqrt().max(1.0);
                                                let step = 10.0_f32;
                                                let dash = 5.0_f32;
                                                let mut d = 0.0_f32;
                                                while d < dist {
                                                    let t0 = d / dist;
                                                    let t1 = (d + dash).min(dist) / dist;
                                                    pb.move_to(point(px(ox + p0.0 + dx * t0), px(oy + p0.1 + dy * t0)));
                                                    pb.line_to(point(px(ox + p0.0 + dx * t1), px(oy + p0.1 + dy * t1)));
                                                    d += step;
                                                }
                                            } else {
                                                pb.move_to(point(px(ox + p0.0), px(oy + p0.1)));
                                                pb.line_to(point(px(ox + p1.0), px(oy + p1.1)));
                                            }
                                            if let Ok(path) = pb.build() {
                                                window.paint_path(path, *color);
                                            }
                                        }
                                    },
                                )
                                .absolute()
                                .inset_0(),
                            )
                            .children(filtered.iter().enumerate().filter_map(|(ix, node)| {
                                let (nx, ny) = *layout.get(&node.id)?;
                                let is_sel = selected_id.as_deref() == Some(node.id.as_str());
                                let is_path = path_nodes.contains(&node.id);
                                let is_aff = affected_ids.contains(&node.id);
                                let accent = self.cluster_accent(node.cluster, cx);
                                let border_col = if is_path {
                                    cx.theme().success
                                } else if is_sel {
                                    cx.theme().primary
                                } else if is_aff {
                                    cx.theme().warning
                                } else {
                                    accent.opacity(0.65)
                                };
                                let nid = node.id.clone();
                                let short_label: SharedString = node
                                    .effective_label()
                                    .chars()
                                    .take(28)
                                    .collect::<String>()
                                    .into();
                                let kind_badge = node.kind.clone();
                                Some(
                                    div()
                                        .id(("kg-node", ix))
                                        .absolute()
                                        .left(px(nx - node_w * 0.5))
                                        .top(px(ny - node_h * 0.5))
                                        .w(px(node_w))
                                        .h(px(node_h))
                                        .px_2p5()
                                        .py_1p5()
                                        .v_flex()
                                        .justify_center()
                                        .rounded_lg()
                                        .border_1()
                                        .border_color(border_col)
                                        .bg(if is_sel {
                                            cx.theme().list_active
                                        } else {
                                            cx.theme().popover
                                        })
                                        .cursor_pointer()
                                        .hover(|s| s.bg(cx.theme().list_hover))
                                        .on_mouse_down(MouseButton::Left, |_, _, cx| {
                                            cx.stop_propagation();
                                        })
                                        .on_click(cx.listener(move |this, _, _, cx| {
                                            this.selected_node_id = Some(nid.clone());
                                            this.inspector_open = true;
                                            cx.notify();
                                        }))
                                        .child(
                                            div()
                                                .h_flex()
                                                .items_center()
                                                .gap_1p5()
                                                .child(
                                                    div()
                                                        .w(px(7.))
                                                        .h(px(7.))
                                                        .flex_shrink_0()
                                                        .rounded_full()
                                                        .bg(accent),
                                                )
                                                .child(
                                                    div()
                                                        .flex_1()
                                                        .min_w_0()
                                                        .truncate()
                                                        .text_size(px(11.))
                                                        .font_semibold()
                                                        .text_color(cx.theme().foreground)
                                                        .child(short_label),
                                                ),
                                        )
                                        .child(
                                            div()
                                                .h_flex()
                                                .items_center()
                                                .justify_between()
                                                .text_size(px(9.5))
                                                .font_features(tabular_nums())
                                                .text_color(cx.theme().muted_foreground)
                                                .child(kind_badge)
                                                .child(rust_i18n::t!("knowledge.links_count", count = node.degree).to_string()),
                                        ),
                                )
                            }))
                            .into_any_element()
                    }),
            )
            .child(if !self.inspector_open {
                div()
                    .id("kg-inspector-collapsed")
                    .w(px(40.))
                    .h_full()
                    .flex_shrink_0()
                    .border_l_1()
                    .border_color(cx.theme().border)
                    .bg(cx.theme().sidebar)
                    .pt_2p5()
                    .v_flex()
                    .items_center()
                    .child(
                        Button::new("kg-insp-expand")
                            .icon(IconName::PanelLeftOpen)
                            .ghost()
                            .small()
                            .tooltip(rust_i18n::t!("knowledge.expand_inspector").to_string())
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.inspector_open = true;
                                cx.notify();
                            })),
                    )
                    .into_any_element()
            } else {
                let mut sidebar = div()
                    .id("kg-inspector")
                    .w(px(300.))
                    .h_full()
                    .flex_shrink_0()
                    .border_l_1()
                    .border_color(cx.theme().border)
                    .bg(cx.theme().sidebar)
                    .p_4()
                    .v_flex()
                    .justify_start()
                    .gap_3()
                    .overflow_y_scrollbar()
                    .child(
                        div()
                            .h_flex()
                            .items_center()
                            .justify_between()
                            .gap_2()
                            .child(
                                div()
                                    .flex_1()
                                    .min_w_0()
                                    .truncate()
                                    .text_sm()
                                    .font_semibold()
                                    .text_color(cx.theme().foreground)
                                    .child(
                                        selected_node
                                            .as_ref()
                                            .map(|n| n.label.clone())
                                            .unwrap_or_else(|| rust_i18n::t!("knowledge.inspector").to_string()),
                                    ),
                            )
                            .child(
                                Button::new("kg-insp-collapse")
                                    .icon(IconName::PanelRightClose)
                                    .ghost()
                                    .small()
                                    .tooltip(rust_i18n::t!("knowledge.collapse_inspector").to_string())
                                    .on_click(cx.listener(|this, _, _, cx| {
                                        this.inspector_open = false;
                                        cx.notify();
                                    })),
                            ),
                    )
                    .child(
                        div()
                            .px_3()
                            .py_2()
                            .rounded_lg()
                            .bg(cx.theme().secondary)
                            .border_1()
                            .border_color(cx.theme().border)
                            .text_xs()
                            .font_features(tabular_nums())
                            .text_color(cx.theme().muted_foreground)
                            .child(
                                rust_i18n::t!(
                                    "knowledge.graph_stats",
                                    nodes = self.graph.nodes.len(),
                                    edges = self.graph.edges.len(),
                                    clusters = self.graph.clusters.len()
                                )
                                .to_string(),
                            ),
                    )
                    .child(
                        div()
                            .v_flex()
                            .gap_1()
                            .px_2p5()
                            .py_2()
                            .rounded_lg()
                            .bg(cx.theme().background)
                            .border_1()
                            .border_color(cx.theme().border)
                            .text_size(px(10.5))
                            .text_color(cx.theme().muted_foreground)
                            .child(format!(
                                "Solid = extracted · Dashed = inferred · algo: {}",
                                if self.graph.meta.cluster_algo.is_empty() {
                                    "folder"
                                } else {
                                    &self.graph.meta.cluster_algo
                                }
                            ))
                            .child("Origin: parser / resolver / llm / manual")
                            .child(format!(
                                "Orphans: {} ({}%) · Ambiguous: {} · Truncated: {}",
                                self.graph.meta.orphan_count,
                                self.graph.meta.orphan_pct,
                                self.graph.meta.ambiguous_calls,
                                self.graph.meta.truncated
                            )),
                    );

                if let Some(node) = selected_node {
                    let incoming: Vec<_> = self
                        .graph
                        .edges
                        .iter()
                        .filter(|e| e.target == node.id)
                        .take(12)
                        .cloned()
                        .collect();
                    let outgoing: Vec<_> = self
                        .graph
                        .edges
                        .iter()
                        .filter(|e| e.source == node.id)
                        .take(12)
                        .cloned()
                        .collect();
                    let nid_aff = node.id.clone();
                    let nid_start = node.id.clone();
                    let nid_end = node.id.clone();
                    let has_start = self.path_start_id.clone();

                    sidebar = sidebar
                        .child(
                            div()
                                .text_size(px(11.))
                                .text_color(cx.theme().muted_foreground)
                                .child(format!("{} · {}:{}", node.kind, node.path, node.line)),
                        )
                        .child(
                            div()
                                .text_xs()
                                .text_color(cx.theme().secondary_foreground)
                                .child(node.summary.clone()),
                        )
                        .child(
                            div()
                                .h_flex()
                                .flex_wrap()
                                .gap_1p5()
                                .child(
                                    pill_button("kg-btn-affected", rust_i18n::t!("knowledge.impact").to_string(), false)
                                        .on_click(cx.listener(move |this, _, _, cx| {
                                            this.load_affected(nid_aff.clone(), cx);
                                        })),
                                )
                                .child(
                                    pill_button("kg-btn-path-start", rust_i18n::t!("knowledge.path_start").to_string(), false)
                                        .on_click(cx.listener(move |this, _, _, cx| {
                                            this.path_start_id = Some(nid_start.clone());
                                            this.banner = Some((true, rust_i18n::t!("knowledge.msg_path_start_set").to_string().into()));
                                            cx.notify();
                                        })),
                                )
                                .when_some(has_start, |d, start_id| {
                                    d.child(
                                        pill_button("kg-btn-path-end", rust_i18n::t!("knowledge.path_end").to_string(), true)
                                            .on_click(cx.listener(move |this, _, _, cx| {
                                                this.load_shortest_path(start_id.clone(), nid_end.clone(), cx);
                                            })),
                                    )
                                })
                                .when(!self.affected_ids.is_empty() || !self.highlighted_path.is_empty(), |d| {
                                    d.child(
                                        Button::new("kg-btn-clear-hl")
                                            .label(rust_i18n::t!("knowledge.clear").to_string())
                                            .ghost()
                                            .xsmall()
                                            .rounded(ButtonRounded::Size(px(999.)))
                                            .on_click(cx.listener(|this, _, _, cx| {
                                                this.affected_ids.clear();
                                                this.highlighted_path.clear();
                                                this.path_start_id = None;
                                                cx.notify();
                                            })),
                                    )
                                }),
                        )
                        .child(
                            div()
                                .v_flex()
                                .gap_1p5()
                                .child(
                                    div()
                                        .text_xs()
                                        .font_semibold()
                                        .text_color(cx.theme().foreground)
                                        .child(rust_i18n::t!("knowledge.connected_from", count = incoming.len()).to_string()),
                                )
                                .when(incoming.is_empty(), |d| {
                                    d.child(
                                        div()
                                            .text_size(px(11.))
                                            .text_color(cx.theme().muted_foreground)
                                            .child(rust_i18n::t!("knowledge.no_incoming").to_string()),
                                    )
                                })
                                .children(incoming.into_iter().enumerate().map(|(ix, e)| {
                                    let jump = e.source.clone();
                                    let label = self
                                        .graph
                                        .nodes
                                        .iter()
                                        .find(|n| n.id == e.source)
                                        .map(|n| n.effective_label().to_string())
                                        .unwrap_or_else(|| e.source.clone());
                                    let rel = relation_label(&e.kind);
                                    let conf_tag = format!("{} · {}", e.confidence, e.origin);
                                    let ev_text = e.evidence.clone();
                                    div()
                                        .id(("kg-in", ix))
                                        .v_flex()
                                        .gap_1()
                                        .px_2p5()
                                        .py_1p5()
                                        .rounded_lg()
                                        .bg(cx.theme().background)
                                        .border_1()
                                        .border_color(cx.theme().border)
                                        .cursor_pointer()
                                        .hover(|s| s.bg(cx.theme().list_hover))
                                        .on_click(cx.listener(move |this, _, _, cx| {
                                            this.selected_node_id = Some(jump.clone());
                                            cx.notify();
                                        }))
                                        .child(
                                            div()
                                                .h_flex()
                                                .items_center()
                                                .justify_between()
                                                .gap_2()
                                                .child(
                                                    div()
                                                        .flex_1()
                                                        .min_w_0()
                                                        .truncate()
                                                        .text_size(px(11.))
                                                        .text_color(cx.theme().foreground)
                                                        .child(label),
                                                )
                                                .child(
                                                    div()
                                                        .flex_shrink_0()
                                                        .px_2()
                                                        .py_0p5()
                                                        .rounded_full()
                                                        .bg(cx.theme().secondary)
                                                        .text_size(px(10.))
                                                        .text_color(cx.theme().muted_foreground)
                                                        .child(rel),
                                                ),
                                        )
                                        .child(
                                            div()
                                                .text_size(px(9.5))
                                                .text_color(cx.theme().muted_foreground)
                                                .truncate()
                                                .child(match ev_text {
                                                    Some(ev) if !ev.is_empty() => format!("{conf_tag} · \"{ev}\""),
                                                    _ => conf_tag,
                                                }),
                                        )
                                })),
                        )
                        .child(
                            div()
                                .v_flex()
                                .gap_1p5()
                                .child(
                                    div()
                                        .text_xs()
                                        .font_semibold()
                                        .text_color(cx.theme().foreground)
                                        .child(rust_i18n::t!("knowledge.connects_to", count = outgoing.len()).to_string()),
                                )
                                .when(outgoing.is_empty(), |d| {
                                    d.child(
                                        div()
                                            .text_size(px(11.))
                                            .text_color(cx.theme().muted_foreground)
                                            .child(rust_i18n::t!("knowledge.no_outgoing").to_string()),
                                    )
                                })
                                .children(outgoing.into_iter().enumerate().map(|(ix, e)| {
                                    let jump = e.target.clone();
                                    let label = self
                                        .graph
                                        .nodes
                                        .iter()
                                        .find(|n| n.id == e.target)
                                        .map(|n| n.effective_label().to_string())
                                        .unwrap_or_else(|| e.target.clone());
                                    let rel = relation_label(&e.kind);
                                    let conf_tag = format!("{} · {}", e.confidence, e.origin);
                                    let ev_text = e.evidence.clone();
                                    div()
                                        .id(("kg-out", ix))
                                        .v_flex()
                                        .gap_1()
                                        .px_2p5()
                                        .py_1p5()
                                        .rounded_lg()
                                        .bg(cx.theme().background)
                                        .border_1()
                                        .border_color(cx.theme().border)
                                        .cursor_pointer()
                                        .hover(|s| s.bg(cx.theme().list_hover))
                                        .on_click(cx.listener(move |this, _, _, cx| {
                                            this.selected_node_id = Some(jump.clone());
                                            cx.notify();
                                        }))
                                        .child(
                                            div()
                                                .h_flex()
                                                .items_center()
                                                .justify_between()
                                                .gap_2()
                                                .child(
                                                    div()
                                                        .flex_1()
                                                        .min_w_0()
                                                        .truncate()
                                                        .text_size(px(11.))
                                                        .text_color(cx.theme().foreground)
                                                        .child(label),
                                                )
                                                .child(
                                                    div()
                                                        .flex_shrink_0()
                                                        .px_2()
                                                        .py_0p5()
                                                        .rounded_full()
                                                        .bg(cx.theme().secondary)
                                                        .text_size(px(10.))
                                                        .text_color(cx.theme().muted_foreground)
                                                        .child(rel),
                                                ),
                                        )
                                        .child(
                                            div()
                                                .text_size(px(9.5))
                                                .text_color(cx.theme().muted_foreground)
                                                .truncate()
                                                .child(match ev_text {
                                                    Some(ev) if !ev.is_empty() => format!("{conf_tag} · \"{ev}\""),
                                                    _ => conf_tag,
                                                }),
                                        )
                                })),
                        );
                } else {
                    sidebar = sidebar.child(
                        div()
                            .p_3()
                            .rounded_lg()
                            .bg(cx.theme().background)
                            .border_1()
                            .border_color(cx.theme().border)
                            .text_xs()
                            .text_color(cx.theme().muted_foreground)
                            .child(rust_i18n::t!("knowledge.inspector_hint").to_string()),
                    );
                }

                sidebar.into_any_element()
            })
    }

    fn render_report_view(&mut self, cx: &mut Context<Self>) -> impl IntoElement {
        let report_text = if self.graph.summary_report.trim().is_empty() {
            rust_i18n::t!("knowledge.no_report").to_string()
        } else {
            self.graph.summary_report.clone()
        };
        let clusters = self.graph.clusters.clone();
        div()
            .id("kg-report-view")
            .flex_1()
            .min_h_0()
            .w_full()
            .overflow_y_scrollbar()
            .child(
                div()
                    .w_full()
                    .max_w(px(960.))
                    .mx_auto()
                    .px_6()
                    .py_5()
                    .v_flex()
                    .gap_4()
                    .child(
                        div()
                            .p_5()
                            .rounded_xl()
                            .border_1()
                            .border_color(cx.theme().border)
                            .bg(cx.theme().popover)
                            .child(TextView::markdown("kg-report-md", report_text).selectable(true)),
                    )
                    .when(!clusters.is_empty(), |this| {
                        this.child(
                            div()
                                .v_flex()
                                .gap_2()
                                .child(
                                    div()
                                        .text_xs()
                                        .font_semibold()
                                        .text_color(cx.theme().foreground)
                                        .child(rust_i18n::t!("knowledge.cluster_summaries").to_string()),
                                )
                                .child(
                                    div()
                                        .flex()
                                        .flex_row()
                                        .flex_wrap()
                                        .items_stretch()
                                        .w_full()
                                        .gap_3()
                                        .children(clusters.into_iter().map(|c| {
                                            let cid = c.id;
                                            let accent = self.cluster_accent(cid, cx);
                                            div()
                                                .id(("kg-rep-cluster", cid))
                                                .flex_1()
                                                .min_w(px(240.))
                                                .min_h(px(108.))
                                                .v_flex()
                                                .justify_start()
                                                .p_4()
                                                .rounded_xl()
                                                .border_1()
                                                .border_color(cx.theme().border)
                                                .bg(cx.theme().popover)
                                                .cursor_pointer()
                                                .hover(|s| s.bg(cx.theme().list_hover))
                                                .on_click(cx.listener(move |this, _, _, cx| {
                                                    this.cluster_filter = Some(cid);
                                                    this.view_mode = KnowledgeViewMode::Graph;
                                                    cx.notify();
                                                }))
                                                .child(
                                                    div()
                                                        .h_flex()
                                                        .items_center()
                                                        .gap_1p5()
                                                        .child(div().w(px(8.)).h(px(8.)).rounded_full().bg(accent))
                                                        .child(
                                                            div()
                                                                .text_xs()
                                                                .font_semibold()
                                                                .text_color(cx.theme().foreground)
                                                                .child(format!("{} ({})", c.label, c.node_count)),
                                                        ),
                                                )
                                                .child(
                                                    div()
                                                        .pt_1()
                                                        .text_size(px(11.))
                                                        .text_color(cx.theme().muted_foreground)
                                                        .child(c.summary),
                                                )
                                        })),
                                ),
                        )
                    }),
            )
    }

    fn render_clusters_view(&mut self, cx: &mut Context<Self>) -> impl IntoElement {
        let filtered = filter_graph_nodes(
            &self.graph.nodes,
            &self.search_query,
            self.kind_filter,
            self.cluster_filter,
            200,
        );
        div()
            .id("kg-clusters-view")
            .flex_1()
            .min_h_0()
            .w_full()
            .overflow_y_scrollbar()
            .child(
                div()
                    .w_full()
                    .max_w(px(960.))
                    .mx_auto()
                    .px_6()
                    .py_5()
                    .v_flex()
                    .gap_2()
                    .children(filtered.into_iter().enumerate().map(|(ix, n)| {
                        let nid = n.id.clone();
                        let accent = self.cluster_accent(n.cluster, cx);
                        div()
                            .id(("kg-list-row", ix))
                            .h_flex()
                            .items_center()
                            .justify_between()
                            .gap_3()
                            .px_4()
                            .py_2p5()
                            .rounded_lg()
                            .border_1()
                            .border_color(cx.theme().border)
                            .bg(cx.theme().popover)
                            .cursor_pointer()
                            .hover(|s| s.bg(cx.theme().list_hover))
                            .on_click(cx.listener(move |this, _, _, cx| {
                                this.selected_node_id = Some(nid.clone());
                                this.view_mode = KnowledgeViewMode::Graph;
                                cx.notify();
                            }))
                            .child(
                                div()
                                    .h_flex()
                                    .items_center()
                                    .gap_2()
                                    .flex_1()
                                    .min_w_0()
                                    .child(div().w(px(7.)).h(px(7.)).flex_shrink_0().rounded_full().bg(accent))
                                    .child(
                                        div()
                                            .text_xs()
                                            .font_semibold()
                                            .text_color(cx.theme().foreground)
                                            .child(n.label.clone()),
                                    )
                                    .child(
                                        div()
                                            .flex_1()
                                            .min_w_0()
                                            .truncate()
                                            .text_size(px(11.))
                                            .text_color(cx.theme().muted_foreground)
                                            .child(n.summary.clone()),
                                    ),
                            )
                            .child(
                                div()
                                    .text_size(px(11.))
                                    .font_features(tabular_nums())
                                    .text_color(cx.theme().muted_foreground)
                                    .child(format!("{} · d:{}", n.kind, n.degree)),
                            )
                    })),
            )
    }

    fn render_memory_view(&mut self, cx: &mut Context<Self>) -> impl IntoElement {
        let active_target = self.memory_target;
        let layer = match active_target {
            "user" => self.memory_snapshot.user.clone(),
            "soul" => self.memory_snapshot.soul.clone(),
            _ => self.memory_snapshot.workspace.clone(),
        };
        let bar_color = if layer.usage_pct >= 90 {
            cx.theme().danger
        } else {
            cx.theme().primary
        };
        let pending_proposals: Vec<_> = self
            .memory_snapshot
            .proposals
            .iter()
            .filter(|p| p.status == "pending")
            .cloned()
            .collect();
        let logs = self.memory_snapshot.daily_logs.clone();
        let candidate_count = self.memory_snapshot.candidate_count;
        let tabs: [(&'static str, &'static str, usize, usize); 3] = [
            (
                "workspace",
                "MEMORY.md",
                self.memory_snapshot.workspace.used_chars,
                self.memory_snapshot.workspace.max_chars,
            ),
            (
                "user",
                "USER.md",
                self.memory_snapshot.user.used_chars,
                self.memory_snapshot.user.max_chars,
            ),
            (
                "soul",
                "SOUL.md",
                self.memory_snapshot.soul.used_chars,
                self.memory_snapshot.soul.max_chars,
            ),
        ];

        div()
            .id("kg-memory-view")
            .flex_1()
            .min_h_0()
            .w_full()
            .overflow_y_scrollbar()
            .child(
                div()
                    .w_full()
                    .max_w(px(960.))
                    .mx_auto()
                    .px_6()
                    .py_5()
                    .v_flex()
                    .gap_4()
                    .child(
                        div()
                            .h_flex()
                            .flex_wrap()
                            .items_center()
                            .justify_between()
                            .gap_3()
                    .child(
                        div()
                            .h_flex()
                            .items_center()
                            .gap_1()
                            .p_1()
                            .rounded_full()
                            .bg(cx.theme().tab_bar)
                            .border_1()
                            .border_color(cx.theme().border)
                            .children(tabs.into_iter().enumerate().map(|(ix, (id, label, used, max))| {
                                let is_sel = active_target == id;
                                    pill_button(("mem-tab", ix), format!("{} ({}/{})", label, used, max), is_sel)
                                    .on_click(cx.listener(move |this, _, _, cx| {
                                        this.memory_target = id;
                                        cx.notify();
                                    }))
                            })),
                    )
                    .child(
                        div()
                            .h_flex()
                            .items_center()
                            .gap_2()
                            .child(
                                div()
                                    .text_xs()
                                    .font_features(tabular_nums())
                                    .text_color(cx.theme().muted_foreground)
                                    .child(rust_i18n::t!("knowledge.candidates_count", count = candidate_count).to_string()),
                            )
                            .child(
                                Button::new("mem-compact-btn")
                                    .icon(AssetIcon::Minimize2)
                                    .secondary()
                                    .small()
                                    .rounded(ButtonRounded::Size(px(999.)))
                                    .tooltip(rust_i18n::t!("knowledge.compact_memory").to_string())
                                    .on_click(cx.listener(move |this, _, window, cx| {
                                        this.mutate_memory(
                                            "compact",
                                            active_target,
                                            None,
                                            None,
                                            window,
                                            cx,
                                        );
                                    })),
                            )
                            .child(
                                Button::new("mem-refresh-btn")
                                    .icon(Icon::new(IconName::RefreshCw).xsmall())
                                    .ghost()
                                    .xsmall()
                                    .rounded(ButtonRounded::Size(px(999.)))
                                    .on_click(cx.listener(|this, _, _, cx| {
                                        this.refresh_memory(cx);
                                    })),
                            ),
                    ),
            )
            .child(
                div()
                    .v_flex()
                    .p_4()
                    .gap_3()
                    .rounded_xl()
                    .border_1()
                    .border_color(cx.theme().border)
                    .bg(cx.theme().popover)
                    .child(
                        div()
                            .h_flex()
                            .items_center()
                            .justify_between()
                            .child(
                                div()
                                    .text_xs()
                                    .font_semibold()
                                    .text_color(cx.theme().foreground)
                                    .child(rust_i18n::t!("knowledge.capacity_title", target = active_target.to_uppercase()).to_string()),
                            )
                            .child(
                                div()
                                    .text_xs()
                                    .font_features(tabular_nums())
                                    .text_color(cx.theme().muted_foreground)
                                    .child(
                                        rust_i18n::t!(
                                            "knowledge.chars_used",
                                            used = layer.used_chars,
                                            max = layer.max_chars,
                                            pct = layer.usage_pct
                                        )
                                        .to_string(),
                                    ),
                            ),
                    )
                    .child(
                        div()
                            .w_full()
                            .h(px(6.))
                            .rounded_full()
                            .bg(cx.theme().secondary)
                            .overflow_hidden()
                            .child(
                                div()
                                    .h_full()
                                    .rounded_full()
                                    .bg(bar_color)
                                    .w(relative((layer.usage_pct.min(100) as f32) / 100.0)),
                            ),
                    )
                    .child(
                        div()
                            .h_flex()
                            .w_full()
                            .items_center()
                            .gap_2()
                            .px_3()
                            .py_1p5()
                            .rounded_full()
                            .bg(cx.theme().background)
                            .border_1()
                            .border_color(cx.theme().border)
                            .child(
                                div()
                                    .flex_1()
                                    .min_w_0()
                                    .child(
                                        Input::new(&self.memory_entry_input)
                                            .appearance(false)
                                            .bordered(false)
                                            .small(),
                                    ),
                            )
                            .child(
                                Button::new("mem-add-btn")
                                    .icon(Icon::new(IconName::Plus).small())
                                    .primary()
                                    .small()
                                    .w(px(28.))
                                    .h(px(28.))
                                    .rounded(ButtonRounded::Size(px(999.)))
                                    .tooltip(rust_i18n::t!("knowledge.add_note").to_string())
                                    .on_click(cx.listener(move |this, _, window, cx| {
                                        let txt = this
                                            .memory_entry_input
                                            .read(cx)
                                            .value()
                                            .trim()
                                            .to_string();
                                        if !txt.is_empty() {
                                            this.mutate_memory(
                                                "add",
                                                active_target,
                                                Some(txt),
                                                None,
                                                window,
                                                cx,
                                            );
                                        }
                                    })),
                            ),
                    )
                    .child(
                        div()
                            .v_flex()
                            .gap_1p5()
                            .when(layer.entries.is_empty(), |d| {
                                d.child(
                                    div()
                                        .text_xs()
                                        .text_color(cx.theme().muted_foreground)
                                        .child(rust_i18n::t!("knowledge.no_entries").to_string()),
                                )
                            })
                            .children(layer.entries.iter().enumerate().map(|(ix, entry)| {
                                let needle = entry.clone();
                                div()
                                    .id(("mem-entry", ix))
                                    .h_flex()
                                    .items_center()
                                    .justify_between()
                                    .gap_2()
                                    .px_3()
                                    .py_2()
                                    .rounded_lg()
                                    .border_1()
                                    .border_color(cx.theme().border)
                                    .bg(cx.theme().background)
                                    .child(
                                        div()
                                            .flex_1()
                                            .min_w_0()
                                            .text_xs()
                                            .text_color(cx.theme().foreground)
                                            .child(entry.clone()),
                                    )
                                    .child(
                                        Button::new(("mem-rm", ix))
                                            .icon(AssetIcon::Trash)
                                            .ghost()
                                            .xsmall()
                                            .tooltip(rust_i18n::t!("knowledge.remove_entry").to_string())
                                            .on_click(cx.listener(move |this, _, window, cx| {
                                                this.mutate_memory(
                                                    "remove",
                                                    active_target,
                                                    None,
                                                    Some(needle.clone()),
                                                    window,
                                                    cx,
                                                );
                                            })),
                                    )
                            })),
                    ),
            )
            .when(!pending_proposals.is_empty(), |this| {
                this.child(
                    div()
                        .v_flex()
                        .p_4()
                        .gap_2()
                        .rounded_xl()
                        .border_1()
                        .border_color(cx.theme().border)
                        .bg(cx.theme().popover)
                        .child(
                            div()
                                .text_xs()
                                .font_semibold()
                                .text_color(cx.theme().foreground)
                                .child(rust_i18n::t!("knowledge.pending_proposals", count = pending_proposals.len()).to_string()),
                        )
                        .children(pending_proposals.into_iter().enumerate().map(|(ix, p)| {
                            let pid_app = p.id.clone();
                            let pid_dis = p.id.clone();
                            div()
                                .id(("mem-prop", ix))
                                .h_flex()
                                .items_center()
                                .justify_between()
                                .gap_2()
                                .px_3()
                                .py_2()
                                .rounded_lg()
                                .border_1()
                                .border_color(cx.theme().border)
                                .bg(cx.theme().background)
                                .child(
                                    div()
                                        .flex_1()
                                        .min_w_0()
                                        .text_xs()
                                        .text_color(cx.theme().foreground)
                                        .child(p.text),
                                )
                                .child(
                                    div()
                                        .h_flex()
                                        .items_center()
                                        .gap_1()
                                        .child(
                                            Button::new(("mem-prop-approve", ix))
                                                .label(rust_i18n::t!("knowledge.approve_proposal").to_string())
                                                .primary()
                                                .xsmall()
                                                .rounded(ButtonRounded::Size(px(999.)))
                                                .on_click(cx.listener(move |this, _, _, cx| {
                                                    this.resolve_proposal(pid_app.clone(), true, cx);
                                                })),
                                        )
                                        .child(
                                            Button::new(("mem-prop-dismiss", ix))
                                                .label(rust_i18n::t!("knowledge.dismiss").to_string())
                                                .ghost()
                                                .xsmall()
                                                .rounded(ButtonRounded::Size(px(999.)))
                                                .on_click(cx.listener(move |this, _, _, cx| {
                                                    this.resolve_proposal(pid_dis.clone(), false, cx);
                                                })),
                                        ),
                                )
                        })),
                )
            })
            .child(
                div()
                    .v_flex()
                    .p_4()
                    .gap_2()
                    .rounded_xl()
                    .border_1()
                    .border_color(cx.theme().border)
                    .bg(cx.theme().popover)
                    .child(
                        div()
                            .text_xs()
                            .font_semibold()
                            .text_color(cx.theme().foreground)
                            .child(rust_i18n::t!("knowledge.daily_logs").to_string()),
                    )
                    .when(logs.is_empty(), |d| {
                        d.child(
                            div()
                                .text_xs()
                                .text_color(cx.theme().muted_foreground)
                                .child(rust_i18n::t!("knowledge.no_daily_logs").to_string()),
                        )
                    })
                    .children(logs.into_iter().map(|log| {
                        div()
                            .h_flex()
                            .items_center()
                            .justify_between()
                            .text_xs()
                            .font_features(tabular_nums())
                            .text_color(cx.theme().secondary_foreground)
                            .child(format!("{}.md", log.date))
                            .child(format!("{} B", log.bytes))
                    })),
                ),
            )
    }
}

impl Render for KnowledgePage {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let mode = self.view_mode;
        let nav_tabs: [(KnowledgeViewMode, String); 4] = [
            (KnowledgeViewMode::Graph, rust_i18n::t!("knowledge.tab_graph").to_string()),
            (KnowledgeViewMode::Report, rust_i18n::t!("knowledge.tab_report").to_string()),
            (KnowledgeViewMode::Clusters, rust_i18n::t!("knowledge.tab_clusters").to_string()),
            (KnowledgeViewMode::Memory, rust_i18n::t!("knowledge.tab_memory").to_string()),
        ];

        div()
            .id("knowledge-page")
            .relative()
            .size_full()
            .min_h_0()
            .v_flex()
            .bg(cx.theme().background)
            .child(
                div()
                    .w_full()
                    .flex_shrink_0()
                    .px_6()
                    .py_3()
                    .border_b_1()
                    .border_color(cx.theme().border)
                    .flex()
                    .justify_center()
                    .child(
                        div()
                            .h_flex()
                            .flex_wrap()
                            .items_center()
                            .gap_3()
                            .px_3()
                            .py_1()
                            .rounded_full()
                            .bg(cx.theme().popover)
                            .border_1()
                            .border_color(cx.theme().border)
                            .child(
                                div()
                                    .w(px(220.))
                                    .child(
                                        Input::new(&self.search_input)
                                            .appearance(false)
                                            .bordered(false)
                                            .small(),
                                    ),
                            )
                            .child(div().w(px(1.)).h(px(18.)).bg(cx.theme().border))
                            .child(
                                pill_group(cx)
                                    .children(nav_tabs.into_iter().enumerate().map(|(ix, (m, label))| {
                                        let active = mode == m;
                                        pill_button(("kg-mode-tab", ix), label, active)
                                            .on_click(cx.listener(move |this, _, _, cx| {
                                                this.view_mode = m;
                                                if m == KnowledgeViewMode::Memory {
                                                    this.refresh_memory(cx);
                                                }
                                                cx.notify();
                                            }))
                                    })),
                            )
                            .child(div().w(px(1.)).h(px(18.)).bg(cx.theme().border))
                            .child(
                                icon_pill_button(
                                    "kg-rebuild-btn",
                                    IconName::RefreshCw,
                                    if self.rebuilding {
                                        rust_i18n::t!("knowledge.scanning").to_string()
                                    } else {
                                        rust_i18n::t!("knowledge.rebuild_graph").to_string()
                                    },
                                )
                                    .rounded(ButtonRounded::Size(px(999.)))
                                    .on_click(cx.listener(|this, _, _, cx| {
                                        this.rebuild_graph(false, cx);
                                    })),
                            )
                            .child(
                                Button::new("kg-export-wiki-btn")
                                    .icon(Icon::new(IconName::FileText).xsmall())
                                    .ghost()
                                    .xsmall()
                                    .rounded(ButtonRounded::Size(px(999.)))
                                    .tooltip(rust_i18n::t!("knowledge.export_wiki_tip").to_string())
                                    .on_click(cx.listener(|this, _, _, cx| {
                                        this.export_wiki(cx);
                                    })),
                            )
                            .child(
                                Button::new("kg-export-html-btn")
                                    .icon(Icon::new(IconName::Globe).xsmall())
                                    .ghost()
                                    .xsmall()
                                    .rounded(ButtonRounded::Size(px(999.)))
                                    .tooltip("Export GRAPH_REPORT.md & graph.html")
                                    .on_click(cx.listener(|this, _, _, cx| {
                                        this.export_report_and_html(cx);
                                    })),
                            ),
                    ),
            )
            .child(
                div()
                    .flex_1()
                    .min_h_0()
                    .w_full()
                    .v_flex()
                    .child(match self.view_mode {
                        KnowledgeViewMode::Graph => self.render_graph_view(cx).into_any_element(),
                        KnowledgeViewMode::Report => self.render_report_view(cx).into_any_element(),
                        KnowledgeViewMode::Clusters => {
                            self.render_clusters_view(cx).into_any_element()
                        }
                        KnowledgeViewMode::Memory => self.render_memory_view(cx).into_any_element(),
                    }),
            )
            .when_some(self.banner.clone(), |this, (ok, msg)| {
                this.child(
                    div()
                        .absolute()
                        .bottom_3()
                        .left_4()
                        .right_4()
                        .flex()
                        .justify_center()
                        .child(
                            div()
                                .h_flex()
                                .items_center()
                                .gap_2()
                                .px_3()
                                .py_1p5()
                                .rounded_full()
                                .border_1()
                                .border_color(if ok {
                                    cx.theme().border
                                } else {
                                    cx.theme().danger
                                })
                                .bg(cx.theme().popover)
                                .text_xs()
                                .text_color(if ok {
                                    cx.theme().foreground
                                } else {
                                    cx.theme().danger
                                })
                                .child(msg)
                                .child(
                                    Button::new("kg-banner-close")
                                        .icon(IconName::Close)
                                        .ghost()
                                        .xsmall()
                                        .on_click(cx.listener(|this, _, _, cx| {
                                            this.banner = None;
                                            cx.notify();
                                        })),
                                ),
                        ),
                )
            })
    }
}

#[cfg(test)]
mod tests {
    use super::KnowledgePage;
    use crate::engine_bridge::EngineBridge;
    use crate::theme::apply_arunika_theme;
    use gpui_kit::test::TestWindowExt;
    use gpui_kit::{AppContext as _, Bounds, WindowBounds, WindowOptions, px, size};

    #[gpui_kit::test]
    async fn knowledge_graph_filter_bar_stays_top_and_viewport_expands_on_sample(
        cx: &mut gpui_kit::TestAppContext,
    ) {
        cx.executor().allow_parking();
        let bridge = EngineBridge::in_memory();
        cx.update(|cx| {
            gpui_kit::init(cx);
            gpui_kit::base::set_popups_beyond_window(false, cx);
            apply_arunika_theme(cx);
        });

        let (handle, _page) = cx
            .update(|cx| {
                let b = bridge.clone();
                gpui_kit::open_window(
                    WindowOptions {
                        window_bounds: Some(WindowBounds::Windowed(Bounds::new(
                            Default::default(),
                            size(px(1280.), px(800.)),
                        ))),
                        ..Default::default()
                    },
                    cx,
                    move |window, cx| cx.new(|cx| KnowledgePage::new(b, None, window, cx)),
                )
            })
            .await
            .expect("open knowledge window");

        cx.update_window(handle.into(), |_, window, cx| {
            window.render_frame(cx);
            let insp = window.find("kg-insp-collapse").bounds();
            let zoom = window.find("kg-zoom-reset").bounds();
            let sample_btn = window.find("kg-empty-sample").bounds();
            assert!(
                (zoom.origin.y.as_f32() - insp.origin.y.as_f32()).abs() < 24.0,
                "filter bar must align at top with inspector header: zoom_y={}, insp_y={}",
                zoom.origin.y.as_f32(),
                insp.origin.y.as_f32()
            );
            assert!(
                sample_btn.origin.y.as_f32() > zoom.origin.y.as_f32() + 120.0,
                "empty state must be centered well below filter bar: sample_y={}, zoom_y={}",
                sample_btn.origin.y.as_f32(),
                zoom.origin.y.as_f32()
            );
            window.click("kg-empty-sample", cx);
            window.render_frame(cx);
            let zoom_after = window.find("kg-zoom-reset").bounds();
            assert!(
                (zoom_after.origin.y.as_f32() - insp.origin.y.as_f32()).abs() < 24.0,
                "filter bar must stay pinned at top after Preview Sample: zoom_y={}, insp_y={}",
                zoom_after.origin.y.as_f32(),
                insp.origin.y.as_f32()
            );
            assert!(window.try_find("kg-btn-affected").is_some());
            assert!(window.try_find("kg-exit-sample").is_some());
            window.click("kg-zoom-reset", cx);
            window.render_frame(cx);
            assert!(window.try_find("kg-empty-sample").is_some());
            assert!(window.try_find("kg-exit-sample").is_none());
        })
        .unwrap();
    }
}
