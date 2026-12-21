pub mod model;

use crate::components::icon_pill_button;
use crate::engine_bridge::EngineBridge;
use crate::pages::knowledge::model::encode_dir_query;
use crate::theme::tabular_nums;
use gpui_kit::component::button::{Button, ButtonRounded, ButtonVariants as _};
use gpui_kit::component::input::{Input, InputEvent, InputState, Textarea, TextareaState};
use gpui_kit::component::scroll::ScrollableElement as _;
use gpui_kit::assets::IconName as AssetIcon;
use gpui_kit::component::switch::Switch;
use gpui_kit::component::{
    ActiveTheme as _, Disableable as _, Icon, IconName, Sizable as _, StyledExt as _,
};
use gpui_kit::{
    AppContext as _, Context, Entity, InteractiveElement as _, IntoElement, ParentElement as _,
    Render, SharedString, StatefulInteractiveElement as _, Styled as _, Subscription, Window, div,
    prelude::FluentBuilder as _, px,
};
use model::{
    AutomationItem, DEFAULT_AUTOMATION_INTERVAL_SECS, TaskItem, TaskSubtask, active_columns,
    automation_create_payload, automation_interval_presets, automation_status_failed,
    automation_status_label, automation_status_ok, encode_automation_path_segment, filter_tasks,
    format_interval_label, format_last_output_snippet, format_last_run_label,
    format_next_run_label, parse_automation_item, parse_automations,
    parse_custom_interval_secs, parse_tasks_response, validate_automation_form,
};
use serde_json::{Value, json};

#[derive(Debug, Clone)]
pub enum TasksPageEvent {
    CloseRequested,
    OpenFile { path: String, name: String },
}

