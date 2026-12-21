pub mod mcp_model;

use crate::components::{modal_backdrop, popup_card, popup_header, rounded_input_box};
use crate::engine_bridge::EngineBridge;
use crate::theme::tabular_nums;
use gpui_kit::assets::IconName as AssetIcon;
use gpui_kit::component::button::{Button, ButtonRounded, ButtonVariants as _};
use gpui_kit::component::input::{InputState, Textarea, TextareaState};
use gpui_kit::component::scroll::ScrollableElement as _;
use gpui_kit::component::switch::Switch;
use gpui_kit::component::{
    ActiveTheme as _, Disableable as _, Icon, IconName, Sizable as _, StyledExt as _,
};
use gpui_kit::{
    AppContext as _, ClipboardItem, Context, Entity, EventEmitter, InteractiveElement as _,
    IntoElement, ParentElement as _, Render, SharedString, StatefulInteractiveElement as _,
    Styled as _, Window, div, prelude::FluentBuilder as _, px,
};
use mcp_model::{
    DEFAULT_MCP_TIMEOUT_MS, McpResourceItem, McpServerConfigItem, McpServerItem, McpToolItem,
    McpTransportKind, encode_mcp_path_segment, format_command_line, format_key_value_lines,
    format_resource_preview, mcp_remove_patch, mcp_status_label, mcp_toggle_patch,
    mcp_upsert_patch, merge_mcp_servers, parse_mcp_resources, parse_mcp_settings, parse_mcp_status,
    validate_mcp_form, validate_mcp_server_name,
};
use serde_json::{Value, json};
use std::collections::HashMap;
use std::path::PathBuf;

#[derive(Debug, Clone)]
pub enum WorkspaceSettingsEvent {
    CloseRequested,
}

impl EventEmitter<WorkspaceSettingsEvent> for WorkspaceSettingsModal {}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
enum WorkspaceSettingsTab {
    #[default]
    General,
    Mcp,
}

#[derive(Clone, Debug, PartialEq, Eq)]
enum McpLoadState {
    Idle,
    Loading,
    Ready,
    Failed(SharedString),
}

pub struct WorkspaceSettingsModal {
    engine: EngineBridge,
    workspace_dir: String,
    active_tab: WorkspaceSettingsTab,
    busy_turn_mode: String,
    status_message: Option<(bool, SharedString)>,

    mcp_state: McpLoadState,
    mcp_configs: Vec<McpServerConfigItem>,
    mcp_servers: Vec<McpServerItem>,
    mcp_tools: Vec<McpToolItem>,
    mcp_resources: Vec<McpResourceItem>,
    mcp_auth: HashMap<String, bool>,
    mcp_busy_server: Option<String>,
    mcp_show_form: bool,
    mcp_editing_name: Option<String>,
    mcp_form_mode: McpTransportKind,
    mcp_form_name_input: Entity<InputState>,
    mcp_form_command_input: Entity<InputState>,
    mcp_form_url_input: Entity<InputState>,
    mcp_form_kv_input: Entity<TextareaState>,
    mcp_form_timeout_input: Entity<InputState>,
    mcp_form_enabled: bool,
    mcp_remove_confirm: Option<String>,
    mcp_resource_preview: Option<(String, String)>,
    mcp_resource_loading: Option<String>,
}

fn config_path_for_workspace(workspace_dir: &str) -> Option<PathBuf> {
    let trimmed = workspace_dir.trim();
    if trimmed.is_empty() {
        return None;
    }
    Some(PathBuf::from(trimmed).join("arunika.json"))
}

pub fn load_busy_turn_mode(workspace_dir: &str) -> String {
    let Some(path) = config_path_for_workspace(workspace_dir) else {
        return "queue".to_string();
    };
    let Ok(raw) = std::fs::read_to_string(&path) else {
        return "queue".to_string();
    };
    let Ok(val) = serde_json::from_str::<Value>(&raw) else {
        return "queue".to_string();
    };
    let mode = val
        .get("busyTurnMode")
        .or_else(|| val.pointer("/chat/busyTurnMode"))
        .or_else(|| val.get("promptDelivery"))
        .and_then(|v| v.as_str())
        .map(|s| s.trim().to_ascii_lowercase());
    match mode.as_deref() {
        Some("interrupt") | Some("auto_interrupt") | Some("auto-interrupt") => {
            "interrupt".to_string()
        }
        Some("steer") => "steer".to_string(),
        _ => "queue".to_string(),
    }
}

pub fn save_busy_turn_mode(workspace_dir: &str, mode: &str) -> Result<(), String> {
    let Some(path) = config_path_for_workspace(workspace_dir) else {
        return Err("No active workspace folder open.".to_string());
    };
    let mut obj = if let Ok(raw) = std::fs::read_to_string(&path) {
        serde_json::from_str::<Value>(&raw)
            .ok()
            .and_then(|v| v.as_object().cloned())
            .unwrap_or_default()
    } else {
        serde_json::Map::new()
    };
    obj.insert("busyTurnMode".to_string(), json!(mode));
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent).map_err(|e| e.to_string())?;
    }
    let body = serde_json::to_string_pretty(&Value::Object(obj)).map_err(|e| e.to_string())?;
    std::fs::write(&path, body).map_err(|e| e.to_string())
}

impl WorkspaceSettingsModal {
    pub fn new(
        engine: EngineBridge,
        workspace_dir: String,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let busy_turn_mode = load_busy_turn_mode(&workspace_dir);
        Self {
            engine,
            workspace_dir,
            active_tab: WorkspaceSettingsTab::General,
            busy_turn_mode,
            status_message: None,
            mcp_state: McpLoadState::Idle,
            mcp_configs: Vec::new(),
            mcp_servers: Vec::new(),
            mcp_tools: Vec::new(),
            mcp_resources: Vec::new(),
            mcp_auth: HashMap::new(),
            mcp_busy_server: None,
            mcp_show_form: false,
            mcp_editing_name: None,
            mcp_form_mode: McpTransportKind::Local,
            mcp_form_name_input: cx
                .new(|cx| InputState::new(window, cx).placeholder("e.g. filesystem")),
            mcp_form_command_input: cx.new(|cx| {
                InputState::new(window, cx)
                    .placeholder("npx -y @modelcontextprotocol/server-filesystem C:\\workspace")
            }),
            mcp_form_url_input: cx
                .new(|cx| InputState::new(window, cx).placeholder("https://mcp.example.com/mcp")),
            mcp_form_kv_input: cx.new(|cx| {
                let mut st =
                    TextareaState::new(window, cx).placeholder("KEY=VALUE (one per line)");
                st.set_auto_grow(2, 5, cx);
                st
            }),
            mcp_form_timeout_input: cx.new(|cx| {
                InputState::new(window, cx)
                    .placeholder("15000")
                    .default_value(DEFAULT_MCP_TIMEOUT_MS.to_string())
            }),
            mcp_form_enabled: true,
            mcp_remove_confirm: None,
            mcp_resource_preview: None,
            mcp_resource_loading: None,
        }
    }

