pub mod model;

use crate::engine_bridge::EngineBridge;
use crate::pages::knowledge::model::encode_dir_query;
use crate::theme::tabular_nums;
use gpui_kit::component::button::{Button, ButtonRounded, ButtonVariants as _};
use gpui_kit::component::input::{Input, InputEvent, InputState, Textarea, TextareaState};
use gpui_kit::component::scroll::ScrollableElement as _;
use gpui_kit::assets::IconName as AssetIcon;
use gpui_kit::component::{ActiveTheme as _, Icon, IconName, Sizable as _, StyledExt as _};
use gpui_kit::{
    AppContext as _, Context, Entity, InteractiveElement as _, IntoElement, ParentElement as _,
    Render, SharedString, StatefulInteractiveElement as _, Styled as _, Subscription, Window, div,
    prelude::FluentBuilder as _, px,
};
use model::{TaskItem, TaskSubtask, active_columns, filter_tasks, parse_tasks_response};
use serde_json::{Value, json};

#[derive(Debug, Clone)]
pub enum TasksPageEvent {
    CloseRequested,
    OpenFile { path: String, name: String },
}

impl gpui_kit::EventEmitter<TasksPageEvent> for TasksBoardPage {}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
enum AgendaFilter {
    #[default]
    All,
    Active,
    Completed,
}

pub struct TasksBoardPage {
    engine: EngineBridge,
    workspace_path: SharedString,
    tasks: Vec<TaskItem>,
    show_history: bool,
    agenda_filter: AgendaFilter,
    search_input: Entity<InputState>,
    search_query: String,

    show_form: bool,
    editing_id: Option<String>,
    form_column: String,
    form_title: Entity<InputState>,
    form_desc: Entity<TextareaState>,
    form_date: Entity<InputState>,
    form_time: Entity<InputState>,
    form_file: Entity<InputState>,

    banner: Option<(bool, SharedString)>,
    _subscriptions: Vec<Subscription>,
}

impl TasksBoardPage {
    pub fn new(
        engine: EngineBridge,
        initial_workspace: Option<String>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let workspace_path: SharedString = initial_workspace.unwrap_or_default().into();
        let search_input =
            cx.new(|cx| InputState::new(window, cx).placeholder("Search agenda..."));
        let search_sub = cx.subscribe(&search_input, |this, state, event, cx| {
            if let InputEvent::Change = event {
                this.search_query = state.read(cx).value().to_string();
                cx.notify();
            }
        });
        let form_title = cx.new(|cx| InputState::new(window, cx).placeholder("Task title"));
        let form_desc = cx.new(|cx| {
            let mut st = TextareaState::new(window, cx).placeholder("Notes or action checklist...");
            st.set_auto_grow(2, 6, cx);
            st
        });
        let form_date =
            cx.new(|cx| InputState::new(window, cx).placeholder("YYYY-MM-DD (optional)"));
        let form_time = cx.new(|cx| InputState::new(window, cx).placeholder("HH:MM (optional)"));
        let form_file =
            cx.new(|cx| InputState::new(window, cx).placeholder("Attached file path (optional)"));

        let page = Self {
            engine,
            workspace_path,
            tasks: Vec::new(),
            show_history: false,
            agenda_filter: AgendaFilter::All,
            search_input,
            search_query: String::new(),
            show_form: false,
            editing_id: None,
            form_column: "today".to_string(),
            form_title,
            form_desc,
            form_date,
            form_time,
            form_file,
            banner: None,
            _subscriptions: vec![search_sub],
        };
        page
    }