impl gpui_kit::EventEmitter<TasksPageEvent> for TasksBoardPage {}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
enum TasksTab {
    #[default]
    Agenda,
    Schedules,
}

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
    active_tab: TasksTab,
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

    automations: Vec<AutomationItem>,
    automations_loaded: bool,
    automations_loading: bool,
    automation_running_id: Option<String>,
    automation_busy_id: Option<String>,
    automation_delete_confirm: Option<String>,
    automation_saving: bool,
    show_automation_form: bool,
    automation_form_name: Entity<InputState>,
    automation_form_prompt: Entity<TextareaState>,
    automation_form_directory: Entity<InputState>,
    automation_form_interval: u64,
    automation_form_custom: bool,
    automation_form_custom_secs: Entity<InputState>,
    automation_form_enabled: bool,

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
        let search_input = cx.new(|cx| {
            InputState::new(window, cx)
                .placeholder(rust_i18n::t!("tasks.search_placeholder").to_string())
        });
        let search_sub = cx.subscribe(&search_input, |this, state, event, cx| {
            if let InputEvent::Change = event {
                this.search_query = state.read(cx).value().to_string();
                cx.notify();
            }
        });
        let form_title = cx.new(|cx| {
            InputState::new(window, cx)
                .placeholder(rust_i18n::t!("tasks.form_title").to_string())
        });
        let form_desc = cx.new(|cx| {
            let mut st = TextareaState::new(window, cx)
                .placeholder(rust_i18n::t!("tasks.form_desc").to_string());
            st.set_auto_grow(2, 6, cx);
            st
        });
        let form_date = cx.new(|cx| {
            InputState::new(window, cx)
                .placeholder(rust_i18n::t!("tasks.form_date").to_string())
        });
        let form_time = cx.new(|cx| {
            InputState::new(window, cx)
                .placeholder(rust_i18n::t!("tasks.form_time").to_string())
        });
        let form_file = cx.new(|cx| {
            InputState::new(window, cx)
                .placeholder(rust_i18n::t!("tasks.form_file").to_string())
        });
        let automation_form_name = cx.new(|cx| {
            InputState::new(window, cx)
                .placeholder(rust_i18n::t!("tasks.auto_name_ph").to_string())
        });
        let automation_form_prompt = cx.new(|cx| {
            let mut st = TextareaState::new(window, cx)
                .placeholder(rust_i18n::t!("tasks.auto_prompt_ph").to_string());
            st.set_auto_grow(2, 6, cx);
            st
        });
        let automation_form_directory = cx.new(|cx| {
            InputState::new(window, cx)
                .placeholder(rust_i18n::t!("tasks.auto_dir_ph").to_string())
        });
        let automation_form_custom_secs = cx.new(|cx| {
            InputState::new(window, cx)
                .placeholder(rust_i18n::t!("tasks.auto_custom_secs_ph").to_string())
        });

        let page = Self {
            engine,
            workspace_path,
            active_tab: TasksTab::Agenda,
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
            automations: Vec::new(),
            automations_loaded: false,
            automations_loading: false,
            automation_running_id: None,
            automation_busy_id: None,
            automation_delete_confirm: None,
            automation_saving: false,
            show_automation_form: false,
            automation_form_name,
            automation_form_prompt,
            automation_form_directory,
            automation_form_interval: DEFAULT_AUTOMATION_INTERVAL_SECS,
            automation_form_custom: false,
            automation_form_custom_secs,
            automation_form_enabled: true,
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
            self.banner = Some((false, rust_i18n::t!("tasks.task_title_required").to_string().into()));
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
        self.banner = Some((true, rust_i18n::t!("tasks.task_board_saved").to_string().into()));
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

    fn load_automations(&mut self, cx: &mut Context<Self>) {
        if self.automations_loading {
            return;
        }
        self.automations_loading = true;
        cx.notify();
        let engine = self.engine.clone();
        cx.spawn(async move |this, cx| {
            let res = engine
                .dispatch_json("GET", "/api/automation", Value::Null)
                .await;
            let _ = this.update(cx, |page, cx| {
                page.automations_loading = false;
                page.automations_loaded = true;
                match res {
                    Ok(v) => {
                        page.automations = parse_automations(&v);
                    }
                    Err(e) => {
                        page.banner = Some((
                            false,
                            rust_i18n::t!("tasks.load_auto_fail", err = e).to_string().into(),
                        ));
                    }
                }
                cx.notify();
            });
        })
        .detach();
    }

    fn open_automation_form(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.show_automation_form = true;
        self.automation_delete_confirm = None;
        self.automation_form_interval = DEFAULT_AUTOMATION_INTERVAL_SECS;
        self.automation_form_custom = false;
        self.automation_form_enabled = true;
        let ws = self.workspace_path.to_string();
        self.automation_form_name
            .update(cx, |st, cx| st.set_value(String::new(), window, cx));
        self.automation_form_prompt
            .update(cx, |st, cx| st.set_value(String::new(), window, cx));
        self.automation_form_directory
            .update(cx, |st, cx| st.set_value(ws, window, cx));
        self.automation_form_custom_secs
            .update(cx, |st, cx| st.set_value(String::new(), window, cx));
        cx.notify();
    }

    fn upsert_automation(&mut self, item: AutomationItem) {
        if let Some(existing) = self.automations.iter_mut().find(|a| a.id == item.id) {
            *existing = item;
        } else {
            self.automations.push(item);
        }
    }

    fn save_automation_form(&mut self, cx: &mut Context<Self>) {
        if self.automation_saving {
            return;
        }
        let name = self.automation_form_name.read(cx).value().to_string();
        let prompt = self.automation_form_prompt.read(cx).value().to_string();
        let directory = self.automation_form_directory.read(cx).value().to_string();
        let interval = if self.automation_form_custom {
            match parse_custom_interval_secs(&self.automation_form_custom_secs.read(cx).value()) {
                Ok(secs) => secs,
                Err(e) => {
                    self.banner = Some((false, e.into()));
                    cx.notify();
                    return;
                }
            }
        } else {
            self.automation_form_interval
        };
        let data = match validate_automation_form(&name, &prompt, &directory, interval) {
            Ok(data) => data,
            Err(e) => {
                self.banner = Some((false, e.into()));
                cx.notify();
                return;
            }
        };
        let payload = automation_create_payload(&data, self.automation_form_enabled);
        let created_name = data.name.clone();
        self.automation_saving = true;
        cx.notify();
        let engine = self.engine.clone();
        cx.spawn(async move |this, cx| {
            let res = engine
                .dispatch_json("POST", "/api/automation", payload)
                .await;
            let _ = this.update(cx, |page, cx| {
                page.automation_saving = false;
                match res {
                    Ok(v) => {
                        if let Some(item) = parse_automation_item(&v) {
                            page.upsert_automation(item);
                        } else {
                            page.load_automations(cx);
                        }
                        page.show_automation_form = false;
                        page.banner = Some((
                            true,
                            rust_i18n::t!("tasks.created_auto", name = created_name).to_string().into(),
                        ));
                    }
                    Err(e) => {
                        page.banner = Some((false, rust_i18n::t!("tasks.create_fail", err = e).to_string().into()));
                    }
                }
                cx.notify();
            });
        })
        .detach();
    }

    fn toggle_automation(&mut self, id: String, enabled: bool, cx: &mut Context<Self>) {
        if self.automation_busy_id.is_some() {
            return;
        }
        let name = self
            .automations
            .iter()
            .find(|a| a.id == id)
            .map(|a| a.name.clone())
            .unwrap_or_else(|| id.clone());
        self.automation_busy_id = Some(id.clone());
        cx.notify();
        let engine = self.engine.clone();
        let seg = encode_automation_path_segment(&id);
        cx.spawn(async move |this, cx| {
            let res = engine
                .dispatch_json(
                    "POST",
                    &format!("/api/automation/{}/toggle", seg),
                    json!({ "enabled": enabled }),
                )
                .await;
            let _ = this.update(cx, |page, cx| {
                page.automation_busy_id = None;
                match res {
                    Ok(v) => {
                        if let Some(item) = parse_automation_item(&v) {
                            page.upsert_automation(item);
                        } else {
                            page.load_automations(cx);
                        }
                        let state_word = if enabled {
                            rust_i18n::t!("tasks.state_enabled").to_string()
                        } else {
                            rust_i18n::t!("tasks.state_paused").to_string()
                        };
                        page.banner = Some((
                            true,
                            rust_i18n::t!("tasks.toggle_ok", state = state_word, name = name)
                                .to_string()
                                .into(),
                        ));
                    }
                    Err(e) => {
                        page.banner = Some((false, rust_i18n::t!("tasks.toggle_fail", err = e).to_string().into()));
                    }
                }
                cx.notify();
            });
        })
        .detach();
    }

    fn run_automation_now(&mut self, id: String, cx: &mut Context<Self>) {
        if self.automation_running_id.is_some() {
            return;
        }
        let name = self
            .automations
            .iter()
            .find(|a| a.id == id)
            .map(|a| a.name.clone())
            .unwrap_or_else(|| id.clone());
        self.automation_running_id = Some(id.clone());
        self.automation_delete_confirm = None;
        cx.notify();
        let engine = self.engine.clone();
        let seg = encode_automation_path_segment(&id);
        cx.spawn(async move |this, cx| {
            let res = engine
                .dispatch_json("POST", &format!("/api/automation/{}/run", seg), json!({}))
                .await;
            let _ = this.update(cx, |page, cx| {
                page.automation_running_id = None;
                match res {
                    Ok(v) => {
                        if let Some(item) = parse_automation_item(&v) {
                            let status = automation_status_label(item.last_status.as_deref());
                            page.upsert_automation(item);
                            page.banner = Some((
                                true,
                                rust_i18n::t!("tasks.run_finished", name = name, status = status).to_string().into(),
                            ));
                        } else {
                            page.banner = Some((
                                true,
                                rust_i18n::t!("tasks.run_finished_plain", name = name).to_string().into(),
                            ));
                            page.load_automations(cx);
                        }
                    }
                    Err(e) => {
                        page.banner = Some((false, rust_i18n::t!("tasks.run_fail", err = e).to_string().into()));
                    }
                }
                cx.notify();
            });
        })
        .detach();
    }

    fn delete_automation(&mut self, id: String, cx: &mut Context<Self>) {
        if self.automation_busy_id.is_some() {
            return;
        }
        let name = self
            .automations
            .iter()
            .find(|a| a.id == id)
            .map(|a| a.name.clone())
            .unwrap_or_else(|| id.clone());
        self.automation_delete_confirm = None;
        self.automation_busy_id = Some(id.clone());
        cx.notify();
        let engine = self.engine.clone();
        let seg = encode_automation_path_segment(&id);
        cx.spawn(async move |this, cx| {
            let res = engine
                .dispatch_json("DELETE", &format!("/api/automation/{}", seg), Value::Null)
                .await;
            let _ = this.update(cx, |page, cx| {
                page.automation_busy_id = None;
                match res {
                    Ok(_) => {
                        page.automations.retain(|a| a.id != id);
                        page.banner = Some((
                            true,
                            rust_i18n::t!("tasks.deleted_auto", name = name).to_string().into(),
                        ));
                    }
                    Err(e) => {
                        page.banner = Some((false, rust_i18n::t!("tasks.delete_fail", err = e).to_string().into()));
                    }
                }
                cx.notify();
            });
        })
        .detach();
    }

    fn render_automation_form(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let mut interval_pills = div().h_flex().items_center().gap_1().flex_wrap();
        for (label, secs) in automation_interval_presets() {
            let active = !self.automation_form_custom && self.automation_form_interval == *secs;
            let secs = *secs;
            interval_pills = interval_pills.child(
                Button::new(SharedString::from(format!("auto-int-{}", label)))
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
                        this.automation_form_interval = secs;
                        this.automation_form_custom = false;
                        cx.notify();
                    })),
            );
        }
        let custom_active = self.automation_form_custom;
        interval_pills = interval_pills.child(
            Button::new("auto-int-custom")
                .label(rust_i18n::t!("tasks.custom").to_string())
                .with_variant(if custom_active {
                    gpui_kit::component::button::ButtonVariant::Secondary
                } else {
                    gpui_kit::component::button::ButtonVariant::Ghost
                })
                .small()
                .rounded(ButtonRounded::Size(px(999.)))
                .px_3()
                .on_click(cx.listener(|this, _, _, cx| {
                    this.automation_form_custom = true;
                    cx.notify();
                })),
        );
        div()
            .v_flex()
            .flex_shrink_0()
            .gap_3()
            .p_4()
            .rounded_lg()
            .bg(cx.theme().secondary)
            .border_1()
            .border_color(cx.theme().border)
            .child(
                div()
                    .text_sm()
                    .font_semibold()
                    .text_color(cx.theme().foreground)
                    .child(rust_i18n::t!("tasks.new_automation").to_string()),
            )
            .child(
                div()
                    .v_flex()
                    .gap_1()
                    .child(
                        div()
                            .text_xs()
                            .text_color(cx.theme().secondary_foreground)
                            .child(rust_i18n::t!("tasks.label_name").to_string()),
                    )
                    .child(Input::new(&self.automation_form_name).small()),
            )
            .child(
                div()
                    .v_flex()
                    .gap_1()
                    .child(
                        div()
                            .text_xs()
                            .text_color(cx.theme().secondary_foreground)
                            .child(rust_i18n::t!("tasks.label_prompt").to_string()),
                    )
                    .child(Textarea::new(&self.automation_form_prompt).small()),
            )
            .child(
                div()
                    .v_flex()
                    .gap_1()
                    .child(
                        div()
                            .text_xs()
                            .text_color(cx.theme().secondary_foreground)
                            .child(rust_i18n::t!("tasks.label_folder").to_string()),
                    )
                    .child(Input::new(&self.automation_form_directory).small()),
            )
            .child(
                div()
                    .v_flex()
                    .gap_1()
                    .child(
                        div()
                            .text_xs()
                            .text_color(cx.theme().secondary_foreground)
                            .child(rust_i18n::t!("tasks.label_interval").to_string()),
                    )
                    .child(
                        div()
                            .h_flex()
                            .items_center()
                            .gap_2()
                            .flex_wrap()
                            .child(interval_pills)
                            .when(self.automation_form_custom, |d| {
                                d.child(
                                    div()
                                        .w(px(150.))
                                        .child(Input::new(&self.automation_form_custom_secs).small()),
                                )
                            }),
                    ),
            )
            .child(
                div()
                    .h_flex()
                    .items_center()
                    .gap_2()
                    .child(
                        Switch::new("automation-form-enabled")
                            .checked(self.automation_form_enabled)
                            .on_change(cx.listener(|this, checked, _, cx| {
                                this.automation_form_enabled = *checked;
                                cx.notify();
                            })),
                    )
                    .child(
                        div()
                            .text_xs()
                            .text_color(cx.theme().secondary_foreground)
                            .child(rust_i18n::t!("tasks.enable_immediately").to_string()),
                    ),
            )
            .child(
                div()
                    .h_flex()
                    .justify_end()
                    .gap_2()
                    .child(
                        Button::new("automation-form-cancel")
                            .label(rust_i18n::t!("tasks.cancel").to_string())
                            .ghost()
                            .small()
                            .rounded(ButtonRounded::Size(px(999.)))
                            .px_4()
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.show_automation_form = false;
                                cx.notify();
                            })),
                    )
                    .child(
                        Button::new("automation-form-save")
                            .icon(Icon::new(IconName::Check).xsmall())
                            .label(if self.automation_saving {
                                rust_i18n::t!("tasks.creating").to_string()
                            } else {
                                rust_i18n::t!("tasks.create_automation").to_string()
                            })
                            .primary()
                            .small()
                            .rounded(ButtonRounded::Size(px(999.)))
                            .px_4()
                            .disabled(self.automation_saving)
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.save_automation_form(cx);
                            })),
                    ),
            )
    }

    fn render_automation_card(
        &self,
        item: &AutomationItem,
        idx: usize,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let now_ms = crate::engine_api::paths::now_ms();
        let id_toggle = item.id.clone();
        let id_run = item.id.clone();
        let id_del = item.id.clone();
        let id_confirm_delete = item.id.clone();
        let enabled = item.enabled;
        let running = self.automation_running_id.as_deref() == Some(item.id.as_str());
        let busy = self.automation_busy_id.as_deref() == Some(item.id.as_str());
        let confirming = self.automation_delete_confirm.as_deref() == Some(item.id.as_str());
        let status = item.last_status.as_deref();
        let status_label = automation_status_label(status);
        let status_color = if automation_status_ok(status) {
            cx.theme().success
        } else if automation_status_failed(status) {
            cx.theme().danger
        } else {
            cx.theme().muted_foreground
        };
        let status_text_color = if automation_status_failed(status) {
            cx.theme().danger_foreground
        } else {
            cx.theme().secondary_foreground
        };
        let last_label = format_last_run_label(item.last_run_ms, now_ms);
        let next_label = format_next_run_label(item.next_run_ms, item.enabled, now_ms);
        let prompt_snippet = format_last_output_snippet(Some(&item.prompt), 180);
        let output_snippet = format_last_output_snippet(item.last_output.as_deref(), 260);
        let dir_display = if item.directory.trim().is_empty() {
            rust_i18n::t!("tasks.active_workspace").to_string()
        } else {
            item.directory.clone()
        };
        let mut card = div()
            .v_flex()
            .w_full()
            .gap_2()
            .p_3()
            .rounded_lg()
            .bg(cx.theme().secondary)
            .border_1()
            .border_color(cx.theme().border)
            .child(
                div()
                    .h_flex()
                    .items_center()
                    .justify_between()
                    .gap_3()
                    .flex_wrap()
                    .child(
                        div()
                            .h_flex()
                            .items_center()
                            .gap_2()
                            .flex_wrap()
                            .child(
                                div()
                                    .text_sm()
                                    .font_semibold()
                                    .text_color(cx.theme().foreground)
                                    .child(item.name.clone()),
                            )
                            .child(
                                div()
                                    .px_2()
                                    .py(px(1.))
                                    .rounded_full()
                                    .bg(cx.theme().background)
                                    .border_1()
                                    .border_color(cx.theme().border)
                                    .text_size(px(11.))
                                    .font_medium()
                                    .text_color(cx.theme().secondary_foreground)
                                    .font_features(tabular_nums())
                                    .child(rust_i18n::t!("tasks.every_interval", interval = format_interval_label(item.interval_secs)).to_string()),
                            )
                            .child(
                                div()
                                    .h_flex()
                                    .items_center()
                                    .gap_1p5()
                                    .child(
                                        div()
                                            .w(px(7.))
                                            .h(px(7.))
                                            .rounded_full()
                                            .bg(status_color),
                                    )
                                    .child(
                                        div()
                                            .text_size(px(11.))
                                            .font_medium()
                                            .text_color(status_text_color)
                                            .child(status_label),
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
                                Switch::new(SharedString::from(format!(
                                    "automation-toggle-{}",
                                    idx
                                )))
                                .checked(enabled)
                                .on_change(cx.listener(move |this, checked, _, cx| {
                                    this.toggle_automation(id_toggle.clone(), *checked, cx);
                                })),
                            )
                            .child(
                                Button::new(SharedString::from(format!(
                                    "automation-run-{}",
                                    idx
                                )))
                                .icon(Icon::new(IconName::Play).xsmall())
                                .label(if running {
                                    rust_i18n::t!("tasks.running").to_string()
                                } else {
                                    rust_i18n::t!("tasks.run_now").to_string()
                                })
                                .secondary()
                                .small()
                                .rounded(ButtonRounded::Size(px(999.)))
                                .px_3()
                                .disabled(running || busy)
                                .on_click(cx.listener(move |this, _, _, cx| {
                                    this.run_automation_now(id_run.clone(), cx);
                                })),
                            )
                            .child(
                                Button::new(SharedString::from(format!(
                                    "automation-delete-{}",
                                    idx
                                )))
                                .icon(Icon::new(IconName::Delete).xsmall())
                                .label(rust_i18n::t!("tasks.delete").to_string())
                                .secondary()
                                .small()
                                .rounded(ButtonRounded::Size(px(999.)))
                                .px_3()
                                .text_color(cx.theme().danger_foreground)
                                .disabled(running || busy)
                                .on_click(cx.listener(move |this, _, _, cx| {
                                    this.automation_delete_confirm = Some(id_del.clone());
                                    cx.notify();
                                })),
                            ),
                    ),
            )
            .child(
                div()
                    .text_xs()
                    .text_color(cx.theme().secondary_foreground)
                    .child(prompt_snippet),
            )
            .child(
                div()
                    .text_size(px(11.))
                    .font_family(cx.theme().mono_font_family.clone())
                    .text_color(cx.theme().muted_foreground)
                    .truncate()
                    .child(rust_i18n::t!("tasks.folder_prefix", dir = dir_display).to_string()),
            )
            .child(
                div()
                    .h_flex()
                    .items_center()
                    .gap_3()
                    .flex_wrap()
                    .text_size(px(11.))
                    .text_color(cx.theme().muted_foreground)
                    .font_features(tabular_nums())
                    .child(rust_i18n::t!("tasks.last_run", val = last_label).to_string())
                    .child(rust_i18n::t!("tasks.next_run", val = next_label).to_string()),
            );
        if !output_snippet.is_empty() {
            card = card.child(
                div()
                    .p_2()
                    .rounded_md()
                    .bg(cx.theme().background)
                    .border_1()
                    .border_color(cx.theme().border)
                    .text_size(px(11.))
                    .text_color(cx.theme().secondary_foreground)
                    .child(output_snippet),
            );
        }
        if confirming {
            card = card.child(
                div()
                    .h_flex()
                    .items_center()
                    .justify_between()
                    .gap_2()
                    .px_3()
                    .py_2()
                    .rounded_lg()
                    .bg(cx.theme().background)
                    .border_1()
                    .border_color(cx.theme().danger)
                    .child(
                        div()
                            .text_xs()
                            .text_color(cx.theme().foreground)
                            .child(rust_i18n::t!("tasks.confirm_delete_auto", name = item.name).to_string()),
                    )
                    .child(
                        div()
                            .h_flex()
                            .items_center()
                            .gap_1()
                            .child(
                                Button::new(SharedString::from(format!(
                                    "automation-delete-cancel-{}",
                                    idx
                                )))
                                .label(rust_i18n::t!("tasks.cancel").to_string())
                                .ghost()
                                .small()
                                .rounded(ButtonRounded::Size(px(999.)))
                                .px_3()
                                .on_click(cx.listener(|this, _, _, cx| {
                                    this.automation_delete_confirm = None;
                                    cx.notify();
                                })),
                            )
                            .child(
                                Button::new(SharedString::from(format!(
                                    "automation-delete-confirm-{}",
                                    idx
                                )))
                                .label(rust_i18n::t!("tasks.confirm_delete").to_string())
                                .danger()
                                .small()
                                .rounded(ButtonRounded::Size(px(999.)))
                                .px_3()
                                .on_click(cx.listener(move |this, _, _, cx| {
                                    this.delete_automation(id_confirm_delete.clone(), cx);
                                })),
                            ),
                    ),
            );
        }
        card
    }

    fn render_schedules_tab(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let enabled_count = self.automations.iter().filter(|a| a.enabled).count();
        let total_count = self.automations.len();
        let mut container = div()
            .v_flex()
            .flex_1()
            .min_w_0()
            .min_h_0()
            .gap_4()
            .child(
                div()
                    .h_flex()
                    .items_center()
                    .justify_between()
                    .gap_3()
                    .flex_wrap()
                    .child(
                        div()
                            .v_flex()
                            .gap_1()
                            .flex_1()
                            .min_w(px(240.))
                            .child(
                                div()
                                    .text_sm()
                                    .font_semibold()
                                    .text_color(cx.theme().foreground)
                                    .child(rust_i18n::t!("tasks.scheduled_title").to_string()),
                            )
                            .child(
                                div()
                                    .text_xs()
                                    .text_color(cx.theme().muted_foreground)
                                    .child(rust_i18n::t!("tasks.scheduled_desc").to_string()),
                            ),
                    )
                    .child(
                        div()
                            .px_2()
                            .py(px(1.))
                            .rounded_full()
                            .bg(cx.theme().secondary)
                            .border_1()
                            .border_color(cx.theme().border)
                            .text_size(px(11.))
                            .font_medium()
                            .text_color(cx.theme().secondary_foreground)
                            .font_features(tabular_nums())
                            .child(rust_i18n::t!("tasks.active_total", active = enabled_count, total = total_count).to_string()),
                    ),
            );
        if self.show_automation_form {
            container = container.child(self.render_automation_form(cx));
        }
        let mut card = div()
            .v_flex()
            .flex_1()
            .min_w_0()
            .min_h_0()
            .gap_3()
            .p_4()
            .rounded_lg()
            .bg(cx.theme().sidebar)
            .border_1()
            .border_color(cx.theme().border)
            .child(
                div()
                    .h_flex()
                    .items_center()
                    .justify_between()
                    .gap_2()
                    .child(
                        div()
                            .text_sm()
                            .font_semibold()
                            .text_color(cx.theme().foreground)
                            .child(rust_i18n::t!("tasks.queue_title").to_string()),
                    )
                    .when(self.automations_loading, |d| {
                        d.child(
                            div()
                                .text_size(px(11.))
                                .text_color(cx.theme().muted_foreground)
                                .child(rust_i18n::t!("tasks.loading_schedules").to_string()),
                        )
                    }),
            );
        if self.automations.is_empty() {
            card = card.child(
                div()
                    .v_flex()
                    .flex_1()
                    .items_center()
                    .justify_center()
                    .gap_2()
                    .p_6()
                    .rounded_md()
                    .bg(cx.theme().background)
                    .child(
                        div()
                            .text_xs()
                            .text_color(cx.theme().muted_foreground)
                            .text_center()
                            .child(if self.automations_loading {
                                rust_i18n::t!("tasks.loading_automations").to_string()
                            } else {
                                rust_i18n::t!("tasks.empty_automations").to_string()
                            }),
                    ),
            );
        } else {
            let mut list = div().v_flex().w_full().gap_2();
            for (idx, item) in self.automations.iter().enumerate() {
                list = list.child(self.render_automation_card(item, idx, cx));
            }
            card = card.child(
                div()
                    .flex_1()
                    .min_h_0()
                    .child(list)
                    .overflow_y_scrollbar(),
            );
        }
        container = container.child(card);
        container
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
                                    .label(rust_i18n::t!("tasks.edit").to_string())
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
                        .label(rust_i18n::t!("tasks.add_check").to_string())
                        .ghost()
                        .xsmall()
                        .rounded(ButtonRounded::Size(px(999.)))
                        .px_2p5()
                        .on_click(cx.listener(move |this, _, _, cx| {
                            let label = rust_i18n::t!("tasks.verify_doc").to_string();
                            this.add_quick_subtask(&tid_sub, &label, cx);
                        })),
                )
                .child(
                    div()
                        .h_flex()
                        .gap_1p5()
                        .when(task.column_id != "inprogress" && task.column_id != "done", |this| {
                            this.child(
                                Button::new(SharedString::from(format!("task-start-{}", task.id)))
                                    .label(rust_i18n::t!("tasks.start").to_string())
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
                                    rust_i18n::t!("tasks.restore").to_string()
                                } else {
                                    rust_i18n::t!("tasks.done").to_string()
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
        let is_schedules = self.active_tab == TasksTab::Schedules;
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
            rust_i18n::t!("tasks.no_workspace").to_string().into()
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
                                    .child(Icon::new(if is_schedules {
                                        AssetIcon::Clock
                                    } else {
                                        AssetIcon::Kanban
                                    }).size_4()),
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
                                                    .child(if is_schedules {
                                                        rust_i18n::t!("tasks.title_schedules").to_string()
                                                    } else if showing_completed {
                                                        rust_i18n::t!("tasks.title_history").to_string()
                                                    } else {
                                                        rust_i18n::t!("tasks.title_agenda").to_string()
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
                                                    .child(if is_schedules {
                                                        rust_i18n::t!("tasks.count_schedules", count = self.automations.len()).to_string()
                                                    } else {
                                                        rust_i18n::t!("tasks.count_tasks", count = total_count).to_string()
                                                    }),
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
                            .gap_1()
                            .p_1()
                            .rounded_full()
                            .bg(cx.theme().sidebar)
                            .border_1()
                            .border_color(cx.theme().border)
                            .flex_shrink_0()
                            .children([
                                ("tasks-tab-agenda", rust_i18n::t!("tasks.tab_agenda").to_string(), TasksTab::Agenda),
                                ("tasks-tab-schedules", rust_i18n::t!("tasks.tab_schedules").to_string(), TasksTab::Schedules),
                            ].into_iter().map(|(id, label, target)| {
                                let active = self.active_tab == target;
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
                                        this.active_tab = target;
                                        this.banner = None;
                                        if target == TasksTab::Schedules
                                            && !this.automations_loaded
                                        {
                                            this.load_automations(cx);
                                        }
                                        cx.notify();
                                    }))
                                    .child(label)
                            })),
                    )
                    .when(!is_schedules, |d| {
                        d.child(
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
                                        ("tasks-flt-all", rust_i18n::t!("tasks.flt_all").to_string(), AgendaFilter::All),
                                        ("tasks-flt-active", rust_i18n::t!("tasks.flt_active").to_string(), AgendaFilter::Active),
                                        ("tasks-flt-done", rust_i18n::t!("tasks.flt_done").to_string(), AgendaFilter::Completed),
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
                                icon_pill_button(
                                    "tasks-refresh",
                                    IconName::RefreshCw,
                                    rust_i18n::t!("tasks.refresh_tasks").to_string(),
                                )
                                    .w(px(36.))
                                    .h(px(36.))
                                    .on_click(cx.listener(|this, _, _, cx| {
                                        this.refresh(cx);
                                    })),
                            )
                            .child(
                                Button::new("tasks-toggle-history")
                                    .icon(Icon::new(AssetIcon::Clock).xsmall())
                                    .label(if showing_completed {
                                        rust_i18n::t!("tasks.board").to_string()
                                    } else {
                                        rust_i18n::t!("tasks.history").to_string()
                                    })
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
                                    .label(rust_i18n::t!("tasks.new_agenda").to_string())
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
                        )
                    })
                    .when(is_schedules, |d| {
                        d.child(
                            div()
                                .h_flex()
                                .items_center()
                                .gap_2()
                                .flex_shrink_0()
                                .child(
                                    Button::new("automation-refresh")
                                        .icon(Icon::new(IconName::RefreshCw).xsmall())
                                        .secondary()
                                        .w(px(36.))
                                        .h(px(36.))
                                        .rounded(ButtonRounded::Size(px(999.)))
                                        .tooltip(rust_i18n::t!("tasks.refresh_schedules").to_string())
                                        .on_click(cx.listener(|this, _, _, cx| {
                                            this.load_automations(cx);
                                        })),
                                )
                                .child(
                                    Button::new("automation-new")
                                        .icon(Icon::new(IconName::Plus).xsmall())
                                        .label(if self.show_automation_form {
                                            rust_i18n::t!("tasks.close_form").to_string()
                                        } else {
                                            rust_i18n::t!("tasks.new_automation").to_string()
                                        })
                                        .with_variant(if self.show_automation_form {
                                            gpui_kit::component::button::ButtonVariant::Secondary
                                        } else {
                                            gpui_kit::component::button::ButtonVariant::Primary
                                        })
                                        .h(px(36.))
                                        .px_4()
                                        .rounded(ButtonRounded::Size(px(999.)))
                                        .on_click(cx.listener(|this, _, window, cx| {
                                            if this.show_automation_form {
                                                this.show_automation_form = false;
                                                cx.notify();
                                            } else {
                                                this.open_automation_form(window, cx);
                                            }
                                        })),
                                ),
                        )
                    }),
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
            .when(self.active_tab == TasksTab::Agenda && self.show_form, |this| {
                let mut col_pills = div().h_flex().gap_1();
                for (cid, label) in active_columns() {
                    let col_label = match *cid {
                        "overdue" => rust_i18n::t!("tasks.col_overdue").to_string(),
                        "today" => rust_i18n::t!("tasks.col_today").to_string(),
                        "inprogress" => rust_i18n::t!("tasks.col_inprogress").to_string(),
                        "upcoming" => rust_i18n::t!("tasks.col_upcoming").to_string(),
                        _ => (*label).to_string(),
                    };
                    let active = self.form_column == *cid;
                    let col_id = (*cid).to_string();
                    col_pills = col_pills.child(
                        Button::new(SharedString::from(format!("task-col-{}", cid)))
                            .label(col_label)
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
                                            rust_i18n::t!("tasks.edit_task").to_string()
                                        } else {
                                            rust_i18n::t!("tasks.new_task").to_string()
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
                                        .label(rust_i18n::t!("tasks.cancel").to_string())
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
                                        .label(rust_i18n::t!("tasks.save_task").to_string())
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
            .when(self.active_tab == TasksTab::Agenda && showing_completed, |this| {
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
            .when(self.active_tab == TasksTab::Agenda && !showing_completed, |this| {
                let mut board = div().h_flex().flex_1().min_w_0().min_h_0().gap_3().overflow_x_scrollbar();
                for (cid, title) in active_columns() {
                    let display_title = match *cid {
                        "overdue" => rust_i18n::t!("tasks.col_overdue").to_string(),
                        "today" => rust_i18n::t!("tasks.col_today").to_string(),
                        "inprogress" => rust_i18n::t!("tasks.col_inprogress").to_string(),
                        "upcoming" => rust_i18n::t!("tasks.col_incoming").to_string(),
                        _ => (*title).to_string(),
                    };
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
                                        .child(rust_i18n::t!("tasks.empty_column").to_string()),
                                )
                                .child(
                                    Button::new(SharedString::from(format!("col-empty-add-{}", cid)))
                                        .icon(Icon::new(IconName::Plus).xsmall())
                                        .label(rust_i18n::t!("tasks.create_agenda").to_string())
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
            .when(self.active_tab == TasksTab::Schedules, |this| {
                this.child(self.render_schedules_tab(cx))
            })
    }
}