    fn set_banner(&mut self, ok: bool, msg: impl Into<SharedString>, cx: &mut Context<Self>) {
        self.status_message = Some((ok, msg.into()));
        cx.notify();
    }

    fn select_mode(&mut self, mode: &str, cx: &mut Context<Self>) {
        self.busy_turn_mode = mode.to_string();
        match save_busy_turn_mode(&self.workspace_dir, mode) {
            Ok(()) => {
                self.set_banner(true, "Saved to arunika.json", cx);
            }
            Err(e) => {
                self.set_banner(false, format!("Failed to save: {}", e), cx);
            }
        }
    }

    fn mcp_dir_qs(&self) -> String {
        if self.workspace_dir.trim().is_empty() {
            String::new()
        } else {
            format!(
                "?directory={}",
                crate::pages::knowledge::model::encode_dir_query(&self.workspace_dir)
            )
        }
    }

    fn load_mcp(&mut self, cx: &mut Context<Self>) {
        self.mcp_state = McpLoadState::Loading;
        cx.notify();
        let engine = self.engine.clone();
        let qs = self.mcp_dir_qs();
        let status_path = format!("/api/mcp{}", qs);
        let resources_path = format!("/api/mcp/resources{}", qs);
        cx.spawn(async move |this, cx| {
            let status_res = engine.dispatch_json("GET", &status_path, Value::Null).await;
            let resources_res = engine
                .dispatch_json("GET", &resources_path, Value::Null)
                .await;
            let settings = {
                let eng = engine.clone();
                engine
                    .spawn_blocking(move || eng.engine().read_settings())
                    .await
                    .unwrap_or(Value::Null)
            };
            let configs = parse_mcp_settings(&settings);
            let (statuses, tools, mut load_err) = match status_res {
                Ok(v) => {
                    let (servers, tool_specs) = parse_mcp_status(&v);
                    (servers, tool_specs, None)
                }
                Err(e) => (Vec::new(), Vec::new(), Some(e)),
            };
            let resources = match resources_res {
                Ok(v) => parse_mcp_resources(&v),
                Err(e) => {
                    if load_err.is_none() {
                        load_err = Some(e);
                    }
                    Vec::new()
                }
            };
            let mut auth = HashMap::new();
            for cfg in configs
                .iter()
                .filter(|c| c.transport == McpTransportKind::Remote)
            {
                let seg = encode_mcp_path_segment(&cfg.name);
                if let Ok(v) = engine
                    .dispatch_json("GET", &format!("/api/mcp/{}/auth", seg), Value::Null)
                    .await
                {
                    let authed = v
                        .get("authenticated")
                        .and_then(|b| b.as_bool())
                        .unwrap_or(false);
                    auth.insert(cfg.name.clone(), authed);
                }
            }
            let servers = merge_mcp_servers(&configs, &statuses);
            let _ = this.update(cx, |modal, cx| {
                modal.mcp_configs = configs;
                modal.mcp_servers = servers;
                modal.mcp_tools = tools;
                modal.mcp_resources = resources;
                modal.mcp_auth = auth;
                modal.mcp_state = match load_err {
                    Some(e) => McpLoadState::Failed(e.into()),
                    None => McpLoadState::Ready,
                };
                cx.notify();
            });
        })
        .detach();
    }

    fn open_mcp_new_form(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.mcp_show_form = true;
        self.mcp_editing_name = None;
        self.mcp_form_mode = McpTransportKind::Local;
        self.mcp_form_enabled = true;
        self.mcp_remove_confirm = None;
        self.mcp_form_name_input
            .update(cx, |st, cx| st.set_value(String::new(), window, cx));
        self.mcp_form_command_input
            .update(cx, |st, cx| st.set_value(String::new(), window, cx));
        self.mcp_form_url_input
            .update(cx, |st, cx| st.set_value(String::new(), window, cx));
        self.mcp_form_kv_input
            .update(cx, |st, cx| st.set_value(String::new(), window, cx));
        self.mcp_form_timeout_input.update(cx, |st, cx| {
            st.set_value(DEFAULT_MCP_TIMEOUT_MS.to_string(), window, cx)
        });
        cx.notify();
    }

    fn open_mcp_edit_form(&mut self, name: &str, window: &mut Window, cx: &mut Context<Self>) {
        let Some(item) = self.mcp_servers.iter().find(|s| s.name == name).cloned() else {
            return;
        };
        let timeout = self
            .mcp_configs
            .iter()
            .find(|c| c.name == name)
            .map(|c| c.timeout_ms)
            .unwrap_or(item.timeout_ms);
        self.mcp_show_form = true;
        self.mcp_editing_name = Some(item.name.clone());
        self.mcp_form_mode = item.transport;
        self.mcp_form_enabled = item.enabled;
        self.mcp_remove_confirm = None;
        let cmd = format_command_line(&item.command);
        let kv = match item.transport {
            McpTransportKind::Local => format_key_value_lines(&item.environment),
            McpTransportKind::Remote => format_key_value_lines(&item.headers),
        };
        self.mcp_form_name_input
            .update(cx, |st, cx| st.set_value(item.name.clone(), window, cx));
        self.mcp_form_command_input
            .update(cx, |st, cx| st.set_value(cmd, window, cx));
        self.mcp_form_url_input
            .update(cx, |st, cx| st.set_value(item.url.clone(), window, cx));
        self.mcp_form_kv_input
            .update(cx, |st, cx| st.set_value(kv, window, cx));
        self.mcp_form_timeout_input
            .update(cx, |st, cx| st.set_value(timeout.to_string(), window, cx));
        cx.notify();
    }

