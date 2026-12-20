pub mod model;

use crate::assets::arunika_logo;
use crate::engine_bridge::EngineBridge;
use crate::theme::tabular_nums;
use gpui_kit::assets::IconName as AssetIcon;
use gpui_kit::component::button::{Button, ButtonRounded, ButtonVariants as _};
use gpui_kit::component::input::{Input, InputEvent, InputState, Textarea, TextareaState};
use gpui_kit::component::scroll::ScrollableElement as _;
use gpui_kit::component::{ActiveTheme as _, Icon, IconName, Sizable as _, StyledExt as _};
use gpui_kit::{
    AppContext as _, Context, Entity, InteractiveElement as _, IntoElement, ParentElement as _,
    PathPromptOptions, Render, SharedString, StatefulInteractiveElement as _, Styled as _,
    Subscription, Window, div, prelude::FluentBuilder as _, px, uniform_list,
};
use model::{
    KnowledgeEdge, KnowledgeNode, KnowledgeViewMode, MemorySnapshot, encode_dir_query,
    filter_knowledge_nodes, parse_knowledge_edges, parse_knowledge_nodes, parse_memory_snapshot,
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
    zoom_scale: f32,
    nodes_locked: bool,

    title_input: Entity<InputState>,
    city_input: Entity<InputState>,
    content_input: Entity<TextareaState>,
    urls_input: Entity<TextareaState>,

    syncing: bool,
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
        let search_input = cx.new(|cx| InputState::new(window, cx).placeholder("Search knowledge..."));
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
        let memory_entry_input =
            cx.new(|cx| InputState::new(window, cx).placeholder("Add concise imperative memory note..."));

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
            zoom_scale: 1.0,
            nodes_locked: false,
            title_input,
            city_input,
            content_input,
            urls_input,
            syncing: false,
            banner: None,
            memory_snapshot: MemorySnapshot::default(),
            memory_target: "workspace",
            memory_entry_input,
            _subscriptions: vec![search_sub],
        };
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

    fn refresh_memory(&mut self, cx: &mut Context<Self>) {
        let ws = self.workspace_path.to_string();
        let path = if ws.trim().is_empty() {
            "/api/memory".to_string()
        } else {
            format!("/api/memory?workspace={}", encode_dir_query(&ws))
        };
        let eng = self.engine.clone();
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
        let ws = self.workspace_path.to_string();
        let body = json!({
            "workspace": ws,
            "action": action,
            "target": target,
            "content": content,
            "old_text": old_text
        });
        let eng = self.engine.clone();
        let clear_input = action == "add";
        if clear_input {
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
                            .unwrap_or("Memory updated.")
                            .to_string();
                        page.banner = Some((true, msg.into()));
                    }
                    Ok(val) => {
                        let err = val
                            .get("error")
                            .and_then(|v| v.as_str())
                            .unwrap_or("Memory operation failed.")
                            .to_string();
                        page.banner = Some((false, err.into()));
                    }
                    Err(e) => {
                        page.banner = Some((false, e.into()));
                    }
                }
                page.refresh_memory(cx);
                cx.notify();
            });
        })
        .detach();
    }

    fn resolve_proposal(&mut self, id: String, approve: bool, cx: &mut Context<Self>) {
        let ws = self.workspace_path.to_string();
        let body = json!({ "workspace": ws, "approve": approve });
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
                            .unwrap_or("Proposal updated.")
                            .to_string();
                        page.banner = Some((true, msg.into()));
                    }
                    Ok(val) => {
                        let err = val
                            .get("error")
                            .and_then(|v| v.as_str())
                            .unwrap_or("Failed to update proposal.")
                            .to_string();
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
            .overflow_y_scrollbar()
            .p_6()
            .pt_16()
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
                                Button::new(("mem-tab", ix))
                                    .label(format!("{} ({}/{})", label, used, max))
                                    .xsmall()
                                    .rounded(ButtonRounded::Size(px(999.)))
                                    .when(is_sel, |b| b.primary())
                                    .when(!is_sel, |b| b.ghost())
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
                                    .child(format!("Candidates: {}", candidate_count)),
                            )
                            .child(
                                Button::new("mem-compact-btn")
                                    .label("Compact Memory")
                                    .secondary()
                                    .xsmall()
                                    .rounded(ButtonRounded::Size(px(999.)))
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
                                    .child(format!("{} Capacity", active_target.to_uppercase())),
                            )
                            .child(
                                div()
                                    .text_xs()
                                    .font_features(tabular_nums())
                                    .text_color(cx.theme().muted_foreground)
                                    .child(format!(
                                        "{} / {} chars ({}%)",
                                        layer.used_chars, layer.max_chars, layer.usage_pct
                                    )),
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
                                    .w(gpui_kit::relative(
                                        (layer.usage_pct.min(100) as f32) / 100.0,
                                    )),
                            ),
                    )
                    .child(
                        div()
                            .h_flex()
                            .items_center()
                            .gap_2()
                            .child(
                                div().flex_1().child(
                                    Input::new(&self.memory_entry_input)
                                        .small(),
                                ),
                            )
                            .child(
                                Button::new("mem-add-btn")
                                    .label("Add Note")
                                    .primary()
                                    .small()
                                    .rounded(ButtonRounded::Size(px(999.)))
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
                                        .child("No curated entries stored in this layer yet."),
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
                                            .tooltip("Remove entry")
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
                                .child(format!(
                                    "Pending AGENTS.md Proposals ({})",
                                    pending_proposals.len()
                                )),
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
                                                .label("Approve -> AGENTS.md")
                                                .primary()
                                                .xsmall()
                                                .rounded(ButtonRounded::Size(px(999.)))
                                                .on_click(cx.listener(move |this, _, _, cx| {
                                                    this.resolve_proposal(pid_app.clone(), true, cx);
                                                })),
                                        )
                                        .child(
                                            Button::new(("mem-prop-dismiss", ix))
                                                .label("Dismiss")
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
                            .child("Daily Logs (.arunika/memory/)"),
                    )
                    .when(logs.is_empty(), |d| {
                        d.child(
                            div()
                                .text_xs()
                                .text_color(cx.theme().muted_foreground)
                                .child("No daily logs recorded yet."),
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
            )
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

    fn render_graph_canvas(
        &self,
        filtered: &[&KnowledgeNode],
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let scale = self.zoom_scale.clamp(0.6, 1.6);
        let canvas_w = 1100.0 * scale;
        let canvas_h = 680.0 * scale;
        let mut inner = div().relative().w(px(canvas_w)).h(px(canvas_h));
        let mut minimap_dots = Vec::with_capacity(filtered.len());

        for (idx, node) in filtered.iter().enumerate() {
            let selected = self.selected_id.as_deref() == Some(node.id.as_str());
            let is_core = node.id == "main-ai-node";
            let raw_left = if is_core {
                514.0
            } else if node.position_x > 10.0 {
                node.position_x
            } else {
                120.0 + ((idx % 4) as f32) * 230.0
            };
            let raw_top = if is_core {
                304.0
            } else if node.position_y > 10.0 {
                node.position_y
            } else {
                100.0 + ((idx / 4) as f32) * 140.0
            };
            let left_px = (raw_left * scale).clamp(16.0, (canvas_w - 190.0).max(16.0));
            let top_px = (raw_top * scale).clamp(16.0, (canvas_h - 84.0).max(16.0));
            let dot_x = (raw_left / 1100.0 * 132.0).clamp(4.0, 126.0);
            let dot_y = (raw_top / 680.0 * 72.0).clamp(4.0, 66.0);
            minimap_dots.push((dot_x, dot_y, is_core, node.active));

            let node_id = node.id.clone();

            if is_core {
                inner = inner.child(
                    div()
                        .id(SharedString::from(format!("kg-card-{}", node.id)))
                        .absolute()
                        .left(px(left_px))
                        .top(px(top_px))
                        .w(px(72.))
                        .h(px(72.))
                        .rounded_full()
                        .bg(cx.theme().background)
                        .border_1()
                        .border_color(if selected {
                            cx.theme().ring
                        } else {
                            cx.theme().background
                        })
                        .flex()
                        .items_center()
                        .justify_center()
                        .cursor_pointer()
                        .hover(|s| s.bg(cx.theme().secondary))
                        .on_click(cx.listener(move |this, _, window, cx| {
                            this.select_node(node_id.clone(), window, cx);
                        }))
                        .child(arunika_logo(px(36.)).text_color(cx.theme().foreground)),
                );
            } else {
                inner = inner.child(
                    div()
                        .id(SharedString::from(format!("kg-card-{}", node.id)))
                        .absolute()
                        .left(px(left_px))
                        .top(px(top_px))
                        .h_flex()
                        .items_center()
                        .gap_2()
                        .px_3()
                        .py_2()
                        .w(px(184.))
                        .rounded_lg()
                        .bg(cx.theme().popover)
                        .border_1()
                        .border_color(if selected {
                            cx.theme().ring
                        } else {
                            cx.theme().border
                        })
                        .cursor_pointer()
                        .hover(|s| s.bg(cx.theme().list_hover))
                        .on_click(cx.listener(move |this, _, window, cx| {
                            this.select_node(node_id.clone(), window, cx);
                        }))
                        .child(
                            div()
                                .w(px(28.))
                                .h(px(28.))
                                .flex_shrink_0()
                                .rounded_md()
                                .bg(cx.theme().secondary)
                                .flex()
                                .items_center()
                                .justify_center()
                                .child(
                                    Icon::new(IconName::HardDrive)
                                        .size_4()
                                        .text_color(if node.active {
                                            cx.theme().foreground
                                        } else {
                                            cx.theme().muted_foreground
                                        }),
                                ),
                        )
                        .child(
                            div()
                                .v_flex()
                                .flex_1()
                                .min_w_0()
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
                                        .text_size(px(11.))
                                        .text_color(cx.theme().muted_foreground)
                                        .truncate()
                                        .child(node.node_type.clone()),
                                ),
                        ),
                );
            }
        }

        div()
            .relative()
            .flex_1()
            .min_w_0()
            .min_h_0()
            .bg(cx.theme().background)
            .child(div().size_full().child(inner).overflow_scrollbar())
            .child(
                div()
                    .absolute()
                    .left_4()
                    .bottom_4()
                    .v_flex()
                    .p_1()
                    .gap_1()
                    .rounded_lg()
                    .bg(cx.theme().popover)
                    .border_1()
                    .border_color(cx.theme().border)
                    .child(
                        Button::new("kg-zoom-in")
                            .icon(IconName::Plus)
                            .ghost()
                            .xsmall()
                            .tooltip("Zoom In")
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.zoom_scale = (this.zoom_scale + 0.15).min(1.6);
                                cx.notify();
                            })),
                    )
                    .child(
                        Button::new("kg-zoom-out")
                            .icon(IconName::Minus)
                            .ghost()
                            .xsmall()
                            .tooltip("Zoom Out")
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.zoom_scale = (this.zoom_scale - 0.15).max(0.6);
                                cx.notify();
                            })),
                    )
                    .child(
                        Button::new("kg-zoom-fit")
                            .icon(IconName::Maximize)
                            .ghost()
                            .xsmall()
                            .tooltip("Reset Zoom")
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.zoom_scale = 1.0;
                                cx.notify();
                            })),
                    )
                    .child(
                        Button::new("kg-toggle-lock")
                            .icon(if self.nodes_locked {
                                IconName::CircleCheck
                            } else {
                                IconName::CircleAlert
                            })
                            .with_variant(if self.nodes_locked {
                                gpui_kit::component::button::ButtonVariant::Secondary
                            } else {
                                gpui_kit::component::button::ButtonVariant::Ghost
                            })
                            .xsmall()
                            .tooltip(if self.nodes_locked {
                                "Unlock Canvas"
                            } else {
                                "Lock Canvas"
                            })
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.nodes_locked = !this.nodes_locked;
                                cx.notify();
                            })),
                    ),
            )
            .child(
                div()
                    .absolute()
                    .right_4()
                    .bottom_4()
                    .w(px(152.))
                    .h(px(92.))
                    .p_2()
                    .rounded_lg()
                    .bg(cx.theme().popover)
                    .border_1()
                    .border_color(cx.theme().border)
                    .child(
                        div()
                            .relative()
                            .size_full()
                            .rounded_sm()
                            .bg(cx.theme().background)
                            .children(minimap_dots.into_iter().map(|(x, y, is_core, active)| {
                                let w = if is_core { px(8.) } else { px(12.) };
                                let h = if is_core { px(8.) } else { px(5.) };
                                div()
                                    .absolute()
                                    .left(px(x))
                                    .top(px(y))
                                    .w(w)
                                    .h(h)
                                    .rounded(px(2.))
                                    .bg(if is_core {
                                        cx.theme().foreground
                                    } else if active {
                                        cx.theme().secondary_foreground
                                    } else {
                                        cx.theme().muted_foreground
                                    })
                            })),
                    ),
            )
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
        let selected_node = self
            .selected_id
            .as_deref()
            .and_then(|sid| self.nodes.iter().find(|n| n.id == sid))
            .cloned();

        div()
            .relative()
            .h_flex()
            .flex_1()
            .size_full()
            .min_w_0()
            .min_h_0()
            .bg(cx.theme().background)
            .child(
                div()
                    .relative()
                    .v_flex()
                    .flex_1()
                    .min_w_0()
                    .min_h_0()
                    .h_full()
                    .child(
                        div()
                            .w_full()
                            .flex()
                            .justify_center()
                            .flex_shrink_0()
                            .pt_4()
                            .pb_2()
                            .px_4()
                            .child(
                                div()
                                    .h_flex()
                                    .items_center()
                                    .gap_2()
                                    .px_3()
                                    .py_1()
                                    .rounded_full()
                                    .bg(cx.theme().popover)
                                    .border_1()
                                    .border_color(cx.theme().border)
                                    .child(
                                        div()
                                            .w(px(210.))
                                            .child(
                                                Input::new(&self.search_input)
                                                    .appearance(false)
                                                    .bordered(false)
                                                    .small(),
                                            ),
                                    )
                                    .child(
                                        div()
                                            .w(px(1.))
                                            .h(px(18.))
                                            .bg(cx.theme().border),
                                    )
                                    .child(
                                        Button::new("kg-new-node")
                                            .icon(Icon::new(IconName::Plus).xsmall())
                                            .label("Add Node")
                                            .secondary()
                                            .xsmall()
                                            .rounded(ButtonRounded::Size(px(999.)))
                                            .on_click(cx.listener(|this, _, window, cx| {
                                                this.create_node(window, cx);
                                            })),
                                    )
                                    .child(
                                        Button::new("kg-mode-toggle")
                                            .icon(if self.view_mode == KnowledgeViewMode::Graph {
                                                IconName::LayoutDashboard
                                            } else {
                                                IconName::Network
                                            })
                                            .ghost()
                                            .xsmall()
                                            .rounded(ButtonRounded::Size(px(999.)))
                                            .tooltip(if self.view_mode == KnowledgeViewMode::Graph {
                                                "Directory View"
                                            } else {
                                                "Graph View"
                                            })
                                            .on_click(cx.listener(|this, _, _, cx| {
                                                this.view_mode = match this.view_mode {
                                                    KnowledgeViewMode::Graph => KnowledgeViewMode::List,
                                                    KnowledgeViewMode::List => KnowledgeViewMode::Graph,
                                                    KnowledgeViewMode::Memory => KnowledgeViewMode::Graph,
                                                };
                                                cx.notify();
                                            })),
                                    )
                                    .child(
                                        Button::new("kg-memory-tab")
                                            .icon(AssetIcon::Brain)
                                            .label("Memory")
                                            .xsmall()
                                            .rounded(ButtonRounded::Size(px(999.)))
                                            .when(self.view_mode == KnowledgeViewMode::Memory, |b| b.primary())
                                            .when(self.view_mode != KnowledgeViewMode::Memory, |b| b.ghost())
                                            .on_click(cx.listener(|this, _, _, cx| {
                                                this.view_mode = KnowledgeViewMode::Memory;
                                                this.refresh_memory(cx);
                                                cx.notify();
                                            })),
                                    )
                                    .child(
                                        Button::new("kg-sync-urls")
                                            .icon(Icon::new(IconName::RefreshCw).xsmall())
                                            .ghost()
                                            .xsmall()
                                            .rounded(ButtonRounded::Size(px(999.)))
                                            .tooltip(if self.syncing {
                                                "Syncing..."
                                            } else {
                                                "Sync URLs"
                                            })
                                            .on_click(cx.listener(|this, _, window, cx| {
                                                this.sync_urls(window, cx);
                                            })),
                                    )
                                    .child(
                                        Button::new("kg-import-file")
                                            .icon(Icon::new(IconName::FileText).xsmall())
                                            .ghost()
                                            .xsmall()
                                            .rounded(ButtonRounded::Size(px(999.)))
                                            .tooltip("Import File")
                                            .on_click(cx.listener(|this, _, window, cx| {
                                                this.import_file(window, cx);
                                            })),
                                    ),
                            ),
                    )
                    .child(match self.view_mode {
                        KnowledgeViewMode::Graph => {
                            self.render_graph_canvas(&filtered, cx).into_any_element()
                        }
                        KnowledgeViewMode::List => div()
                            .flex_1()
                            .min_h_0()
                            .p_5()
                            .child(self.render_list_view(cx))
                            .into_any_element(),
                        KnowledgeViewMode::Memory => {
                            self.render_memory_view(cx).into_any_element()
                        }
                    })
                    .when_some(self.banner.clone(), |this, (ok, msg)| {
                        this.child(
                            div()
                                .absolute()
                                .top(px(62.))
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
                                        .py_1()
                                        .rounded_full()
                                        .bg(cx.theme().popover)
                                        .border_1()
                                        .border_color(if ok {
                                            cx.theme().primary
                                        } else {
                                            cx.theme().danger
                                        })
                                        .child(
                                            div()
                                                .text_xs()
                                                .text_color(cx.theme().foreground)
                                                .child(msg),
                                        )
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
                                ),
                        )
                    }),
            )
            .when_some(selected_node, |this, node| {
                this.child(
                    div()
                        .p_3()
                        .h_full()
                        .bg(cx.theme().sidebar)
                        .border_l_1()
                        .border_color(cx.theme().sidebar_border)
                        .child(self.render_inspector(&node, cx)),
                )
            })
    }
}