    pub fn set_workspace_path(&mut self, path: SharedString, cx: &mut Context<Self>) {
        if self.workspace_path != path {
            self.workspace_path = path;
            self.refresh(cx);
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

    pub fn refresh(&self, cx: &mut Context<Self>) {
        let engine = self.engine.clone();
        let qs = self.dir_qs();
        cx.spawn(async move |this, cx| {
            let res = engine
                .dispatch_json("GET", &format!("/api/tasks{}", qs), Value::Null)
                .await;
            let _ = this.update(cx, |page, cx| {
                if let Ok(v) = res {
                    page.tasks = parse_tasks_response(&v);
                }
                cx.notify();
            });
        })
        .detach();
    }

    fn persist_tasks(&mut self, next: Vec<TaskItem>, cx: &mut Context<Self>) {
        self.tasks = next.clone();
        cx.notify();
        let ws = self.workspace_path.to_string();
        let engine = self.engine.clone();
        let payload = json!({
            "directory": ws,
            "tasks": next,
        });
        cx.spawn(async move |this, cx| {
            let res = engine.dispatch_json("POST", "/api/tasks", payload).await;
            let _ = this.update(cx, |page, cx| {
                if let Err(e) = res {
                    page.banner = Some((false, e.into()));
                    cx.notify();
                }
            });
        })
        .detach();
    }

    fn open_new_form(&mut self, column: &str, window: &mut Window, cx: &mut Context<Self>) {
        self.editing_id = None;
        self.form_column = column.to_string();
        self.form_title
            .update(cx, |st, cx| st.set_value(String::new(), window, cx));
        self.form_desc
            .update(cx, |st, cx| st.set_value(String::new(), window, cx));
        self.form_date
            .update(cx, |st, cx| st.set_value(String::new(), window, cx));
        self.form_time
            .update(cx, |st, cx| st.set_value(String::new(), window, cx));
        self.form_file
            .update(cx, |st, cx| st.set_value(String::new(), window, cx));
        self.show_form = true;
        cx.notify();
    }

    fn open_edit_form(&mut self, task: &TaskItem, window: &mut Window, cx: &mut Context<Self>) {
        self.editing_id = Some(task.id.clone());
        self.form_column = task.column_id.clone();
        self.form_title
            .update(cx, |st, cx| st.set_value(task.title.clone(), window, cx));
        self.form_desc
            .update(cx, |st, cx| st.set_value(task.description.clone(), window, cx));
        self.form_date
            .update(cx, |st, cx| st.set_value(task.target_date.clone(), window, cx));
        self.form_time
            .update(cx, |st, cx| st.set_value(task.reminder_time.clone(), window, cx));
        self.form_file
            .update(cx, |st, cx| st.set_value(task.attached_file.clone(), window, cx));
        self.show_form = true;
        cx.notify();
    }

    fn save_form(&mut self, cx: &mut Context<Self>) {
        let title = self.form_title.read(cx).value().trim().to_string();
        if title.is_empty() {
            self.banner = Some((false, "Task title is required.".into()));
            cx.notify();
            return;
        }
        let desc = self.form_desc.read(cx).value().to_string();
        let target_date = self.form_date.read(cx).value().trim().to_string();
        let reminder_time = self.form_time.read(cx).value().trim().to_string();
        let attached_file = self.form_file.read(cx).value().trim().to_string();
        let now = crate::engine_api::paths::now_iso();
        let mut next = self.tasks.clone();
        if let Some(eid) = &self.editing_id {
            if let Some(item) = next.iter_mut().find(|t| t.id == *eid) {
                item.title = title;
                item.description = desc;
                item.column_id = self.form_column.clone();
                item.target_date = target_date;
                item.reminder_time = reminder_time;
                item.attached_file = attached_file;
                item.updated_at = now;
            }
        } else {
            let new_id = format!("task_{}_{}", crate::engine_api::paths::now_ms(), next.len() + 1);
            next.insert(
                0,
                TaskItem {
                    id: new_id,
                    title,
                    description: desc,
                    column_id: self.form_column.clone(),
                    target_date,
                    reminder_time,
                    attached_file,
                    subtasks: Vec::new(),
                    created_at: now.clone(),
                    updated_at: now,
                },
            );
        }
        self.show_form = false;
        self.editing_id = None;
        self.banner = Some((true, "Task board saved.".into()));
        self.persist_tasks(next, cx);
    }

    fn move_task(&mut self, id: &str, column_id: &str, cx: &mut Context<Self>) {
        let mut next = self.tasks.clone();
        if let Some(t) = next.iter_mut().find(|x| x.id == id) {
            t.column_id = column_id.to_string();
            t.updated_at = crate::engine_api::paths::now_iso();
        }
        self.persist_tasks(next, cx);
    }

    fn delete_task(&mut self, id: &str, cx: &mut Context<Self>) {
        let next: Vec<TaskItem> = self
            .tasks
            .iter()
            .filter(|t| t.id != id)
            .cloned()
            .collect();
        self.persist_tasks(next, cx);
    }

    fn toggle_subtask(&mut self, task_id: &str, sub_id: &str, cx: &mut Context<Self>) {
        let mut next = self.tasks.clone();
        if let Some(t) = next.iter_mut().find(|x| x.id == task_id) {
            if let Some(st) = t.subtasks.iter_mut().find(|s| s.id == sub_id) {
                st.completed = !st.completed;
            }
        }
        self.persist_tasks(next, cx);
    }

    fn add_quick_subtask(&mut self, task_id: &str, title: &str, cx: &mut Context<Self>) {
        let mut next = self.tasks.clone();
        if let Some(t) = next.iter_mut().find(|x| x.id == task_id) {
            let sid = format!("sub_{}", t.subtasks.len() + 1);
            t.subtasks.push(TaskSubtask {
                id: sid,
                title: title.to_string(),
                completed: false,
            });
        }
        self.persist_tasks(next, cx);
    }

    fn render_task_card(&self, task: &TaskItem, cx: &mut Context<Self>) -> impl IntoElement {
        let t_edit = task.clone();
        let tid_done = task.id.clone();
        let tid_prog = task.id.clone();
        let tid_del = task.id.clone();
        let tid_sub = task.id.clone();
        let target_done = if task.column_id == "done" {
            "today"
        } else {
            "done"
        };
        let attached = task.attached_file.clone();

        let mut card = div()
            .v_flex()
            .flex_shrink_0()
            .gap_2()
            .p_3()
            .rounded_lg()
            .bg(cx.theme().secondary)
            .border_1()
            .border_color(cx.theme().border)
            .child(
                div()
                    .h_flex()
                    .items_start()
                    .justify_between()
                    .gap_2()
                    .child(
                        div()
                            .text_xs()
                            .font_semibold()
                            .text_color(cx.theme().foreground)
                            .flex_1()
                            .min_w_0()
                            .child(task.title.clone()),
                    )
                    .child(
                        div()
                            .h_flex()
                            .gap_1()
                            .child(
                                Button::new(SharedString::from(format!("task-edit-{}", task.id)))
                                    .label("Edit")
                                    .ghost()
                                    .xsmall()
                                    .rounded(ButtonRounded::Size(px(999.)))
                                    .px_2p5()
                                    .on_click(cx.listener(move |this, _, window, cx| {
                                        this.open_edit_form(&t_edit, window, cx);
                                    })),
                            )
                            .child(
                                Button::new(SharedString::from(format!("task-del-{}", task.id)))
                                    .icon(Icon::new(IconName::Delete).xsmall())
                                    .ghost()
                                    .xsmall()
                                    .rounded(ButtonRounded::Size(px(999.)))
                                    .on_click(cx.listener(move |this, _, _, cx| {
                                        this.delete_task(&tid_del, cx);
                                    })),
                            ),
                    ),
            );

        if !task.description.trim().is_empty() {
            card = card.child(
                div()
                    .text_xs()
                    .text_color(cx.theme().muted_foreground)
                    .child(task.description.clone()),
            );
        }

        if !task.target_date.is_empty() || !task.reminder_time.is_empty() {
            card = card.child(
                div()
                    .h_flex()
                    .items_center()
                    .gap_2()
                    .text_xs()
                    .text_color(cx.theme().muted_foreground)
                    .font_features(tabular_nums())
                    .child(format!(
                        "{}{}{}",
                        task.target_date,
                        if !task.target_date.is_empty() && !task.reminder_time.is_empty() {
                            " · "
                        } else {
                            ""
                        },
                        task.reminder_time
                    )),
            );
        }

        if !attached.is_empty() {
            let file_path = attached.clone();
            let file_name = std::path::Path::new(&attached)
                .file_name()
                .and_then(|n| n.to_str())
                .unwrap_or(&attached)
                .to_string();
            card = card.child(
                Button::new(SharedString::from(format!("task-open-file-{}", task.id)))
                    .icon(Icon::new(IconName::FileText).xsmall())
                    .label(file_name.clone())
                    .ghost()
                    .xsmall()
                    .rounded(ButtonRounded::Size(px(999.)))
                    .on_click(cx.listener(move |_, _, _, cx| {
                        cx.emit(TasksPageEvent::OpenFile {
                            path: file_path.clone(),
                            name: file_name.clone(),
                        });
                    })),
            );
        }

        if !task.subtasks.is_empty() {
            let mut sub_list = div().v_flex().gap_1();
            for st in &task.subtasks {
                let tid = task.id.clone();
                let sid = st.id.clone();
                sub_list = sub_list.child(
                    Button::new(SharedString::from(format!("task-sub-{}-{}", task.id, st.id)))
                        .icon(
                            Icon::new(if st.completed {
                                IconName::CircleCheck
                            } else {
                                IconName::Square
                            })
                            .xsmall(),
                        )
                        .label(st.title.clone())
                        .ghost()
                        .xsmall()
                        .on_click(cx.listener(move |this, _, _, cx| {
                            this.toggle_subtask(&tid, &sid, cx);
                        })),
                );
            }
            card = card.child(sub_list);
        }

        card.child(
            div()
                .h_flex()
                .items_center()
                .justify_between()
                .pt_1()
                .border_t_1()
                .border_color(cx.theme().border)
                .child(
                    Button::new(SharedString::from(format!("task-addsub-{}", task.id)))
                        .label("+ Check")
                        .ghost()
                        .xsmall()
                        .rounded(ButtonRounded::Size(px(999.)))
                        .px_2p5()
                        .on_click(cx.listener(move |this, _, _, cx| {
                            this.add_quick_subtask(&tid_sub, "Verify document", cx);
                        })),
                )
                .child(
                    div()
                        .h_flex()
                        .gap_1p5()
                        .when(task.column_id != "inprogress" && task.column_id != "done", |this| {
                            this.child(
                                Button::new(SharedString::from(format!("task-start-{}", task.id)))
                                    .label("Start")
                                    .secondary()
                                    .small()
                                    .rounded(ButtonRounded::Size(px(999.)))
                                    .px_3()
                                    .on_click(cx.listener(move |this, _, _, cx| {
                                        this.move_task(&tid_prog, "inprogress", cx);
                                    })),
                            )
                        })
                        .child(
                            Button::new(SharedString::from(format!("task-done-{}", task.id)))
                                .icon(Icon::new(IconName::Check).xsmall())
                                .label(if task.column_id == "done" {
                                    "Restore"
                                } else {
                                    "Done"
                                })
                                .secondary()
                                .small()
                                .rounded(ButtonRounded::Size(px(999.)))
                                .px_3()
                                .on_click(cx.listener(move |this, _, _, cx| {
                                    this.move_task(&tid_done, target_done, cx);
                                })),
                        ),
                ),
        )
    }
}

impl Render for TasksBoardPage {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let showing_completed = self.show_history || self.agenda_filter == AgendaFilter::Completed;
        let filtered = if self.agenda_filter == AgendaFilter::All && !self.show_history {
            let mut items = filter_tasks(&self.tasks, &self.search_query, false);
            items.extend(filter_tasks(&self.tasks, &self.search_query, true));
            items
        } else {
            filter_tasks(&self.tasks, &self.search_query, showing_completed)
        };
        let total_count = self.tasks.len();
        let ws_display: SharedString = if self.workspace_path.as_ref().trim().is_empty() {
            "No workspace selected".into()
        } else {
            self.workspace_path.clone()
        };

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
                    .flex_shrink_0()
                    .items_center()
                    .justify_between()
                    .gap_3()
                    .flex_wrap()
                    .child(
                        div()
                            .h_flex()
                            .items_center()
                            .gap_3()
                            .min_w_0()
                            .child(
                                div()
                                    .w(px(32.))
                                    .h(px(32.))
                                    .flex_shrink_0()
                                    .rounded_md()
                                    .bg(cx.theme().secondary)
                                    .border_1()
                                    .border_color(cx.theme().border)
                                    .flex()
                                    .items_center()
                                    .justify_center()
                                    .child(Icon::new(AssetIcon::Kanban).size_4()),
                            )
                            .child(
                                div()
                                    .v_flex()
                                    .gap(px(2.))
                                    .min_w_0()
                                    .child(
                                        div()
                                            .h_flex()
                                            .items_center()
                                            .gap_2()
                                            .child(
                                                div()
                                                    .text_base()
                                                    .font_semibold()
                                                    .text_color(cx.theme().foreground)
                                                    .child(if showing_completed {
                                                        "Agenda History"
                                                    } else {
                                                        "Operational Agenda"
                                                    }),
                                            )
                                            .child(
                                                div()
                                                    .px_2()
                                                    .py(px(1.))
                                                    .rounded_full()
                                                    .bg(cx.theme().secondary)
                                                    .text_size(px(11.))
                                                    .font_medium()
                                                    .text_color(cx.theme().secondary_foreground)
                                                    .font_features(tabular_nums())
                                                    .child(format!("{} Tasks", total_count)),
                                            ),
                                    )
                                    .child(
                                        div()
                                            .text_size(px(11.))
                                            .text_color(cx.theme().muted_foreground)
                                            .truncate()
                                            .child(ws_display),
                                    ),
                            ),
                    )
                    .child(
                        div()
                            .h_flex()
                            .items_center()
                            .gap_2()
                            .flex_shrink_0()
                            .child(
                                div()
                                    .h_flex()
                                    .items_center()
                                    .gap_1p5()
                                    .w(px(230.))
                                    .h(px(36.))
                                    .px_3p5()
                                    .rounded_full()
                                    .bg(cx.theme().background)
                                    .border_1()
                                    .border_color(cx.theme().input)
                                    .child(
                                        Icon::new(IconName::Search)
                                            .size_3p5()
                                            .flex_shrink_0()
                                            .text_color(cx.theme().muted_foreground),
                                    )
                                    .child(
                                        div()
                                            .flex_1()
                                            .min_w_0()
                                            .child(
                                                Input::new(&self.search_input)
                                                    .appearance(false)
                                                    .bordered(false)
                                                    .small(),
                                            ),
                                    ),
                            )
                            .child(
                                div()
                                    .h_flex()
                                    .items_center()
                                    .gap_1()
                                    .p_1p5()
                                    .rounded_full()
                                    .bg(cx.theme().sidebar)
                                    .border_1()
                                    .border_color(cx.theme().border)
                                    .children([
                                        ("tasks-flt-all", "All", AgendaFilter::All),
                                        ("tasks-flt-active", "Active", AgendaFilter::Active),
                                        ("tasks-flt-done", "Completed", AgendaFilter::Completed),
                                    ].into_iter().map(|(id, label, target)| {
                                        let active = self.agenda_filter == target;
                                        div()
                                            .id(id)
                                            .h(px(28.))
                                            .px_3p5()
                                            .h_flex()
                                            .items_center()
                                            .justify_center()
                                            .rounded_full()
                                            .border_1()
                                            .border_color(if active {
                                                cx.theme().input
                                            } else {
                                                cx.theme().transparent
                                            })
                                            .cursor_pointer()
                                            .text_xs()
                                            .when(active, |d| {
                                                d.bg(cx.theme().secondary)
                                                    .font_semibold()
                                                    .text_color(cx.theme().foreground)
                                            })
                                            .when(!active, |d| {
                                                d.text_color(cx.theme().secondary_foreground)
                                                    .hover(|s| {
                                                        s.bg(cx.theme().list_hover)
                                                            .text_color(cx.theme().foreground)
                                                    })
                                            })
                                            .on_click(cx.listener(move |this, _, _, cx| {
                                                this.agenda_filter = target;
                                                this.show_history = target == AgendaFilter::Completed;
                                                cx.notify();
                                            }))
                                            .child(label)
                                    })),
                            )
                            .child(
                                Button::new("tasks-refresh")
                                    .icon(Icon::new(IconName::RefreshCw).xsmall())
                                    .secondary()
                                    .w(px(36.))
                                    .h(px(36.))
                                    .rounded(ButtonRounded::Size(px(999.)))
                                    .tooltip("Refresh Tasks")
                                    .on_click(cx.listener(|this, _, _, cx| {
                                        this.refresh(cx);
                                    })),
                            )
                            .child(
                                Button::new("tasks-toggle-history")
                                    .icon(Icon::new(AssetIcon::Clock).xsmall())
                                    .label(if showing_completed { "Board" } else { "History" })
                                    .secondary()
                                    .h(px(36.))
                                    .px_4()
                                    .rounded(ButtonRounded::Size(px(999.)))
                                    .on_click(cx.listener(|this, _, _, cx| {
                                        let next = !this.show_history;
                                        this.show_history = next;
                                        this.agenda_filter = if next {
                                            AgendaFilter::Completed
                                        } else {
                                            AgendaFilter::All
                                        };
                                        cx.notify();
                                    })),
                            )
                            .child(
                                Button::new("tasks-new")
                                    .icon(Icon::new(IconName::Plus).xsmall())
                                    .label("New Agenda")
                                    .with_variant(if self.show_form {
                                        gpui_kit::component::button::ButtonVariant::Secondary
                                    } else {
                                        gpui_kit::component::button::ButtonVariant::Primary
                                    })
                                    .h(px(36.))
                                    .px_4()
                                    .rounded(ButtonRounded::Size(px(999.)))
                                    .on_click(cx.listener(|this, _, window, cx| {
                                        this.open_new_form("today", window, cx);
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
                            Button::new("tasks-banner-close")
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
            .when(self.show_form, |this| {
                let mut col_pills = div().h_flex().gap_1();
                for (cid, label) in active_columns() {
                    let active = self.form_column == *cid;
                    let col_id = (*cid).to_string();
                    col_pills = col_pills.child(
                        Button::new(SharedString::from(format!("task-col-{}", cid)))
                            .label(*label)
                            .with_variant(if active {
                                gpui_kit::component::button::ButtonVariant::Secondary
                            } else {
                                gpui_kit::component::button::ButtonVariant::Ghost
                            })
                            .small()
                            .rounded(ButtonRounded::Size(px(999.)))
                            .px_3()
                            .on_click(cx.listener(move |this, _, _, cx| {
                                this.form_column = col_id.clone();
                                cx.notify();
                            })),
                    );
                }
                this.child(
                    div()
                        .v_flex()
                        .gap_3()
                        .p_4()
                        .rounded(px(8.0))
                        .bg(cx.theme().secondary)
                        .border_1()
                        .border_color(cx.theme().border)
                        .child(
                            div()
                                .h_flex()
                                .items_center()
                                .justify_between()
                                .child(
                                    div()
                                        .text_sm()
                                        .font_semibold()
                                        .text_color(cx.theme().foreground)
                                        .child(if self.editing_id.is_some() {
                                            "Edit Task"
                                        } else {
                                            "New Task"
                                        }),
                                )
                                .child(col_pills),
                        )
                        .child(Input::new(&self.form_title).small())
                        .child(Textarea::new(&self.form_desc).small())
                        .child(
                            div()
                                .h_flex()
                                .gap_2()
                                .child(div().flex_1().min_w_0().child(Input::new(&self.form_date).small()))
                                .child(div().flex_1().min_w_0().child(Input::new(&self.form_time).small()))
                                .child(div().flex_1().min_w_0().child(Input::new(&self.form_file).small())),
                        )
                        .child(
                            div()
                                .h_flex()
                                .justify_end()
                                .gap_2()
                                .child(
                                    Button::new("task-form-cancel")
                                        .label("Cancel")
                                        .ghost()
                                        .small()
                                        .rounded(ButtonRounded::Size(px(999.)))
                                        .px_4()
                                        .on_click(cx.listener(|this, _, _, cx| {
                                            this.show_form = false;
                                            this.editing_id = None;
                                            cx.notify();
                                        })),
                                )
                                .child(
                                    Button::new("task-form-save")
                                        .icon(Icon::new(IconName::Check).xsmall())
                                        .label("Save Task")
                                        .primary()
                                        .small()
                                        .rounded(ButtonRounded::Size(px(999.)))
                                        .px_4()
                                        .on_click(cx.listener(|this, _, _, cx| {
                                            this.save_form(cx);
                                        })),
                                ),
                        ),
                )
            })
            .when(showing_completed, |this| {
                let mut list = div().v_flex().gap_2();
                for t in &filtered {
                    list = list.child(self.render_task_card(t, cx));
                }
                this.child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .min_h_0()
                        .p_3()
                        .rounded_lg()
                        .bg(cx.theme().sidebar)
                        .border_1()
                        .border_color(cx.theme().border)
                        .child(list)
                        .overflow_y_scrollbar(),
                )
            })
            .when(!showing_completed, |this| {
                let mut board = div().h_flex().flex_1().min_w_0().min_h_0().gap_3().overflow_x_scrollbar();
                for (cid, title) in active_columns() {
                    let display_title = if *cid == "upcoming" { "Incoming" } else { *title };
                    let dot_color = match *cid {
                        "overdue" => cx.theme().danger,
                        "today" => cx.theme().foreground,
                        "inprogress" => cx.theme().info,
                        _ => cx.theme().primary,
                    };
                    let col_tasks: Vec<&TaskItem> = filtered
                        .iter()
                        .copied()
                        .filter(|t| t.column_id == *cid)
                        .collect();
                    let count = col_tasks.len();
                    let col_for_add = (*cid).to_string();
                    let col_for_empty = (*cid).to_string();
                    let is_empty = col_tasks.is_empty();
                    let mut col_body = div().v_flex().gap_2();
                    if is_empty {
                        col_body = col_body.child(
                            div()
                                .v_flex()
                                .items_center()
                                .justify_center()
                                .p_6()
                                .gap_2()
                                .rounded_md()
                                .bg(cx.theme().background)
                                .child(
                                    div()
                                        .text_xs()
                                        .text_color(cx.theme().muted_foreground)
                                        .text_center()
                                        .child("No agenda scheduled for this section"),
                                )
                                .child(
                                    Button::new(SharedString::from(format!("col-empty-add-{}", cid)))
                                        .icon(Icon::new(IconName::Plus).xsmall())
                                        .label("Create Agenda")
                                        .ghost()
                                        .small()
                                        .rounded(ButtonRounded::Size(px(999.)))
                                        .px_3()
                                        .text_color(cx.theme().link)
                                        .on_click(cx.listener(move |this, _, window, cx| {
                                            this.open_new_form(&col_for_empty, window, cx);
                                        })),
                                ),
                        );
                    } else {
                        for t in col_tasks {
                            col_body = col_body.child(self.render_task_card(t, cx));
                        }
                    }
                    board = board.child(
                        div()
                            .v_flex()
                            .flex_1()
                            .min_w(px(220.0))
                            .h_full()
                            .min_h_0()
                            .p_3()
                            .gap_3()
                            .rounded_lg()
                            .bg(cx.theme().sidebar)
                            .border_1()
                            .border_color(cx.theme().border)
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
                                            .h_flex()
                                            .items_center()
                                            .gap_2()
                                            .child(
                                                div()
                                                    .w(px(8.))
                                                    .h(px(8.))
                                                    .rounded_full()
                                                    .bg(dot_color),
                                            )
                                            .child(
                                                div()
                                                    .text_sm()
                                                    .font_semibold()
                                                    .text_color(cx.theme().foreground)
                                                    .child(display_title),
                                            )
                                            .child(
                                                div()
                                                    .px_2()
                                                    .py(px(1.))
                                                    .rounded_full()
                                                    .bg(cx.theme().secondary)
                                                    .text_size(px(11.))
                                                    .text_color(cx.theme().secondary_foreground)
                                                    .font_features(tabular_nums())
                                                    .child(format!("{}", count)),
                                            ),
                                    )
                                    .child(
                                        Button::new(SharedString::from(format!("col-add-{}", cid)))
                                            .icon(Icon::new(IconName::Plus).xsmall())
                                            .ghost()
                                            .xsmall()
                                            .rounded(ButtonRounded::Size(px(999.)))
                                            .on_click(cx.listener(move |this, _, window, cx| {
                                                this.open_new_form(&col_for_add, window, cx);
                                            })),
                                    ),
                            )
                            .child(div().flex_1().min_h_0().child(col_body).overflow_y_scrollbar()),
                    );
                }
                this.child(board)
            })
    }
}
