pub mod mcp_model;

use crate::components::{icon_pill_button, rounded_input_box};
use crate::engine_bridge::EngineBridge;
use crate::shell::{EDITABLE_SHORTCUTS, apply_shell_keybindings};
use crate::ui_state::{
    find_shortcut_conflict, format_shortcut_binding, format_shortcut_display, load_shortcuts,
    save_shortcuts,
};
use crate::pages::settings::model::{
    DEFAULT_PAIRING_TTL_SECS, MAX_PAIRING_ATTEMPTS, PairedDeviceItem, PairingChallengeItem,
    RemoteAccessStatusItem, default_pairing_scopes, format_pairing_countdown,
    format_pairing_timestamp, pairing_attempts_label, pairing_create_payload, pairing_revoke_path,
    pairing_scope_catalog, pairing_ttl_presets, parse_pairing_challenge, parse_pairing_summary,
    parse_remote_access_status, remote_access_state_label, scope_label,
};
use crate::theme::tabular_nums;
use gpui_kit::assets::IconName as AssetIcon;
use gpui_kit::component::button::{Button, ButtonRounded, ButtonVariants as _};
use gpui_kit::component::checkbox::Checkbox;
use gpui_kit::component::input::{InputState, Textarea, TextareaState};
use gpui_kit::component::scroll::ScrollableElement as _;
use gpui_kit::component::switch::Switch;
use gpui_kit::component::{
    ActiveTheme as _, Disableable as _, Icon, IconName, Sizable as _, StyledExt as _,
};
use gpui_kit::{
    AppContext as _, ClipboardItem, Context, Entity, EventEmitter, InteractiveElement as _,
    IntoElement, ParentElement as _, Render, SharedString, StatefulInteractiveElement as _,
    Styled as _, Subscription, Window, div, prelude::FluentBuilder as _, px,
};
use mcp_model::{
    DEFAULT_MCP_TIMEOUT_MS, McpResourceItem, McpServerConfigItem, McpServerItem, McpToolItem,
    McpTransportKind, encode_mcp_path_segment, format_command_line, format_key_value_lines,
    format_resource_preview, mcp_remove_patch, mcp_status_label, mcp_toggle_patch,
    mcp_upsert_patch, merge_mcp_servers, parse_mcp_resources, parse_mcp_settings, parse_mcp_status,
    validate_mcp_form, validate_mcp_server_name,
};
use serde_json::{Value, json};
use std::collections::{BTreeMap, HashMap};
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
    Pairing,
    Shortcuts,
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
    graph_semantic_enabled: bool,
    graph_semantic_preview: Option<(usize, usize)>,
    graph_semantic_busy: bool,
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

    pairing_state: McpLoadState,
    pairing_challenges: Vec<PairingChallengeItem>,
    pairing_devices: Vec<PairedDeviceItem>,
    pairing_code_challenge: Option<PairingChallengeItem>,
    pairing_seq: u64,
    pairing_busy: bool,
    pairing_label_input: Entity<InputState>,
    pairing_ttl_secs: u64,
    pairing_scopes: Vec<String>,
    pairing_revoke_confirm: Option<String>,
    remote_status: Option<RemoteAccessStatusItem>,
    remote_disable_confirm: bool,
    remote_busy: bool,
    shortcut_overrides: BTreeMap<String, String>,
    recording_shortcut_id: Option<&'static str>,
    _shortcut_interceptor: Subscription,
}

fn config_path_for_workspace(workspace_dir: &str) -> Option<PathBuf> {
    let trimmed = workspace_dir.trim();
    if trimmed.is_empty() {
        return None;
    }
    Some(PathBuf::from(trimmed).join(".arunika").join("arunika.json"))
}