    fn save_mcp_form(&mut self, cx: &mut Context<Self>) {
        let name = self.mcp_form_name_input.read(cx).value().trim().to_string();
        if let Err(e) =
            validate_mcp_server_name(&name, &self.mcp_configs, self.mcp_editing_name.as_deref())
        {
            self.set_banner(false, e, cx);
            return;
        }
        let command_line = self.mcp_form_command_input.read(cx).value().to_string();
        let url = self.mcp_form_url_input.read(cx).value().to_string();
        let kv_text = self.mcp_form_kv_input.read(cx).value().to_string();
        let timeout_text = self.mcp_form_timeout_input.read(cx).value().to_string();
        let item = match validate_mcp_form(
            self.mcp_form_mode,
            &name,
            &command_line,
            &url,
            &kv_text,
            &timeout_text,
            self.mcp_form_enabled,
        ) {
            Ok(item) => item,
            Err(e) => {
                self.set_banner(false, e, cx);
                return;
            }
        };
        let editing_name = self.mcp_editing_name.clone();
        let old = editing_name
            .as_deref()
            .and_then(|n| self.mcp_configs.iter().find(|c| c.name == n))
            .cloned();
        let patch = mcp_upsert_patch(&item, old.as_ref(), editing_name.as_deref());
        let saved_name = item.name.clone();
        let engine = self.engine.clone();
        cx.spawn(async move |this, cx| {
            let eng = engine.clone();
            let _ = engine
                .spawn_blocking(move || {
                    let _ = eng.engine().patch_settings(&patch);
                })
                .await;
            let _ = this.update(cx, |modal, cx| {
                modal.mcp_show_form = false;
                modal.mcp_editing_name = None;
                modal.set_banner(true, format!("Saved MCP server '{}'.", saved_name), cx);
                modal.load_mcp(cx);
            });
        })
        .detach();
    }

    fn toggle_mcp_server(&mut self, name: String, enabled: bool, cx: &mut Context<Self>) {
        let patch = mcp_toggle_patch(&name, enabled);
        let label = if enabled { "Enabled" } else { "Disabled" };
        let engine = self.engine.clone();
        cx.spawn(async move |this, cx| {
            let eng = engine.clone();
            let _ = engine
                .spawn_blocking(move || {
                    let _ = eng.engine().patch_settings(&patch);
                })
                .await;
            let _ = this.update(cx, |modal, cx| {
                modal.set_banner(true, format!("{} MCP server '{}'.", label, name), cx);
                modal.load_mcp(cx);
            });
        })
        .detach();
    }

    fn remove_mcp_server(&mut self, name: String, cx: &mut Context<Self>) {
        self.mcp_remove_confirm = None;
        let patch = mcp_remove_patch(&name);
        let engine = self.engine.clone();
        let auth_seg = encode_mcp_path_segment(&name);
        cx.spawn(async move |this, cx| {
            let _ = engine
                .dispatch_json(
                    "DELETE",
                    &format!("/api/mcp/{}/auth", auth_seg),
                    Value::Null,
                )
                .await;
            let eng = engine.clone();
            let _ = engine
                .spawn_blocking(move || {
                    let _ = eng.engine().patch_settings(&patch);
                })
                .await;
            let _ = this.update(cx, |modal, cx| {
                if modal.mcp_editing_name.as_deref() == Some(name.as_str()) {
                    modal.mcp_show_form = false;
                    modal.mcp_editing_name = None;
                }
                modal.mcp_resource_preview = None;
                modal.set_banner(true, format!("Removed MCP server '{}'.", name), cx);
                modal.load_mcp(cx);
            });
        })
        .detach();
    }

    fn start_mcp_oauth(&mut self, name: String, cx: &mut Context<Self>) {
        if self.mcp_busy_server.is_some() {
            return;
        }
        self.mcp_busy_server = Some(name.clone());
        cx.notify();
        let engine = self.engine.clone();
        let seg = encode_mcp_path_segment(&name);
        cx.spawn(async move |this, cx| {
            let start_res = engine
                .dispatch_json("POST", &format!("/api/mcp/{}/auth/start", seg), json!({}))
                .await;
            let auth_url = match start_res {
                Ok(v) => v
                    .get("authorizationUrl")
                    .or_else(|| v.get("authorization_url"))
                    .and_then(|s| s.as_str())
                    .unwrap_or("")
                    .to_string(),
                Err(e) => {
                    let _ = this.update(cx, |modal, cx| {
                        modal.mcp_busy_server = None;
                        modal.set_banner(false, format!("OAuth start failed: {}", e), cx);
                        cx.notify();
                    });
                    return;
                }
            };
            if auth_url.is_empty() {
                let _ = this.update(cx, |modal, cx| {
                    modal.mcp_busy_server = None;
                    modal.set_banner(
                        false,
                        "OAuth response did not include an authorization URL.",
                        cx,
                    );
                    cx.notify();
                });
                return;
            }
            let opened = this.update(cx, |modal, cx| {
                cx.open_url(&auth_url);
                modal.set_banner(
                    true,
                    format!(
                        "Opened browser for '{}' OAuth sign-in. Waiting for authorization...",
                        name
                    ),
                    cx,
                );
                cx.notify();
            });
            if opened.is_err() {
                return;
            }
            let status_seg = encode_mcp_path_segment(&name);
            for _ in 0..60 {
                cx.background_executor()
                    .timer(std::time::Duration::from_secs(2))
                    .await;
                let st = engine
                    .dispatch_json(
                        "GET",
                        &format!("/api/mcp/{}/auth", status_seg),
                        Value::Null,
                    )
                    .await;
                let authed = st
                    .as_ref()
                    .ok()
                    .and_then(|v| v.get("authenticated").and_then(|b| b.as_bool()))
                    .unwrap_or(false);
                if authed {
                    let _ = this.update(cx, |modal, cx| {
                        modal.mcp_busy_server = None;
                        modal.mcp_auth.insert(name.clone(), true);
                        modal.set_banner(true, format!("MCP server '{}' authorized.", name), cx);
                        modal.load_mcp(cx);
                    });
                    return;
                }
            }
            let _ = this.update(cx, |modal, cx| {
                modal.mcp_busy_server = None;
                modal.set_banner(
                    false,
                    format!(
                        "OAuth for '{}' was not completed. Refresh to check status.",
                        name
                    ),
                    cx,
                );
                cx.notify();
            });
        })
        .detach();
    }

    fn disconnect_mcp_oauth(&mut self, name: String, cx: &mut Context<Self>) {
        let engine = self.engine.clone();
        let seg = encode_mcp_path_segment(&name);
        cx.spawn(async move |this, cx| {
            let res = engine
                .dispatch_json("DELETE", &format!("/api/mcp/{}/auth", seg), Value::Null)
                .await;
            let _ = this.update(cx, |modal, cx| {
                match res {
                    Ok(_) => {
                        modal.mcp_auth.insert(name.clone(), false);
                        modal.set_banner(
                            true,
                            format!("Removed stored OAuth tokens for '{}'.", name),
                            cx,
                        );
                        modal.load_mcp(cx);
                    }
                    Err(e) => modal.set_banner(false, e, cx),
                }
                cx.notify();
            });
        })
        .detach();
    }

