pub mod model;

use crate::engine_bridge::EngineBridge;
use crate::theme::tabular_nums;
use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::input::{Input, InputState};
use gpui_kit::component::{ActiveTheme as _, Icon, IconName, Sizable as _, StyledExt as _};
use gpui_kit::{
    AppContext as _, Context, Entity, EventEmitter, InteractiveElement as _, IntoElement,
    ParentElement as _, Render, SharedString, StatefulInteractiveElement as _, Styled as _, Window,
    div, prelude::FluentBuilder as _, px, uniform_list,
};
use model::{
    DetectedDocumentItem, ExecutiveKpiSummary, ReconcileAuditMode, ReconcileAuditSummary,
    SopCenterMode, SopPlaybookDef, SopStepDef, default_playbook_steps, dispatch_json, format_idr,
};
use serde_json::json;

#[derive(Debug, Clone)]
pub enum SopPanelEvent {
    OpenCenter {
        mode: SopCenterMode,
        playbook: Option<SopPlaybookDef>,
    },
    RequestClosePanel,
}

#[derive(Debug, Clone)]
pub enum FolderIngestionEvent {
    OpenFile(String),
    RefreshExplorer,
}

#[derive(Debug, Clone)]
pub enum SopCenterEvent {
    PlaybooksChanged,
    OpenFile(String),
    CloseCenter,
}

pub struct SopPlaybookPanel {
    engine: EngineBridge,
    workspace_root: Option<String>,
    playbooks: Vec<SopPlaybookDef>,
    selected_id: Option<String>,
    loading: bool,
    generating: bool,
    root_expanded: bool,
    studios_expanded: bool,
}

impl EventEmitter<SopPanelEvent> for SopPlaybookPanel {}

impl SopPlaybookPanel {
    pub fn new(
        engine: EngineBridge,
        workspace_root: Option<String>,
        cx: &mut Context<Self>,
    ) -> Self {
        let mut panel = Self {
            engine,
            workspace_root: workspace_root.clone(),
            playbooks: Vec::new(),
            selected_id: None,
            loading: false,
            generating: false,
            root_expanded: true,
            studios_expanded: true,
        };
        if workspace_root.is_some() {
            panel.refresh(cx);
        }
        panel
    }

    pub fn set_workspace(&mut self, root: Option<String>, cx: &mut Context<Self>) {
        if self.workspace_root == root {
            return;
        }
        self.workspace_root = root.clone();
        self.selected_id = None;
        if root.is_some() {
            self.refresh(cx);
        } else {
            self.playbooks.clear();
            cx.notify();
        }
    }

    pub fn refresh(&mut self, cx: &mut Context<Self>) {
        let Some(root) = self.workspace_root.clone() else {
            return;
        };
        self.loading = true;
        cx.notify();
        let eng = self.engine.clone();
        cx.spawn(async move |this, cx| {
            let res =
                dispatch_json(&eng, "POST", "/api/sop/playbooks", json!({ "workspace_dir": root }))
                    .await;
            _ = this.update(cx, |panel, cx| {
                panel.loading = false;
                if let Ok(val) = res {
                    if let Some(arr) = val.get("playbooks").and_then(|v| v.as_array()) {
                        panel.playbooks = arr
                            .iter()
                            .filter_map(|x| serde_json::from_value::<SopPlaybookDef>(x.clone()).ok())
                            .collect();
                    }
                }
                cx.notify();
            });
        })
        .detach();
    }

    pub fn generate_from_folder(&mut self, cx: &mut Context<Self>) {
        let Some(root) = self.workspace_root.clone() else {
            return;
        };
        self.generating = true;
        cx.notify();
        let eng = self.engine.clone();
        cx.spawn(async move |this, cx| {
            let _ =
                dispatch_json(&eng, "POST", "/api/sop/generate", json!({ "workspace_dir": root }))
                    .await;
            _ = this.update(cx, |panel, cx| {
                panel.generating = false;
                panel.refresh(cx);
            });
        })
        .detach();
    }
}

impl Render for SopPlaybookPanel {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let pb_count = self.playbooks.len();
        let has_ws = self.workspace_root.is_some();