fn legacy_config_path_for_workspace(workspace_dir: &str) -> Option<PathBuf> {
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
    let raw = std::fs::read_to_string(&path).or_else(|_| {
        legacy_config_path_for_workspace(workspace_dir)
            .ok_or_else(|| std::io::Error::new(std::io::ErrorKind::NotFound, "missing"))
            .and_then(std::fs::read_to_string)
    });
    let Ok(raw) = raw else {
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
    } else if let Some(legacy) = legacy_config_path_for_workspace(workspace_dir) {
        std::fs::read_to_string(&legacy)
            .ok()
            .and_then(|raw| serde_json::from_str::<Value>(&raw).ok())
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
        let shortcut_overrides = load_shortcuts();
        let weak = cx.entity().downgrade();
        let shortcut_interceptor = cx.intercept_keystrokes(move |event, window, cx| {
            let Some(entity) = weak.upgrade() else {
                return;
            };
            let Some(target_id) = entity.read(cx).recording_shortcut_id else {
                return;
            };
            window.prevent_default();
            cx.stop_propagation();
            let ks = &event.keystroke;
            if ks.key.eq_ignore_ascii_case("escape")
                && !ks.modifiers.control
                && !ks.modifiers.alt
                && !ks.modifiers.shift
                && !ks.modifiers.platform
            {
                entity.update(cx, |this, cx| {
                    this.recording_shortcut_id = None;
                    cx.notify();
                });
                return;
            }
            let Some(binding) = format_shortcut_binding(
                &ks.key,
                ks.modifiers.control,
                ks.modifiers.alt,
                ks.modifiers.shift,
                ks.modifiers.platform,
            ) else {
                return;
            };
            let updated = entity.update(cx, |this, cx| {
                this.record_shortcut(target_id, binding, cx)
            });
            if let Some(overrides) = updated {
                apply_shell_keybindings(cx, &overrides);
            }
        });
        let mut modal = Self {
            engine,
            workspace_dir,
            active_tab: WorkspaceSettingsTab::General,
            busy_turn_mode,
            graph_semantic_enabled: false,
            graph_semantic_preview: None,
            graph_semantic_busy: false,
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
            pairing_state: McpLoadState::Idle,
            pairing_challenges: Vec::new(),
            pairing_devices: Vec::new(),
            pairing_code_challenge: None,
            pairing_seq: 0,
            pairing_busy: false,
            pairing_label_input: cx
                .new(|cx| InputState::new(window, cx).placeholder("e.g. My Phone")),
            pairing_ttl_secs: DEFAULT_PAIRING_TTL_SECS,
            pairing_scopes: default_pairing_scopes(),
            pairing_revoke_confirm: None,
            remote_status: None,
            remote_disable_confirm: false,
            remote_busy: false,
            shortcut_overrides,
            recording_shortcut_id: None,
            _shortcut_interceptor: shortcut_interceptor,
        };
        if !modal.workspace_dir.trim().is_empty() {
            modal.load_graph_semantic_state(cx);
        }
        modal
    }

    fn load_graph_semantic_state(&mut self, cx: &mut Context<Self>) {
        let eng = self.engine.clone();
        let ws = self.workspace_dir.clone();
        let cfg_path = format!(
            "/api/graph/config?workspace={}",
            crate::pages::knowledge::model::encode_dir_query(&ws)
        );
        let prev_body = json!({ "workspace": ws });
        cx.spawn(async move |this, cx| {
            let cfg_res = eng.dispatch_json("GET", &cfg_path, Value::Null).await;
            let prev_res = eng
                .dispatch_json("POST", "/api/graph/semantic/preview", prev_body)
                .await;
            _ = this.update(cx, |modal, cx| {
                if let Ok(v) = cfg_res {
                    modal.graph_semantic_enabled = v
                        .pointer("/config/graph_semantic_enabled")
                        .and_then(|x| x.as_bool())
                        .unwrap_or(false);
                }
                if let Ok(v) = prev_res {
                    if v.get("ok").and_then(|x| x.as_bool()) == Some(true) {
                        let fc = v.get("fileCount").and_then(|x| x.as_u64()).unwrap_or(0) as usize;
                        let cc = v.get("charCount").and_then(|x| x.as_u64()).unwrap_or(0) as usize;
                        modal.graph_semantic_preview = Some((fc, cc));
                    }
                }
                cx.notify();
            });
        })
        .detach();
    }

    fn toggle_graph_semantic(&mut self, enabled: bool, cx: &mut Context<Self>) {
        self.graph_semantic_enabled = enabled;
        let eng = self.engine.clone();
        let body = json!({
            "workspace": self.workspace_dir,
            "graph_semantic_enabled": enabled
        });
        cx.spawn(async move |this, cx| {
            let res = eng.dispatch_json("POST", "/api/graph/config", body).await;
            _ = this.update(cx, |modal, cx| {
                match res {
                    Ok(v) if v.get("ok").and_then(|x| x.as_bool()) == Some(true) => {
                        modal.set_banner(true, "Saved graph.config.json", cx);
                    }
                    Ok(v) => {
                        let err = v
                            .get("error")
                            .and_then(|x| x.as_str())
                            .unwrap_or("Failed to save graph.config.json");
                        modal.set_banner(false, err.to_string(), cx);
                    }
                    Err(e) => modal.set_banner(false, e, cx),
                }
            });
        })
        .detach();
        cx.notify();
    }

    fn run_graph_semantic(&mut self, cx: &mut Context<Self>) {
        if self.graph_semantic_busy || !self.graph_semantic_enabled {
            return;
        }
        self.graph_semantic_busy = true;
        cx.notify();
        let eng = self.engine.clone();
        let body = json!({ "workspace": self.workspace_dir });
        cx.spawn(async move |this, cx| {
            let res = eng
                .dispatch_json("POST", "/api/graph/semantic/run", body)
                .await;
            _ = this.update(cx, |modal, cx| {
                modal.graph_semantic_busy = false;
                match res {
                    Ok(v) if v.get("ok").and_then(|x| x.as_bool()) == Some(true) => {
                        let kept = v
                            .pointer("/stats/entitiesKept")
                            .and_then(|x| x.as_u64())
                            .unwrap_or(0);
                        let dropped = v
                            .pointer("/stats/entitiesDroppedEvidence")
                            .and_then(|x| x.as_u64())
                            .unwrap_or(0);
                        modal.set_banner(
                            true,
                            format!("Semantic done: {kept} kept, {dropped} dropped"),
                            cx,
                        );
                    }
                    Ok(v) => {
                        let err = v
                            .get("error")
                            .and_then(|x| x.as_str())
                            .unwrap_or("Semantic extraction failed");
                        modal.set_banner(false, err.to_string(), cx);
                    }
                    Err(e) => modal.set_banner(false, e, cx),
                }
            });
        })
        .detach();
    }

    fn clear_graph_semantic(&mut self, cx: &mut Context<Self>) {
        let eng = self.engine.clone();
        let body = json!({ "workspace": self.workspace_dir });
        cx.spawn(async move |this, cx| {
            let res = eng
                .dispatch_json("POST", "/api/graph/semantic/clear", body)
                .await;
            _ = this.update(cx, |modal, cx| match res {
                Ok(v) if v.get("ok").and_then(|x| x.as_bool()) == Some(true) => {
                    modal.set_banner(true, "Cleared semantic cache", cx);
                }
                Ok(v) => {
                    let err = v
                        .get("error")
                        .and_then(|x| x.as_str())
                        .unwrap_or("Failed to clear semantic cache");
                    modal.set_banner(false, err.to_string(), cx);
                }
                Err(e) => modal.set_banner(false, e, cx),
            });
        })
        .detach();
    }

    fn set_banner(&mut self, ok: bool, msg: impl Into<SharedString>, cx: &mut Context<Self>) {
        self.status_message = Some((ok, msg.into()));
        cx.notify();
    }

    fn select_mode(&mut self, mode: &str, cx: &mut Context<Self>) {
        self.busy_turn_mode = mode.to_string();
        match save_busy_turn_mode(&self.workspace_dir, mode) {
            Ok(()) => {
                self.set_banner(true, "Saved to .arunika/arunika.json", cx);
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
                rust_i18n::t!("ws_settings.general.queue_title").to_string(),
                rust_i18n::t!("ws_settings.general.queue_desc").to_string(),
            ),
            (
                "steer",
                rust_i18n::t!("ws_settings.general.steer_title").to_string(),
                rust_i18n::t!("ws_settings.general.steer_desc").to_string(),
            ),
            (
                "interrupt",
                rust_i18n::t!("ws_settings.general.interrupt_title").to_string(),
                rust_i18n::t!("ws_settings.general.interrupt_desc").to_string(),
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
                    .child(rust_i18n::t!("ws_settings.general.busy_heading").to_string()),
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
                                        .child(rust_i18n::t!("ws_settings.general.active").to_string()),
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
            .child(
                div()
                    .v_flex()
                    .gap_2()
                    .mt_3()
                    .p_3()
                    .rounded(px(8.))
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
                                    .v_flex()
                                    .gap_0p5()
                                    .flex_1()
                                    .min_w_0()
                                    .child(
                                        div()
                                            .text_xs()
                                            .font_semibold()
                                            .text_color(cx.theme().foreground)
                                            .child(rust_i18n::t!("ws_settings.general.graph_semantic_heading").to_string()),
                                    )
                                    .child(
                                        div()
                                            .text_xs()
                                            .text_color(cx.theme().muted_foreground)
                                            .child(rust_i18n::t!("ws_settings.general.graph_semantic_desc").to_string()),
                                    ),
                            )
                            .child(
                                Switch::new("ws-graph-semantic-toggle")
                                    .checked(self.graph_semantic_enabled)
                                    .on_change(cx.listener(|this, checked, _, cx| {
                                        this.toggle_graph_semantic(*checked, cx);
                                    })),
                            ),
                    )
                    .when_some(self.graph_semantic_preview, |d, (files, chars)| {
                        d.child(
                            div()
                                .text_xs()
                                .text_color(cx.theme().muted_foreground)
                                .font_features(tabular_nums())
                                .child(
                                    rust_i18n::t!(
                                        "ws_settings.general.graph_semantic_preview",
                                        files = files,
                                        chars = chars
                                    )
                                    .to_string(),
                                ),
                        )
                    })
                    .child(
                        div()
                            .h_flex()
                            .items_center()
                            .gap_2()
                            .child(
                                Button::new("ws-graph-semantic-run")
                                    .label(if self.graph_semantic_busy {
                                        rust_i18n::t!("ws_settings.general.graph_semantic_running").to_string()
                                    } else {
                                        rust_i18n::t!("ws_settings.general.graph_semantic_run").to_string()
                                    })
                                    .primary()
                                    .xsmall()
                                    .disabled(!self.graph_semantic_enabled || self.graph_semantic_busy)
                                    .on_click(cx.listener(|this, _, _, cx| {
                                        this.run_graph_semantic(cx);
                                    })),
                            )
                            .child(
                                Button::new("ws-graph-semantic-clear")
                                    .label(rust_i18n::t!("ws_settings.general.graph_semantic_clear").to_string())
                                    .ghost()
                                    .xsmall()
                                    .on_click(cx.listener(|this, _, _, cx| {
                                        this.clear_graph_semantic(cx);
                                    })),
                            ),
                    ),
            )
    }

    fn render_mcp_form(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let is_editing = self.mcp_editing_name.is_some();
        let is_local = self.mcp_form_mode == McpTransportKind::Local;
        let mode_local = Button::new("ws-mcp-mode-local")
            .label(rust_i18n::t!("ws_settings.mcp.mode_local").to_string())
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
            .label(rust_i18n::t!("ws_settings.mcp.mode_remote").to_string())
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
            rust_i18n::t!("ws_settings.mcp.env_vars").to_string()
        } else {
            rust_i18n::t!("ws_settings.mcp.http_headers").to_string()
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
                                rust_i18n::t!("ws_settings.mcp.edit_server").to_string()
                            } else {
                                rust_i18n::t!("ws_settings.mcp.add_server").to_string()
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
                            .child(rust_i18n::t!("ws_settings.mcp.server_name").to_string()),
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
                                .child(rust_i18n::t!("ws_settings.mcp.command_args").to_string()),
                        )
                        .child(rounded_input_box(&self.mcp_form_command_input, cx))
                        .child(
                            div()
                                .text_size(px(11.))
                                .text_color(cx.theme().muted_foreground)
                                .child(rust_i18n::t!("ws_settings.mcp.command_hint").to_string()),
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
                                .child(rust_i18n::t!("ws_settings.mcp.remote_url").to_string()),
                        )
                        .child(rounded_input_box(&self.mcp_form_url_input, cx))
                        .child(
                            div()
                                .text_size(px(11.))
                                .text_color(cx.theme().muted_foreground)
                                .child(rust_i18n::t!("ws_settings.mcp.remote_url_hint").to_string()),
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
                                    .child(rust_i18n::t!("ws_settings.mcp.timeout_ms").to_string()),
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
                                    .child(rust_i18n::t!("ws_settings.mcp.enable_immediately").to_string()),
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
                            .label(rust_i18n::t!("ws_settings.mcp.cancel").to_string())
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
                            .label(rust_i18n::t!("ws_settings.mcp.save_server").to_string())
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
                                    .child(rust_i18n::t!("ws_settings.mcp.tools_count", count = item.tools.len()).to_string()),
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
                                    .label(rust_i18n::t!("ws_settings.mcp.edit").to_string())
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
                                        .label(rust_i18n::t!("ws_settings.mcp.disconnect").to_string())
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
                                        .label(if busy {
                                            rust_i18n::t!("ws_settings.mcp.waiting").to_string()
                                        } else {
                                            rust_i18n::t!("ws_settings.mcp.oauth_login").to_string()
                                        })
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
                                    .label(rust_i18n::t!("ws_settings.mcp.remove").to_string())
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
                                .child(rust_i18n::t!("ws_settings.mcp.confirm_remove_msg", name = name_confirm).to_string()),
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
                                    .label(rust_i18n::t!("ws_settings.mcp.cancel").to_string())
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
                                    .label(rust_i18n::t!("ws_settings.mcp.confirm_remove").to_string())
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
                                .child(rust_i18n::t!("ws_settings.mcp.title").to_string()),
                        )
                        .child(
                            div()
                                .text_xs()
                                .text_color(cx.theme().muted_foreground)
                                .child(rust_i18n::t!("ws_settings.mcp.subtitle").to_string()),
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
                                .label(rust_i18n::t!("ws_settings.mcp.refresh").to_string())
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
                                    rust_i18n::t!("ws_settings.mcp.close_form").to_string()
                                } else {
                                    rust_i18n::t!("ws_settings.mcp.add_server").to_string()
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
                        .child(rust_i18n::t!("ws_settings.mcp.loading_servers").to_string()),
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
                        .child(rust_i18n::t!("ws_settings.mcp.load_failed", err = err).to_string()),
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
                                .child(rust_i18n::t!("ws_settings.mcp.configured_servers").to_string()),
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
                            .child(rust_i18n::t!("ws_settings.mcp.authorizing", name = name).to_string()),
                    )
                }),
        );
        if self.mcp_servers.is_empty() {
            servers_card = servers_card.child(
                div()
                    .py_1()
                    .text_xs()
                    .text_color(cx.theme().muted_foreground)
                    .child(rust_i18n::t!("ws_settings.mcp.no_servers").to_string()),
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
                        .child(rust_i18n::t!("ws_settings.mcp.discovered_tools").to_string()),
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
                    .child(rust_i18n::t!("ws_settings.mcp.no_tools").to_string()),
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
                        .child(rust_i18n::t!("ws_settings.mcp.resources").to_string()),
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
                    .child(rust_i18n::t!("ws_settings.mcp.no_resources").to_string()),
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
                                .label(if loading {
                                    rust_i18n::t!("ws_settings.mcp.reading").to_string()
                                } else {
                                    rust_i18n::t!("ws_settings.mcp.preview").to_string()
                                })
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
                                            .label(rust_i18n::t!("ws_settings.mcp.copy").to_string())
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
                                                    rust_i18n::t!("ws_settings.mcp.copied_preview").to_string(),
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

    fn load_pairing(&mut self, cx: &mut Context<Self>) {
        self.pairing_state = McpLoadState::Loading;
        self.pairing_seq = self.pairing_seq.wrapping_add(1);
        let seq = self.pairing_seq;
        cx.notify();
        let engine = self.engine.clone();
        cx.spawn(async move |this, cx| {
            let pairing_res = engine.dispatch_json("GET", "/api/pairing", Value::Null).await;
            let remote_res = engine
                .dispatch_json("GET", "/api/remote-access", Value::Null)
                .await;
            let _ = this.update(cx, |page, cx| {
                if page.pairing_seq != seq {
                    return;
                }
                if let Ok(rv) = remote_res {
                    page.remote_status = Some(parse_remote_access_status(&rv));
                }
                match pairing_res {
                    Ok(v) => {
                        let mut summary = parse_pairing_summary(&v);
                        if let Some(cached) = page.pairing_code_challenge.clone() {
                            if let Some(ch) =
                                summary.challenges.iter_mut().find(|c| c.id == cached.id)
                            {
                                ch.code = cached.code.clone();
                                page.pairing_code_challenge = Some(ch.clone());
                            } else {
                                page.pairing_code_challenge = None;
                            }
                        }
                        page.pairing_challenges = summary.challenges;
                        page.pairing_devices = summary.devices;
                        page.pairing_state = McpLoadState::Ready;
                    }
                    Err(e) => {
                        page.pairing_state = McpLoadState::Failed(e.into());
                    }
                }
                cx.notify();
            });
        })
        .detach();
    }

    fn create_pairing_challenge(&mut self, cx: &mut Context<Self>) {
        if self.pairing_busy {
            return;
        }
        let label = self.pairing_label_input.read(cx).value().to_string();
        let payload =
            match pairing_create_payload(&label, &self.pairing_scopes, self.pairing_ttl_secs) {
                Ok(p) => p,
                Err(e) => {
                    self.set_banner(false, e, cx);
                    return;
                }
            };
        self.pairing_busy = true;
        self.pairing_revoke_confirm = None;
        cx.notify();
        let engine = self.engine.clone();
        cx.spawn(async move |this, cx| {
            let res = engine.dispatch_json("POST", "/api/pairing", payload).await;
            let _ = this.update(cx, |page, cx| {
                page.pairing_busy = false;
                match res {
                    Ok(v) => {
                        if let Some(ch) = parse_pairing_challenge(&v) {
                            page.pairing_seq = page.pairing_seq.wrapping_add(1);
                            page.pairing_challenges.retain(|c| c.id != ch.id);
                            page.pairing_challenges.insert(0, ch.clone());
                            page.pairing_code_challenge = Some(ch.clone());
                            page.pairing_state = McpLoadState::Ready;
                            if let Some(status) = page.remote_status.as_mut() {
                                status.pending_challenges_count = page.pairing_challenges.len();
                            }
                            page.set_banner(
                                true,
                                rust_i18n::t!("ws_settings.pairing.gen_ok", label = ch.label).to_string(),
                                cx,
                            );
                        } else {
                            page.set_banner(false, rust_i18n::t!("ws_settings.pairing.gen_unexpected").to_string(), cx);
                        }
                    }
                    Err(e) => {
                        page.set_banner(
                            false,
                            rust_i18n::t!("ws_settings.pairing.gen_fail", err = e).to_string(),
                            cx,
                        );
                    }
                }
                cx.notify();
            });
        })
        .detach();
    }

    fn cancel_pairing_challenge(&mut self, id: String, cx: &mut Context<Self>) {
        if self.pairing_busy {
            return;
        }
        self.pairing_busy = true;
        cx.notify();
        let engine = self.engine.clone();
        let path = pairing_revoke_path(&id);
        cx.spawn(async move |this, cx| {
            let res = engine.dispatch_json("DELETE", &path, Value::Null).await;
            let _ = this.update(cx, |page, cx| {
                page.pairing_busy = false;
                match res {
                    Ok(_) => {
                        page.pairing_seq = page.pairing_seq.wrapping_add(1);
                        page.pairing_challenges.retain(|c| c.id != id);
                        if page
                            .pairing_code_challenge
                            .as_ref()
                            .map(|c| c.id == id)
                            .unwrap_or(false)
                        {
                            page.pairing_code_challenge = None;
                        }
                        if let Some(status) = page.remote_status.as_mut() {
                            status.pending_challenges_count = page.pairing_challenges.len();
                        }
                        page.set_banner(true, rust_i18n::t!("ws_settings.pairing.cancel_ok").to_string(), cx);
                    }
                    Err(e) => {
                        page.set_banner(
                            false,
                            rust_i18n::t!("ws_settings.pairing.cancel_fail", err = e).to_string(),
                            cx,
                        );
                    }
                }
                cx.notify();
            });
        })
        .detach();
    }

    fn revoke_paired_device(&mut self, id: String, cx: &mut Context<Self>) {
        if self.pairing_busy {
            return;
        }
        let name = self
            .pairing_devices
            .iter()
            .find(|d| d.id == id)
            .map(|d| d.name.clone())
            .unwrap_or_else(|| id.clone());
        self.pairing_busy = true;
        self.pairing_revoke_confirm = None;
        cx.notify();
        let engine = self.engine.clone();
        let path = pairing_revoke_path(&id);
        cx.spawn(async move |this, cx| {
            let res = engine.dispatch_json("DELETE", &path, Value::Null).await;
            let _ = this.update(cx, |page, cx| {
                page.pairing_busy = false;
                match res {
                    Ok(_) => {
                        page.pairing_seq = page.pairing_seq.wrapping_add(1);
                        if let Some(dev) = page.pairing_devices.iter_mut().find(|d| d.id == id) {
                            dev.revoked = true;
                        }
                        if let Some(status) = page.remote_status.as_mut() {
                            status.paired_devices_count =
                                page.pairing_devices.iter().filter(|d| !d.revoked).count();
                        }
                        page.set_banner(true, rust_i18n::t!("ws_settings.pairing.revoke_ok", name = name).to_string(), cx);
                    }
                    Err(e) => {
                        page.set_banner(false, rust_i18n::t!("ws_settings.pairing.revoke_fail", err = e).to_string(), cx);
                    }
                }
                cx.notify();
            });
        })
        .detach();
    }

    fn disable_remote_access(&mut self, cx: &mut Context<Self>) {
        if self.remote_busy {
            return;
        }
        self.remote_busy = true;
        cx.notify();
        let engine = self.engine.clone();
        cx.spawn(async move |this, cx| {
            let res = engine
                .dispatch_json("POST", "/api/remote-access/disable", json!({}))
                .await;
            let _ = this.update(cx, |page, cx| {
                page.remote_busy = false;
                page.remote_disable_confirm = false;
                match res {
                    Ok(v) => {
                        page.remote_status = Some(parse_remote_access_status(&v));
                        page.set_banner(true, rust_i18n::t!("ws_settings.pairing.disable_ok").to_string(), cx);
                    }
                    Err(e) => {
                        page.set_banner(
                            false,
                            rust_i18n::t!("ws_settings.pairing.disable_fail", err = e).to_string(),
                            cx,
                        );
                    }
                }
                cx.notify();
            });
        })
        .detach();
    }

    fn render_pairing_tab(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let mut container = div().v_flex().gap_4().w_full();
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
                        .gap_1()
                        .flex_1()
                        .min_w(px(260.))
                        .child(
                            div()
                                .text_base()
                                .font_semibold()
                                .text_color(cx.theme().foreground)
                                .child(rust_i18n::t!("ws_settings.pairing.title").to_string()),
                        )
                        .child(
                            div()
                                .text_xs()
                                .text_color(cx.theme().muted_foreground)
                                .child(rust_i18n::t!("ws_settings.pairing.subtitle").to_string()),
                        ),
                )
                .child(
                    div()
                        .h_flex()
                        .items_center()
                        .gap_2()
                        .flex_shrink_0()
                        .child(
                            Button::new("pairing-refresh")
                                .icon(Icon::new(IconName::RefreshCw).xsmall())
                                .label(rust_i18n::t!("ws_settings.pairing.refresh").to_string())
                                .secondary()
                                .h(px(34.))
                                .px_4()
                                .rounded_full()
                                .on_click(cx.listener(|this, _, _, cx| {
                                    this.load_pairing(cx);
                                })),
                        ),
                ),
        );
        container = container.child(self.render_pairing_generator_card(cx));
        container = container.child(self.render_pairing_challenges_card(cx));
        container = container.child(self.render_paired_devices_card(cx));
        container = container.child(self.render_remote_access_card(cx));
        container
    }

    fn render_pairing_generator_card(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let mut ttl_pills = div().h_flex().items_center().gap_1().flex_wrap();
        for (label, secs) in pairing_ttl_presets() {
            let secs = *secs;
            let active = self.pairing_ttl_secs == secs;
            ttl_pills = ttl_pills.child(
                Button::new(SharedString::from(format!("pairing-ttl-{}", label)))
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
                        this.pairing_ttl_secs = secs;
                        cx.notify();
                    })),
            );
        }
        let mut scope_row = div().h_flex().items_center().gap_3().flex_wrap();
        for (scope, label, desc) in pairing_scope_catalog() {
            let scope_s = (*scope).to_string();
            let checked = self.pairing_scopes.iter().any(|s| s == scope);
            scope_row = scope_row.child(
                div()
                    .h_flex()
                    .items_center()
                    .gap_1p5()
                    .child(
                        Checkbox::new(SharedString::from(format!("pairing-scope-{}", scope)))
                            .label(*label)
                            .checked(checked)
                            .on_change(cx.listener(move |this, now_checked, _, cx| {
                                let scope = scope_s.clone();
                                if *now_checked {
                                    if !this.pairing_scopes.iter().any(|s| s == &scope) {
                                        this.pairing_scopes.push(scope);
                                    }
                                } else {
                                    this.pairing_scopes.retain(|s| s != &scope);
                                }
                                cx.notify();
                            })),
                    )
                    .child(
                        div()
                            .text_size(px(11.))
                            .text_color(cx.theme().muted_foreground)
                            .child(*desc),
                    ),
            );
        }
        Self::render_section_card(cx)
            .child(
                div()
                    .h_flex()
                    .items_center()
                    .gap_2()
                    .child(
                        div()
                            .text_sm()
                            .font_semibold()
                            .text_color(cx.theme().foreground)
                            .child(rust_i18n::t!("ws_settings.pairing.generator_title").to_string()),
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
                            .child(rust_i18n::t!("ws_settings.pairing.device_label").to_string()),
                    )
                    .child(Self::render_input_box(&self.pairing_label_input, cx)),
            )
            .child(
                div()
                    .v_flex()
                    .gap_1()
                    .child(
                        div()
                            .text_xs()
                            .text_color(cx.theme().secondary_foreground)
                            .child(rust_i18n::t!("ws_settings.pairing.code_ttl").to_string()),
                    )
                    .child(ttl_pills),
            )
            .child(
                div()
                    .v_flex()
                    .gap_1()
                    .child(
                        div()
                            .text_xs()
                            .text_color(cx.theme().secondary_foreground)
                            .child(rust_i18n::t!("ws_settings.pairing.allowed_scopes").to_string()),
                    )
                    .child(scope_row),
            )
            .child(
                div()
                    .h_flex()
                    .items_center()
                    .justify_between()
                    .gap_3()
                    .flex_wrap()
                    .child(
                        div()
                            .flex_1()
                            .min_w(px(220.))
                            .text_size(px(11.))
                            .text_color(cx.theme().muted_foreground)
                            .child(rust_i18n::t!("ws_settings.pairing.ttl_hint", max = MAX_PAIRING_ATTEMPTS).to_string()),
                    )
                    .child(
                        Button::new("pairing-generate")
                            .icon(Icon::new(AssetIcon::KeyRound).xsmall())
                            .label(if self.pairing_busy {
                                rust_i18n::t!("ws_settings.pairing.generating").to_string()
                            } else {
                                rust_i18n::t!("ws_settings.pairing.generate_code").to_string()
                            })
                            .primary()
                            .h(px(34.))
                            .px_4()
                            .rounded_full()
                            .disabled(self.pairing_busy)
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.create_pairing_challenge(cx);
                            })),
                    ),
            )
    }

    fn render_pairing_challenges_card(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let now_ms = crate::engine_api::paths::now_ms();
        let mut card = Self::render_section_card(cx).child(
            div()
                .h_flex()
                .items_center()
                .gap_2()
                .child(
                    div()
                        .text_sm()
                        .font_semibold()
                        .text_color(cx.theme().foreground)
                        .child(rust_i18n::t!("ws_settings.pairing.active_codes_title").to_string()),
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
                        .child(rust_i18n::t!("ws_settings.pairing.active_count", count = self.pairing_challenges.len()).to_string()),
                ),
        );
        if self.pairing_challenges.is_empty() {
            card = card.child(
                div()
                    .text_xs()
                    .text_color(cx.theme().muted_foreground)
                    .child(rust_i18n::t!("ws_settings.pairing.no_active_codes").to_string()),
            );
        } else {
            let total = self.pairing_challenges.len();
            let mut list = div().v_flex().w_full();
            for (idx, ch) in self.pairing_challenges.iter().enumerate() {
                list = list.child(self.render_pairing_challenge_row(
                    ch,
                    idx,
                    idx + 1 < total,
                    now_ms,
                    cx,
                ));
            }
            card = card.child(list);
        }
        card
    }

    fn render_pairing_challenge_row(
        &self,
        ch: &PairingChallengeItem,
        idx: usize,
        divider: bool,
        now_ms: u64,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let id_cancel = ch.id.clone();
        let busy = self.pairing_busy;
        let code = ch.code.trim().to_string();
        let copy_code = code.clone();
        let countdown = format_pairing_countdown(ch.expires_ms, now_ms);
        let expiry = format_pairing_timestamp(ch.expires_ms);
        let attempts = pairing_attempts_label(ch.attempts);
        let mut scopes = div().h_flex().items_center().gap_1().flex_wrap();
        for scope in ch.scopes.iter() {
            scopes = scopes.child(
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
                    .child(scope_label(scope)),
            );
        }
        let mut row = div()
            .v_flex()
            .w_full()
            .gap_2()
            .py_3()
            .when(divider, |d| {
                d.border_b_1().border_color(cx.theme().border)
            })
            .child(
                div()
                    .h_flex()
                    .items_center()
                    .justify_between()
                    .gap_2()
                    .flex_wrap()
                    .child(
                        div()
                            .h_flex()
                            .items_center()
                            .gap_2()
                            .flex_wrap()
                            .child(
                                div()
                                    .text_xs()
                                    .font_semibold()
                                    .text_color(cx.theme().foreground)
                                    .child(ch.label.clone()),
                            )
                            .child(scopes)
                            .child(
                                div()
                                    .text_size(px(11.))
                                    .text_color(cx.theme().muted_foreground)
                                    .font_features(tabular_nums())
                                    .child(rust_i18n::t!("ws_settings.pairing.attempts", val = attempts).to_string()),
                            ),
                    )
                    .child(
                        Button::new(SharedString::from(format!(
                            "pairing-challenge-cancel-{}",
                            idx
                        )))
                        .icon(Icon::new(IconName::Close).xsmall())
                        .label(rust_i18n::t!("ws_settings.pairing.cancel_code").to_string())
                        .secondary()
                        .small()
                        .rounded(ButtonRounded::Size(px(999.)))
                        .px_3()
                        .text_color(cx.theme().danger_foreground)
                        .disabled(busy)
                        .on_click(cx.listener(move |this, _, _, cx| {
                            this.cancel_pairing_challenge(id_cancel.clone(), cx);
                        })),
                    ),
            );
        if code.is_empty() {
            row = row.child(
                div()
                    .text_size(px(11.))
                    .text_color(cx.theme().muted_foreground)
                    .child(rust_i18n::t!("ws_settings.pairing.other_session_code").to_string()),
            );
        } else {
            row = row.child(
                div()
                    .h_flex()
                    .items_center()
                    .justify_between()
                    .gap_3()
                    .px_3()
                    .py_2()
                    .rounded_lg()
                    .bg(cx.theme().background)
                    .border_1()
                    .border_color(cx.theme().input)
                    .child(
                        div()
                            .text_size(px(24.))
                            .font_family(cx.theme().mono_font_family.clone())
                            .font_semibold()
                            .text_color(cx.theme().foreground)
                            .font_features(tabular_nums())
                            .child(code),
                    )
                    .child(
                        Button::new("pairing-code-copy")
                            .icon(Icon::new(AssetIcon::Copy).xsmall())
                            .label(rust_i18n::t!("ws_settings.pairing.copy_code").to_string())
                            .secondary()
                            .small()
                            .rounded(ButtonRounded::Size(px(999.)))
                            .px_3()
                            .on_click(cx.listener(move |this, _, _, cx| {
                                cx.write_to_clipboard(ClipboardItem::new_string(
                                    copy_code.clone(),
                                ));
                                this.set_banner(true, rust_i18n::t!("ws_settings.pairing.copied_code").to_string(), cx);
                            })),
                    ),
            );
        }
        row.child(
            div()
                .h_flex()
                .items_center()
                .gap_3()
                .flex_wrap()
                .text_size(px(11.))
                .text_color(cx.theme().muted_foreground)
                .font_features(tabular_nums())
                .child(rust_i18n::t!("ws_settings.pairing.expires_in", countdown = countdown, expiry = expiry).to_string())
                .child(rust_i18n::t!("ws_settings.pairing.attempts", val = format!("{}/{}", ch.attempts.min(MAX_PAIRING_ATTEMPTS), MAX_PAIRING_ATTEMPTS)).to_string()),
        )
    }

    fn render_paired_devices_card(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let active_count = self.pairing_devices.iter().filter(|d| !d.revoked).count();
        let mut card = Self::render_section_card(cx).child(
            div()
                .h_flex()
                .items_center()
                .gap_2()
                .child(
                    div()
                        .text_sm()
                        .font_semibold()
                        .text_color(cx.theme().foreground)
                        .child(rust_i18n::t!("ws_settings.pairing.paired_devices").to_string()),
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
                        .child(rust_i18n::t!("ws_settings.pairing.active_total", active = active_count, total = self.pairing_devices.len()).to_string()),
                ),
        );
        if self.pairing_devices.is_empty() {
            card = card.child(
                div()
                    .text_xs()
                    .text_color(cx.theme().muted_foreground)
                    .child(rust_i18n::t!("ws_settings.pairing.no_paired_devices").to_string()),
            );
        } else {
            let total = self.pairing_devices.len();
            let mut list = div().v_flex().w_full();
            for (idx, dev) in self.pairing_devices.iter().enumerate() {
                list = list.child(self.render_paired_device_row(
                    dev,
                    idx,
                    idx + 1 < total,
                    cx,
                ));
            }
            card = card.child(list);
        }
        card
    }

    fn render_paired_device_row(
        &self,
        dev: &PairedDeviceItem,
        idx: usize,
        divider: bool,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let id_confirm = dev.id.clone();
        let id_revoke = dev.id.clone();
        let busy = self.pairing_busy;
        let confirming = self.pairing_revoke_confirm.as_deref() == Some(dev.id.as_str());
        let last_used = dev
            .last_used_ms
            .map(format_pairing_timestamp)
            .unwrap_or_else(|| rust_i18n::t!("ws_settings.pairing.never").to_string());
        let created = format_pairing_timestamp(dev.created_ms);
        let mut scopes = div().h_flex().items_center().gap_1().flex_wrap();
        for scope in dev.scopes.iter() {
            scopes = scopes.child(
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
                    .child(scope_label(scope)),
            );
        }
        let mut row = div()
            .v_flex()
            .w_full()
            .gap_2()
            .py_3()
            .when(divider, |d| {
                d.border_b_1().border_color(cx.theme().border)
            })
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
                            .flex_1()
                            .min_w(px(200.))
                            .gap_1()
                            .child(
                                div()
                                    .h_flex()
                                    .items_center()
                                    .gap_2()
                                    .flex_wrap()
                                    .child(
                                        div()
                                            .text_xs()
                                            .font_semibold()
                                            .text_color(cx.theme().foreground)
                                            .child(dev.name.clone()),
                                    )
                                    .when(dev.revoked, |d| {
                                        d.child(
                                            div()
                                                .px_2()
                                                .py(px(1.))
                                                .rounded_full()
                                                .bg(cx.theme().background)
                                                .border_1()
                                                .border_color(cx.theme().danger)
                                                .text_size(px(11.))
                                                .font_medium()
                                                .text_color(cx.theme().danger_foreground)
                                                .child(rust_i18n::t!("ws_settings.pairing.revoked").to_string()),
                                        )
                                    })
                                    .child(scopes),
                            )
                            .child(
                                div()
                                    .text_size(px(11.))
                                    .font_family(cx.theme().mono_font_family.clone())
                                    .text_color(cx.theme().muted_foreground)
                                    .truncate()
                                    .child(rust_i18n::t!("ws_settings.pairing.token_prefix", prefix = dev.token_prefix).to_string()),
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
                                    .child(rust_i18n::t!("ws_settings.pairing.created", date = created).to_string())
                                    .child(rust_i18n::t!("ws_settings.pairing.last_used", date = last_used).to_string()),
                            ),
                    )
                    .when(!dev.revoked, |d| {
                        d.child(
                            Button::new(SharedString::from(format!("pairing-device-revoke-{}", idx)))
                                .icon(Icon::new(AssetIcon::Trash).xsmall())
                                .label(rust_i18n::t!("ws_settings.pairing.revoke").to_string())
                                .secondary()
                                .small()
                                .rounded(ButtonRounded::Size(px(999.)))
                                .px_3()
                                .text_color(cx.theme().danger_foreground)
                                .disabled(busy)
                                .on_click(cx.listener(move |this, _, _, cx| {
                                    this.pairing_revoke_confirm = Some(id_revoke.clone());
                                    cx.notify();
                                })),
                        )
                    }),
            );
        if confirming && !dev.revoked {
            row = row.child(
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
                            .child(rust_i18n::t!("ws_settings.pairing.confirm_revoke_msg", name = dev.name).to_string()),
                    )
                    .child(
                        div()
                            .h_flex()
                            .items_center()
                            .gap_1()
                            .child(
                                Button::new(SharedString::from(format!(
                                    "pairing-revoke-cancel-{}",
                                    idx
                                )))
                                .label(rust_i18n::t!("ws_settings.mcp.cancel").to_string())
                                .ghost()
                                .small()
                                .rounded(ButtonRounded::Size(px(999.)))
                                .px_3()
                                .on_click(cx.listener(|this, _, _, cx| {
                                    this.pairing_revoke_confirm = None;
                                    cx.notify();
                                })),
                            )
                            .child(
                                Button::new(SharedString::from(format!(
                                    "pairing-revoke-confirm-{}",
                                    idx
                                )))
                                .label(rust_i18n::t!("ws_settings.pairing.confirm_revoke").to_string())
                                .danger()
                                .small()
                                .rounded(ButtonRounded::Size(px(999.)))
                                .px_3()
                                .disabled(busy)
                                .on_click(cx.listener(move |this, _, _, cx| {
                                    this.revoke_paired_device(id_confirm.clone(), cx);
                                })),
                            ),
                    ),
            );
        }
        row
    }

    fn render_remote_access_card(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let status = self.remote_status.clone();
        let mut card = Self::render_section_card(cx).child(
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
                        .child(rust_i18n::t!("ws_settings.pairing.remote_title").to_string()),
                )
                .when_some(status.clone(), |d, st| {
                    d.child(
                        div()
                            .h_flex()
                            .items_center()
                            .gap_1p5()
                            .child(
                                div()
                                    .w(px(7.))
                                    .h(px(7.))
                                    .rounded_full()
                                    .bg(if st.enabled {
                                        cx.theme().success
                                    } else {
                                        cx.theme().muted_foreground
                                    }),
                            )
                            .child(
                                div()
                                    .text_size(px(11.))
                                    .font_medium()
                                    .text_color(cx.theme().secondary_foreground)
                                    .child(remote_access_state_label(st.enabled)),
                            ),
                    )
                }),
        );
        match status {
            None => {
                card = card.child(
                    div()
                        .text_xs()
                        .text_color(cx.theme().muted_foreground)
                        .child(rust_i18n::t!("ws_settings.pairing.remote_unavailable").to_string()),
                );
            }
            Some(st) => {
                let yes_no = |b: bool| {
                    if b {
                        rust_i18n::t!("ws_settings.pairing.yes").to_string()
                    } else {
                        rust_i18n::t!("ws_settings.pairing.no").to_string()
                    }
                };
                let mut meta = div()
                    .v_flex()
                    .gap_1()
                    .text_size(px(11.))
                    .text_color(cx.theme().secondary_foreground)
                    .font_features(tabular_nums())
                    .child(rust_i18n::t!("ws_settings.pairing.bind_host", host = st.bind_hostname).to_string())
                    .child(rust_i18n::t!("ws_settings.pairing.require_pairing", val = yes_no(st.require_pairing)).to_string())
                    .child(rust_i18n::t!("ws_settings.pairing.auth_configured", val = yes_no(st.auth_configured)).to_string())
                    .child(rust_i18n::t!("ws_settings.pairing.paired_count", count = st.paired_devices_count).to_string())
                    .child(rust_i18n::t!("ws_settings.pairing.pending_challenges", count = st.pending_challenges_count).to_string());
                if let Some(url) = st.listen_url.as_ref().filter(|s| !s.trim().is_empty()) {
                    meta = meta.child(rust_i18n::t!("ws_settings.pairing.listen_url", url = url).to_string());
                }
                if let Some(url) = st.public_url.as_ref().filter(|s| !s.trim().is_empty()) {
                    meta = meta.child(rust_i18n::t!("ws_settings.pairing.public_url", url = url).to_string());
                }
                if !st.allowed_origins.is_empty() {
                    meta = meta.child(rust_i18n::t!("ws_settings.pairing.allowed_origins", origins = st.allowed_origins.join(", ")).to_string());
                }
                card = card.child(meta);
                if st.enabled {
                    if self.remote_disable_confirm {
                        card = card.child(
                            div()
                                .h_flex()
                                .items_center()
                                .justify_between()
                                .gap_2()
                                .flex_wrap()
                                .px_3()
                                .py_2()
                                .rounded_lg()
                                .bg(cx.theme().background)
                                .border_1()
                                .border_color(cx.theme().danger)
                                .child(
                                    div()
                                        .flex_1()
                                        .min_w(px(200.))
                                        .text_xs()
                                        .text_color(cx.theme().foreground)
                                        .child(rust_i18n::t!("ws_settings.pairing.disable_confirm_msg").to_string()),
                                )
                                .child(
                                    div()
                                        .h_flex()
                                        .items_center()
                                        .gap_1()
                                        .flex_shrink_0()
                                        .child(
                                            Button::new("remote-disable-cancel")
                                                .label(rust_i18n::t!("ws_settings.mcp.cancel").to_string())
                                                .ghost()
                                                .small()
                                                .rounded(ButtonRounded::Size(px(999.)))
                                                .px_3()
                                                .on_click(cx.listener(|this, _, _, cx| {
                                                    this.remote_disable_confirm = false;
                                                    cx.notify();
                                                })),
                                        )
                                        .child(
                                            Button::new("remote-disable-confirm")
                                                .label(rust_i18n::t!("ws_settings.pairing.confirm_disable").to_string())
                                                .danger()
                                                .small()
                                                .rounded(ButtonRounded::Size(px(999.)))
                                                .px_3()
                                                .disabled(self.remote_busy)
                                                .on_click(cx.listener(|this, _, _, cx| {
                                                    this.disable_remote_access(cx);
                                                })),
                                        ),
                                ),
                        );
                    } else {
                        card = card.child(
                            div()
                                .h_flex()
                                .items_center()
                                .justify_between()
                                .gap_3()
                                .flex_wrap()
                                .child(
                                    div()
                                        .flex_1()
                                        .min_w(px(200.))
                                        .text_size(px(11.))
                                        .text_color(cx.theme().muted_foreground)
                                        .child(rust_i18n::t!("ws_settings.pairing.emergency_hint").to_string()),
                                )
                                .child(
                                    Button::new("remote-disable")
                                        .icon(Icon::new(AssetIcon::Lock).xsmall())
                                        .label(if self.remote_busy {
                                            rust_i18n::t!("ws_settings.pairing.disabling").to_string()
                                        } else {
                                            rust_i18n::t!("ws_settings.pairing.disable_remote").to_string()
                                        })
                                        .danger()
                                        .small()
                                        .rounded(ButtonRounded::Size(px(999.)))
                                        .px_3()
                                        .disabled(self.remote_busy)
                                        .on_click(cx.listener(|this, _, _, cx| {
                                            this.remote_disable_confirm = true;
                                            cx.notify();
                                        })),
                                ),
                        );
                    }
                } else {
                    card = card.child(
                        div()
                            .text_size(px(11.))
                            .text_color(cx.theme().muted_foreground)
                            .child(rust_i18n::t!("ws_settings.pairing.remote_disabled").to_string()),
                    );
                }
            }
        }
        card
    }


    fn render_section_card(cx: &gpui_kit::App) -> gpui_kit::Div {
        div()
            .v_flex()
            .flex_shrink_0()
            .gap_3()
            .p_4()
            .rounded_lg()
            .bg(cx.theme().secondary)
            .border_1()
            .border_color(cx.theme().border)
    }

    fn render_input_box(state: &Entity<InputState>, cx: &gpui_kit::App) -> impl IntoElement {
        rounded_input_box(state, cx).h(px(38.))
    }

    fn shortcut_label(id: &str) -> String {
        rust_i18n::t!(format!("ws_settings.shortcuts.actions.{}", id)).to_string()
    }

    fn record_shortcut(
        &mut self,
        target_id: &'static str,
        binding: String,
        cx: &mut Context<Self>,
    ) -> Option<BTreeMap<String, String>> {
        self.recording_shortcut_id = None;
        let specs: Vec<(&str, &str)> = EDITABLE_SHORTCUTS
            .iter()
            .map(|s| (s.id, s.default_key))
            .collect();
        if let Some(conflict_id) =
            find_shortcut_conflict(target_id, &binding, &specs, &self.shortcut_overrides)
        {
            self.status_message = Some((
                false,
                rust_i18n::t!(
                    "ws_settings.shortcuts.conflict",
                    key = format_shortcut_display(&binding),
                    action = Self::shortcut_label(&conflict_id)
                )
                .to_string()
                .into(),
            ));
            cx.notify();
            return None;
        }
        let default_key = EDITABLE_SHORTCUTS
            .iter()
            .find(|s| s.id == target_id)
            .map(|s| s.default_key);
        if default_key.is_some_and(|d| d.eq_ignore_ascii_case(&binding)) {
            self.shortcut_overrides.remove(target_id);
        } else {
            self.shortcut_overrides
                .insert(target_id.to_string(), binding.clone());
        }
        save_shortcuts(&self.shortcut_overrides);
        self.status_message = Some((
            true,
            rust_i18n::t!(
                "ws_settings.shortcuts.saved",
                key = format_shortcut_display(&binding)
            )
            .to_string()
            .into(),
        ));
        cx.notify();
        Some(self.shortcut_overrides.clone())
    }

    fn render_shortcuts_tab(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let has_overrides = !self.shortcut_overrides.is_empty();
        div()
            .v_flex()
            .w_full()
            .gap_3()
            .child(
                div()
                    .h_flex()
                    .items_center()
                    .justify_between()
                    .gap_2()
                    .child(
                        div()
                            .v_flex()
                            .gap_0p5()
                            .min_w_0()
                            .child(
                                div()
                                    .text_xs()
                                    .font_semibold()
                                    .text_color(cx.theme().foreground)
                                    .child(rust_i18n::t!("ws_settings.shortcuts.heading").to_string()),
                            )
                            .child(
                                div()
                                    .text_xs()
                                    .text_color(cx.theme().muted_foreground)
                                    .child(rust_i18n::t!("ws_settings.shortcuts.desc").to_string()),
                            ),
                    )
                    .child(
                        Button::new("ws-shortcuts-reset-all")
                            .label(rust_i18n::t!("ws_settings.shortcuts.reset_all").to_string())
                            .secondary()
                            .xsmall()
                            .rounded(ButtonRounded::Size(px(999.)))
                            .disabled(!has_overrides)
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.recording_shortcut_id = None;
                                this.shortcut_overrides.clear();
                                save_shortcuts(&this.shortcut_overrides);
                                let empty = BTreeMap::new();
                                cx.defer(move |cx| {
                                    apply_shell_keybindings(cx, &empty);
                                });
                                this.status_message = Some((
                                    true,
                                    rust_i18n::t!("ws_settings.shortcuts.reset_all_ok")
                                        .to_string()
                                        .into(),
                                ));
                                cx.notify();
                            })),
                    ),
            )
            .child(
                div()
                    .v_flex()
                    .w_full()
                    .gap_1p5()
                    .children(EDITABLE_SHORTCUTS.into_iter().map(|spec| {
                        let is_recording = self.recording_shortcut_id == Some(spec.id);
                        let is_custom = self.shortcut_overrides.contains_key(spec.id);
                        let effective = self
                            .shortcut_overrides
                            .get(spec.id)
                            .map(|s| s.as_str())
                            .unwrap_or(spec.default_key);
                        let badge_label = if is_recording {
                            rust_i18n::t!("ws_settings.shortcuts.press_keys").to_string()
                        } else {
                            format_shortcut_display(effective)
                        };
                        let id_rec = spec.id;
                        let id_rst = spec.id;
                        let btn = Button::new(SharedString::from(format!("ws-shortcut-{}", spec.id)))
                            .label(badge_label)
                            .xsmall()
                            .rounded(ButtonRounded::Size(px(999.)))
                            .on_click(cx.listener(move |this, _, _, cx| {
                                this.recording_shortcut_id = if this.recording_shortcut_id == Some(id_rec) {
                                    None
                                } else {
                                    Some(id_rec)
                                };
                                this.status_message = None;
                                cx.notify();
                            }));
                        let btn = if is_recording {
                            btn.primary()
                        } else if is_custom {
                            btn.secondary()
                        } else {
                            btn.outline()
                        };
                        div()
                            .h_flex()
                            .w_full()
                            .items_center()
                            .justify_between()
                            .gap_2()
                            .px_3()
                            .py_2()
                            .rounded_lg()
                            .bg(cx.theme().background)
                            .border_1()
                            .border_color(if is_recording {
                                cx.theme().primary
                            } else {
                                cx.theme().border
                            })
                            .child(
                                div()
                                    .text_xs()
                                    .font_medium()
                                    .text_color(cx.theme().foreground)
                                    .child(Self::shortcut_label(spec.id)),
                            )
                            .child(
                                div()
                                    .h_flex()
                                    .items_center()
                                    .gap_1p5()
                                    .child(btn)
                                    .when(is_custom, |row| {
                                        row.child(
                                            icon_pill_button(
                                                SharedString::from(format!(
                                                    "ws-shortcut-reset-{}",
                                                    spec.id
                                                )),
                                                IconName::Undo2,
                                                rust_i18n::t!("ws_settings.shortcuts.reset")
                                                    .to_string(),
                                            )
                                            .xsmall()
                                            .on_click(cx.listener(move |this, _, _, cx| {
                                                this.recording_shortcut_id = None;
                                                this.shortcut_overrides.remove(id_rst);
                                                save_shortcuts(&this.shortcut_overrides);
                                                let overrides = this.shortcut_overrides.clone();
                                                cx.defer(move |cx| {
                                                    apply_shell_keybindings(cx, &overrides);
                                                });
                                                this.status_message = Some((
                                                    true,
                                                    rust_i18n::t!("ws_settings.shortcuts.reset_ok")
                                                        .to_string()
                                                        .into(),
                                                ));
                                                cx.notify();
                                            })),
                                        )
                                    }),
                            )
                    })),
            )
    }
}