    fn read_mcp_resource(&mut self, resource: McpResourceItem, cx: &mut Context<Self>) {
        self.mcp_resource_loading = Some(resource.key.clone());
        cx.notify();
        let engine = self.engine.clone();
        let qs = self.mcp_dir_qs();
        let label = format!("{} · {}", resource.server, resource.name);
        cx.spawn(async move |this, cx| {
            let res = engine
                .dispatch_json(
                    "POST",
                    &format!("/api/mcp/resources/read{}", qs),
                    json!({ "server": resource.server, "uri": resource.uri }),
                )
                .await;
            let _ = this.update(cx, |modal, cx| {
                modal.mcp_resource_loading = None;
                match res {
                    Ok(v) => {
                        modal.mcp_resource_preview = Some((label, format_resource_preview(&v)));
                    }
                    Err(e) => {
                        modal.set_banner(false, format!("Resource read failed: {}", e), cx);
                    }
                }
                cx.notify();
            });
        })
        .detach();
    }

    fn section_card(cx: &gpui_kit::App) -> gpui_kit::Div {
        div()
            .v_flex()
            .w_full()
            .gap_3()
            .p_4()
            .rounded_xl()
            .bg(cx.theme().secondary)
            .border_1()
            .border_color(cx.theme().border)
    }