        div()
            .id("sop-playbook-panel")
            .v_flex()
            .size_full()
            .min_h_0()
            .bg(cx.theme().sidebar)
            .child(
                div()
                    .h(px(34.))
                    .px_3()
                    .h_flex()
                    .items_center()
                    .justify_between()
                    .border_b_1()
                    .border_color(cx.theme().sidebar_border)
                    .child(
                        div()
                            .h_flex()
                            .items_center()
                            .gap_2()
                            .child(Icon::new(IconName::CircleCheck).size_3())
                            .child(
                                div()
                                    .text_xs()
                                    .font_semibold()
                                    .text_color(cx.theme().foreground)
                                    .child("Playbooks"),
                            ),
                    )
                    .child(
                        div()
                            .h_flex()
                            .items_center()
                            .gap_1()
                            .when(has_ws, |this| {
                                this.child(
                                    Button::new("sop-generate")
                                        .icon(IconName::Bot)
                                        .ghost()
                                        .xsmall()
                                        .tooltip("Auto-generate from Folder")
                                        .on_click(cx.listener(|panel, _, _, cx| {
                                            panel.generate_from_folder(cx);
                                        })),
                                )
                            })
                            .child(
                                Button::new("sop-new")
                                    .icon(IconName::Plus)
                                    .ghost()
                                    .xsmall()
                                    .tooltip("New Playbook")
                                    .on_click(cx.listener(|panel, _, _, cx| {
                                        panel.selected_id = Some("__new__".to_string());
                                        cx.emit(SopPanelEvent::OpenCenter {
                                            mode: SopCenterMode::NewPlaybook,
                                            playbook: None,
                                        });
                                        cx.notify();
                                    })),
                            )
                            .child(
                                Button::new("sop-refresh")
                                    .icon(IconName::RefreshCw)
                                    .ghost()
                                    .xsmall()
                                    .tooltip("Refresh Playbooks")
                                    .on_click(cx.listener(|panel, _, _, cx| {
                                        panel.refresh(cx);
                                    })),
                            )
                            .child(
                                Button::new("sop-close-panel")
                                    .icon(IconName::PanelLeftClose)
                                    .ghost()
                                    .xsmall()
                                    .tooltip("Hide Panel (Ctrl+B)")
                                    .on_click(cx.listener(|_, _, _, cx| {
                                        cx.emit(SopPanelEvent::RequestClosePanel);
                                    })),
                            ),
                    ),
            )
            .child(
                div()
                    .id("sop-root-toggle")
                    .h(px(26.))
                    .px_3()
                    .h_flex()
                    .items_center()
                    .justify_between()
                    .cursor_pointer()
                    .border_b_1()
                    .border_color(cx.theme().sidebar_border)
                    .hover(|s| s.bg(cx.theme().list_hover))
                    .on_click(cx.listener(|panel, _, _, cx| {
                        panel.root_expanded = !panel.root_expanded;
                        cx.notify();
                    }))
                    .child(
                        div()
                            .h_flex()
                            .items_center()
                            .gap_1()
                            .child(
                                Icon::new(if self.root_expanded {
                                    IconName::ChevronDown
                                } else {
                                    IconName::ChevronRight
                                })
                                .size_3(),
                            )
                            .child(
                                div()
                                    .text_xs()
                                    .font_semibold()
                                    .text_color(cx.theme().secondary_foreground)
                                    .child(if self.generating {
                                        "Generating..."
                                    } else if self.loading {
                                        "Loading..."
                                    } else {
                                        "Workspace SOPs"
                                    }),
                            ),
                    )
                    .child(
                        div()
                            .px_1()
                            .rounded_full()
                            .bg(cx.theme().secondary)
                            .text_size(px(11.))
                            .font_features(tabular_nums())
                            .child(pb_count.to_string()),
                    ),
            )
            .child(
                div()
                    .flex_1()
                    .min_h_0()
                    .overflow_hidden()
                    .when(self.root_expanded && pb_count > 0, |this| {
                        this.child(
                            uniform_list(
                                "sop-playbook-list",
                                pb_count,
                                cx.processor(|panel, range: std::ops::Range<usize>, _, cx| {
                                    range
                                        .filter_map(|ix| {
                                            let pb = panel.playbooks.get(ix)?.clone();
                                            let selected = panel.selected_id.as_deref()
                                                == Some(pb.id.as_str());
                                            let pb_click = pb.clone();
                                            let steps_label: SharedString =
                                                format!("{}s", pb.steps.len()).into();
                                            Some(
                                                div()
                                                    .id(("sop-item", ix))
                                                    .h(px(30.))
                                                    .px_2()
                                                    .h_flex()
                                                    .items_center()
                                                    .justify_between()
                                                    .gap_2()
                                                    .rounded_sm()
                                                    .cursor_pointer()
                                                    .when(selected, |d| d.bg(cx.theme().list_active))
                                                    .when(!selected, |d| {
                                                        d.hover(|s| s.bg(cx.theme().list_hover))
                                                    })
                                                    .on_click(cx.listener(move |p, _, _, cx| {
                                                        p.selected_id = Some(pb_click.id.clone());
                                                        cx.emit(SopPanelEvent::OpenCenter {
                                                            mode: SopCenterMode::Playbook,
                                                            playbook: Some(pb_click.clone()),
                                                        });
                                                        cx.notify();
                                                    }))
                                                    .child(
                                                        div()
                                                            .h_flex()
                                                            .items_center()
                                                            .gap_2()
                                                            .min_w_0()
                                                            .child(
                                                                Icon::new(IconName::BookOpen)
                                                                    .size_3(),
                                                            )
                                                            .child(
                                                                div()
                                                                    .text_xs()
                                                                    .text_color(
                                                                        cx.theme().foreground,
                                                                    )
                                                                    .truncate()
                                                                    .child(pb.title),
                                                            ),
                                                    )
                                                    .child(
                                                        div()
                                                            .text_size(px(11.))
                                                            .text_color(
                                                                cx.theme().muted_foreground,
                                                            )
                                                            .font_features(tabular_nums())
                                                            .child(steps_label),
                                                    ),
                                            )
                                        })
                                        .collect()
                                }),
                            )
                            .size_full()
                            .p_1(),
                        )
                    })
                    .when(self.root_expanded && pb_count == 0, |this| {
                        this.child(
                            div()
                                .p_4()
                                .text_xs()
                                .text_color(cx.theme().muted_foreground)
                                .child("No playbooks found. Click + or Bot to generate."),
                        )
                    }),
            )
            .child(
                div()
                    .v_flex()
                    .flex_shrink_0()
                    .border_t_1()
                    .border_color(cx.theme().sidebar_border)
                    .child(
                        div()
                            .id("sop-studios-hdr")
                            .h(px(28.))
                            .px_3()
                            .h_flex()
                            .items_center()
                            .gap_1()
                            .cursor_pointer()
                            .hover(|s| s.bg(cx.theme().list_hover))
                            .on_click(cx.listener(|panel, _, _, cx| {
                                panel.studios_expanded = !panel.studios_expanded;
                                cx.notify();
                            }))
                            .child(
                                Icon::new(if self.studios_expanded {
                                    IconName::ChevronDown
                                } else {
                                    IconName::ChevronRight
                                })
                                .size_3(),
                            )
                            .child(
                                div()
                                    .text_xs()
                                    .font_semibold()
                                    .text_color(cx.theme().foreground)
                                    .child("Studios"),
                            ),
                    )
                    .when(self.studios_expanded, |this| {
                        this.child(
                            div()
                                .v_flex()
                                .p_1()
                                .gap_1()
                                .child(
                                    Button::new("sop-open-reconcile")
                                        .icon(IconName::ChartPie)
                                        .label("3-Way Reconciliation")
                                        .ghost()
                                        .xsmall()
                                        .on_click(cx.listener(|panel, _, _, cx| {
                                            panel.selected_id = Some("__reconcile__".to_string());
                                            cx.emit(SopPanelEvent::OpenCenter {
                                                mode: SopCenterMode::Reconcile,
                                                playbook: None,
                                            });
                                            cx.notify();
                                        })),
                                )
                                .child(
                                    Button::new("sop-open-executive")
                                        .icon(IconName::LayoutDashboard)
                                        .label("Executive Brief KPI")
                                        .ghost()
                                        .xsmall()
                                        .on_click(cx.listener(|panel, _, _, cx| {
                                            panel.selected_id = Some("__executive__".to_string());
                                            cx.emit(SopPanelEvent::OpenCenter {
                                                mode: SopCenterMode::Executive,
                                                playbook: None,
                                            });
                                            cx.notify();
                                        })),
                                ),
                        )
                    }),
            )
    }
}