impl Render for WorkspaceSettingsModal {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let ws_label: SharedString = if self.workspace_dir.trim().is_empty() {
            rust_i18n::t!("ws_settings.no_workspace").to_string().into()
        } else {
            self.workspace_dir.clone().into()
        };
        let tabs = [
            (
                WorkspaceSettingsTab::General,
                "General",
                rust_i18n::t!("ws_settings.tab_general").to_string(),
                Icon::new(IconName::Settings2),
            ),
            (
                WorkspaceSettingsTab::Mcp,
                "MCP Servers",
                rust_i18n::t!("ws_settings.tab_mcp").to_string(),
                Icon::new(IconName::Network),
            ),
            (
                WorkspaceSettingsTab::Pairing,
                "Pairing & Remote",
                rust_i18n::t!("ws_settings.tab_pairing").to_string(),
                Icon::new(AssetIcon::Link),
            ),
            (
                WorkspaceSettingsTab::Shortcuts,
                "Shortcuts",
                rust_i18n::t!("ws_settings.tab_shortcuts").to_string(),
                Icon::new(AssetIcon::SlidersHorizontal),
            ),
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
            .children(tabs.into_iter().map(|(tab, id_key, label, icon)| {
                let active = self.active_tab == tab;
                div()
                    .id(SharedString::from(format!("ws-settings-tab-{}", id_key)))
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
                        this.recording_shortcut_id = None;
                        this.status_message = None;
                        if tab == WorkspaceSettingsTab::Mcp && this.mcp_state == McpLoadState::Idle {
                            this.load_mcp(cx);
                        }
                        if tab == WorkspaceSettingsTab::Pairing
                            && this.pairing_state == McpLoadState::Idle
                        {
                            this.load_pairing(cx);
                        }
                        cx.notify();
                    }))
                    .child(icon.xsmall())
                    .child(label)
            }));

        div()
            .id("workspace-settings-body")
            .v_flex()
            .w_full()
            .h(px(540.))
            .gap_3()
            .child(
                div()
                    .text_xs()
                    .text_color(cx.theme().muted_foreground)
                    .child(ws_label),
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
                                WorkspaceSettingsTab::Pairing => {
                                    self.render_pairing_tab(cx).into_any_element()
                                }
                                WorkspaceSettingsTab::Shortcuts => {
                                    self.render_shortcuts_tab(cx).into_any_element()
                                }
                            }),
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
        let cfg_dir = dir.join(".arunika");
        std::fs::create_dir_all(&cfg_dir).unwrap();
        let cfg_path = cfg_dir.join("arunika.json");
        std::fs::write(&cfg_path, r#"{"theme":"dark"}"#).unwrap();
        let ws = dir.to_string_lossy().to_string();
        assert_eq!(load_busy_turn_mode(&ws), "queue");
        save_busy_turn_mode(&ws, "interrupt").unwrap();
        assert_eq!(load_busy_turn_mode(&ws), "interrupt");
        let saved: Value =
            serde_json::from_str(&std::fs::read_to_string(&cfg_path).unwrap()).unwrap();
        assert_eq!(saved["theme"], "dark");
        assert_eq!(saved["busyTurnMode"], "interrupt");
        assert!(!dir.join("arunika.json").exists());
        let _ = std::fs::remove_dir_all(&dir);
    }
}