    fn render_general_tab(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let options = [
            (
                "queue",
                "Queue (Default)",
                "Wait until the current turn finishes, then send the queued message.",
            ),
            (
                "steer",
                "Steer",
                "Inject the new message at the next step boundary while running.",
            ),
            (
                "interrupt",
                "Auto-Interrupt",
                "Stop the active turn immediately and start the new message.",
            ),
        ];

        div()
            .v_flex()
            .w_full()
            .gap_2()
            .child(
                div()
                    .text_xs()
                    .font_medium()
                    .text_color(cx.theme().foreground)
                    .child("When sending a message while Arunika is busy"),
            )
            .children(options.into_iter().map(|(key, title, desc)| {
                let selected = self.busy_turn_mode == key;
                let border = if selected {
                    cx.theme().primary
                } else {
                    cx.theme().border
                };
                let bg = if selected {
                    cx.theme().secondary
                } else {
                    cx.theme().background
                };
                div()
                    .id(SharedString::from(format!("ws-mode-{}", key)))
                    .v_flex()
                    .gap_1()
                    .p_3()
                    .rounded(px(8.))
                    .bg(bg)
                    .border_1()
                    .border_color(border)
                    .cursor_pointer()
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.select_mode(key, cx);
                    }))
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
                                    .child(title),
                            )
                            .when(selected, |this| {
                                this.child(
                                    div()
                                        .text_xs()
                                        .font_medium()
                                        .text_color(cx.theme().primary)
                                        .child("Active"),
                                )
                            }),
                    )
                    .child(
                        div()
                            .text_xs()
                            .text_color(cx.theme().muted_foreground)
                            .child(desc),
                    )
            }))
    }

    fn render_mcp_form(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let is_editing = self.mcp_editing_name.is_some();
        let is_local = self.mcp_form_mode == McpTransportKind::Local;
        let mode_local = Button::new("ws-mcp-mode-local")
            .label("Local (stdio)")
            .with_variant(if is_local {
                gpui_kit::component::button::ButtonVariant::Secondary
            } else {
                gpui_kit::component::button::ButtonVariant::Ghost
            })
            .small()
            .rounded(ButtonRounded::Size(px(999.)))
            .px_3()
            .on_click(cx.listener(|this, _, window, cx| {
                if this.mcp_form_mode != McpTransportKind::Local {
                    this.mcp_form_mode = McpTransportKind::Local;
                    this.mcp_form_kv_input
                        .update(cx, |st, cx| st.set_value(String::new(), window, cx));
                }
                cx.notify();
            }));
        let mode_remote = Button::new("ws-mcp-mode-remote")
            .label("Remote (HTTP/SSE)")
            .with_variant(if is_local {
                gpui_kit::component::button::ButtonVariant::Ghost
            } else {
                gpui_kit::component::button::ButtonVariant::Secondary
            })
            .small()
            .rounded(ButtonRounded::Size(px(999.)))
            .px_3()
            .on_click(cx.listener(|this, _, window, cx| {
                if this.mcp_form_mode != McpTransportKind::Remote {
                    this.mcp_form_mode = McpTransportKind::Remote;
                    this.mcp_form_kv_input
                        .update(cx, |st, cx| st.set_value(String::new(), window, cx));
                }
                cx.notify();
            }));
        let kv_label = if is_local {
            "Environment Variables (KEY=VALUE, one per line)"
        } else {
            "HTTP Headers (KEY=VALUE, one per line)"
        };
        Self::section_card(cx)
            .child(
                div()
                    .h_flex()
                    .items_center()
                    .justify_between()
                    .gap_3()
                    .flex_wrap()
                    .child(
                        div()
                            .text_sm()
                            .font_semibold()
                            .text_color(cx.theme().foreground)
                            .child(if is_editing {
                                "Edit MCP Server"
                            } else {
                                "Add MCP Server"
                            }),
                    )
                    .child(
                        div()
                            .h_flex()
                            .items_center()
                            .gap_1()
                            .child(mode_local)
                            .child(mode_remote),
                    ),
            )
            .child(
                div()
                    .v_flex()
                    .gap_1()
                    .child(
                        div()
                            .text_xs()
                            .text_color(cx.theme().secondary_foreground)
                            .child("Server Name"),
                    )
                    .child(rounded_input_box(&self.mcp_form_name_input, cx)),
            )
            .when(is_local, |d| {
                d.child(
                    div()
                        .v_flex()
                        .gap_1()
                        .child(
                            div()
                                .text_xs()
                                .text_color(cx.theme().secondary_foreground)
                                .child("Command + Args"),
                        )
                        .child(rounded_input_box(&self.mcp_form_command_input, cx))
                        .child(
                            div()
                                .text_size(px(11.))
                                .text_color(cx.theme().muted_foreground)
                                .child("Executable followed by arguments, for example: npx -y @modelcontextprotocol/server-filesystem C:\\workspace"),
                        ),
                )
            })
            .when(!is_local, |d| {
                d.child(
                    div()
                        .v_flex()
                        .gap_1()
                        .child(
                            div()
                                .text_xs()
                                .text_color(cx.theme().secondary_foreground)
                                .child("Remote URL"),
                        )
                        .child(rounded_input_box(&self.mcp_form_url_input, cx))
                        .child(
                            div()
                                .text_size(px(11.))
                                .text_color(cx.theme().muted_foreground)
                                .child("HTTP or HTTPS endpoint for Streamable HTTP or SSE MCP transport."),
                        ),
                )
            })
            .child(
                div()
                    .v_flex()
                    .gap_1()
                    .child(
                        div()
                            .text_xs()
                            .text_color(cx.theme().secondary_foreground)
                            .child(kv_label),
                    )
                    .child(
                        div()
                            .w_full()
                            .p_2()
                            .rounded_lg()
                            .bg(cx.theme().background)
                            .border_1()
                            .border_color(cx.theme().input)
                            .child(
                                Textarea::new(&self.mcp_form_kv_input)
                                    .appearance(false)
                                    .bordered(false)
                                    .small(),
                            ),
                    ),
            )
            .child(
                div()
                    .h_flex()
                    .items_end()
                    .gap_3()
                    .flex_wrap()
                    .child(
                        div()
                            .v_flex()
                            .gap_1()
                            .w(px(180.))
                            .child(
                                div()
                                    .text_xs()
                                    .text_color(cx.theme().secondary_foreground)
                                    .child("Timeout (ms)"),
                            )
                            .child(rounded_input_box(&self.mcp_form_timeout_input, cx)),
                    )
                    .child(
                        div()
                            .h_flex()
                            .items_center()
                            .gap_2()
                            .h(px(38.))
                            .child(
                                Switch::new("ws-mcp-form-enabled")
                                    .checked(self.mcp_form_enabled)
                                    .on_change(cx.listener(|this, checked, _, cx| {
                                        this.mcp_form_enabled = *checked;
                                        cx.notify();
                                    })),
                            )
                            .child(
                                div()
                                    .text_xs()
                                    .text_color(cx.theme().secondary_foreground)
                                    .child("Enable server immediately"),
                            ),
                    ),
            )
            .child(
                div()
                    .h_flex()
                    .items_center()
                    .justify_end()
                    .gap_2()
                    .child(
                        Button::new("ws-mcp-form-cancel")
                            .label("Cancel")
                            .ghost()
                            .small()
                            .rounded(ButtonRounded::Size(px(999.)))
                            .px_4()
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.mcp_show_form = false;
                                this.mcp_editing_name = None;
                                cx.notify();
                            })),
                    )
                    .child(
                        Button::new("ws-mcp-form-save")
                            .icon(Icon::new(IconName::Check).xsmall())
                            .label("Save Server")
                            .primary()
                            .small()
                            .rounded(ButtonRounded::Size(px(999.)))
                            .px_4()
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.save_mcp_form(cx);
                            })),
                    ),
            )
    }

    fn render_mcp_server_row(
        &self,
        item: &McpServerItem,
        idx: usize,
        divider: bool,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let status = item.status.as_str();
        let status_color = match status {
            "connected" => cx.theme().success,
            "needs_auth" => cx.theme().warning,
            "failed" => cx.theme().danger,
            _ => cx.theme().muted_foreground,
        };
        let status_text_color = match status {
            "connected" | "needs_auth" => cx.theme().foreground,
            "failed" => cx.theme().danger_foreground,
            _ => cx.theme().secondary_foreground,
        };
        let name_toggle = item.name.clone();
        let name_edit = item.name.clone();
        let name_oauth = item.name.clone();
        let name_disconnect = item.name.clone();
        let name_remove = item.name.clone();
        let name_confirm = item.name.clone();
        let is_remote = item.transport == McpTransportKind::Remote;
        let authed = self.mcp_auth.get(&item.name).copied().unwrap_or(false);
        let busy = self.mcp_busy_server.as_deref() == Some(item.name.as_str());
        let confirming = self.mcp_remove_confirm.as_deref() == Some(item.name.as_str());
        let summary = match item.transport {
            McpTransportKind::Local => format_command_line(&item.command),
            McpTransportKind::Remote => item.url.clone(),
        };
        div()
            .v_flex()
            .w_full()
            .gap_2()
            .py_3()
            .when(divider, |d| d.border_b_1().border_color(cx.theme().border))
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
                            .flex_1()
                            .min_w(px(200.))
                            .child(
                                div()
                                    .text_sm()
                                    .font_semibold()
                                    .text_color(cx.theme().foreground)
                                    .truncate()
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
                                    .child(item.transport.label()),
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
                                            .child(mcp_status_label(status)),
                                    ),
                            )
                            .child(
                                div()
                                    .px_2()
                                    .py(px(1.))
                                    .rounded_full()
                                    .bg(cx.theme().background)
                                    .text_size(px(11.))
                                    .font_medium()
                                    .text_color(cx.theme().secondary_foreground)
                                    .font_features(tabular_nums())
                                    .child(format!("{} Tools", item.tools.len())),
                            ),
                    )
                    .child(
                        div()
                            .h_flex()
                            .items_center()
                            .gap_2()
                            .flex_shrink_0()
                            .child(
                                Switch::new(SharedString::from(format!("ws-mcp-enable-{}", idx)))
                                    .checked(item.enabled)
                                    .on_change(cx.listener(move |this, checked, _, cx| {
                                        this.toggle_mcp_server(name_toggle.clone(), *checked, cx);
                                    })),
                            )
                            .child(
                                Button::new(SharedString::from(format!("ws-mcp-edit-{}", idx)))
                                    .icon(Icon::new(AssetIcon::Pencil).xsmall())
                                    .label("Edit")
                                    .secondary()
                                    .small()
                                    .rounded(ButtonRounded::Size(px(999.)))
                                    .px_3()
                                    .on_click(cx.listener(move |this, _, window, cx| {
                                        this.open_mcp_edit_form(&name_edit, window, cx);
                                    })),
                            )
                            .when(is_remote, |d| {
                                if authed {
                                    d.child(
                                        Button::new(SharedString::from(format!(
                                            "ws-mcp-disconnect-{}",
                                            idx
                                        )))
                                        .label("Disconnect")
                                        .secondary()
                                        .small()
                                        .rounded(ButtonRounded::Size(px(999.)))
                                        .px_3()
                                        .on_click(cx.listener(move |this, _, _, cx| {
                                            this.disconnect_mcp_oauth(name_disconnect.clone(), cx);
                                        })),
                                    )
                                } else {
                                    d.child(
                                        Button::new(SharedString::from(format!(
                                            "ws-mcp-login-{}",
                                            idx
                                        )))
                                        .label(if busy { "Waiting..." } else { "OAuth Login" })
                                        .secondary()
                                        .small()
                                        .rounded(ButtonRounded::Size(px(999.)))
                                        .px_3()
                                        .disabled(busy)
                                        .on_click(cx.listener(move |this, _, _, cx| {
                                            this.start_mcp_oauth(name_oauth.clone(), cx);
                                        })),
                                    )
                                }
                            })
                            .child(
                                Button::new(SharedString::from(format!("ws-mcp-remove-{}", idx)))
                                    .icon(Icon::new(AssetIcon::Trash).xsmall())
                                    .label("Remove")
                                    .secondary()
                                    .small()
                                    .rounded(ButtonRounded::Size(px(999.)))
                                    .px_3()
                                    .text_color(cx.theme().danger_foreground)
                                    .on_click(cx.listener(move |this, _, _, cx| {
                                        this.mcp_remove_confirm = Some(name_remove.clone());
                                        cx.notify();
                                    })),
                            ),
                    ),
            )
            .child(
                div()
                    .text_size(px(11.))
                    .font_family(cx.theme().mono_font_family.clone())
                    .text_color(cx.theme().muted_foreground)
                    .truncate()
                    .child(summary),
            )
            .when_some(item.error.clone(), |d, err| {
                d.child(
                    div()
                        .text_xs()
                        .text_color(cx.theme().danger_foreground)
                        .child(err),
                )
            })
            .when(confirming, |d| {
                d.child(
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
                                .child(format!(
                                    "Remove '{}' from global MCP configuration?",
                                    name_confirm
                                )),
                        )
                        .child(
                            div()
                                .h_flex()
                                .items_center()
                                .gap_1()
                                .child(
                                    Button::new(SharedString::from(format!(
                                        "ws-mcp-remove-cancel-{}",
                                        idx
                                    )))
                                    .label("Cancel")
                                    .ghost()
                                    .small()
                                    .rounded(ButtonRounded::Size(px(999.)))
                                    .px_3()
                                    .on_click(cx.listener(|this, _, _, cx| {
                                        this.mcp_remove_confirm = None;
                                        cx.notify();
                                    })),
                                )
                                .child(
                                    Button::new(SharedString::from(format!(
                                        "ws-mcp-remove-confirm-{}",
                                        idx
                                    )))
                                    .label("Confirm Remove")
                                    .danger()
                                    .small()
                                    .rounded(ButtonRounded::Size(px(999.)))
                                    .px_3()
                                    .on_click(cx.listener(move |this, _, _, cx| {
                                        this.remove_mcp_server(name_confirm.clone(), cx);
                                    })),
                                ),
                        ),
                )
            })
    }

    fn render_mcp_tab(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let mut container = div().v_flex().gap_3().w_full();
        let add_variant = if self.mcp_show_form {
            gpui_kit::component::button::ButtonVariant::Secondary
        } else {
            gpui_kit::component::button::ButtonVariant::Primary
        };
        container = container.child(
            div()
                .h_flex()
                .items_center()
                .justify_between()
                .gap_3()
                .flex_wrap()
                .child(
                    div()
                        .v_flex()
                        .gap_0p5()
                        .flex_1()
                        .min_w(px(220.))
                        .child(
                            div()
                                .text_sm()
                                .font_semibold()
                                .text_color(cx.theme().foreground)
                                .child("MCP Servers"),
                        )
                        .child(
                            div()
                                .text_xs()
                                .text_color(cx.theme().muted_foreground)
                                .child("Connect to local stdio or remote HTTP/SSE MCP servers. Saved globally to arunika.json."),
                        ),
                )
                .child(
                    div()
                        .h_flex()
                        .items_center()
                        .gap_2()
                        .flex_shrink_0()
                        .child(
                            Button::new("ws-mcp-refresh")
                                .icon(Icon::new(IconName::RefreshCw).xsmall())
                                .label("Refresh")
                                .secondary()
                                .h(px(32.))
                                .px_3p5()
                                .rounded_full()
                                .on_click(cx.listener(|this, _, _, cx| {
                                    this.load_mcp(cx);
                                })),
                        )
                        .child(
                            Button::new("ws-mcp-add")
                                .icon(Icon::new(IconName::Plus).xsmall())
                                .label(if self.mcp_show_form {
                                    "Close Form"
                                } else {
                                    "Add Server"
                                })
                                .with_variant(add_variant)
                                .h(px(32.))
                                .px_3p5()
                                .rounded_full()
                                .on_click(cx.listener(|this, _, window, cx| {
                                    if this.mcp_show_form {
                                        this.mcp_show_form = false;
                                        this.mcp_editing_name = None;
                                        cx.notify();
                                    } else {
                                        this.open_mcp_new_form(window, cx);
                                    }
                                })),
                        ),
                ),
        );

        match &self.mcp_state {
            McpLoadState::Loading => {
                container = container.child(
                    div()
                        .px_3()
                        .py_2()
                        .rounded_lg()
                        .bg(cx.theme().background)
                        .border_1()
                        .border_color(cx.theme().border)
                        .text_xs()
                        .text_color(cx.theme().muted_foreground)
                        .child("Loading MCP servers..."),
                );
            }
            McpLoadState::Failed(err) => {
                container = container.child(
                    div()
                        .px_3()
                        .py_2()
                        .rounded_lg()
                        .bg(cx.theme().background)
                        .border_1()
                        .border_color(cx.theme().danger)
                        .text_xs()
                        .text_color(cx.theme().danger_foreground)
                        .child(format!("Failed to load MCP status: {}", err)),
                );
            }
            McpLoadState::Idle | McpLoadState::Ready => {}
        }

        if self.mcp_show_form {
            container = container.child(self.render_mcp_form(cx));
        }

        let mut servers_card = Self::section_card(cx).child(
            div()
                .h_flex()
                .items_center()
                .justify_between()
                .gap_2()
                .child(
                    div()
                        .h_flex()
                        .items_center()
                        .gap_2()
                        .child(
                            div()
                                .text_xs()
                                .font_semibold()
                                .text_color(cx.theme().foreground)
                                .child("Configured Servers"),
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
                                .child(format!("{}", self.mcp_servers.len())),
                        ),
                )
                .when_some(self.mcp_busy_server.clone(), |d, name| {
                    d.child(
                        div()
                            .text_size(px(11.))
                            .text_color(cx.theme().muted_foreground)
                            .child(format!("Authorizing {}...", name)),
                    )
                }),
        );
        if self.mcp_servers.is_empty() {
            servers_card = servers_card.child(
                div()
                    .py_1()
                    .text_xs()
                    .text_color(cx.theme().muted_foreground)
                    .child("No MCP servers configured yet. Use Add Server to register a local command or remote HTTP/SSE endpoint."),
            );
        } else {
            let total = self.mcp_servers.len();
            let mut list = div().v_flex().w_full();
            for (idx, item) in self.mcp_servers.iter().enumerate() {
                list = list.child(self.render_mcp_server_row(item, idx, idx + 1 < total, cx));
            }
            servers_card = servers_card.child(list);
        }
        container = container.child(servers_card);

        let mut tools_card = Self::section_card(cx).child(
            div()
                .h_flex()
                .items_center()
                .gap_2()
                .child(
                    div()
                        .text_xs()
                        .font_semibold()
                        .text_color(cx.theme().foreground)
                        .child("Discovered Tools"),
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
                        .child(format!("{}", self.mcp_tools.len())),
                ),
        );
        if self.mcp_tools.is_empty() {
            tools_card = tools_card.child(
                div()
                    .text_xs()
                    .text_color(cx.theme().muted_foreground)
                    .child("No tools discovered yet. Connected MCP servers expose their tools here."),
            );
        } else {
            let total = self.mcp_tools.len();
            let mut list = div().v_flex().w_full();
            for (idx, tool) in self.mcp_tools.iter().enumerate() {
                list = list.child(
                    div()
                        .v_flex()
                        .w_full()
                        .gap_1()
                        .py_2()
                        .when(idx + 1 < total, |d| {
                            d.border_b_1().border_color(cx.theme().border)
                        })
                        .child(
                            div()
                                .h_flex()
                                .items_center()
                                .gap_2()
                                .child(
                                    div()
                                        .text_size(px(11.))
                                        .font_family(cx.theme().mono_font_family.clone())
                                        .text_color(cx.theme().foreground)
                                        .child(tool.remote_name.clone()),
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
                                        .text_color(cx.theme().secondary_foreground)
                                        .child(tool.server.clone()),
                                ),
                        )
                        .when(!tool.description.trim().is_empty(), |d| {
                            d.child(
                                div()
                                    .text_xs()
                                    .text_color(cx.theme().secondary_foreground)
                                    .child(tool.description.clone()),
                            )
                        }),
                );
            }
            tools_card = tools_card.child(list);
        }
        container = container.child(tools_card);

        let mut resources_card = Self::section_card(cx).child(
            div()
                .h_flex()
                .items_center()
                .gap_2()
                .child(
                    div()
                        .text_xs()
                        .font_semibold()
                        .text_color(cx.theme().foreground)
                        .child("MCP Resources"),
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
                        .child(format!("{}", self.mcp_resources.len())),
                ),
        );
        if self.mcp_resources.is_empty() {
            resources_card = resources_card.child(
                div()
                    .text_xs()
                    .text_color(cx.theme().muted_foreground)
                    .child("No resources exposed by connected MCP servers."),
            );
        } else {
            let total = self.mcp_resources.len();
            let mut list = div().v_flex().w_full();
            for (idx, res) in self.mcp_resources.iter().enumerate() {
                let loading = self.mcp_resource_loading.as_deref() == Some(res.key.as_str());
                let res_for_click = res.clone();
                let mut meta = format!("{} · {}", res.server, res.uri);
                if !res.mime_type.trim().is_empty() {
                    meta = format!("{} · {}", meta, res.mime_type);
                }
                list = list.child(
                    div()
                        .h_flex()
                        .items_center()
                        .justify_between()
                        .gap_3()
                        .py_2()
                        .when(idx + 1 < total, |d| {
                            d.border_b_1().border_color(cx.theme().border)
                        })
                        .child(
                            div()
                                .v_flex()
                                .flex_1()
                                .min_w_0()
                                .gap_1()
                                .child(
                                    div()
                                        .text_xs()
                                        .font_semibold()
                                        .text_color(cx.theme().foreground)
                                        .truncate()
                                        .child(res.name.clone()),
                                )
                                .child(
                                    div()
                                        .text_size(px(11.))
                                        .font_family(cx.theme().mono_font_family.clone())
                                        .text_color(cx.theme().muted_foreground)
                                        .truncate()
                                        .child(meta),
                                )
                                .when(!res.description.trim().is_empty(), |d| {
                                    d.child(
                                        div()
                                            .text_size(px(11.))
                                            .text_color(cx.theme().secondary_foreground)
                                            .child(res.description.clone()),
                                    )
                                }),
                        )
                        .child(
                            Button::new(SharedString::from(format!("ws-mcp-res-preview-{}", idx)))
                                .icon(Icon::new(IconName::Eye).xsmall())
                                .label(if loading { "Reading..." } else { "Preview" })
                                .secondary()
                                .small()
                                .rounded(ButtonRounded::Size(px(999.)))
                                .px_3()
                                .disabled(loading)
                                .on_click(cx.listener(move |this, _, _, cx| {
                                    this.read_mcp_resource(res_for_click.clone(), cx);
                                })),
                        ),
                );
            }
            resources_card = resources_card.child(list);
        }
        if let Some((label, text)) = self.mcp_resource_preview.clone() {
            let copy_text = text.clone();
            resources_card = resources_card.child(
                div()
                    .v_flex()
                    .w_full()
                    .gap_2()
                    .p_3()
                    .rounded_lg()
                    .bg(cx.theme().background)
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
                                    .text_xs()
                                    .font_semibold()
                                    .text_color(cx.theme().foreground)
                                    .truncate()
                                    .child(label),
                            )
                            .child(
                                div()
                                    .h_flex()
                                    .items_center()
                                    .gap_1()
                                    .flex_shrink_0()
                                    .child(
                                        Button::new("ws-mcp-preview-copy")
                                            .icon(Icon::new(IconName::Copy).xsmall())
                                            .label("Copy")
                                            .ghost()
                                            .small()
                                            .rounded(ButtonRounded::Size(px(999.)))
                                            .px_3()
                                            .on_click(cx.listener(move |this, _, _, cx| {
                                                cx.write_to_clipboard(ClipboardItem::new_string(
                                                    copy_text.clone(),
                                                ));
                                                this.set_banner(
                                                    true,
                                                    "Copied resource preview to clipboard.",
                                                    cx,
                                                );
                                            })),
                                    )
                                    .child(
                                        Button::new("ws-mcp-preview-close")
                                            .icon(Icon::new(IconName::Close).xsmall())
                                            .ghost()
                                            .small()
                                            .rounded(ButtonRounded::Size(px(999.)))
                                            .on_click(cx.listener(|this, _, _, cx| {
                                                this.mcp_resource_preview = None;
                                                cx.notify();
                                            })),
                                    ),
                            ),
                    )
                    .child(
                        div()
                            .max_h(px(220.))
                            .overflow_y_scrollbar()
                            .text_size(px(11.))
                            .font_family(cx.theme().mono_font_family.clone())
                            .text_color(cx.theme().secondary_foreground)
                            .child(text),
                    ),
            );
        }
        container.child(resources_card)
    }
}