pub struct FolderIngestionBanner {
    engine: EngineBridge,
    workspace_root: Option<String>,
    pending_docs: Vec<DetectedDocumentItem>,
    processing: bool,
}

impl EventEmitter<FolderIngestionEvent> for FolderIngestionBanner {}

impl FolderIngestionBanner {
    pub fn new(
        engine: EngineBridge,
        workspace_root: Option<String>,
        cx: &mut Context<Self>,
    ) -> Self {
        let mut banner = Self {
            engine,
            workspace_root: workspace_root.clone(),
            pending_docs: Vec::new(),
            processing: false,
        };
        if workspace_root.is_some() {
            banner.scan_now(cx);
        }
        banner
    }

    pub fn set_workspace(&mut self, root: Option<String>, cx: &mut Context<Self>) {
        if self.workspace_root == root {
            return;
        }
        self.workspace_root = root.clone();
        self.pending_docs.clear();
        if root.is_some() {
            self.scan_now(cx);
        } else {
            cx.notify();
        }
    }

    pub fn scan_now(&mut self, cx: &mut Context<Self>) {
        let Some(root) = self.workspace_root.clone() else {
            return;
        };
        if root.trim().is_empty() {
            return;
        }
        let eng = self.engine.clone();
        cx.spawn(async move |this, cx| {
            let res = dispatch_json(
                &eng,
                "POST",
                "/api/desktop/folder-watch",
                json!({ "workspace_dir": root, "detect_all": false }),
            )
            .await;
            _ = this.update(cx, |banner, cx| {
                if let Ok(val) = res {
                    if let Some(arr) = val.get("pendingDocuments").and_then(|v| v.as_array()) {
                        let parsed: Vec<DetectedDocumentItem> = arr
                            .iter()
                            .filter_map(|x| serde_json::from_value(x.clone()).ok())
                            .collect();
                        if banner.pending_docs != parsed {
                            banner.pending_docs = parsed;
                            cx.notify();
                        }
                    }
                }
            });
        })
        .detach();
    }

    pub fn dismiss(&mut self, cx: &mut Context<Self>) {
        let Some(root) = self.workspace_root.clone() else {
            return;
        };
        self.pending_docs.clear();
        cx.notify();
        let eng = self.engine.clone();
        cx.spawn(async move |_, _| {
            let _ = dispatch_json(
                &eng,
                "POST",
                "/api/desktop/folder-watch/acknowledge",
                json!({ "workspace_dir": root }),
            )
            .await;
        })
        .detach();
    }

    pub fn process_now(&mut self, cx: &mut Context<Self>) {
        let Some(root) = self.workspace_root.clone() else {
            return;
        };
        if self.pending_docs.is_empty() || self.processing {
            return;
        }
        self.processing = true;
        cx.notify();
        let primary_playbook = self
            .pending_docs
            .first()
            .map(|d| d.suggested_playbook_id.clone())
            .filter(|s| !s.is_empty())
            .unwrap_or_else(|| "supplier_invoice_verification".to_string());
        let names = self
            .pending_docs
            .iter()
            .map(|d| d.filename.as_str())
            .collect::<Vec<_>>()
            .join(", ");
        let eng = self.engine.clone();
        cx.spawn(async move |this, cx| {
            let res = dispatch_json(
                &eng,
                "POST",
                "/api/sop/execute",
                json!({
                    "playbook_id": primary_playbook,
                    "workspace_dir": root,
                    "session_id": "auto_ingestion_monitor",
                    "params": {
                        "cashier_name": "OPERATOR",
                        "notes": format!("Auto-ingested {}", names)
                    }
                }),
            )
            .await;
            _ = this.update(cx, |banner, cx| {
                banner.processing = false;
                if let Ok(val) = res {
                    banner.dismiss(cx);
                    cx.emit(FolderIngestionEvent::RefreshExplorer);
                    if let Some(last_deliv) = val
                        .get("deliverables")
                        .and_then(|v| v.as_array())
                        .and_then(|a| a.last())
                        .and_then(|v| v.as_str())
                    {
                        cx.emit(FolderIngestionEvent::OpenFile(last_deliv.to_string()));
                    }
                }
                cx.notify();
            });
        })
        .detach();
    }
}

impl Render for FolderIngestionBanner {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        if self.pending_docs.is_empty() {
            return div().into_any_element();
        }
        let count_text: SharedString =
            format!("{} new document(s) detected", self.pending_docs.len()).into();

        div()
            .id("folder-ingestion-banner")
            .h(px(34.))
            .px_3()
            .h_flex()
            .items_center()
            .justify_between()
            .gap_2()
            .bg(cx.theme().tab_bar)
            .border_b_1()
            .border_color(cx.theme().border)
            .child(
                div()
                    .h_flex()
                    .items_center()
                    .gap_2()
                    .min_w_0()
                    .child(Icon::new(IconName::Inbox).size_4())
                    .child(
                        div()
                            .text_xs()
                            .font_semibold()
                            .text_color(cx.theme().foreground)
                            .child(count_text),
                    )
                    .child(
                        div()
                            .h_flex()
                            .items_center()
                            .gap_1()
                            .children(self.pending_docs.iter().take(3).map(|d| {
                                div()
                                    .px_2()
                                    .py(px(1.))
                                    .rounded_md()
                                    .bg(cx.theme().secondary)
                                    .text_size(px(11.))
                                    .text_color(cx.theme().secondary_foreground)
                                    .child(d.filename.clone())
                            })),
                    ),
            )
            .child(
                div()
                    .h_flex()
                    .items_center()
                    .gap_1()
                    .child(
                        Button::new("ingest-process")
                            .label(if self.processing {
                                "Processing..."
                            } else {
                                "Ingest via SOP"
                            })
                            .primary()
                            .xsmall()
                            .on_click(cx.listener(|b, _, _, cx| {
                                b.process_now(cx);
                            })),
                    )
                    .child(
                        Button::new("ingest-dismiss")
                            .icon(IconName::Close)
                            .ghost()
                            .xsmall()
                            .tooltip("Dismiss")
                            .on_click(cx.listener(|b, _, _, cx| {
                                b.dismiss(cx);
                            })),
                    ),
            )
            .into_any_element()
    }
}

pub struct SopCenterView {
    engine: EngineBridge,
    workspace_root: Option<String>,
    mode: SopCenterMode,
    playbook: Option<SopPlaybookDef>,
    is_editing: bool,
    title_input: Entity<InputState>,
    desc_input: Entity<InputState>,
    steps: Vec<SopStepDef>,
    audit_mode: ReconcileAuditMode,
    auditing: bool,
    audit_result: Option<ReconcileAuditSummary>,
    period_input: Entity<InputState>,
    synthesizing: bool,
    exec_result: Option<ExecutiveKpiSummary>,
    executing: bool,
    status_message: Option<SharedString>,
}