impl Render for WorkspaceSettingsModal {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let ws_label: SharedString = if self.workspace_dir.trim().is_empty() {
            "No workspace folder open".into()
        } else {
            self.workspace_dir.clone().into()
        };
        let card_width = match self.active_tab {
            WorkspaceSettingsTab::General => 540.,
            WorkspaceSettingsTab::Mcp => 840.,
        };
        let tabs = [
            (WorkspaceSettingsTab::General, "General", IconName::Settings2),
            (WorkspaceSettingsTab::Mcp, "MCP Servers", IconName::Network),
        ];

        let tabs_bar = div()
            .h_flex()
            .items_center()
            .gap_1p5()
            .p_1()
            .rounded_full()
            .bg(cx.theme().background)
            .border_1()
            .border_color(cx.theme().border)
            .flex_shrink_0()
            .children(tabs.into_iter().map(|(tab, label, icon)| {
                let active = self.active_tab == tab;
                div()
                    .id(SharedString::from(format!("ws-settings-tab-{}", label)))
                    .h_flex()
                    .flex_1()
                    .items_center()
                    .justify_center()
                    .gap_2()
                    .h(px(32.))
                    .px_3p5()
                    .rounded_full()
                    .cursor_pointer()
                    .text_xs()
                    .when(active, |d| {
                        d.bg(cx.theme().secondary)
                            .border_1()
                            .border_color(cx.theme().input)
                            .text_color(cx.theme().foreground)
                            .font_semibold()
                    })
                    .when(!active, |d| {
                        d.text_color(cx.theme().secondary_foreground)
                            .hover(|s| s.bg(cx.theme().list_hover).text_color(cx.theme().foreground))
                    })
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.active_tab = tab;
                        this.status_message = None;
                        if tab == WorkspaceSettingsTab::Mcp && this.mcp_state == McpLoadState::Idle {
                            this.load_mcp(cx);
                        }
                        cx.notify();
                    }))
                    .child(Icon::new(icon).xsmall())
                    .child(label)
            }));

        modal_backdrop()
            .id("workspace-settings-backdrop")
            .on_click(cx.listener(|_, _, _, cx| {
                cx.emit(WorkspaceSettingsEvent::CloseRequested);
            }))
            .child(
                popup_card(card_width, cx)
                    .id("workspace-settings-card")
                    .on_click(|_, _, cx| {
                        cx.stop_propagation();
                    })
                    .child(
                        div()
                            .h_flex()
                            .w_full()
                            .items_center()
                            .justify_between()
                            .flex_shrink_0()
                            .child(popup_header("Workspace Settings", ws_label, cx))
                            .child(
                                Button::new("workspace-settings-close")
                                    .icon(IconName::Close)
                                    .ghost()
                                    .small()
                                    .rounded(ButtonRounded::Large)
                                    .on_click(cx.listener(|_, _, _, cx| {
                                        cx.emit(WorkspaceSettingsEvent::CloseRequested);
                                    })),
                            ),
                    )
                    .child(tabs_bar)
                    .when_some(self.status_message.clone(), |this, (ok, msg)| {
                        this.child(
                            div()
                                .h_flex()
                                .flex_shrink_0()
                                .items_center()
                                .justify_between()
                                .gap_2()
                                .px_3()
                                .py_2()
                                .rounded_lg()
                                .bg(cx.theme().background)
                                .border_1()
                                .border_color(if ok {
                                    cx.theme().input
                                } else {
                                    cx.theme().danger
                                })
                                .child(
                                    div()
                                        .flex_1()
                                        .min_w_0()
                                        .text_xs()
                                        .text_color(if ok {
                                            cx.theme().foreground
                                        } else {
                                            cx.theme().danger_foreground
                                        })
                                        .child(msg),
                                )
                                .child(
                                    Button::new("ws-banner-close")
                                        .icon(Icon::new(IconName::Close).xsmall())
                                        .ghost()
                                        .xsmall()
                                        .on_click(cx.listener(|this, _, _, cx| {
                                            this.status_message = None;
                                            cx.notify();
                                        })),
                                ),
                        )
                    })
                    .child(
                        div()
                            .flex_1()
                            .min_h_0()
                            .overflow_hidden()
                            .child(
                                div()
                                    .v_flex()
                                    .size_full()
                                    .pr_1()
                                    .overflow_y_scrollbar()
                                    .child(match self.active_tab {
                                        WorkspaceSettingsTab::General => {
                                            self.render_general_tab(cx).into_any_element()
                                        }
                                        WorkspaceSettingsTab::Mcp => {
                                            self.render_mcp_tab(cx).into_any_element()
                                        }
                                    }),
                            ),
                    ),
            )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_save_and_load_busy_turn_mode_preserves_other_keys() {
        let dir =
            std::env::temp_dir().join(format!("arunika_ws_settings_ui_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("arunika.json"), r#"{"theme":"dark"}"#).unwrap();
        let ws = dir.to_string_lossy().to_string();
        assert_eq!(load_busy_turn_mode(&ws), "queue");
        save_busy_turn_mode(&ws, "interrupt").unwrap();
        assert_eq!(load_busy_turn_mode(&ws), "interrupt");
        let saved: Value =
            serde_json::from_str(&std::fs::read_to_string(dir.join("arunika.json")).unwrap())
                .unwrap();
        assert_eq!(saved["theme"], "dark");
        assert_eq!(saved["busyTurnMode"], "interrupt");
        let _ = std::fs::remove_dir_all(&dir);
    }
}