impl EventEmitter<SopCenterEvent> for SopCenterView {}

impl SopCenterView {
    pub fn new(
        engine: EngineBridge,
        workspace_root: Option<String>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let title_input = cx.new(|cx| InputState::new(window, cx).placeholder("Playbook title..."));
        let desc_input =
            cx.new(|cx| InputState::new(window, cx).placeholder("Playbook description..."));
        let period_input = cx.new(|cx| {
            InputState::new(window, cx)
                .placeholder("Period (e.g. October 2026)")
                .default_value("October 2026")
        });

        Self {
            engine,
            workspace_root,
            mode: SopCenterMode::Playbook,
            playbook: None,
            is_editing: false,
            title_input,
            desc_input,
            steps: default_playbook_steps(),
            audit_mode: ReconcileAuditMode::CashAndBank,
            auditing: false,
            audit_result: None,
            period_input,
            synthesizing: false,
            exec_result: None,
            executing: false,
            status_message: None,
        }
    }

    pub fn set_workspace(&mut self, root: Option<String>) {
        self.workspace_root = root;
    }

    pub fn open(
        &mut self,
        mode: SopCenterMode,
        playbook: Option<SopPlaybookDef>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.mode = mode;
        self.status_message = None;
        match mode {
            SopCenterMode::NewPlaybook => {
                self.playbook = None;
                self.is_editing = true;
                self.steps = default_playbook_steps();
                self.title_input.update(cx, |i, cx| i.set_value("", window, cx));
                self.desc_input.update(cx, |i, cx| i.set_value("", window, cx));
            }
            SopCenterMode::Playbook => {
                self.is_editing = false;
                if let Some(ref pb) = playbook {
                    self.steps = pb.steps.clone();
                    self.title_input
                        .update(cx, |i, cx| i.set_value(pb.title.clone(), window, cx));
                    self.desc_input
                        .update(cx, |i, cx| i.set_value(pb.description.clone(), window, cx));
                }
                self.playbook = playbook;
            }
            SopCenterMode::Reconcile | SopCenterMode::Executive => {}
        }
        cx.notify();
    }

    fn save_playbook(&mut self, cx: &mut Context<Self>) {
        let Some(root) = self.workspace_root.clone() else {
            return;
        };
        let title = self.title_input.read(cx).value().trim().to_string();
        if title.is_empty() {
            return;
        }
        let desc = self.desc_input.read(cx).value().to_string();
        let pb_id = self.playbook.as_ref().map(|p| p.id.clone());
        let steps_val = serde_json::to_value(&self.steps).unwrap_or_else(|_| json!([]));
        let eng = self.engine.clone();
        cx.spawn(async move |this, cx| {
            let res = dispatch_json(
                &eng,
                "POST",
                "/api/sop/save",
                json!({
                    "workspace_dir": root,
                    "id": pb_id,
                    "title": title,
                    "category": "Operations",
                    "description": desc,
                    "steps": steps_val
                }),
            )
            .await;
            _ = this.update(cx, |view, cx| {
                if let Ok(val) = res {
                    view.is_editing = false;
                    if let Some(pb) = val
                        .get("playbook")
                        .and_then(|x| serde_json::from_value::<SopPlaybookDef>(x.clone()).ok())
                    {
                        view.playbook = Some(pb);
                    }
                    view.status_message = Some("Playbook saved.".into());
                    cx.emit(SopCenterEvent::PlaybooksChanged);
                }
                cx.notify();
            });
        })
        .detach();
    }

    fn execute_playbook(&mut self, cx: &mut Context<Self>) {
        let Some(root) = self.workspace_root.clone() else {
            return;
        };
        let Some(pb_id) = self.playbook.as_ref().map(|p| p.id.clone()) else {
            return;
        };
        self.executing = true;
        cx.notify();
        let eng = self.engine.clone();
        cx.spawn(async move |this, cx| {
            let res = dispatch_json(
                &eng,
                "POST",
                "/api/sop/execute",
                json!({
                    "workspace_dir": root,
                    "playbook_id": pb_id,
                    "session_id": "gpui_sop_studio"
                }),
            )
            .await;
            _ = this.update(cx, |view, cx| {
                view.executing = false;
                if let Ok(val) = res {
                    view.status_message = Some("Playbook executed cleanly.".into());
                    if let Some(last_deliv) = val
                        .get("deliverables")
                        .and_then(|v| v.as_array())
                        .and_then(|a| a.last())
                        .and_then(|v| v.as_str())
                    {
                        cx.emit(SopCenterEvent::OpenFile(last_deliv.to_string()));
                    }
                }
                cx.notify();
            });
        })
        .detach();
    }

    fn run_reconcile(&mut self, cx: &mut Context<Self>) {
        let Some(root) = self.workspace_root.clone() else {
            return;
        };
        self.auditing = true;
        cx.notify();
        let eng = self.engine.clone();
        let mode = self.audit_mode.as_str().to_string();
        cx.spawn(async move |this, cx| {
            let res = dispatch_json(
                &eng,
                "POST",
                "/api/reconcile/audit",
                json!({ "workspace_dir": root, "mode": mode, "session_id": "gpui_audit" }),
            )
            .await;
            _ = this.update(cx, |view, cx| {
                view.auditing = false;
                if let Ok(val) = res {
                    if let Ok(summary) = serde_json::from_value::<ReconcileAuditSummary>(val) {
                        view.audit_result = Some(summary);
                    }
                }
                cx.notify();
            });
        })
        .detach();
    }

    fn delete_playbook(&mut self, cx: &mut Context<Self>) {
        let Some(root) = self.workspace_root.clone() else {
            self.status_message = Some("Select a workspace folder first.".into());
            cx.notify();
            return;
        };
        let Some(pb_id) = self.playbook.as_ref().map(|p| p.id.clone()) else {
            return;
        };
        let eng = self.engine.clone();
        cx.spawn(async move |this, cx| {
            let res = dispatch_json(
                &eng,
                "POST",
                "/api/sop/delete",
                json!({ "workspace_dir": root, "playbook_id": pb_id }),
            )
            .await;
            _ = this.update(cx, |view, cx| {
                match res {
                    Ok(_) => {
                        view.playbook = None;
                        view.status_message = Some("Playbook deleted.".into());
                        cx.emit(SopCenterEvent::PlaybooksChanged);
                        cx.emit(SopCenterEvent::CloseCenter);
                    }
                    Err(e) => {
                        view.status_message = Some(format!("Delete failed: {}", e).into());
                    }
                }
                cx.notify();
            });
        })
        .detach();
    }

    fn run_governance_check(&mut self, cx: &mut Context<Self>) {
        let Some(root) = self.workspace_root.clone() else {
            self.status_message = Some("Select a workspace folder first.".into());
            cx.notify();
            return;
        };
        let eng = self.engine.clone();
        cx.spawn(async move |this, cx| {
            let res = dispatch_json(
                &eng,
                "POST",
                "/api/governance/manage",
                json!({
                    "workspace_dir": root,
                    "action": "status",
                    "session_id": "gpui_governance"
                }),
            )
            .await;
            _ = this.update(cx, |view, cx| {
                view.status_message = Some(match res {
                    Ok(v) => v
                        .get("message")
                        .or_else(|| v.get("summary"))
                        .and_then(|s| s.as_str())
                        .unwrap_or("Governance status checked.")
                        .to_string()
                        .into(),
                    Err(e) => format!("Governance error: {}", e).into(),
                });
                cx.notify();
            });
        })
        .detach();
    }

    fn send_telegram_summary(&mut self, cx: &mut Context<Self>) {
        let Some(root) = self.workspace_root.clone() else {
            self.status_message = Some("Select a workspace folder first.".into());
            cx.notify();
            return;
        };
        let title = self
            .playbook
            .as_ref()
            .map(|p| p.title.clone())
            .unwrap_or_else(|| "SOP Studio Update".to_string());
        let eng = self.engine.clone();
        cx.spawn(async move |this, cx| {
            let res = dispatch_json(
                &eng,
                "POST",
                "/api/telegram/dispatch",
                json!({
                    "workspace_dir": root,
                    "kind": "alert",
                    "title": title,
                    "message": format!("Report dispatched from Arunika Studio: {}", title),
                    "session_id": "gpui_telegram"
                }),
            )
            .await;
            _ = this.update(cx, |view, cx| {
                view.status_message = Some(match res {
                    Ok(v) => v
                        .get("message")
                        .and_then(|s| s.as_str())
                        .unwrap_or("Telegram dispatch completed.")
                        .to_string()
                        .into(),
                    Err(e) => format!("Telegram error: {}", e).into(),
                });
                cx.notify();
            });
        })
        .detach();
    }

    fn run_executive(&mut self, cx: &mut Context<Self>) {
        let Some(root) = self.workspace_root.clone() else {
            return;
        };
        self.synthesizing = true;
        cx.notify();
        let eng = self.engine.clone();
        let period = self.period_input.read(cx).value().trim().to_string();
        cx.spawn(async move |this, cx| {
            let res = dispatch_json(
                &eng,
                "POST",
                "/api/executive/synthesize",
                json!({ "workspace_dir": root, "period": period, "session_id": "gpui_exec" }),
            )
            .await;
            _ = this.update(cx, |view, cx| {
                view.synthesizing = false;
                if let Ok(val) = res {
                    if let Ok(summary) = serde_json::from_value::<ExecutiveKpiSummary>(val) {
                        view.exec_result = Some(summary);
                    }
                }
                cx.notify();
            });
        })
        .detach();
    }
}

impl Render for SopCenterView {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        div()
            .id("sop-center-view")
            .v_flex()
            .size_full()
            .min_w_0()
            .bg(cx.theme().background)
            .p_4()
            .gap_3()
            .child(
                div()
                    .h_flex()
                    .items_center()
                    .justify_between()
                    .pb_2()
                    .border_b_1()
                    .border_color(cx.theme().border)
                    .child(
                        div()
                            .text_base()
                            .font_semibold()
                            .text_color(cx.theme().foreground)
                            .child(match self.mode {
                                SopCenterMode::Playbook => self
                                    .playbook
                                    .as_ref()
                                    .map(|p| p.title.clone())
                                    .unwrap_or_else(|| "Playbook Studio".to_string()),
                                SopCenterMode::NewPlaybook => "New Playbook".to_string(),
                                SopCenterMode::Reconcile => "3-Way Reconciliation Audit".to_string(),
                                SopCenterMode::Executive => "Executive Brief Synthesis".to_string(),
                            }),
                    )
                    .child(
                        div()
                            .h_flex()
                            .items_center()
                            .gap_1()
                            .child(
                                Button::new("sop-center-governance")
                                    .label("Governance")
                                    .ghost()
                                    .xsmall()
                                    .on_click(cx.listener(|v, _, _, cx| {
                                        v.run_governance_check(cx);
                                    })),
                            )
                            .child(
                                Button::new("sop-center-telegram")
                                    .label("Send Telegram")
                                    .ghost()
                                    .xsmall()
                                    .on_click(cx.listener(|v, _, _, cx| {
                                        v.send_telegram_summary(cx);
                                    })),
                            )
                            .when(
                                self.mode == SopCenterMode::Playbook && self.playbook.is_some(),
                                |bar| {
                                    bar.child(
                                        Button::new("sop-center-delete")
                                            .label("Delete")
                                            .danger()
                                            .xsmall()
                                            .on_click(cx.listener(|v, _, _, cx| {
                                                v.delete_playbook(cx);
                                            })),
                                    )
                                },
                            )
                            .child(
                                Button::new("sop-center-close")
                                    .label("Close Studio")
                                    .ghost()
                                    .xsmall()
                                    .on_click(cx.listener(|_, _, _, cx| {
                                        cx.emit(SopCenterEvent::CloseCenter);
                                    })),
                            ),
                    ),
            )
            .when_some(self.status_message.clone(), |this, msg| {
                this.child(
                    div()
                        .px_3()
                        .py_1()
                        .rounded_md()
                        .bg(cx.theme().secondary)
                        .text_xs()
                        .text_color(cx.theme().secondary_foreground)
                        .child(msg),
                )
            })
            .when(self.mode == SopCenterMode::Reconcile, |this| {
                this.child(
                    div()
                        .h_flex()
                        .items_center()
                        .gap_2()
                        .child(
                            Button::new("rec-mode-cash")
                                .label(ReconcileAuditMode::CashAndBank.label())
                                .small()
                                .with_variant(if self.audit_mode == ReconcileAuditMode::CashAndBank {
                                    gpui_kit::component::button::ButtonVariant::Secondary
                                } else {
                                    gpui_kit::component::button::ButtonVariant::Ghost
                                })
                                .on_click(cx.listener(|v, _, _, cx| {
                                    v.audit_mode = ReconcileAuditMode::CashAndBank;
                                    cx.notify();
                                })),
                        )
                        .child(
                            Button::new("rec-mode-proc")
                                .label(ReconcileAuditMode::ProcurementThreeWay.label())
                                .small()
                                .with_variant(
                                    if self.audit_mode == ReconcileAuditMode::ProcurementThreeWay {
                                        gpui_kit::component::button::ButtonVariant::Secondary
                                    } else {
                                        gpui_kit::component::button::ButtonVariant::Ghost
                                    },
                                )
                                .on_click(cx.listener(|v, _, _, cx| {
                                    v.audit_mode = ReconcileAuditMode::ProcurementThreeWay;
                                    cx.notify();
                                })),
                        )
                        .child(
                            Button::new("rec-run")
                                .label(if self.auditing { "Auditing..." } else { "Run Audit" })
                                .primary()
                                .small()
                                .on_click(cx.listener(|v, _, _, cx| v.run_reconcile(cx))),
                        ),
                )
                .when_some(self.audit_result.clone(), |d, res| {
                    d.child(
                        div()
                            .h_flex()
                            .gap_3()
                            .p_3()
                            .rounded_md()
                            .border_1()
                            .border_color(cx.theme().border)
                            .font_features(tabular_nums())
                            .child(div().text_xs().child(format!("Status: {}", res.audit_status)))
                            .child(div().text_xs().child(format!("Matched: {}", res.matched_count)))
                            .child(
                                div()
                                    .text_xs()
                                    .child(format!("Mismatch: {}", res.mismatch_count)),
                            )
                            .child(
                                div()
                                    .text_xs()
                                    .child(format!("Anomalies: {}", res.anomalies_count)),
                            ),
                    )
                })
            })
            .when(self.mode == SopCenterMode::Executive, |this| {
                this.child(
                    div()
                        .h_flex()
                        .items_center()
                        .gap_2()
                        .max_w(px(520.))
                        .child(
                            div()
                                .flex_1()
                                .min_w_0()
                                .child(Input::new(&self.period_input).small()),
                        )
                        .child(
                            Button::new("exec-run")
                                .label(if self.synthesizing {
                                    "Synthesizing..."
                                } else {
                                    "Synthesize KPIs"
                                })
                                .primary()
                                .small()
                                .on_click(cx.listener(|v, _, _, cx| v.run_executive(cx))),
                        ),
                )
                .when_some(self.exec_result.clone(), |d, res| {
                    d.child(
                        div()
                            .h_flex()
                            .gap_4()
                            .p_3()
                            .rounded_md()
                            .border_1()
                            .border_color(cx.theme().border)
                            .font_features(tabular_nums())
                            .child(
                                div()
                                    .text_xs()
                                    .child(format!("Revenue: {}", format_idr(res.gross_revenue))),
                            )
                            .child(div().text_xs().child(format!(
                                "Expenses: {}",
                                format_idr(res.operating_expenses)
                            )))
                            .child(div().text_xs().child(format!(
                                "Net: {}",
                                format_idr(res.net_operating_income)
                            )))
                            .child(
                                div()
                                    .text_xs()
                                    .child(format!("Margin: {:.1}%", res.operating_margin_pct)),
                            ),
                    )
                })
            })
            .when(
                matches!(self.mode, SopCenterMode::Playbook | SopCenterMode::NewPlaybook),
                |this| {
                    let is_edit = self.is_editing;
                    this.child(
                        div()
                            .v_flex()
                            .gap_2()
                            .max_w(px(672.))
                            .when(is_edit, |d| {
                                d.child(Input::new(&self.title_input).small())
                                    .child(Input::new(&self.desc_input).small())
                            })
                            .child(
                                div()
                                    .h_flex()
                                    .gap_2()
                                    .when(!is_edit, |b| {
                                        b.child(
                                            Button::new("pb-run")
                                                .label(if self.executing {
                                                    "Running..."
                                                } else {
                                                    "Run Playbook"
                                                })
                                                .primary()
                                                .small()
                                                .on_click(cx.listener(|v, _, _, cx| {
                                                    v.execute_playbook(cx)
                                                })),
                                        )
                                        .child(
                                            Button::new("pb-edit")
                                                .label("Edit")
                                                .secondary()
                                                .small()
                                                .on_click(cx.listener(|v, _, _, cx| {
                                                    v.is_editing = true;
                                                    cx.notify();
                                                })),
                                        )
                                    })
                                    .when(is_edit, |b| {
                                        b.child(
                                            Button::new("pb-save")
                                                .label("Save Playbook")
                                                .primary()
                                                .small()
                                                .on_click(cx.listener(|v, _, _, cx| {
                                                    v.save_playbook(cx)
                                                })),
                                        )
                                        .child(
                                            Button::new("pb-add-step")
                                                .label("Add Step")
                                                .secondary()
                                                .small()
                                                .on_click(cx.listener(|v, _, _, cx| {
                                                    v.steps.push(SopStepDef {
                                                        step_index: v.steps.len(),
                                                        title: format!("Step {}", v.steps.len() + 1),
                                                        description: String::new(),
                                                        target_file: "output.md".to_string(),
                                                        app: "wordcraft".to_string(),
                                                    });
                                                    cx.notify();
                                                })),
                                        )
                                    }),
                            )
                            .child(div().v_flex().gap_1().children(
                                self.steps.iter().enumerate().map(|(ix, step)| {
                                    div()
                                        .p_2()
                                        .rounded_md()
                                        .border_1()
                                        .border_color(cx.theme().border)
                                        .h_flex()
                                        .justify_between()
                                        .child(
                                            div()
                                                .text_xs()
                                                .text_color(cx.theme().foreground)
                                                .child(format!("{}. {}", ix + 1, step.title)),
                                        )
                                        .child(
                                            div()
                                                .text_size(px(11.))
                                                .text_color(cx.theme().muted_foreground)
                                                .child(step.target_file.clone()),
                                        )
                                }),
                            )),
                    )
                },
            )
    }
}

#[cfg(test)]
mod tests {
    use super::model::*;

    #[test]
    fn format_idr_groups_thousands_cleanly() {
        assert_eq!(format_idr(1_500_000.0), "Rp 1.500.000");
        assert_eq!(format_idr(-2500.0), "-Rp 2.500");
    }

    #[test]
    fn reconcile_and_playbook_defaults_deserialize_cleanly() {
        let pb: SopPlaybookDef = serde_json::from_value(serde_json::json!({
            "id": "pb_1",
            "title": "Invoice Check",
            "steps": default_playbook_steps()
        }))
        .expect("deserialize playbook");
        assert_eq!(pb.steps.len(), 2);
        assert_eq!(ReconcileAuditMode::CashAndBank.as_str(), "cash_and_bank");
    }
}
